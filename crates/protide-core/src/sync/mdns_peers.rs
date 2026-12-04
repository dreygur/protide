//! LAN peers mDNS reports. mDNS speaks once per address, so a peer joins
//! on its first address and leaves with its last.
#![cfg(feature = "p2p-sync")]

use std::collections::{HashMap, HashSet};

use libp2p::{Multiaddr, PeerId};

/// LAN peers mDNS currently reports, with the addresses each was seen at.
#[derive(Default)]
pub(super) struct MdnsPeers(HashMap<PeerId, HashSet<Multiaddr>>);

impl MdnsPeers {
    /// Record `addr` for `peer`; true when the peer is new.
    pub(super) fn add(&mut self, peer: PeerId, addr: Multiaddr) -> bool {
        let addrs = self.0.entry(peer).or_default();
        let new = addrs.is_empty();
        addrs.insert(addr);
        new
    }

    /// Forget `addr` of `peer`; true when it was the peer's last.
    pub(super) fn remove(&mut self, peer: &PeerId, addr: &Multiaddr) -> bool {
        let Some(addrs) = self.0.get_mut(peer) else {
            return false;
        };
        if !addrs.remove(addr) || !addrs.is_empty() {
            return false;
        }
        self.0.remove(peer);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// REGRESSION: mDNS reports a peer once per address, and every report
    /// raised PeerJoined or PeerLeft, so a peer left when its first address
    /// expired although others were still live.
    #[test]
    fn a_peer_joins_on_its_first_address_and_leaves_with_its_last() {
        let peer = PeerId::random();
        let (a, b): (Multiaddr, Multiaddr) = (
            "/ip4/10.0.0.1/tcp/1".parse().unwrap(),
            "/ip4/10.0.0.1/udp/1/quic-v1".parse().unwrap(),
        );
        let mut peers = MdnsPeers::default();
        assert!(peers.add(peer, a.clone()));
        assert!(!peers.add(peer, b.clone()));
        assert!(!peers.remove(&peer, &a));
        assert!(peers.remove(&peer, &b));
    }
}
