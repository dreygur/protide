use notify::{Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use std::cell::Cell;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};
use tracing::{debug, warn};
use uuid::Uuid;

use super::error::SyncError;
use super::folder_io::{read_regular, write_new};
use super::seal::{MAX_SEALED_LEN, open_entry, seal_entry};
use super::types::{CrdtEntry, GroupSecret};

/// Context of every entry sealed for a sync folder. It differs from every
/// gossip topic, so a folder seal never opens as a P2P message or the
/// reverse.
const FOLDER_AAD: &str = "protide file sync v1";

/// Folder Protide owns inside the shared directory.
const PROTIDE_DIR: &str = ".protide";

/// Folder of entry files inside `PROTIDE_DIR`.
const ENTRIES_DIR: &str = "entries";

/// Extension of a sealed entry file, named by its entry id.
const ENTRY_EXT: &str = "crdt";

/// Extension of a file still being written, renamed to `ENTRY_EXT` once
/// whole so no peer reads half an entry.
const TMP_EXT: &str = "tmp";

/// Associated data of the file of entry `id`: the folder context bound to
/// the id, so a sealed entry never opens under another file name.
fn folder_aad(id: &Uuid) -> String {
    format!("{FOLDER_AAD}|{id}")
}

/// The extension of `path`, when it is valid UTF 8.
fn extension(path: &Path) -> Option<&str> {
    path.extension().and_then(|e| e.to_str())
}

/// The entry id an entry file is named by. Temp files and foreign files
/// name none.
fn path_to_uuid(path: &Path) -> Option<Uuid> {
    if extension(path) == Some(TMP_EXT) {
        return None;
    }
    Uuid::parse_str(path.file_stem()?.to_str()?).ok()
}

/// Whether the watcher event is a created or changed entry file. A delete
/// reaches peers as a tombstone file, so removals never matter.
fn is_entry_change(event: &Event) -> bool {
    matches!(event.kind, EventKind::Create(_) | EventKind::Modify(_))
        && (event.paths.iter()).any(|p| matches!(extension(p), Some(ENTRY_EXT | TMP_EXT)))
}

/// The entry in the file at `path`, opened under the key of `secret`
/// for the id its name carries. A file that does not open, or holds
/// another entry, is skipped unread: it was sealed by another group,
/// altered, renamed, or written in the clear by an older version.
fn open_file(path: &Path, secret: Option<&GroupSecret>) -> Option<CrdtEntry> {
    let id = path_to_uuid(path)?;
    let data = read_regular(path)?;
    let entry = secret
        .and_then(|s| open_entry(s, &folder_aad(&id), &data))
        .filter(|entry| entry.id == id);
    if entry.is_none() {
        debug!("[FileSync] Skipped a sync file that did not open");
    }
    entry
}

/// Ids of every entry file in `entries`. An unreadable folder holds none
/// as far as sync can tell, so it is logged and read as empty.
fn scan_existing(entries: &Path) -> Vec<Uuid> {
    match fs::read_dir(entries) {
        Ok(dir) => dir
            .flatten()
            .filter_map(|e| path_to_uuid(&e.path()))
            .collect(),
        Err(e) => {
            warn!("[FileSync] Cannot list {}: {}", entries.display(), e);
            Vec::new()
        }
    }
}

/// Folder sync for BYOB backends: one sealed file per CRDT entry in a
/// shared `.protide/entries` folder.
///
/// Each file is sealed under the key of the sync group, so anyone else
/// with access to the shared folder can neither read nor inject entries.
/// One file per entry leaves the sync service (Dropbox, Google Drive,
/// OneDrive) no file level conflict to resolve.
pub struct FileSync {
    /// The entries folder inside the shared directory
    entries: PathBuf,
    /// Entry files the watcher saw created or changed, opened on poll under
    /// the group key current at that time
    watch_rx: Receiver<PathBuf>,
    /// Kept alive so the watcher keeps reporting
    _watcher: RecommendedWatcher,
    /// Whether the warning that folder sync needs a group was logged
    warned_no_group: Cell<bool>,
}

impl FileSync {
    /// Open the sync folder inside `root`, creating it when missing, and
    /// start watching it. `root` is a directory a sync service shares,
    /// such as a Dropbox, Google Drive or OneDrive folder or a git checkout.
    pub fn open(root: &Path) -> Result<Self, SyncError> {
        let entries = root.join(PROTIDE_DIR).join(ENTRIES_DIR);
        fs::create_dir_all(&entries).map_err(|source| SyncError::CreateFolder {
            path: entries.clone(),
            source,
        })?;
        let watch_err = |source| SyncError::WatchFolder {
            path: entries.clone(),
            source,
        };

        let (watch_tx, watch_rx) = mpsc::channel::<PathBuf>();
        let mut watcher =
            notify::recommended_watcher(move |result: Result<Event, notify::Error>| {
                let event = match result {
                    Ok(event) => event,
                    Err(e) => {
                        warn!("[FileSync] Watcher error: {}", e);
                        return;
                    }
                };
                if !is_entry_change(&event) {
                    return;
                }
                for path in event.paths {
                    // Fails only once FileSync, the receiver, is gone.
                    let _ = watch_tx.send(path);
                }
            })
            .map_err(watch_err)?;
        watcher
            .watch(&entries, RecursiveMode::NonRecursive)
            .map_err(watch_err)?;

        Ok(Self {
            entries,
            watch_rx,
            _watcher: watcher,
            warned_no_group: Cell::new(false),
        })
    }

    /// Path of the file of entry `id`.
    fn entry_path(&self, id: &Uuid) -> PathBuf {
        self.entries.join(format!("{id}.{ENTRY_EXT}"))
    }

    /// A temp file name nobody can predict, so none can be planted for it.
    fn entry_path_tmp(&self, id: &Uuid) -> PathBuf {
        let nonce = Uuid::new_v4().simple();
        self.entries.join(format!("{id}.{nonce}.{TMP_EXT}"))
    }

    /// Write `entry` to its own file, sealed under the key of `secret`.
    /// A node without a group has no key and writes nothing; the first
    /// such write logs why.
    pub fn write_entry(
        &self,
        secret: Option<&GroupSecret>,
        entry: &CrdtEntry,
    ) -> Result<(), SyncError> {
        let Some(secret) = secret else {
            if !self.warned_no_group.replace(true) {
                warn!(
                    "[FileSync] Folder sync needs a sync group: nothing is written to the \
                     shared folder until this node pairs with a group"
                );
            }
            return Ok(());
        };
        let id = entry.id;
        let data =
            seal_entry(secret, &folder_aad(&id), entry).ok_or(SyncError::SealEntry { id })?;
        if data.len() > MAX_SEALED_LEN {
            return Err(SyncError::EntryTooLarge {
                id,
                len: data.len(),
            });
        }
        // Written whole under a temp name, then renamed, so a peer never
        // reads half an entry.
        let tmp_path = self.entry_path_tmp(&id);
        if let Err(source) = write_new(&tmp_path, &data) {
            if let Err(rm) = fs::remove_file(&tmp_path) {
                debug!("[FileSync] Left a temp file behind: {}", rm);
            }
            return Err(SyncError::WriteEntry {
                path: tmp_path,
                source,
            });
        }
        let path = self.entry_path(&id);
        fs::rename(&tmp_path, &path).map_err(|source| SyncError::WriteEntry { path, source })
    }

    /// Remove the file of entry `id`. A file already gone is not an error.
    pub fn delete_entry(&self, id: &Uuid) -> Result<(), SyncError> {
        let path = self.entry_path(id);
        match fs::remove_file(&path) {
            Err(e) if e.kind() != ErrorKind::NotFound => {
                Err(SyncError::DeleteEntry { path, source: e })
            }
            _ => Ok(()),
        }
    }

    /// Entries in the files that changed since the last poll and open
    /// under the key of `secret`. Never blocks.
    pub fn poll_changed(&self, secret: Option<&GroupSecret>) -> Vec<CrdtEntry> {
        self.watch_rx
            .try_iter()
            .filter_map(|path| open_file(&path, secret))
            .collect()
    }

    /// Every entry on disk that opens under the key of `secret`, read once
    /// at startup to catch up on what changed while this node was closed.
    pub fn read_all_entries(&self, secret: Option<&GroupSecret>) -> Vec<CrdtEntry> {
        scan_existing(&self.entries)
            .iter()
            .filter_map(|id| open_file(&self.entry_path(id), secret))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::super::seal::NONCE_LEN;
    use super::*;
    use crate::sync::crdt::CrdtStore;
    use crate::sync::{DataType, NodeId, SyncConfig, SyncEngine, SyncEvent};
    use crate::test_support::TempDir;

    const FIELD_VALUE: &str = "https://internal.example/token-4f2a";
    const GROUP: GroupSecret = GroupSecret([1; 32]);
    const OTHER_GROUP: GroupSecret = GroupSecret([2; 32]);

    fn folder() -> TempDir {
        TempDir::new("protide_file_sync_test")
    }

    fn node(tmp: &TempDir) -> FileSync {
        FileSync::open(tmp.path()).unwrap()
    }

    fn request_entry() -> CrdtEntry {
        let data = format!(r#"{{"url":"{FIELD_VALUE}"}}"#);
        CrdtStore::new(NodeId::new()).apply_local(DataType::Request, data)
    }

    /// Paths of every file in the entries folder.
    fn entry_files(sync: &FileSync) -> Vec<PathBuf> {
        let dir = fs::read_dir(&sync.entries).unwrap();
        dir.flatten().map(|e| e.path()).collect()
    }

    /// An engine on the folder of `tmp`, in the group of `secret` if any.
    fn engine(tmp: &TempDir, secret: Option<GroupSecret>) -> SyncEngine {
        let mut engine = SyncEngine::new(SyncConfig {
            sync_folder: Some(tmp.path().to_path_buf()),
            group_secret: secret,
            ..Default::default()
        });
        engine.init();
        engine
    }

    #[test]
    fn two_nodes_in_the_same_group_share_entries_through_the_folder() {
        let tmp = folder();
        let (alice, bob) = (node(&tmp), node(&tmp));
        let entry = request_entry();
        alice.write_entry(Some(&GROUP), &entry).unwrap();

        let entries = bob.read_all_entries(Some(&GROUP));
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].id, entry.id);
        assert_eq!(entries[0].data, entry.data);
    }

    #[test]
    fn an_engine_loads_the_entries_another_member_wrote() {
        let tmp = folder();
        let mut alice = engine(&tmp, Some(GROUP));
        let entry = alice.apply_local_change(DataType::Request, FIELD_VALUE.into());
        let bob = engine(&tmp, Some(GROUP));
        assert_eq!(bob.store.get(&entry.id).unwrap().data, FIELD_VALUE);
    }

    /// REGRESSION: entries were written as plaintext JSON, readable by
    /// anyone with access to the shared folder.
    #[test]
    fn the_folder_holds_nothing_another_group_or_a_loner_can_read() {
        let tmp = folder();
        let alice = node(&tmp);
        alice.write_entry(Some(&GROUP), &request_entry()).unwrap();

        let plain = FIELD_VALUE.as_bytes();
        for path in entry_files(&alice) {
            let data = fs::read(path).unwrap();
            assert!(!data.windows(plain.len()).any(|w| w == plain));
            assert!(serde_json::from_slice::<CrdtEntry>(&data).is_err());
        }
        let outsider = node(&tmp);
        assert!(outsider.read_all_entries(Some(&OTHER_GROUP)).is_empty());
        assert!(outsider.read_all_entries(None).is_empty());
        let mut loner = engine(&tmp, None);
        assert!(loner.store.is_empty());
        assert!(loner.tick().is_empty());
    }

    #[test]
    fn files_from_another_group_or_in_the_clear_are_rejected() {
        let tmp = folder();
        let (alice, mallory) = (node(&tmp), node(&tmp));
        mallory
            .write_entry(Some(&OTHER_GROUP), &request_entry())
            .unwrap();
        let legacy = request_entry();
        let json = serde_json::to_vec(&legacy).unwrap();
        fs::write(alice.entry_path(&legacy.id), json).unwrap();

        assert_eq!(entry_files(&alice).len(), 2);
        assert!(alice.read_all_entries(Some(&GROUP)).is_empty());
    }

    #[test]
    fn a_tampered_file_is_rejected() {
        let tmp = folder();
        let sync = node(&tmp);
        let entry = request_entry();
        sync.write_entry(Some(&GROUP), &entry).unwrap();
        let path = sync.entry_path(&entry.id);
        let intact = fs::read(&path).unwrap();

        for i in [0, NONCE_LEN, intact.len() - 1] {
            let mut tampered = intact.clone();
            tampered[i] ^= 1;
            fs::write(&path, &tampered).unwrap();
            assert!(sync.read_all_entries(Some(&GROUP)).is_empty(), "byte {i}");
        }
        fs::write(&path, &intact).unwrap();
        assert_eq!(sync.read_all_entries(Some(&GROUP)).len(), 1);
    }

    /// REGRESSION: with a fixed associated data, a sealed entry copied to
    /// the file name of another entry still opened.
    #[test]
    fn a_sealed_file_copied_to_another_name_is_rejected() {
        let tmp = folder();
        let sync = node(&tmp);
        let (entry, other) = (request_entry(), request_entry());
        sync.write_entry(Some(&GROUP), &entry).unwrap();
        let sealed = fs::read(sync.entry_path(&entry.id)).unwrap();
        fs::remove_file(sync.entry_path(&entry.id)).unwrap();
        fs::write(sync.entry_path(&other.id), sealed).unwrap();
        assert!(sync.read_all_entries(Some(&GROUP)).is_empty());
    }

    /// The sealed file of `id` currently in the folder of `tmp`.
    fn sealed_file(tmp: &TempDir, id: &Uuid) -> Vec<u8> {
        fs::read(node(tmp).entry_path(id)).unwrap()
    }

    /// Put `sealed` back as the file of `id` and merge whatever the folder
    /// then holds into `to`, returning the events the merge reported.
    fn replay(tmp: &TempDir, to: &mut SyncEngine, id: &Uuid, sealed: &[u8]) -> Vec<SyncEvent> {
        let reader = node(tmp);
        fs::write(reader.entry_path(id), sealed).unwrap();
        let entries = reader.read_all_entries(Some(&GROUP));
        assert_eq!(entries.len(), 1, "the replayed file opens");
        let mut events = Vec::new();
        for entry in entries {
            to.merge_remote_entry(entry, &mut events);
        }
        events
    }

    #[test]
    fn replaying_an_older_sealed_version_changes_nothing() {
        let tmp = folder();
        let mut alice = engine(&tmp, Some(GROUP));
        let id = alice.apply_local_change(DataType::Request, "v1".into()).id;
        let v1 = sealed_file(&tmp, &id);
        alice.update_local_change(id, DataType::Request, "v2".into());

        let mut bob = engine(&tmp, Some(GROUP));
        assert!(replay(&tmp, &mut bob, &id, &v1).is_empty());
        assert_eq!(bob.store.get(&id).unwrap().data, "v2");
    }

    #[test]
    fn replaying_a_version_from_before_a_delete_changes_nothing() {
        let tmp = folder();
        let mut alice = engine(&tmp, Some(GROUP));
        let id = alice.apply_local_change(DataType::Request, "v1".into()).id;
        let live = sealed_file(&tmp, &id);
        alice.delete_local_change(id);

        let mut bob = engine(&tmp, Some(GROUP));
        assert!(bob.store.get(&id).unwrap().deleted);
        assert!(replay(&tmp, &mut bob, &id, &live).is_empty());
        assert!(bob.store.get(&id).unwrap().deleted);
    }

    #[test]
    fn a_node_without_a_group_writes_nothing() {
        let tmp = folder();
        let sync = node(&tmp);
        sync.write_entry(None, &request_entry()).unwrap();
        sync.write_entry(None, &request_entry()).unwrap();
        assert!(entry_files(&sync).is_empty());

        let mut loner = engine(&tmp, None);
        loner.apply_local_change(DataType::Request, FIELD_VALUE.into());
        assert!(entry_files(&sync).is_empty());
    }

    /// REGRESSION: the temp file had a fixed name and was opened following
    /// symlinks, so a planted `<id>.crdt.tmp` link made a write clobber
    /// any file the link pointed at.
    #[cfg(unix)]
    #[test]
    fn a_planted_temp_link_never_redirects_a_write() {
        let tmp = folder();
        let victim = tmp.write("victim", b"keep me");
        let sync = node(&tmp);
        let entry = request_entry();
        std::os::unix::fs::symlink(
            &victim,
            sync.entry_path(&entry.id).with_extension("crdt.tmp"),
        )
        .unwrap();

        sync.write_entry(Some(&GROUP), &entry).unwrap();
        assert_eq!(fs::read(&victim).unwrap(), b"keep me");
        assert_eq!(sync.read_all_entries(Some(&GROUP)).len(), 1);
    }

    /// REGRESSION: any `<uuid>.crdt` path was read whole, links and devices
    /// included, so a planted link to a FIFO or /dev/zero hung startup.
    #[cfg(unix)]
    #[test]
    fn only_regular_files_under_the_size_cap_are_read() {
        let tmp = folder();
        let elsewhere = folder();
        let sync = node(&tmp);
        let outside = node(&elsewhere);
        let entry = request_entry();
        outside.write_entry(Some(&GROUP), &entry).unwrap();
        std::os::unix::fs::symlink(outside.entry_path(&entry.id), sync.entry_path(&entry.id))
            .unwrap();
        let huge = request_entry();
        fs::write(sync.entry_path(&huge.id), vec![0u8; MAX_SEALED_LEN + 1]).unwrap();

        assert!(sync.read_all_entries(Some(&GROUP)).is_empty());
    }

    /// A FIFO swapped in under an entry name, even after any check on its
    /// path, must never block the read: the open itself refuses to wait.
    #[cfg(unix)]
    #[test]
    fn a_fifo_in_the_folder_never_blocks_a_read() {
        let tmp = folder();
        let path = node(&tmp).entry_path(&Uuid::new_v4());
        let c_path = std::ffi::CString::new(path.as_os_str().as_encoded_bytes()).unwrap();
        // SAFETY: c_path is a valid NUL terminated path for the call.
        assert_eq!(unsafe { libc::mkfifo(c_path.as_ptr(), 0o600) }, 0);

        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || tx.send(read_regular(&path)).ok());
        let read = rx.recv_timeout(std::time::Duration::from_secs(5));
        assert!(
            matches!(read, Ok(None)),
            "the read blocked or accepted a FIFO"
        );
    }

    /// REGRESSION: entries loaded from the folder at startup were merged
    /// without an event, so a file a peer changed while this node was
    /// closed never reached disk. Our own entries are already on disk.
    #[test]
    fn startup_reports_files_other_members_left_in_the_folder() {
        let tmp = folder();
        let mut alice = engine(&tmp, Some(GROUP));
        let ws = tmp.path().join("ws");
        alice.broadcast_workspace_file(&ws, &ws.join("a.http"), "GET /".into(), false);
        let received = |engine: &SyncEngine| {
            let events = engine.drain_events();
            events
                .iter()
                .any(|e| matches!(e, SyncEvent::FileReceived { relative_path, .. } if relative_path == "a.http"))
        };

        assert!(received(&engine(&tmp, Some(GROUP))));
        // Alice restarting finds only what she wrote herself.
        let mut restarted = SyncEngine::new(SyncConfig {
            node_id: Some(alice.node_id().clone()),
            sync_folder: Some(tmp.path().to_path_buf()),
            group_secret: Some(GROUP),
            ..Default::default()
        });
        restarted.init();
        assert!(!received(&restarted));
    }

    #[test]
    fn test_delete_entry() {
        let tmp = folder();
        let sync = node(&tmp);
        let entry = request_entry();

        sync.write_entry(Some(&GROUP), &entry).unwrap();
        assert_eq!(sync.read_all_entries(Some(&GROUP)).len(), 1);

        sync.delete_entry(&entry.id).unwrap();
        assert_eq!(sync.read_all_entries(Some(&GROUP)).len(), 0);
    }
}
