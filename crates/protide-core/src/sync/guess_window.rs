//! Online guess budget of the pairing code we show: each answered init is
//! one guess at it.
#![cfg(all(feature = "p2p-sync", feature = "pake-auth"))]

use std::collections::HashMap;
use std::time::{Duration, Instant};

/// Length of the per peer throttle window.
pub(super) const GUESS_WINDOW: Duration = Duration::from_secs(60);

/// Inits answered per peer in one window. A peer over it is dropped until
/// the window ends; this only throttles that peer and never rotates the
/// code or turns anyone else away.
pub(super) const MAX_GUESSES_PER_PEER: u32 = 3;

/// Guesses answered for the shown code, and per peer in the current
/// throttle window. The per peer table only holds peers that spent one of
/// the code's guesses, so it never outgrows the code's budget.
pub(super) struct GuessWindow {
    pub(super) start: Instant,
    pub(super) for_code: u32,
    per_peer: HashMap<String, u32>,
}

impl Default for GuessWindow {
    fn default() -> Self {
        Self {
            start: Instant::now(),
            for_code: 0,
            per_peer: HashMap::new(),
        }
    }
}

impl GuessWindow {
    /// Spend one of the code's guesses for `peer`, or refuse when that
    /// peer is over its throttle for the current window.
    pub(super) fn take(&mut self, peer: &str) -> bool {
        if self.start.elapsed() >= GUESS_WINDOW {
            self.start = Instant::now();
            self.per_peer.clear();
        }
        let spent = self.per_peer.get(peer).copied().unwrap_or(0);
        if spent >= MAX_GUESSES_PER_PEER {
            return false;
        }
        self.per_peer.insert(peer.to_string(), spent + 1);
        self.for_code += 1;
        true
    }
}
