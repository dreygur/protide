#![cfg(feature = "p2p-sync")]
//! Turns libp2p swarm events into the `P2PEvent`s the engine consumes.

use std::sync::mpsc::Sender;

use libp2p::gossipsub;
use libp2p::kad;
use libp2p::mdns;
use libp2p::swarm::SwarmEvent;
use libp2p::{PeerId, Swarm};
use tracing::{debug, info, warn};

use super::mdns_peers::MdnsPeers;
use super::p2p::P2PEvent;
use super::p2p_run::send_event;
use super::p2p_swarm::{PakeMsgPayload, ProtideBehaviour, ProtideBehaviourEvent};
use super::p2p_topic::PAKE_TOPIC_PREFIX;

/// Pass a gossip message on: a handshake message parsed, a sync message
/// still sealed for the engine to open under the current group key.
fn on_message(message: gossipsub::Message, events: &Sender<P2PEvent>) {
    let topic = message.topic.to_string();
    if !topic.starts_with(PAKE_TOPIC_PREFIX) {
        send_event(events, P2PEvent::SyncMsg(message.data));
        return;
    }
    // Strict validation makes every message carry its signed source.
    let from = message.source.unwrap_or_else(PeerId::random);
    debug!("[PAKE] Received packet on topic '{}' from {}", topic, from);
    match serde_json::from_slice::<PakeMsgPayload>(&message.data) {
        Ok(payload) => {
            debug!(
                "[PAKE] Message kind='{}' node='{}'",
                payload.kind, payload.node_name
            );
            send_event(
                events,
                P2PEvent::PakeMsg {
                    from,
                    topic,
                    payload,
                },
            );
        }
        Err(e) => debug!("[PAKE] Dropped a malformed message from {}: {}", from, e),
    }
}

/// Connect to peers mDNS found and drop the ones it lost. Discovery alone
/// opens no connection: without the dial and the explicit gossipsub peer,
/// every publish found nobody to send to.
fn on_mdns(
    swarm: &mut Swarm<ProtideBehaviour>,
    event: mdns::Event,
    peers: &mut MdnsPeers,
    events: &Sender<P2PEvent>,
) {
    match event {
        mdns::Event::Discovered(found) => {
            for (peer, addr) in found {
                info!("[mDNS] Discovered peer {} at {}", peer, addr);
                let behaviour = swarm.behaviour_mut();
                behaviour.gossipsub.add_explicit_peer(&peer);
                behaviour.kademlia.add_address(&peer, addr.clone());
                let joined = peers.add(peer, addr.clone());
                if let Err(e) = swarm.dial(addr) {
                    debug!("[mDNS] Dial to {} failed: {}", peer, e);
                }
                if joined {
                    send_event(events, P2PEvent::PeerJoined(peer));
                }
            }
        }
        // A peer leaves with its last address, not its first.
        mdns::Event::Expired(lost) => {
            for (peer, addr) in lost {
                if peers.remove(&peer, &addr) {
                    swarm.behaviour_mut().gossipsub.remove_explicit_peer(&peer);
                    send_event(events, P2PEvent::PeerLeft(peer));
                }
            }
        }
    }
}

/// Log Kademlia progress; it only helps discovery, so nothing reaches the
/// engine.
fn on_kademlia(event: kad::Event) {
    match event {
        kad::Event::OutboundQueryProgressed {
            result: kad::QueryResult::Bootstrap(Ok(ok)),
            ..
        } => debug!(
            "[Kad] Bootstrap progress: peer={} remaining={}",
            ok.peer, ok.num_remaining
        ),
        kad::Event::OutboundQueryProgressed {
            result: kad::QueryResult::Bootstrap(Err(e)),
            ..
        } => warn!("[Kad] Bootstrap error: {:?}", e),
        kad::Event::RoutingUpdated { peer, .. } => {
            debug!("[Kad] Routing table updated: new peer {}", peer);
        }
        _ => {}
    }
}

/// Handle one swarm event, reporting to the engine what it acts on.
pub(super) fn handle_swarm_event(
    swarm: &mut Swarm<ProtideBehaviour>,
    event: SwarmEvent<ProtideBehaviourEvent>,
    peers: &mut MdnsPeers,
    events: &Sender<P2PEvent>,
) {
    match event {
        SwarmEvent::Behaviour(ProtideBehaviourEvent::Gossipsub(gossip)) => match gossip {
            gossipsub::Event::Message { message, .. } => on_message(message, events),
            // The subscription exists once this fires, so a catch up the
            // engine sends in answer reaches the new subscriber.
            gossipsub::Event::Subscribed { topic, .. } => {
                let topic = topic.to_string();
                if !topic.starts_with(PAKE_TOPIC_PREFIX) {
                    send_event(events, P2PEvent::Subscribed(topic));
                }
            }
            _ => {}
        },
        SwarmEvent::Behaviour(ProtideBehaviourEvent::Mdns(mdns_event)) => {
            on_mdns(swarm, mdns_event, peers, events);
        }
        SwarmEvent::Behaviour(ProtideBehaviourEvent::Kademlia(kad_event)) => on_kademlia(kad_event),
        SwarmEvent::NewListenAddr { address, .. } => {
            info!("[P2P] Bound listen address: {}", address);
            send_event(events, P2PEvent::LocalAddr(address.to_string()));
        }
        _ => {}
    }
}
