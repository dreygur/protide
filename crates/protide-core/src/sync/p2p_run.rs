#![cfg(feature = "p2p-sync")]
//! The swarm thread: owns the libp2p node, runs the commands the engine
//! queues and turns network events into `P2PEvent`s.

use std::collections::HashMap;
use std::sync::mpsc::{Receiver, Sender, TryRecvError};
use std::time::Duration;

use futures_util::StreamExt;
use libp2p::gossipsub::{self, IdentTopic};
use libp2p::{Multiaddr, Swarm, identity, kad};
use tracing::{debug, warn};

use super::error::SyncError;
use super::mdns_peers::MdnsPeers;
use super::p2p::P2PEvent;
use super::p2p_events::handle_swarm_event;
use super::p2p_swarm::{ProtideBehaviour, build_swarm};
use super::p2p_topic::pake_topic;

/// How long the loop waits for a network event before checking the
/// command queue again. The OS wakes it at once when a packet arrives, so
/// this only bounds how late a queued command runs.
const EVENT_WAIT: Duration = Duration::from_millis(200);

/// QUIC listen address on every interface and a port the OS picks. QUIC
/// is optional: TCP alone keeps the node working when it fails.
const QUIC_ANY: &str = "/ip4/0.0.0.0/udp/0/quic-v1";

/// Commands from the engine to the swarm thread.
pub(super) enum SwarmCmd {
    /// Publish bytes on a given gossipsub topic
    Publish(String, Vec<u8>),
    /// Publish bytes on the PAKE topic of a pairing code. The topic is
    /// derived on the swarm thread because the KDF is slow.
    #[cfg(feature = "pake-auth")]
    PublishPake(String, Vec<u8>),
    /// Replace our own pairing code: derive its PAKE topic, move our
    /// subscription there and report it back as `P2PEvent::PakeTopic`
    #[cfg(feature = "pake-auth")]
    SetPairingCode(String),
    /// Move CRDT sync to a new topic after joining a paired group
    #[cfg(feature = "pake-auth")]
    SetSyncTopic(String),
    /// Publish a sealed CRDT entry on the current sync topic. It shares
    /// the command queue so it is never reordered across `SetSyncTopic`.
    PublishSync(Vec<u8>),
}

/// Everything the swarm thread starts from.
pub(super) struct SwarmSetup {
    pub(super) keypair: identity::Keypair,
    /// TCP port to listen on; `None` lets the OS pick one
    pub(super) listen_port: Option<u16>,
    /// Code whose PAKE topic to listen on; empty for none
    pub(super) pairing_code: String,
    pub(super) sync_topic: String,
    pub(super) commands: Receiver<SwarmCmd>,
    pub(super) events: Sender<P2PEvent>,
}

/// Hand `event` to the engine. Sending fails only once the engine dropped
/// its receiver at shutdown, when nobody is left to tell.
pub(super) fn send_event(events: &Sender<P2PEvent>, event: P2PEvent) {
    let _ = events.send(event);
}

/// Log a swarm failure and hand it to the engine, which shows it to the
/// user as a sync error.
fn report(events: &Sender<P2PEvent>, stage: &'static str, detail: impl ToString) {
    let error = SyncError::Swarm {
        stage,
        detail: detail.to_string(),
    };
    warn!("[P2P] {}", error);
    send_event(events, P2PEvent::Error(error));
}

/// Subscribe to `topic`, logging the rare failure: the node then misses
/// that topic's messages but keeps running.
fn subscribe(gossipsub: &mut gossipsub::Behaviour, topic: &IdentTopic) {
    if let Err(e) = gossipsub.subscribe(topic) {
        warn!("[P2P] Cannot subscribe to {}: {:?}", topic, e);
    }
}

/// Listen on TCP, which the node needs, and on QUIC, which it can go
/// without.
fn listen(swarm: &mut Swarm<ProtideBehaviour>, port: Option<u16>) -> Result<(), String> {
    let tcp: Multiaddr = format!("/ip4/0.0.0.0/tcp/{}", port.unwrap_or(0))
        .parse()
        .map_err(|e| format!("{e}"))?;
    swarm.listen_on(tcp).map_err(|e| e.to_string())?;
    let quic: Multiaddr = QUIC_ANY.parse().map_err(|e| format!("{e}"))?;
    if let Err(e) = swarm.listen_on(quic) {
        warn!("[P2P] QUIC listen failed, TCP still active: {}", e);
    }
    Ok(())
}

/// The running node and the state its commands change.
struct SwarmLoop {
    swarm: Swarm<ProtideBehaviour>,
    sync_topic: IdentTopic,
    /// PAKE topic of the code we show, once derived
    own_pake: Option<IdentTopic>,
    /// Topics we published a handshake on, subscribed so replies reach us
    pake_topics: HashMap<String, IdentTopic>,
    mdns_peers: MdnsPeers,
    events: Sender<P2PEvent>,
}

impl SwarmLoop {
    /// Build the node, subscribe to its topics and start listening.
    /// Failures are reported to the engine and leave no node running.
    fn start(setup: SwarmSetup) -> Option<(Self, Receiver<SwarmCmd>)> {
        let events = setup.events;
        let mut swarm = match build_swarm(setup.keypair) {
            Ok(swarm) => swarm,
            Err(e) => {
                report(&events, "setup", e);
                return None;
            }
        };
        let sync_topic = IdentTopic::new(setup.sync_topic);
        if let Err(e) = swarm.behaviour_mut().gossipsub.subscribe(&sync_topic) {
            report(&events, "sync topic subscription", format!("{e:?}"));
            return None;
        }
        if let Err(e) = listen(&mut swarm, setup.listen_port) {
            report(&events, "listen", e);
            return None;
        }
        // Server mode answers Kademlia queries from the peers mDNS finds.
        (swarm.behaviour_mut().kademlia).set_mode(Some(kad::Mode::Server));
        let mut node = Self {
            swarm,
            sync_topic,
            own_pake: None,
            pake_topics: HashMap::new(),
            mdns_peers: MdnsPeers::default(),
            events,
        };
        if !setup.pairing_code.is_empty() {
            node.switch_own_pake_topic(setup.pairing_code);
        }
        Some((node, setup.commands))
    }

    /// Move our own PAKE subscription to the topic of `code` and report it
    /// to the engine, which caches it so incoming messages never run the
    /// slow KDF.
    fn switch_own_pake_topic(&mut self, code: String) {
        let pake = pake_topic(&code);
        let topic = IdentTopic::new(&pake);
        let gossipsub = &mut self.swarm.behaviour_mut().gossipsub;
        if let Some(old) = self.own_pake.replace(topic.clone()) {
            gossipsub.unsubscribe(&old);
        }
        subscribe(gossipsub, &topic);
        send_event(&self.events, P2PEvent::PakeTopic { code, topic: pake });
    }

    /// Move CRDT sync to `topic`, leaving the old one.
    #[cfg(feature = "pake-auth")]
    fn set_sync_topic(&mut self, topic: String) {
        let gossipsub = &mut self.swarm.behaviour_mut().gossipsub;
        gossipsub.unsubscribe(&self.sync_topic);
        self.sync_topic = IdentTopic::new(topic);
        subscribe(gossipsub, &self.sync_topic);
    }

    /// Publish `data` on `topic` and report a failure. Having no
    /// subscriber yet is routine for a node alone on the LAN.
    fn publish(&mut self, topic: IdentTopic, data: Vec<u8>) {
        match self.swarm.behaviour_mut().gossipsub.publish(topic, data) {
            Ok(_) | Err(gossipsub::PublishError::NoPeersSubscribedToTopic) => {}
            Err(e) => report(&self.events, "publish", e),
        }
    }

    /// Publish on a handshake topic, subscribing first so the peer's reply
    /// on the same topic reaches us.
    fn publish_handshake(&mut self, topic: String, data: Vec<u8>) {
        let gossipsub = &mut self.swarm.behaviour_mut().gossipsub;
        let topic = (self.pake_topics.entry(topic))
            .or_insert_with_key(|name| {
                let topic = IdentTopic::new(name);
                subscribe(gossipsub, &topic);
                topic
            })
            .clone();
        self.publish(topic, data);
    }

    fn run_command(&mut self, cmd: SwarmCmd) {
        match cmd {
            SwarmCmd::Publish(topic, data) => self.publish_handshake(topic, data),
            #[cfg(feature = "pake-auth")]
            SwarmCmd::PublishPake(code, data) => self.publish_handshake(pake_topic(&code), data),
            #[cfg(feature = "pake-auth")]
            SwarmCmd::SetPairingCode(code) => self.switch_own_pake_topic(code),
            #[cfg(feature = "pake-auth")]
            SwarmCmd::SetSyncTopic(topic) => self.set_sync_topic(topic),
            SwarmCmd::PublishSync(data) => self.publish(self.sync_topic.clone(), data),
        }
    }

    /// Run every queued command. Returns false once the engine dropped
    /// `P2PSync`, so the node stops listening.
    fn run_commands(&mut self, commands: &Receiver<SwarmCmd>) -> bool {
        loop {
            match commands.try_recv() {
                Ok(cmd) => self.run_command(cmd),
                Err(TryRecvError::Empty) => return true,
                Err(TryRecvError::Disconnected) => return false,
            }
        }
    }

    async fn run(mut self, commands: Receiver<SwarmCmd>) {
        while self.run_commands(&commands) {
            match tokio::time::timeout(EVENT_WAIT, self.swarm.next()).await {
                Ok(Some(event)) => {
                    let peers = &mut self.mdns_peers;
                    handle_swarm_event(&mut self.swarm, event, peers, &self.events);
                }
                Ok(None) => {
                    debug!("[P2P] Swarm stream ended");
                    return;
                }
                Err(_) => {}
            }
        }
    }
}

/// Body of the swarm thread. libp2p's mDNS and its tokio transport need a
/// live reactor and the UI thread has none, so the node runs on a
/// runtime of its own.
pub(super) fn run_swarm(setup: SwarmSetup) {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build();
    let runtime = match runtime {
        Ok(runtime) => runtime,
        Err(e) => {
            report(&setup.events, "runtime setup", e);
            return;
        }
    };
    runtime.block_on(async move {
        if let Some((node, commands)) = SwarmLoop::start(setup) {
            node.run(commands).await;
        }
    });
}
