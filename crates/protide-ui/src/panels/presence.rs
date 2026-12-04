use gpui::SharedString;
use protide_core::sync::SyncEngine;
use std::time::{Duration, Instant};

/// A connected peer on the network
#[derive(Debug, Clone)]
pub struct Peer {
    pub id: String,
    pub name: String,
    pub last_seen: Instant,
    pub is_active: bool,
    /// What protocol the peer was discovered through
    pub source: PeerSource,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PeerSource {
    UDPBroadcast,
    P2P,
    FileSync,
}

impl Peer {
    pub fn new(id: String, name: String, source: PeerSource) -> Self {
        Self {
            id,
            name,
            last_seen: Instant::now(),
            is_active: true,
            source,
        }
    }

    /// Display initials (first letter of each word)
    pub fn initials(&self) -> String {
        self.name
            .split(|c: char| !c.is_alphanumeric())
            .filter_map(|w| w.chars().next())
            .take(2)
            .collect::<String>()
            .to_uppercase()
    }
}

/// Connection state for the Join Peer flow
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConnectionStatus {
    Idle,
    Handshaking,
    Connected,
    /// Handshake timed out or PAKE verification failed
    Error(String),
}

/// Manages the list of known peers and their status.
/// UI component that integrates with the sync engine.
#[derive(Debug, Clone)]
pub struct PresenceManager {
    pub(super) peers: Vec<Peer>,
    /// Whether collaboration is currently enabled
    pub enabled: bool,
    /// Show the pairing flyout
    pub show_pairing: bool,
    /// This node's stable name, shown on the presence chip
    pub display_name: SharedString,
    /// This node's pairing code, from the engine config
    pub pairing_code: SharedString,
    /// Connection state for the join flow
    pub connection_status: ConnectionStatus,
    /// Flips every tick while Handshaking - drives pulsing border
    pub handshake_tick: bool,
}

impl Default for PresenceManager {
    fn default() -> Self {
        Self::new()
    }
}

impl PresenceManager {
    pub fn new() -> Self {
        Self {
            peers: Vec::new(),
            enabled: false,
            show_pairing: false,
            display_name: SharedString::default(),
            pairing_code: SharedString::default(),
            connection_status: ConnectionStatus::Idle,
            handshake_tick: false,
        }
    }

    /// Presence for a running engine, or the off state when there is none.
    pub fn for_engine(engine: Option<&SyncEngine>) -> Self {
        let mut presence = Self::new();
        presence.enabled = engine.is_some();
        if let Some(engine) = engine {
            presence.display_name = SharedString::from(engine.node_id().display_name());
        }
        if let Some(code) = engine.and_then(|e| e.config().pairing_code.as_deref()) {
            presence.pairing_code = SharedString::from(code.to_string());
        }
        presence
    }

    /// Add or update a peer
    pub fn upsert_peer(&mut self, id: String, name: String, source: PeerSource) {
        if let Some(existing) = self.peers.iter_mut().find(|p| p.id == id) {
            existing.last_seen = Instant::now();
            existing.is_active = true;
            existing.name = name;
        } else {
            self.peers.push(Peer::new(id, name, source));
        }
    }

    /// Remove a peer
    pub fn remove_peer(&mut self, id: &str) {
        self.peers.retain(|p| p.id != id);
    }

    /// Reap stale peers (not seen for >30s)
    pub fn reap_stale(&mut self) {
        let cutoff = Instant::now() - Duration::from_secs(30);
        self.peers.retain(|p| p.last_seen > cutoff);
    }

    /// Get active peers
    pub fn active_peers(&self) -> &[Peer] {
        &self.peers
    }

    /// Number of active peers
    pub fn peer_count(&self) -> usize {
        self.peers.len()
    }

    /// Flip the pulse tick - call once per second while Handshaking
    pub fn tick_handshake(&mut self) {
        if self.connection_status == ConnectionStatus::Handshaking {
            self.handshake_tick = !self.handshake_tick;
        }
    }

    /// Transition to Connected, update peer display
    pub fn set_connected(&mut self, peer_id: String, peer_name: String) {
        self.connection_status = ConnectionStatus::Connected;
        self.upsert_peer(peer_id, peer_name, PeerSource::P2P);
        self.show_pairing = false;
    }

    /// Reset connection state back to Idle
    pub fn reset_connection(&mut self) {
        self.connection_status = ConnectionStatus::Idle;
        self.handshake_tick = false;
    }

    /// Peers seen on the LAN probe but not paired. A P2P peer passed the
    /// PAKE handshake, so it belongs under connected peers only.
    pub fn nearby_peers(&self) -> Vec<&Peer> {
        self.peers
            .iter()
            .filter(|p| p.source == PeerSource::UDPBroadcast)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use protide_core::sync::SyncConfig;

    #[test]
    fn the_chip_shows_the_node_name_not_the_pairing_code() {
        let engine = SyncEngine::new(SyncConfig {
            pairing_code: Some("apple-banana-123".into()),
            ..Default::default()
        });
        let presence = PresenceManager::for_engine(Some(&engine));
        assert_eq!(presence.display_name, engine.node_id().display_name());
        assert_eq!(presence.pairing_code, "apple-banana-123");
        assert_ne!(presence.display_name, presence.pairing_code);
    }

    // FIXED: a paired peer counted as nearby too, so the flyout listed it
    // under both NEARBY and CONNECTED.
    #[test]
    fn a_paired_peer_is_not_also_listed_as_nearby() {
        let mut presence = PresenceManager::new();
        presence.upsert_peer("u".into(), "Lan".into(), PeerSource::UDPBroadcast);
        presence.set_connected("p".into(), "Paired".into());
        let nearby: Vec<_> = presence
            .nearby_peers()
            .iter()
            .map(|p| p.id.as_str())
            .collect();
        assert_eq!(nearby, ["u"]);
    }
}
