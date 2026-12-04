#![cfg(feature = "p2p-sync")]
//! The P2P backend as the engine sees it: commands in, events out, with
//! the libp2p node on a thread of its own.

use std::sync::mpsc::{self, Receiver, Sender};

use libp2p::{PeerId, identity};
use tracing::{info, warn};

use super::error::SyncError;
use super::p2p_run::{SwarmCmd, SwarmSetup, run_swarm};
pub use super::p2p_swarm::PakeMsgPayload;

/// Name of the swarm thread, as debuggers and crash reports show it.
const SWARM_THREAD: &str = "protide-p2p";

/// Events from the P2P backend
#[derive(Debug)]
pub enum P2PEvent {
    /// A sealed CRDT entry arrived on the sync topic, still unopened
    SyncMsg(Vec<u8>),
    /// A peer subscribed to this gossip topic, which is not a PAKE topic
    Subscribed(String),
    /// mDNS found a peer on the LAN and the node connected to it
    PeerJoined(PeerId),
    /// mDNS lost the last address of a peer
    PeerLeft(PeerId),
    /// A step of the node failed; the user sees it as a sync error
    Error(SyncError),
    /// A PAKE handshake message arrived on a `protide-pake-*` topic
    PakeMsg {
        from: PeerId,
        /// The full topic string (a `protide-pake-<hash>` topic; the hash is
        /// an Argon2id derivation of the pairing code, see `p2p_topic::pake_topic`)
        topic: String,
        payload: PakeMsgPayload,
    },
    /// Our own listen multiaddress, sent once the swarm binds a port
    LocalAddr(String),
    /// The PAKE topic of our own pairing code, sent once the swarm thread
    /// has derived it and subscribed. It names its code, so a topic that
    /// arrives after the code was replaced is never cached for the new one.
    PakeTopic { code: String, topic: String },
}

/// Handle on the libp2p node. Dropping it stops the node.
pub struct P2PSync {
    event_rx: Receiver<P2PEvent>,
    /// Commands for the swarm thread, run in the order sent
    cmd_tx: Sender<SwarmCmd>,
}

impl P2PSync {
    /// Create and start a new P2P sync node listening on TCP
    /// `listen_port` (`None` lets the OS pick). CRDT entries travel on
    /// `sync_topic`; handshakes for `pairing_code` arrive on its PAKE
    /// topic. A failure on the swarm thread arrives as `P2PEvent::Error`.
    pub fn start(
        listen_port: Option<u16>,
        pairing_code: &str,
        sync_topic: String,
    ) -> Result<Self, SyncError> {
        let (event_tx, event_rx) = mpsc::channel::<P2PEvent>();
        let (cmd_tx, cmd_rx) = mpsc::channel::<SwarmCmd>();

        // The keypair is made here so the PeerId logged below is the one
        // the swarm runs with.
        let keypair = identity::Keypair::generate_ed25519();
        info!(
            "[P2P] Node starting. Local PeerID: {}",
            PeerId::from(keypair.public())
        );
        let setup = SwarmSetup {
            keypair,
            listen_port,
            pairing_code: pairing_code.to_string(),
            sync_topic,
            commands: cmd_rx,
            events: event_tx,
        };
        std::thread::Builder::new()
            .name(SWARM_THREAD.into())
            .spawn(move || run_swarm(setup))
            .map_err(|source| SyncError::SpawnThread {
                thread: SWARM_THREAD,
                source,
            })?;
        Ok(Self { event_rx, cmd_tx })
    }

    /// Queue `cmd` for the swarm thread. It fails only once that thread
    /// has stopped, which it reported then.
    fn send(&self, cmd: SwarmCmd) {
        if self.cmd_tx.send(cmd).is_err() {
            warn!("[P2P] The swarm thread has stopped; command dropped");
        }
    }

    /// Publish a sealed CRDT entry on the current sync topic. Callers seal
    /// first (see `p2p_seal`); this never sees an entry in the clear.
    pub fn publish_sync(&self, data: Vec<u8>) {
        self.send(SwarmCmd::PublishSync(data));
    }

    /// Subscribe to the PAKE topic for `code` and publish raw bytes on it.
    /// Returns at once; the swarm thread derives the topic.
    #[cfg(feature = "pake-auth")]
    pub fn publish_on_pake_topic(&self, code: &str, data: Vec<u8>) {
        self.send(SwarmCmd::PublishPake(code.to_string(), data));
    }

    /// Listen for handshakes on the PAKE topic of a new pairing code.
    /// Returns at once; the swarm thread derives the topic.
    #[cfg(feature = "pake-auth")]
    pub fn set_pairing_code(&self, code: &str) {
        self.send(SwarmCmd::SetPairingCode(code.to_string()));
    }

    /// Send and receive CRDT entries on `topic` from now on.
    #[cfg(feature = "pake-auth")]
    pub fn set_sync_topic(&self, topic: String) {
        self.send(SwarmCmd::SetSyncTopic(topic));
    }

    /// Publish raw bytes on a topic whose name we already hold, such as
    /// the PAKE topic a handshake message came on.
    pub fn publish_on_topic(&self, topic: &str, data: Vec<u8>) {
        self.send(SwarmCmd::Publish(topic.to_string(), data));
    }

    /// Events since the last call. Never blocks.
    pub fn poll_events(&self) -> Vec<P2PEvent> {
        self.event_rx.try_iter().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;
    use std::time::{Duration, Instant};

    /// REGRESSION: a swarm that failed to start only logged it, so the
    /// engine reported P2P ready while nothing listened.
    #[test]
    fn a_swarm_that_cannot_listen_reports_an_error() {
        let taken = TcpListener::bind("0.0.0.0:0").unwrap();
        let port = taken.local_addr().unwrap().port();
        let p2p = P2PSync::start(Some(port), "", "t".into()).unwrap();
        let deadline = Instant::now() + Duration::from_secs(10);
        while Instant::now() < deadline {
            let events = p2p.poll_events();
            if events.iter().any(|e| matches!(e, P2PEvent::Error(_))) {
                return;
            }
            std::thread::yield_now();
        }
        panic!("the failed listen was not reported");
    }
}
