use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::Arc;
use tracing::warn;
use uuid::Uuid;

use super::error::SyncError;

/// Schema version of the entries this build writes.
pub(crate) const ENTRY_VERSION: u32 = 1;

/// FNV 1a offset basis (64 bit), fixed by the FNV specification.
const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
/// FNV 1a prime (64 bit), fixed by the FNV specification.
const FNV_PRIME: u64 = 0x0100_0000_01b3;

/// Words of the first half of a display name.
pub(crate) const ADJECTIVES: &[&str] = &[
    "apple", "brave", "calm", "dark", "eager", "fancy", "golden", "happy", "ivory", "jolly",
    "keen", "lucky", "merry", "noble", "orange", "proud", "quiet", "rapid", "sharp", "tidy",
];
/// Words of the second half of a display name.
pub(crate) const NOUNS: &[&str] = &[
    "banana", "cherry", "dragon", "eagle", "falcon", "garden", "hammer", "island", "jaguar",
    "knight", "lemon", "mango", "ninja", "ocean", "pilot", "queen", "river", "silver", "tiger",
    "union",
];

/// FNV 1a: unlike `DefaultHasher`, its output never changes between Rust
/// releases, so a name derived from it stays the same across upgrades.
fn stable_hash(s: &str) -> u64 {
    s.bytes().fold(FNV_OFFSET, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(FNV_PRIME)
    })
}

/// `word` with its first letter in upper case.
fn capitalized(word: &str) -> String {
    let mut chars = word.chars();
    chars
        .next()
        .map_or_else(String::new, |c| c.to_uppercase().chain(chars).collect())
}

/// Identity of a node, the tie break of last writer wins. Persisted so a
/// node keeps it across restarts (`load_or_create_node_id`).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct NodeId(pub String);

impl NodeId {
    /// A fresh random id.
    pub fn new() -> Self {
        Self(Uuid::new_v4().to_string())
    }

    /// A stable name for the presence chip. The node id is already public in
    /// live probe packets, so deriving from it reveals nothing; it is spelled
    /// "Brave Falcon" so it never reads like a hyphenated pairing code.
    pub fn display_name(&self) -> String {
        let h = stable_hash(&self.0);
        let adj = ADJECTIVES[(h % ADJECTIVES.len() as u64) as usize];
        let noun = NOUNS[((h >> 32) % NOUNS.len() as u64) as usize];
        format!("{} {}", capitalized(adj), capitalized(noun))
    }
}

impl Default for NodeId {
    fn default() -> Self {
        Self::new()
    }
}

/// What an entry holds, which decides how the UI applies it. The names are
/// wire format: peers on older versions must still parse them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DataType {
    /// A collection folder
    Collection,
    /// One saved request
    Request,
    /// An environment and its variables
    Environment,
    /// Which environment is active
    EnvironmentState,
    /// Settings of a collection
    CollectionMeta,
    /// A workspace file whole: its path and content as JSON
    WorkspaceFile,
}

/// A single CRDT entry, the unit of sync: one last writer wins register
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CrdtEntry {
    /// Globally unique ID for this entry
    pub id: Uuid,
    /// What kind of data this is
    pub data_type: DataType,
    /// Serialized data payload (JSON)
    pub data: String,
    /// Wall clock time of the write (ms since the epoch). Local writes
    /// always move it forward; skew between machines is a known limit of
    /// last writer wins.
    pub timestamp: u64,
    /// Node that authored this version
    pub node_id: String,
    /// Whether this entry is deleted (tombstone)
    pub deleted: bool,
    /// Schema version, so a later format can tell old entries apart
    pub version: u32,
}

impl CrdtEntry {
    /// A first version of a new entry, written now by `node_id`.
    pub fn new(data_type: DataType, data: String, node_id: &NodeId) -> Self {
        Self {
            id: Uuid::new_v4(),
            data_type,
            data,
            timestamp: timestamp_now(),
            node_id: node_id.0.clone(),
            deleted: false,
            version: ENTRY_VERSION,
        }
    }

    /// Whether this version of an entry beats `other` under last writer
    /// wins: ordered by timestamp, then node id, then the payload itself.
    ///
    /// The payload tie break is what makes the order total: node ids are
    /// not guaranteed unique (the id is persisted under config_dir, so a
    /// cloned machine image or a synced config directory gives two live
    /// nodes the same one). Without it, two edits in one millisecond from
    /// one node id leave each replica holding whichever it saw first, and the
    /// divergence never heals. Comparing data and deleted is arbitrary but
    /// identical on every replica, which is all convergence needs. Entries
    /// equal on all four are the same write, so neither beats the other.
    pub fn wins_over(&self, other: &Self) -> bool {
        (self.timestamp, &self.node_id, &self.data, self.deleted)
            > (other.timestamp, &other.node_id, &other.data, other.deleted)
    }
}

/// Events emitted by the sync engine for the UI to consume
#[derive(Debug, Clone)]
pub enum SyncEvent {
    /// A CRDT entry was received and applied
    EntryReceived(CrdtEntry),
    /// A peer joined the swarm
    PeerJoined(String),
    /// A peer left the swarm
    PeerLeft(String),
    /// Live probe activity
    LiveActivity(LiveActivity),
    /// A sync backend became ready or stopped
    BackendStatus { backend: SyncBackend, ready: bool },
    /// A backend failed. Shared, as events are cloned and errors are not.
    SyncError(Arc<SyncError>),
    /// PAKE handshake completed: both sides proved the same shared key
    HandshakeComplete { peer_id: String, peer_name: String },
    /// PAKE handshake failed: the peer used another code or never answered
    HandshakeFailed { reason: Arc<SyncError> },
    /// Pairing stopped answering after repeated forced code rotations; it
    /// resumes when the pairing window is opened again
    PairingPaused,
    /// Internal P2P diagnostic log (mDNS discovery, PAKE steps, DHT events)
    P2PDiagnostic(String),
    /// Our own libp2p listen multiaddress, logged once on startup
    LocalAddr(String),
    /// A workspace file arrived from a peer: write it to disk and refresh
    FileReceived {
        relative_path: String,
        content: String,
        deleted: bool,
        /// When the peer wrote this version (ms since the epoch), to
        /// compare with the local file's mtime before overwriting it
        timestamp_ms: u64,
    },
}

/// A request a peer finished, as its live probe broadcast it. The field
/// names are wire format.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LiveActivity {
    /// Id of the sending node, so a node drops its own broadcasts
    pub node_id: String,
    /// Display name of the sending node
    pub node_name: String,
    /// Name of the request in its collection
    pub request_name: String,
    /// HTTP status of the response
    pub status: u16,
    /// How long the request took
    pub time_ms: u64,
    /// HTTP method
    pub method: String,
    /// URL without query, fragment or credentials (`shareable_url`)
    pub url: String,
}

/// Which sync backend an event is about
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SyncBackend {
    /// A shared folder (Dropbox, Drive, git)
    FileSystem,
    /// libp2p over the LAN
    P2P,
    /// UDP broadcast of live activity
    LiveProbe,
}

/// Configuration for the sync engine
#[derive(Debug, Clone)]
pub struct SyncConfig {
    /// Node display name
    pub node_name: String,
    /// Path to the .protide sync folder (for BYOB)
    pub sync_folder: Option<PathBuf>,
    /// Whether to enable P2P sync
    pub p2p_enabled: bool,
    /// Whether to enable live probe
    pub live_probe_enabled: bool,
    /// Port for live probe UDP broadcast
    pub live_probe_port: u16,
    /// PAKE pairing code for secure P2P
    pub pairing_code: Option<String>,
    /// This node's identity, loaded once; a fresh one when `None`
    pub node_id: Option<NodeId>,
    /// Secret of the paired group this node belongs to; the CRDT sync topic
    /// is derived from it
    pub group_secret: Option<GroupSecret>,
}

/// 32 random bytes shared by every member of a paired group. Debug never
/// prints the bytes, so a logged config cannot leak them.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct GroupSecret(pub [u8; 32]);

impl std::fmt::Debug for GroupSecret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("GroupSecret(..)")
    }
}

impl Default for SyncConfig {
    fn default() -> Self {
        Self {
            node_name: format!(
                "protide-{}",
                Uuid::new_v4()
                    .to_string()
                    .split('-')
                    .next()
                    .unwrap_or("node")
            ),
            sync_folder: None,
            p2p_enabled: false,
            live_probe_enabled: false,
            live_probe_port: super::live_probe::DEFAULT_PORT,
            pairing_code: None,
            node_id: None,
            group_secret: None,
        }
    }
}

impl SyncConfig {
    /// The app's LAN sync config. Peers see the node by its stable display
    /// name, the one the presence chip shows, never by the OS account name.
    /// `group_secret` is the persisted group to rejoin; with pake-auth a
    /// node without one starts a group of its own.
    pub fn lan(node_id_path: Option<PathBuf>, group_secret: Option<GroupSecret>) -> Self {
        let node_id = node_id_path
            .as_deref()
            .map(load_or_create_node_id)
            .unwrap_or_default();
        #[cfg(feature = "pake-auth")]
        let (pairing_code, group_secret) = (
            Some(super::pairing_code::generate_pairing_code()),
            group_secret.or_else(|| Some(super::pairing_code::generate_group_secret())),
        );
        #[cfg(not(feature = "pake-auth"))]
        let pairing_code = None;
        Self {
            node_name: node_id.display_name(),
            p2p_enabled: true,
            live_probe_enabled: true,
            pairing_code,
            node_id: Some(node_id),
            group_secret,
            ..Default::default()
        }
    }
}

/// Load the persisted NodeId from `path`, or create and save a new one.
/// A failed save is logged: the node still runs, under an id that changes
/// on the next start.
pub fn load_or_create_node_id(path: &std::path::Path) -> NodeId {
    if let Ok(s) = std::fs::read_to_string(path) {
        let s = s.trim().to_string();
        if !s.is_empty() {
            return NodeId(s);
        }
    }
    let id = NodeId::new();
    let saved = match path.parent() {
        Some(parent) => std::fs::create_dir_all(parent),
        None => Ok(()),
    }
    .and_then(|()| std::fs::write(path, &id.0));
    if let Err(e) = saved {
        warn!(
            "[Sync] Cannot save the node id to {}: {}",
            path.display(),
            e
        );
    }
    id
}

/// Now on the wall clock, in ms since the epoch: the timestamp of a write.
pub(crate) fn timestamp_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TempDir;

    fn entry(ts: u64, node: &str, data: &str) -> CrdtEntry {
        CrdtEntry {
            id: Uuid::new_v4(),
            data_type: DataType::Request,
            data: data.into(),
            timestamp: ts,
            node_id: node.into(),
            deleted: false,
            version: 1,
        }
    }

    #[test]
    fn test_node_ids_are_unique() {
        assert_ne!(NodeId::new(), NodeId::default());
    }

    /// The entry wire format is what peers on other Protide versions parse;
    /// renaming a field silently breaks sync, so pin the exact JSON shape.
    #[test]
    fn test_crdt_entry_wire_format_is_stable() {
        let id = Uuid::nil();
        let e = CrdtEntry {
            id,
            data_type: DataType::EnvironmentState,
            data: "{}".into(),
            timestamp: 7,
            node_id: "n1".into(),
            deleted: true,
            version: 1,
        };
        let json = serde_json::to_value(&e).unwrap();
        assert_eq!(
            json,
            serde_json::json!({
                "id": "00000000-0000-0000-0000-000000000000",
                "data_type": "EnvironmentState",
                "data": "{}",
                "timestamp": 7,
                "node_id": "n1",
                "deleted": true,
                "version": 1,
            })
        );
        let back: CrdtEntry = serde_json::from_value(json).unwrap();
        assert_eq!(back, e);
    }

    #[test]
    fn test_all_data_types_roundtrip() {
        for dt in [
            DataType::Collection,
            DataType::Request,
            DataType::Environment,
            DataType::EnvironmentState,
            DataType::CollectionMeta,
            DataType::WorkspaceFile,
        ] {
            let json = serde_json::to_string(&dt).unwrap();
            assert_eq!(serde_json::from_str::<DataType>(&json).unwrap(), dt);
        }
    }

    /// Malformed entries, or entries of a later version, from a peer must be a clean parse
    /// error, never a panic.
    #[test]
    fn test_malformed_entries_are_rejected_cleanly() {
        for bad in [
            r#"{"data_type":"UnknownFutureType","id":"00000000-0000-0000-0000-000000000000","data":"","timestamp":1,"node_id":"n","deleted":false,"version":1}"#,
            r#"{"id":"not-a-uuid","data_type":"Request","data":"","timestamp":1,"node_id":"n","deleted":false,"version":1}"#,
            r#"{"id":"00000000-0000-0000-0000-000000000000","data_type":"Request"}"#,
            r#"{"timestamp":-1}"#,
            "null",
            "",
        ] {
            assert!(
                serde_json::from_str::<CrdtEntry>(bad).is_err(),
                "accepted {}",
                bad
            );
        }
    }

    /// Of two different versions exactly one wins, whichever side compares,
    /// including the same timestamp from the same node id, and a version
    /// never beats itself, so applying one again changes nothing.
    #[test]
    fn exactly_one_of_two_versions_wins() {
        let base = entry(100, "aaaa", "a");
        let rivals = [
            (200, "bbbb", "b"),
            (100, "bbbb", "b"),
            (50, "bbbb", "b"),
            (100, "aaaa", "b"),
        ];
        for (timestamp, node, data) in rivals {
            let rival = CrdtEntry {
                timestamp,
                node_id: node.into(),
                data: data.into(),
                ..base.clone()
            };
            assert_ne!(base.wins_over(&rival), rival.wins_over(&base), "{rival:?}");
        }
        assert!(!base.wins_over(&base));
    }

    #[test]
    fn the_same_node_id_always_gets_the_same_display_name() {
        let id = NodeId("6f1c2a9e-0b4d-4e2a-9c1f-3d5e7a9b1c2d".into());
        assert_eq!(id.display_name(), NodeId(id.0.clone()).display_name());
        // Pinned so a changed hash, which would rename every user, fails here.
        assert_eq!(id.display_name(), "Lucky Silver");
    }

    #[test]
    fn a_display_name_never_looks_like_a_pairing_code() {
        for _ in 0..50 {
            let name = NodeId::new().display_name();
            assert_eq!(name.split(' ').count(), 2, "{name}");
            assert!(!name.contains('-') && !name.chars().any(|c| c.is_ascii_digit()));
        }
    }

    #[test]
    fn test_load_or_create_node_id_persists_across_calls() {
        let tmp = TempDir::new("protide_node_id");
        let path = tmp.path().join("nested").join("node_id");

        let first = load_or_create_node_id(&path);
        assert!(path.exists(), "missing parent directories must be created");
        assert_eq!(
            load_or_create_node_id(&path),
            first,
            "identity must be stable"
        );
        assert_eq!(std::fs::read_to_string(&path).unwrap().trim(), first.0);
    }

    #[test]
    fn test_load_or_create_node_id_handles_damaged_files() {
        let tmp = TempDir::new("protide_node_id_damaged");

        // Trailing newline (what `echo >` leaves behind) must be trimmed.
        let padded = tmp.write("padded", b"  abcd-1234 \n");
        assert_eq!(load_or_create_node_id(&padded).0, "abcd-1234");

        // A file that is empty or only whitespace must yield a fresh,
        // persisted id.
        let empty = tmp.write("empty", b"   \n");
        let created = load_or_create_node_id(&empty);
        assert!(!created.0.is_empty());
        assert_eq!(load_or_create_node_id(&empty), created);
    }

    #[test]
    fn test_default_config_is_fully_offline() {
        let config = SyncConfig::default();
        assert!(!config.p2p_enabled);
        assert!(!config.live_probe_enabled);
        assert!(config.sync_folder.is_none());
        assert!(config.pairing_code.is_none());
        assert!(config.node_id.is_none());
        assert!(config.node_name.starts_with("protide-"));
        assert_ne!(SyncConfig::default().node_name, config.node_name);
    }

    /// REGRESSION: the app named its node after $USER, so every LAN peer
    /// learned the local account name.
    #[test]
    fn the_lan_config_names_the_node_by_its_display_name_not_the_os_user() {
        let tmp = TempDir::new("lan-config");
        let path = tmp.path().join("node_id");
        let config = SyncConfig::lan(Some(path.clone()), None);
        let engine = crate::sync::SyncEngine::new(config.clone());
        assert_eq!(config.node_name, engine.node_id().display_name());
        for var in ["USER", "USERNAME"] {
            if let Ok(user) = std::env::var(var) {
                assert_ne!(config.node_name, user);
            }
        }
        assert_eq!(config.node_id, Some(load_or_create_node_id(&path)));
        assert!(config.p2p_enabled && config.live_probe_enabled);
        assert_eq!(config.pairing_code.is_some(), cfg!(feature = "pake-auth"));
    }

    /// REGRESSION: `lan` and `SyncEngine::new` each loaded the node id, so
    /// without a writable id file the name came from another random id
    /// than the one the engine used.
    #[test]
    fn the_lan_name_matches_the_engine_id_without_an_id_file() {
        let config = SyncConfig::lan(None, None);
        let engine = crate::sync::SyncEngine::new(config.clone());
        assert_eq!(config.node_name, engine.node_id().display_name());
    }

    /// A persisted group secret is rejoined; without one a pake-auth node
    /// starts its own group. Debug output never shows the bytes.
    #[test]
    fn the_lan_config_keeps_a_given_group_secret() {
        let secret = GroupSecret([9; 32]);
        let config = SyncConfig::lan(None, Some(secret));
        assert_eq!(config.group_secret, Some(secret));
        assert!(!format!("{config:?}").contains("9, 9"));
        let fresh = SyncConfig::lan(None, None).group_secret;
        assert_eq!(fresh.is_some(), cfg!(feature = "pake-auth"));
    }

    #[test]
    fn timestamp_now_is_in_milliseconds_since_the_epoch() {
        // Any wall clock sane enough to sync with is past 2020-01-01. The
        // wall clock can step back, so nothing here assumes it is monotonic.
        let t = timestamp_now();
        assert!(t > 1_577_836_800_000, "timestamp {} looks wrong", t);
    }
}
