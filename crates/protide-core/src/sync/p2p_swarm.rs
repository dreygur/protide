#![cfg(feature = "p2p-sync")]
//! Construction of the libp2p node: its behaviours and their settings.

use std::num::NonZeroUsize;
use std::time::Duration;

use libp2p::gossipsub;
use libp2p::identify;
use libp2p::kad::{self, store::MemoryStore};
use libp2p::mdns;
use libp2p::swarm::NetworkBehaviour;
use libp2p::{StreamProtocol, Swarm, SwarmBuilder, identity};
use serde::{Deserialize, Serialize};

use super::seal::MAX_SEALED_LEN;

/// Room in a gossip message for what wraps the sealed entry: topic,
/// source key, signature and sequence number.
const GOSSIP_FRAME_OVERHEAD: usize = 64 * 1024;

/// Kademlia protocol name, distinct from the public IPFS DHT so the two
/// never mix.
const KAD_PROTOCOL: StreamProtocol = StreamProtocol::new("/protide/kad/1.0.0");

/// Peers contacted per DHT query, down from libp2p's 20: Kademlia only
/// finds peers here, so fewer keeps background traffic low.
const KAD_REPLICATION: NonZeroUsize = NonZeroUsize::new(3).unwrap();

/// How often the DHT crawls again, up from libp2p's 5 minutes to cut churn.
const KAD_BOOTSTRAP_EVERY: Duration = Duration::from_secs(30 * 60);

/// Protocol and agent version announced by identify.
const IDENTIFY_VERSION: &str = "protide/0.1.0";

/// How long an unused connection stays open.
const IDLE_TIMEOUT: Duration = Duration::from_secs(60);

/// Serialised payload for PAKE handshake messages over gossipsub
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PakeMsgPayload {
    /// "init" (Bob to Alice), "resp" (Alice to Bob), "confirm" (Bob to
    /// Alice, mutual key confirmation) or "group" (Alice to Bob, sent only
    /// after Bob's confirm verified)
    pub kind: String,
    /// Display name of the sender
    pub node_name: String,
    /// Raw SPAKE2 public key bytes, empty on "confirm" and "group"
    pub pake_bytes: Vec<u8>,
    /// Role bound key confirmation blob (see `pake::confirm_blob`), present
    /// on "resp" and "confirm" messages once each side has derived a
    /// session key. It proves the sender derived the same shared key as
    /// us, which SPAKE2's `finish()` alone does not.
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

/// Events of every behaviour. The Identify payload is never read, but the
/// derive needs the variant to carry it.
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
        .map_err(|e| format!("gossipsub config: {e:?}"))
}

/// Kademlia used for peer discovery only: no record or provider
/// replication, as nothing is stored in the DHT.
fn kademlia(key: &identity::Keypair) -> kad::Behaviour<MemoryStore> {
    let pid = key.public().to_peer_id();
    let mut config = kad::Config::new(KAD_PROTOCOL);
    config
        .set_replication_factor(KAD_REPLICATION)
        .set_periodic_bootstrap_interval(Some(KAD_BOOTSTRAP_EVERY))
        .set_replication_interval(None)
        .set_publication_interval(None)
        .set_provider_publication_interval(None);
    kad::Behaviour::with_config(pid, MemoryStore::new(pid), config)
}

/// Error type libp2p's builder takes from the behaviour constructor.
type BehaviourError = Box<dyn std::error::Error + Send + Sync>;

/// Every behaviour of the node, built for `key`.
fn behaviour(key: &identity::Keypair) -> Result<ProtideBehaviour, BehaviourError> {
    let pid = key.public().to_peer_id();
    let gossipsub = gossipsub::Behaviour::new(
        gossipsub::MessageAuthenticity::Signed(key.clone()),
        gossip_config()?,
    )
    .map_err(|e| format!("gossipsub: {e:?}"))?;
    let mdns = mdns::tokio::Behaviour::new(mdns::Config::default(), pid)
        .map_err(|e| format!("mDNS: {e:?}"))?;
    let identify = identify::Behaviour::new(
        identify::Config::new(IDENTIFY_VERSION.into(), key.public())
            .with_agent_version(IDENTIFY_VERSION.into()),
    );
    Ok(ProtideBehaviour {
        gossipsub,
        kademlia: kademlia(key),
        mdns,
        identify,
    })
}

/// The libp2p node for `keypair`, on TCP and QUIC. libp2p reports each
/// step with its own error type, so a failure comes back as its message.
pub(super) fn build_swarm(keypair: identity::Keypair) -> Result<Swarm<ProtideBehaviour>, String> {
    Ok(SwarmBuilder::with_existing_identity(keypair)
        .with_tokio()
        .with_tcp(
            libp2p::tcp::Config::new().nodelay(true),
            libp2p::noise::Config::new,
            libp2p::yamux::Config::default,
        )
        .map_err(|e| format!("TCP transport: {e}"))?
        .with_quic()
        .with_behaviour(behaviour)
        .map_err(|e| format!("behaviour: {e:?}"))?
        .with_swarm_config(|cfg| cfg.with_idle_connection_timeout(IDLE_TIMEOUT))
        .build())
}

#[cfg(test)]
mod tests {
    use super::*;
    use libp2p::PeerId;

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
