//! Workspace management: watching a folder of .http files and checking the
//! paths peers ask to write into it.

use notify::event::{CreateKind, RemoveKind};
use notify::{
    Event, EventKind, RecommendedWatcher, RecursiveMode, Result as NotifyResult, Watcher,
};
use std::collections::HashSet;
use std::ffi::OsStr;
use std::path::{Component, Path, PathBuf};
use std::sync::mpsc::{self, Receiver};

/// Windows device names that open a device instead of a file, with or
/// without an extension. COM and LPT take a digit, including ¹ ² ³.
const DEVICE_NAMES: [&str; 7] = ["con", "prn", "aux", "nul", "conin$", "conout$", "clock$"];
const NUMBERED_DEVICES: [&str; 2] = ["com", "lpt"];

/// Why a workspace could not be watched.
#[derive(Debug, thiserror::Error)]
pub enum WorkspaceError {
    #[error("Failed to create file watcher: {0}")]
    Watcher(#[source] notify::Error),
    #[error("Failed to watch directory {}: {source}", path.display())]
    Watch {
        path: PathBuf,
        #[source]
        source: notify::Error,
    },
}

/// Change event from file system watcher. Every variant carries the absolute
/// path that changed.
#[derive(Debug, Clone)]
pub enum WorkspaceEvent {
    /// A file appeared, by creation or by a rename into the workspace.
    FileCreated(PathBuf),
    /// A file's content or metadata changed.
    FileModified(PathBuf),
    /// A file went away.
    FileDeleted(PathBuf),
    /// A folder appeared.
    DirCreated(PathBuf),
    /// A folder went away, together with everything under it.
    DirDeleted(PathBuf),
}

/// Every folder under `dir`, so a later removal can still be told apart
/// from a file's.
fn collect_dirs(dir: &Path, out: &mut HashSet<PathBuf>) {
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) => {
            tracing::warn!("Cannot list {} for the watcher: {e}", dir.display());
            return;
        }
    };
    for entry in entries {
        let path = match entry {
            Ok(entry) => entry.path(),
            Err(e) => {
                tracing::warn!("Skipping an entry of {}: {e}", dir.display());
                continue;
            }
        };
        if path.is_dir() {
            collect_dirs(&path, out);
            out.insert(path);
        }
    }
}

/// The workspace event for one path of a notify event, if its kind matters.
fn map_path(kind: EventKind, path: PathBuf, dirs: &mut HashSet<PathBuf>) -> Option<WorkspaceEvent> {
    let event = match kind {
        EventKind::Create(kind) if kind == CreateKind::Folder || path.is_dir() => {
            dirs.insert(path.clone());
            WorkspaceEvent::DirCreated(path)
        }
        EventKind::Create(_) => WorkspaceEvent::FileCreated(path),
        EventKind::Modify(_) => WorkspaceEvent::FileModified(path),
        EventKind::Remove(kind) => {
            let was_dir = dirs.contains(&path) || kind == RemoveKind::Folder;
            dirs.retain(|d| !d.starts_with(&path));
            if was_dir {
                WorkspaceEvent::DirDeleted(path)
            } else {
                WorkspaceEvent::FileDeleted(path)
            }
        }
        _ => return None,
    };
    Some(event)
}

/// Workspace events for one notify event. A removed path no longer exists
/// to be asked `is_dir()`, so `dirs` remembers the folders seen.
fn map_event(event: Event, dirs: &mut HashSet<PathBuf>) -> Vec<WorkspaceEvent> {
    event
        .paths
        .into_iter()
        .filter_map(|path| map_path(event.kind, path, dirs))
        .collect()
}

/// An open workspace. Watching stops when it is dropped.
pub struct Workspace {
    _watcher: RecommendedWatcher,
    rx: Receiver<WorkspaceEvent>,
}

impl Workspace {
    /// Open a workspace at `root`, starting a file watcher.
    pub fn open(root: impl AsRef<Path>) -> Result<Self, WorkspaceError> {
        let root = root.as_ref();
        let (tx, rx) = mpsc::channel::<WorkspaceEvent>();

        let mut dirs = HashSet::new();
        collect_dirs(root, &mut dirs);
        let mut watcher = notify::recommended_watcher(move |result: NotifyResult<Event>| {
            let event = match result {
                Ok(event) => event,
                Err(e) => {
                    tracing::warn!("File watcher error: {e}");
                    return;
                }
            };
            for evt in map_event(event, &mut dirs) {
                // The receiver only goes away with the workspace, so later
                // events have nobody to reach.
                if tx.send(evt).is_err() {
                    return;
                }
            }
        })
        .map_err(WorkspaceError::Watcher)?;

        watcher
            .watch(root, RecursiveMode::Recursive)
            .map_err(|source| WorkspaceError::Watch {
                path: root.to_path_buf(),
                source,
            })?;

        Ok(Self {
            _watcher: watcher,
            rx,
        })
    }

    /// Events since the last poll; returns at once when there are none.
    pub fn poll_events(&self) -> Vec<WorkspaceEvent> {
        self.rx.try_iter().collect()
    }
}

/// Whether `rel` begins with Protide's own state folder. Compared case
/// insensitively because macOS and Windows treat `.PROTIDE` as the same folder.
fn starts_in_data_dir(rel: &Path) -> bool {
    rel.components().next().is_some_and(|first| {
        first
            .as_os_str()
            .to_string_lossy()
            .eq_ignore_ascii_case(crate::storage::DATA_DIR)
    })
}

/// Whether an event concerns the user's files under `root`. Protide's own
/// state files (environments with secrets, history) must never be broadcast
/// to peers or trigger a tree rescan.
pub fn is_relevant(event: &WorkspaceEvent, root: &Path) -> bool {
    let path = match event {
        WorkspaceEvent::FileCreated(p)
        | WorkspaceEvent::FileModified(p)
        | WorkspaceEvent::FileDeleted(p)
        | WorkspaceEvent::DirCreated(p)
        | WorkspaceEvent::DirDeleted(p) => p,
    };
    let Ok(rel) = path.strip_prefix(root) else {
        return false;
    };
    !starts_in_data_dir(rel)
}

/// Whether `stem` is COM or LPT followed by exactly one digit.
fn is_numbered_device(stem: &str) -> bool {
    NUMBERED_DEVICES.iter().any(|prefix| {
        let Some(rest) = stem.strip_prefix(prefix) else {
            return false;
        };
        let mut chars = rest.chars();
        let digit = chars
            .next()
            .is_some_and(|c| c.is_ascii_digit() || matches!(c, '¹' | '²' | '³'));
        digit && chars.next().is_none()
    })
}

fn is_device_name(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or_default();
    let stem = stem.trim_end_matches([' ', '.']).to_lowercase();
    is_numbered_device(&stem) || DEVICE_NAMES.contains(&stem.as_str())
}

/// Whether a path component means the same file on every platform. Windows
/// drops trailing dots and spaces, reads ':' as a stream, maps `~` names to
/// 8.3 short names (`PROTID~1` is `.protide`) and treats device names
/// specially, so any of those could pass a check here yet resolve elsewhere.
fn portable_name(name: &OsStr) -> bool {
    let name = name.to_string_lossy();
    !name.ends_with(['.', ' ']) && !name.contains([':', '\\', '~']) && !is_device_name(&name)
}

/// Whether the deepest existing folder of `path` resolves inside `root` and
/// outside its `.protide`, after symlinks and short names are resolved.
fn resolves_inside(root: &Path, path: &Path) -> bool {
    let Ok(root) = root.canonicalize() else {
        return false;
    };
    let existing = path.ancestors().find(|p| p.exists());
    let Some(Ok(resolved)) = existing.map(Path::canonicalize) else {
        return false;
    };
    resolved.starts_with(&root)
        && !starts_in_data_dir(resolved.strip_prefix(&root).unwrap_or(&resolved))
}

/// Where a file a peer sent may be written, or `None`. Only plain, portable
/// names are allowed (no `..`, root or `.`), never under `.protide`, and
/// never through a symlinked directory, so a peer cannot write outside the
/// workspace.
pub fn synced_file_path(root: &Path, relative: &str) -> Option<PathBuf> {
    let rel = Path::new(relative);
    let plain = rel.components().all(|c| match c {
        Component::Normal(name) => portable_name(name),
        _ => false,
    });
    if relative.is_empty() || !plain || starts_in_data_dir(rel) {
        return None;
    }

    let mut current = root.to_path_buf();
    for component in rel.components() {
        current.push(component);
        let is_link = std::fs::symlink_metadata(&current)
            .map(|m| m.file_type().is_symlink())
            .unwrap_or(false);
        if is_link {
            return None;
        }
    }
    resolves_inside(root, &current).then_some(current)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TempDir;

    /// FIXED: a removed path was asked `is_dir()` after it was gone, so a
    /// deleted folder always came through as `FileDeleted`.
    #[test]
    fn a_removed_known_folder_is_dir_deleted() {
        let dir = PathBuf::from("/ws/api");
        let mut dirs = HashSet::from([dir.clone(), dir.join("v1")]);
        let event = Event::new(EventKind::Remove(RemoveKind::Any)).add_path(dir.clone());
        let mapped = map_event(event, &mut dirs);
        assert!(matches!(&mapped[..], [WorkspaceEvent::DirDeleted(p)] if *p == dir));
        assert!(dirs.is_empty(), "nested folders go with it: {dirs:?}");

        let file = Event::new(EventKind::Remove(RemoveKind::Any)).add_path("/ws/a.http".into());
        assert!(matches!(
            &map_event(file, &mut dirs)[..],
            [WorkspaceEvent::FileDeleted(_)]
        ));
    }

    #[test]
    fn protide_state_files_are_not_relevant_events() {
        let root = Path::new("/ws");
        let modified = |p: &str| WorkspaceEvent::FileModified(PathBuf::from(p));
        assert!(is_relevant(&modified("/ws/a.http"), root));
        assert!(!is_relevant(
            &modified("/ws/.protide/environments.json"),
            root
        ));
        assert!(!is_relevant(&modified("/other/a.http"), root));
        assert!(
            !is_relevant(&modified("/ws/.PROTIDE/x"), root),
            "case insensitive filesystems treat this as the same folder"
        );
        assert!(is_relevant(&modified("/ws/sub/.protide/a.http"), root));
    }

    /// REGRESSION: a peer's relative path was joined onto the workspace
    /// unchecked, so "../../.ssh/authorized_keys" wrote anywhere on disk.
    #[test]
    fn a_synced_path_cannot_leave_the_workspace() {
        let tmp = TempDir::new("synced_path");
        let root = tmp.path();
        assert_eq!(
            synced_file_path(root, "api/users.http"),
            Some(root.join("api/users.http"))
        );
        for hostile in [
            "../escape.http",
            "api/../../escape.http",
            "/etc/passwd",
            "",
            ".protide/environments.json",
            ".PROTIDE/history.json",
            "./a.http",
            // Windows strips trailing dots and spaces, and reads ':' as a stream
            ".protide./environments.json",
            ".protide /environments.json",
            "a.http:stream",
            "sub\\..\\..\\escape.http",
            // 8.3 short names and DOS devices
            "PROTID~1/environments.json",
            "CON",
            "nul.http",
            "api/com1.txt",
            "con .txt",
            "COM¹",
            "lpt0.http",
            "conin$",
            "clock$.http",
        ] {
            assert_eq!(synced_file_path(root, hostile), None, "{hostile}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_synced_path_cannot_go_through_a_symlink() {
        let tmp = TempDir::new("synced_symlink");
        let outside = TempDir::new("synced_symlink_target");
        std::os::unix::fs::symlink(outside.path(), tmp.path().join("link")).unwrap();
        assert_eq!(synced_file_path(tmp.path(), "link/a.http"), None);
    }
}
