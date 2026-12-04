#![cfg(feature = "p2p-sync")]

use std::num::NonZeroUsize;
use std::sync::mpsc::Sender;
use std::time::Duration;

use libp2p::gossipsub;
use libp2p::identify;
use libp2p::kad::{self, store::MemoryStore};
use libp2p::mdns;
use libp2p::swarm::{NetworkBehaviour, SwarmEvent};
use libp2p::{PeerId, Swarm, SwarmBuilder, identity};

use log::{debug, info, warn};

use serde::{Deserialize, Serialize};

use super::mdns_peers::MdnsPeers;
use super::p2p::P2PEvent;
use super::p2p_topic::{PAKE_TOPIC_PREFIX, pake_topic};
use super::seal::MAX_SEALED_LEN;

/// Room in a gossip message for what wraps the sealed entry: topic,
/// source key, signature and sequence number.
const GOSSIP_FRAME_OVERHEAD: usize = 64 * 1024;

/// Serialised payload for PAKE handshake messages over gossipsub
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PakeMsgPayload {
    /// "init" (Bob → Alice), "resp" (Alice → Bob), "confirm" (Bob → Alice,
    /// mutual key confirmation) or "group" (Alice → Bob, sent only after
    /// Bob's confirm verified)
    pub kind: String,
    /// Display name of the sender
    pub node_name: String,
    /// Raw SPAKE2 public-key bytes (unused/empty for "confirm")
    pub pake_bytes: Vec<u8>,
    /// Role bound key-confirmation blob (see `pake::confirm_blob`), present on
    /// "resp" and "confirm" messages once each side has derived a session
    /// key. Proves the sender derived the same shared key as us - SPAKE2's
    /// `finish()` alone does not guarantee that.
    #[serde(default)]
    pub confirm: Option<Vec<u8>>,
    /// The responder's group secret on "group", sealed under a key derived
    /// from the PAKE session (see `pake::seal_group_secret`), so only a peer
    /// that derived the same key can open it
    #[serde(default)]
    pub group: Option<Vec<u8>>,
}

#[derive(NetworkBehaviour)]
#[behaviour(to_swarm = "ProtideBehaviourEvent")]
pub(super) struct ProtideBehaviour {
    pub(super) gossipsub: gossipsub::Behaviour,
    pub(super) kademlia: kad::Behaviour<MemoryStore>,
    mdns: mdns::tokio::Behaviour,
    identify: identify::Behaviour,
}

#[derive(Debug)]
#[allow(dead_code)]
pub(super) enum ProtideBehaviourEvent {
    Gossipsub(gossipsub::Event),
    Kademlia(kad::Event),
    Mdns(mdns::Event),
    Identify(identify::Event),
}

impl From<gossipsub::Event> for ProtideBehaviourEvent {
    fn from(e: gossipsub::Event) -> Self {
        ProtideBehaviourEvent::Gossipsub(e)
    }
}
impl From<kad::Event> for ProtideBehaviourEvent {
    fn from(e: kad::Event) -> Self {
        ProtideBehaviourEvent::Kademlia(e)
    }
}
impl From<mdns::Event> for ProtideBehaviourEvent {
    fn from(e: mdns::Event) -> Self {
        ProtideBehaviourEvent::Mdns(e)
    }
}
impl From<identify::Event> for ProtideBehaviourEvent {
    fn from(e: identify::Event) -> Self {
        ProtideBehaviourEvent::Identify(e)
    }
}

/// Gossipsub dedupes on this id, so it must cover the whole message: a
/// prefix hash made distinct handshake messages collide and get dropped.
fn message_id(msg: &gossipsub::Message) -> gossipsub::MessageId {
    let mut hasher = blake3::Hasher::new();
    if let Some(source) = &msg.source {
        hasher.update(&source.to_bytes());
    }
    hasher.update(&msg.sequence_number.unwrap_or(0).to_be_bytes());
    hasher.update(msg.topic.as_str().as_bytes());
    hasher.update(&msg.data);
    gossipsub::MessageId::from(&hasher.finalize().as_bytes()[..16])
}

/// Gossipsub settings shared by every message the swarm carries.
pub(super) fn gossip_config() -> Result<gossipsub::Config, String> {
    gossipsub::ConfigBuilder::default()
        // Strict: every message must be signed by its source, so the
        // PeerId the handshake binds sessions to is authenticated.
        .validation_mode(gossipsub::ValidationMode::Strict)
        .message_id_fn(message_id)
        .max_transmit_size(MAX_SEALED_LEN + GOSSIP_FRAME_OVERHEAD)
        .build()
        .map_err(|e| format!("Gossipsub config error: {:?}", e))
}

/// Log a swarm failure and hand it to the engine, which shows it to the
/// user as a sync error.
pub(super) fn report(events: &Sender<P2PEvent>, msg: String) {
    warn!("[P2P] {}", msg);
    // The engine dropped the receiver only when it shut down; nobody is
    // left to tell.
    let _ = events.send(P2PEvent::Error(msg));
}

/// Publish `data` on `topic` and report a failure. Having no subscriber
/// yet is routine for a node alone on the LAN and is not reported.
pub(super) fn publish(
    swarm: &mut Swarm<ProtideBehaviour>,
    topic: gossipsub::IdentTopic,
    data: Vec<u8>,
    events: &Sender<P2PEvent>,
) {
    match swarm.behaviour_mut().gossipsub.publish(topic, data) {
        Ok(_) | Err(gossipsub::PublishError::NoPeersSubscribedToTopic) => {}
        Err(e) => report(events, format!("Publish failed: {e}")),
    }
}

pub(super) fn build_swarm(keypair: identity::Keypair) -> Result<Swarm<ProtideBehaviour>, String> {
    Ok(SwarmBuilder::with_existing_identity(keypair)
        .with_tokio()
        .with_tcp(
            libp2p::tcp::Config::new().nodelay(true),
            libp2p::noise::Config::new,
            libp2p::yamux::Config::default,
        )
        .map_err(|e| format!("TCP transport error: {}", e))?
        .with_quic()
        .with_behaviour(|key: &identity::Keypair| {
            let pid = key.public().to_peer_id();

            let gossipsub = gossipsub::Behaviour::new(
                gossipsub::MessageAuthenticity::Signed(key.clone()),
                gossip_config()?,
            )
            .map_err(|e| format!("Gossipsub error: {:?}", e))?;

            let store = MemoryStore::new(pid);
            // Throttle DHT to minimise background network noise:
            // - replication_factor 3 (down from 20): fewer peers contacted per query
            // - periodic_bootstrap 30 min (down from 5 min): less crawl churn
            // - disable record/provider replication: we use Kademlia only for
            //   peer discovery, not distributed storage
            let mut kad_config =
                kad::Config::new(libp2p::StreamProtocol::new("/protide/kad/1.0.0"));
            kad_config
                .set_replication_factor(NonZeroUsize::new(3).unwrap())
                .set_periodic_bootstrap_interval(Some(Duration::from_secs(30 * 60)))
                .set_replication_interval(None)
                .set_publication_interval(None)
                .set_provider_publication_interval(None);
            let kademlia = kad::Behaviour::with_config(pid, store, kad_config);

            let mdns = mdns::tokio::Behaviour::new(mdns::Config::default(), pid)
                .map_err(|e| format!("mDNS error: {:?}", e))?;

            let identify = identify::Behaviour::new(
                identify::Config::new("protide/0.1.0".into(), key.public())
                    .with_agent_version("protide/0.1.0".into()),
            );

            Ok(ProtideBehaviour {
                gossipsub,
                kademlia,
                mdns,
                identify,
            })
        })
        .map_err(|e| format!("Behaviour error: {:?}", e))?
        .with_swarm_config(|cfg| cfg.with_idle_connection_timeout(Duration::from_secs(60)))
        .build())
}

/// Move our own PAKE subscription to the topic of `code` and report it to
/// the engine, which caches it so incoming messages never run the KDF.
pub(super) fn switch_own_pake_topic(
    gossipsub: &mut gossipsub::Behaviour,
    own: &mut Option<gossipsub::IdentTopic>,
    code: String,
    events: &Sender<P2PEvent>,
) {
    let pake = pake_topic(&code);
    let topic = gossipsub::IdentTopic::new(&pake);
    if let Some(old) = own.replace(topic.clone()) {
        let _ = gossipsub.unsubscribe(&old);
    }
    let _ = gossipsub.subscribe(&topic);
    let _ = events.send(P2PEvent::PakeTopic { code, topic: pake });
}

pub(super) fn handle_swarm_event(
    swarm: &mut Swarm<ProtideBehaviour>,
    event: SwarmEvent<ProtideBehaviourEvent>,
    mdns_peers: &mut MdnsPeers,
    event_tx_thread: &Sender<P2PEvent>,
) {
    match event {
        SwarmEvent::Behaviour(ProtideBehaviourEvent::Gossipsub(gossipsub::Event::Message {
            message,
            ..
        })) => {
            let topic_str = message.topic.to_string();
            let from = message.source.unwrap_or_else(PeerId::random);

            if topic_str.starts_with(PAKE_TOPIC_PREFIX) {
                debug!(
                    "[PAKE] Received packet on topic '{}' from {}",
                    topic_str, from
                );
                if let Ok(payload) = serde_json::from_slice::<PakeMsgPayload>(&message.data) {
                    debug!(
                        "[PAKE] Message kind='{}' node='{}'",
                        payload.kind, payload.node_name
                    );
                    let _ = event_tx_thread.send(P2PEvent::PakeMsg {
                        from,
                        topic: topic_str,
                        payload,
                    });
                }
            } else {
                // Sealed: the engine opens it under the current group key.
                let _ = event_tx_thread.send(P2PEvent::SyncMsg(message.data));
            }
        }
        // The subscription exists once this fires, so a catch up the engine
        // sends in answer reaches the new subscriber.
        SwarmEvent::Behaviour(ProtideBehaviourEvent::Gossipsub(gossipsub::Event::Subscribed {
            topic,
            ..
        })) => {
            let topic = topic.to_string();
            if !topic.starts_with(PAKE_TOPIC_PREFIX) {
                let _ = event_tx_thread.send(P2PEvent::Subscribed(topic));
            }
        }
        SwarmEvent::Behaviour(ProtideBehaviourEvent::Mdns(mdns_event)) => match mdns_event {
            // Discovery alone opens no connection: without the dial and the
            // explicit gossipsub peer, every publish found nobody to send to.
            mdns::Event::Discovered(peers) => {
                for (peer, addr) in peers {
                    info!("[mDNS] Discovered peer {} at {}", peer, addr);
                    let behaviour = swarm.behaviour_mut();
                    behaviour.gossipsub.add_explicit_peer(&peer);
                    behaviour.kademlia.add_address(&peer, addr.clone());
                    let joined = mdns_peers.add(peer, addr.clone());
                    if let Err(e) = swarm.dial(addr) {
                        debug!("[mDNS] Dial to {} failed: {}", peer, e);
                    }
                    if joined {
                        let _ = event_tx_thread.send(P2PEvent::PeerJoined(peer));
                    }
                }
            }
            // A peer leaves with its last address, not its first.
            mdns::Event::Expired(peers) => {
                for (peer, addr) in peers {
                    if mdns_peers.remove(&peer, &addr) {
                        swarm.behaviour_mut().gossipsub.remove_explicit_peer(&peer);
                        let _ = event_tx_thread.send(P2PEvent::PeerLeft(peer));
                    }
                }
            }
        },
        SwarmEvent::Behaviour(ProtideBehaviourEvent::Identify(_)) => {}
        SwarmEvent::Behaviour(ProtideBehaviourEvent::Kademlia(kad_event)) => match kad_event {
            kad::Event::OutboundQueryProgressed {
                result: kad::QueryResult::Bootstrap(res),
                ..
            } => match res {
                Ok(kad::BootstrapOk {
                    peer,
                    num_remaining,
                }) => {
                    debug!(
                        "[Kad] Bootstrap progress: peer={} remaining={}",
                        peer, num_remaining
                    );
                }
                Err(e) => warn!("[Kad] Bootstrap error: {:?}", e),
            },
            kad::Event::RoutingUpdated { peer, .. } => {
                debug!("[Kad] Routing table updated: new peer {}", peer);
            }
            _ => {}
        },
        SwarmEvent::NewListenAddr { address, .. } => {
            info!("[P2P] Bound listen address: {}", address);
            let _ = event_tx_thread.send(P2PEvent::LocalAddr(address.to_string()));
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn msg(data: &[u8], seqno: u64) -> gossipsub::Message {
        gossipsub::Message {
            source: Some(PeerId::random()),
            data: data.to_vec(),
            sequence_number: Some(seqno),
            topic: gossipsub::IdentTopic::new("t").hash(),
        }
    }

    /// REGRESSION: hashing only the first 64 bytes made two handshake
    /// messages with the same JSON prefix collide, so gossipsub dropped the
    /// second as a duplicate.
    #[test]
    fn messages_sharing_a_long_prefix_get_distinct_ids() {
        let prefix = [b'x'; 80];
        let mut a = prefix.to_vec();
        a.extend_from_slice(b"one");
        let mut b = prefix.to_vec();
        b.extend_from_slice(b"two");
        assert_ne!(message_id(&msg(&a, 1)), message_id(&msg(&b, 1)));
    }

    #[test]
    fn the_same_message_gets_the_same_id() {
        let m = msg(b"payload", 7);
        assert_eq!(message_id(&m), message_id(&m.clone()));
    }
}
