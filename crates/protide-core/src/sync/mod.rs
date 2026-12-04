//! Local first sync engine for Protide.
//!
//! Collaboration without any server, through:
//! - **BYOB** (Bring Your Own Backend): file based sync via Dropbox/Drive/GitHub
//! - **P2P**: direct libp2p connections with mDNS and Gossipsub
//! - **Live Probe**: UDP broadcast of request activity on the local network
//! - **PAKE**: password authenticated key exchange for pairing
//!
//! # Architecture
//!
//! Each Protide instance is a node in a swarm. Changes are CRDT entries
//! (last writer wins registers) sent to peers over the configured
//! transports. Conflicts settle by wall clock timestamp, ties by node id
//! and then payload, so every replica converges on the same state.

pub mod crdt;
pub mod file_sync;
pub mod live_probe;
pub mod p2p;
pub mod pake;
pub mod types;

mod engine;
mod folder_io;
mod guess_window;
mod handshake;
mod mdns_peers;
mod p2p_seal;
mod p2p_swarm;
mod p2p_topic;
mod seal;
mod workspace_file;

use std::sync::mpsc::{self, Receiver, Sender};

#[cfg(feature = "p2p-sync")]
use log::{debug, info};

pub use crdt::{CrdtStore, MergeResult};
pub use types::*;

use crate::sync::file_sync::FileSync;

fn push_entry_event(entry: types::CrdtEntry, events: &mut Vec<SyncEvent>) {
    if entry.data_type == DataType::WorkspaceFile {
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(&entry.data) {
            events.push(SyncEvent::FileReceived {
                relative_path: v["path"].as_str().unwrap_or_default().to_string(),
                content: v["content"].as_str().unwrap_or_default().to_string(),
                deleted: v["deleted"].as_bool().unwrap_or(false),
                timestamp_ms: entry.timestamp,
            });
        }
    } else {
        events.push(SyncEvent::EntryReceived(entry));
    }
}

/// The master sync engine - coordinates all backends and exposes a unified
/// event stream for the UI to consume.
pub struct SyncEngine {
    /// Our node identity
    node_id: NodeId,
    /// Configuration
    config: SyncConfig,
    /// CRDT state store
    pub store: CrdtStore,
    /// File-based sync backend (BYOB)
    file_sync: Option<FileSync>,
    /// P2P sync backend
    #[cfg(feature = "p2p-sync")]
    p2p_sync: Option<p2p::P2PSync>,
    /// Live probe for UDP broadcast
    live_probe: Option<live_probe::LiveProbe>,
    /// Event channel for the UI to consume
    event_tx: Sender<SyncEvent>,
    event_rx: Receiver<SyncEvent>,
    /// Pending PAKE handshake of Bob's side, kept until a "resp" verifies
    #[cfg(all(feature = "p2p-sync", feature = "pake-auth"))]
    pake_pending: Option<handshake::PendingInit>,
    /// Alice's derived sessions by the PeerId of the init sender, each held
    /// after sending "resp" until that peer's "confirm" proves it derived
    /// the same key.
    #[cfg(all(feature = "p2p-sync", feature = "pake-auth"))]
    pending_responders: std::collections::HashMap<String, handshake::PendingSession>,
    /// Bob's verified session and the peer it is with, kept after sending
    /// "confirm" to open the group secret that peer then releases
    #[cfg(all(feature = "p2p-sync", feature = "pake-auth"))]
    pending_initiator: Option<(String, handshake::PendingSession)>,
    /// PAKE topic of the code we show, reported by the swarm thread once it
    /// has run the slow KDF. Incoming messages are compared against this
    /// cached string, so no message ever triggers a derivation.
    #[cfg(all(feature = "p2p-sync", feature = "pake-auth"))]
    pake_topic: Option<String>,
    /// Whether the pairing window showing our code is open. Inits are only
    /// answered while it is, which limits online guessing to that window.
    #[cfg(feature = "pake-auth")]
    accepting_pairing: bool,
    /// Online guesses answered in the current window, in total and per peer
    #[cfg(all(feature = "p2p-sync", feature = "pake-auth"))]
    guesses: guess_window::GuessWindow,
    /// Codes replaced because their guess budget ran out since the pairing
    /// window was opened
    #[cfg(all(feature = "p2p-sync", feature = "pake-auth"))]
    forced_rotations: u32,
}

impl SyncEngine {
    /// Create a new sync engine with the given configuration.
    pub fn new(config: SyncConfig) -> Self {
        let node_id = config.node_id.clone().unwrap_or_default();
        let store = CrdtStore::new(node_id.clone());
        let (event_tx, event_rx) = mpsc::channel::<SyncEvent>();

        Self {
            node_id,
            config,
            store,
            file_sync: None,
            live_probe: None,
            event_tx,
            event_rx,
            #[cfg(feature = "p2p-sync")]
            p2p_sync: None,
            #[cfg(all(feature = "p2p-sync", feature = "pake-auth"))]
            pake_pending: None,
            #[cfg(all(feature = "p2p-sync", feature = "pake-auth"))]
            pending_responders: Default::default(),
            #[cfg(all(feature = "p2p-sync", feature = "pake-auth"))]
            pending_initiator: None,
            #[cfg(all(feature = "p2p-sync", feature = "pake-auth"))]
            pake_topic: None,
            #[cfg(feature = "pake-auth")]
            accepting_pairing: false,
            #[cfg(all(feature = "p2p-sync", feature = "pake-auth"))]
            guesses: Default::default(),
            #[cfg(all(feature = "p2p-sync", feature = "pake-auth"))]
            forced_rotations: 0,
        }
    }

    /// Merge the entries found in the sync folder at startup and report the
    /// ones other members wrote, so files changed while this node was
    /// closed reach disk. Our own writes are already in our workspace.
    fn load_folder_entries(&mut self, entries: Vec<types::CrdtEntry>) {
        let mut events = Vec::new();
        for entry in entries {
            if entry.node_id == self.node_id.0 {
                self.store.merge_remote(entry);
            } else {
                self.merge_remote_entry(entry, &mut events);
            }
        }
        for event in events {
            // The receiver lives in `self`, so this send cannot fail.
            let _ = self.event_tx.send(event);
        }
    }

    /// Initialize all configured backends. Call this after creating the engine.
    pub fn init(&mut self) -> Result<(), String> {
        let node_id = self.node_id.clone();
        let event_tx = self.event_tx.clone();

        // Initialize file sync (BYOB)
        if let Some(ref sync_folder) = self.config.sync_folder {
            match FileSync::open(sync_folder) {
                Ok(fs) => {
                    let entries = fs.read_all_entries(self.config.group_secret.as_ref());
                    self.file_sync = Some(fs);
                    self.load_folder_entries(entries);
                    let _ = event_tx.send(SyncEvent::BackendStatus {
                        backend: SyncBackend::FileSystem,
                        ready: true,
                    });
                }
                Err(e) => {
                    let _ = event_tx.send(SyncEvent::SyncError(format!(
                        "File sync init failed: {}",
                        e
                    )));
                }
            }
        }

        // Initialize Live Probe
        if self.config.live_probe_enabled {
            match live_probe::LiveProbe::start(
                node_id.clone(),
                self.config.node_name.clone(),
                self.config.live_probe_port,
            ) {
                Ok(lp) => {
                    self.live_probe = Some(lp);
                    let _ = event_tx.send(SyncEvent::BackendStatus {
                        backend: SyncBackend::LiveProbe,
                        ready: true,
                    });
                }
                Err(e) => {
                    let _ = event_tx.send(SyncEvent::SyncError(format!(
                        "Live probe init failed: {}",
                        e
                    )));
                }
            }
        }

        // Initialize P2P with pairing code for topic scoping
        #[cfg(feature = "p2p-sync")]
        if self.config.p2p_enabled {
            let pairing_code = self.config.pairing_code.clone().unwrap_or_default();
            match p2p::P2PSync::start(None, &pairing_code, self.sync_topic()) {
                Ok(p2p) => {
                    self.p2p_sync = Some(p2p);
                    let _ = event_tx.send(SyncEvent::BackendStatus {
                        backend: SyncBackend::P2P,
                        ready: true,
                    });
                }
                Err(e) => {
                    let _ = event_tx.send(SyncEvent::SyncError(format!("P2P init failed: {}", e)));
                }
            }
        }

        Ok(())
    }

    /// Get our node ID
    pub fn node_id(&self) -> &NodeId {
        &self.node_id
    }

    /// Get the sync configuration
    pub fn config(&self) -> &SyncConfig {
        &self.config
    }

    /// The gossip topic CRDT entries travel on: the group's topic, or the
    /// shared default for a node without a group.
    #[cfg(feature = "p2p-sync")]
    pub(crate) fn sync_topic(&self) -> String {
        self.config.group_secret.map_or_else(
            || p2p_topic::GOSSIP_TOPIC.to_string(),
            |s| p2p_topic::sync_topic(&s.0),
        )
    }

    /// Check if P2P is active
    #[cfg(feature = "p2p-sync")]
    pub fn is_p2p_active(&self) -> bool {
        self.p2p_sync.is_some()
    }

    /// Check if P2P is active (non-feature-gated fallback)
    #[cfg(not(feature = "p2p-sync"))]
    pub fn is_p2p_active(&self) -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_engine_with_networking_disabled_starts_no_listener() {
        let mut engine = SyncEngine::new(SyncConfig {
            pairing_code: Some("apple-banana-123".into()),
            ..Default::default()
        });
        engine.init().unwrap();
        assert!(!engine.is_p2p_active());
        assert!(engine.live_probe.is_none());
        assert!(engine.drain_events().is_empty(), "no backend came online");
        assert!(engine.tick().is_empty());
    }

    /// REGRESSION: a received file carried no time, so the UI could not
    /// tell a stale folder copy from a local edit made while offline.
    #[test]
    fn a_received_file_carries_its_write_time() {
        let data = r#"{"path":"a.http","content":"GET /","deleted":false}"#;
        let mut entry = CrdtEntry::new(DataType::WorkspaceFile, data.into(), &NodeId::new());
        entry.timestamp = 1234;
        let mut events = Vec::new();
        push_entry_event(entry, &mut events);
        assert!(matches!(
            &events[..],
            [SyncEvent::FileReceived {
                timestamp_ms: 1234,
                ..
            }]
        ));
    }
}
