//! PAKE handshake state machine, split out of `engine.rs::poll` so the
//! security critical three step exchange can be driven directly in tests
//! without a libp2p swarm.
#![cfg(all(feature = "p2p-sync", feature = "pake-auth"))]

use std::time::{Duration, Instant};

use zeroize::Zeroizing;

use super::guess_window::GuessWindow;
#[cfg(test)]
use super::guess_window::{GUESS_WINDOW, MAX_GUESSES_PER_PEER};
use super::pake::Role;
use super::*;

/// Inits answered for one shown code over its whole life; every answered
/// init is one online guess at it. The guess that reaches this replaces
/// the code, and only a rotation resets the count, so no code ever takes
/// more guesses however they are spread over time.
const MAX_GUESSES_PER_CODE: u32 = 10;

/// Forced rotations (a code's guess budget ran out) allowed while the
/// pairing window stays open. The next one pauses pairing until the window
/// is opened again, so a sustained attack needs the user to keep reopening.
const MAX_FORCED_ROTATIONS: u32 = 3;

/// How long a pending responder session accepts its peer's "confirm".
/// Matches the UI's handshake timeout.
const PENDING_PAIRING_TIMEOUT: Duration = Duration::from_secs(10);

/// Most pending responder sessions held at once; the oldest is dropped to
/// make room, so no peer can fill the table and lock others out. Every
/// pending session cost a guess, so the budgets of the current code and
/// the one before it fit: an honest session survives the rest of its
/// code's guesses and the rotation they cause.
const MAX_PENDING_PAIRINGS: usize = 2 * MAX_GUESSES_PER_CODE as usize;

/// The responder's session while it waits for its peer's "confirm".
pub(super) struct PendingSession {
    session: pake::PakeSession,
    since: Instant,
}

impl PendingSession {
    fn is_live(&self) -> bool {
        self.since.elapsed() < PENDING_PAIRING_TIMEOUT
    }
}

/// What the initiator keeps after sending "init": the code and the seed
/// its SPAKE2 state came from. Each "resp" is tried on a fresh copy of that
/// state, so a forged one spends nothing and the real one still finishes.
pub(super) struct PendingInit {
    code: Zeroizing<String>,
    seed: pake::PakeSeed,
    since: Instant,
}

impl SyncEngine {
    /// Begin a handshake as Bob for `code`: store the B side state and
    /// return the serialised "init" payload to publish on the code's topic.
    pub(crate) fn start_handshake(&mut self, code: &str) -> Result<Vec<u8>, String> {
        let seed = pake::pake_seed();
        let (msg_b, _) = pake::pake_respond(code, &seed);
        self.pake_pending = Some(PendingInit {
            code: Zeroizing::new(code.to_string()),
            seed,
            since: Instant::now(),
        });
        let payload = p2p::PakeMsgPayload {
            kind: "init".to_string(),
            node_name: self.config.node_name.clone(),
            pake_bytes: msg_b,
            confirm: None,
            group: None,
        };
        serde_json::to_vec(&payload).map_err(|e| format!("Serialisation error: {}", e))
    }

    /// Replace the shown code so further guesses target a new one. The
    /// swarm derives and subscribes the new topic off this thread and
    /// reports it back; until then every init is ignored. Sessions already
    /// pending keep their keys, so peers whose init came first can still
    /// confirm. The new code starts with a fresh budget and no throttled
    /// peers, so whoever types it is answered at once.
    fn regenerate_pairing_code(&mut self) {
        let code = pake::generate_pairing_code();
        if let Some(ref p2p) = self.p2p_sync {
            p2p.set_pairing_code(&code);
        }
        self.config.pairing_code = Some(code);
        self.pake_topic = None;
        self.guesses = GuessWindow::default();
    }

    /// Cache `topic`, which the swarm derived for `code`, unless the code
    /// was replaced since: inits are then answered with the code shown.
    pub(super) fn accept_pake_topic(&mut self, code: String, topic: String) {
        if self.config.pairing_code.as_deref() == Some(code.as_str()) {
            self.pake_topic = Some(topic);
        }
    }

    /// Drop our pending init once it has waited the pairing timeout with
    /// no resp that verified, and report the failure. A resp that fails
    /// to verify is not reported when it arrives: anyone can send one, and
    /// the real resp may still follow.
    pub(super) fn expire_pending_init(&mut self, events: &mut Vec<SyncEvent>) {
        let expired = (self.pake_pending.as_ref())
            .is_some_and(|p| p.since.elapsed() >= PENDING_PAIRING_TIMEOUT);
        if expired {
            self.pake_pending = None;
            events.push(SyncEvent::HandshakeFailed {
                reason: "PAKE mismatch or no answer".to_string(),
            });
        }
    }

    /// Abandon every handshake in flight on either side and replace the
    /// shown code, so none begun before a group reset can finish and
    /// receive the new secret.
    pub(super) fn abandon_handshakes(&mut self) {
        self.pending_responders.clear();
        self.pending_initiator = None;
        self.pake_pending = None;
        self.regenerate_pairing_code();
    }

    /// Hold `session` for `peer` until it confirms, replacing that peer's
    /// own earlier session and dropping expired ones, then the oldest when
    /// the table is full.
    fn hold_pending(&mut self, peer: String, session: pake::PakeSession) {
        let pending = &mut self.pending_responders;
        pending.retain(|_, p| p.is_live());
        if pending.len() >= MAX_PENDING_PAIRINGS && !pending.contains_key(&peer) {
            let oldest = pending
                .iter()
                .min_by_key(|(_, p)| p.since)
                .map(|(k, _)| k.clone());
            if let Some(oldest) = oldest {
                pending.remove(&oldest);
            }
        }
        let since = Instant::now();
        pending.insert(peer, PendingSession { session, since });
    }

    /// Process one PAKE handshake message received on a `protide-pake-*`
    /// topic. Pushes UI events onto `events` and returns an optional
    /// `(topic, payload)` for the caller to publish back to the peer.
    ///
    /// The topic name is an Argon2id hash of the pairing code (see
    /// `p2p_topic::pake_topic`) and cannot be reversed, so an "init" is only answered
    /// when it arrives on the cached topic of the code we show, and "resp"
    /// or "confirm" only while a handshake we took part in is pending.
    pub(crate) fn handle_pake_msg(
        &mut self,
        from: String,
        topic: String,
        msg: p2p::PakeMsgPayload,
        events: &mut Vec<SyncEvent>,
    ) -> Option<(String, Vec<u8>)> {
        let (node_name, pake_bytes) = (msg.node_name, msg.pake_bytes.as_slice());
        let (confirm, group) = (msg.confirm.as_deref(), msg.group.as_deref());
        match msg.kind.as_str() {
            // We are Alice: generate the A-side and finish, but don't trust
            // the handshake yet - SPAKE2's finish() only proves the peer's
            // message was well-formed, not that they used the same code. Send
            // our confirmation blob along with "resp" and wait for Bob's
            // "confirm" before declaring HandshakeComplete.
            "init" => {
                if !self.accepting_pairing
                    || self.pake_topic.as_deref() != Some(topic.as_str())
                    || !self.guesses.take(&from)
                {
                    return None;
                }
                let code = self.config.pairing_code.clone()?;
                let (msg_a, state_a) = pake::pake_initiate(&code);
                // Only a malformed message fails here, never an honest wrong
                // code, so it is logged rather than shown to the user.
                let session_a = match pake::pake_finish(state_a, pake_bytes) {
                    Ok(s) => s,
                    Err(_) => {
                        info!("[PAKE] Malformed 'init' from peer {}", from);
                        return None;
                    }
                };
                let confirm_a = pake::confirm_blob(&session_a, Role::Responder);
                self.hold_pending(from, session_a);
                if self.guesses.for_code >= MAX_GUESSES_PER_CODE {
                    self.regenerate_pairing_code();
                    self.forced_rotations += 1;
                    if self.forced_rotations >= MAX_FORCED_ROTATIONS {
                        self.set_accepting_pairing(false);
                        events.push(SyncEvent::PairingPaused);
                    }
                }
                self.reply(topic, "resp", msg_a, Some(confirm_a), None)
            }
            // We are Bob: finish with Alice's message, then verify her
            // confirmation blob before trusting the handshake. Only once that
            // verifies do we send our own confirmation, and keep the session
            // to open the group Alice releases once she verified it.
            "resp" => {
                let pending = self.pake_pending.as_ref()?;
                let (_, state_b) = pake::pake_respond(&pending.code, &pending.seed);
                let session_b = pake::pake_finish(state_b, pake_bytes).ok()?;
                if !confirm
                    .is_some_and(|blob| pake::verify_confirm(&session_b, Role::Responder, blob))
                {
                    // Reported only if no valid resp comes before the init
                    // expires: see expire_pending_init.
                    info!("[PAKE] Handshake mismatch on 'resp' from peer {}", from);
                    return None;
                }
                self.pake_pending = None;
                let confirm_b = pake::confirm_blob(&session_b, Role::Initiator);
                let since = Instant::now();
                let pending = PendingSession {
                    session: session_b,
                    since,
                };
                self.pending_initiator = Some((from, pending));
                self.reply(topic, "confirm", Vec::new(), Some(confirm_b), None)
            }
            // We are Bob: Alice verified our confirm and released her group
            // secret, sealed. Only the peer whose "resp" we verified counts;
            // a seal that fails to open under that key was tampered with.
            "group" => {
                let (peer, pending) = self.pending_initiator.as_ref()?;
                if *peer != from || !pending.is_live() {
                    return None;
                }
                // The sealed secret is what authenticates this message: a
                // missing or unopenable one leaves the session for the real
                // "group" and reports nothing.
                let Some(secret) =
                    group.and_then(|blob| pake::open_group_secret(&pending.session, blob))
                else {
                    info!("[PAKE] Group secret from peer {} did not open", from);
                    return None;
                };
                self.pending_initiator = None;
                self.join_group(secret);
                info!("[PAKE] Handshake complete (group) with peer {}", from);
                events.push(SyncEvent::HandshakeComplete {
                    peer_id: from,
                    peer_name: node_name,
                });
                None
            }
            // We are Alice: Bob has (claimed to have) proven he derived the
            // same key as us. A confirm is only checked against the session
            // of the peer that sent it, while it is live and the window open.
            // Only a verified confirm releases our group secret, sealed.
            "confirm" => {
                if !self.accepting_pairing {
                    return None;
                }
                let pending = self.pending_responders.remove(&from)?;
                if !pending.is_live() {
                    return None;
                }
                if confirm.is_some_and(|blob| {
                    pake::verify_confirm(&pending.session, Role::Initiator, blob)
                }) {
                    info!("[PAKE] Handshake complete (confirm) with peer {}", from);
                    // Single use: a code that paired once never pairs again.
                    self.regenerate_pairing_code();
                    events.push(SyncEvent::HandshakeComplete {
                        peer_id: from,
                        peer_name: node_name,
                    });
                    // Always sealed: a node without a group starts one and
                    // moves its swarm to that group's topic.
                    let secret = self.config.group_secret.unwrap_or_else(|| {
                        let secret = pake::generate_group_secret();
                        self.join_group(secret);
                        secret
                    });
                    let sealed = pake::seal_group_secret(&pending.session, &secret);
                    return self.reply(topic, "group", Vec::new(), None, sealed);
                }
                info!("[PAKE] Handshake mismatch on 'confirm' from peer {}", from);
                events.push(SyncEvent::HandshakeFailed {
                    reason: "PAKE mismatch".to_string(),
                });
                None
            }
            _ => None,
        }
    }

    /// Serialise an outgoing handshake message for `topic`.
    fn reply(
        &self,
        topic: String,
        kind: &str,
        pake_bytes: Vec<u8>,
        confirm: Option<Vec<u8>>,
        group: Option<Vec<u8>>,
    ) -> Option<(String, Vec<u8>)> {
        let payload = p2p::PakeMsgPayload {
            kind: kind.to_string(),
            node_name: self.config.node_name.clone(),
            pake_bytes,
            confirm,
            group,
        };
        serde_json::to_vec(&payload).ok().map(|data| (topic, data))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CODE: &str = "amber-otter-river-tiger-482";
    const OTHER: &str = "amber-otter-river-tiger-483";

    fn engine(name: &str, pairing_code: Option<&str>) -> SyncEngine {
        SyncEngine::new(SyncConfig {
            node_name: name.to_string(),
            pairing_code: pairing_code.map(str::to_string),
            group_secret: Some(pake::generate_group_secret()),
            ..Default::default()
        })
    }

    /// Stand in for the PAKE topic of `code`. The engine only compares the
    /// topic the swarm reported with the one a message came on, so the
    /// slow Argon2 derivation (tested in `p2p_topic`) is skipped here.
    fn pake_topic(code: &str) -> String {
        format!("test-pake-{code}")
    }

    /// Alice showing `code` in an open pairing window, with its topic
    /// cached as the swarm reports it.
    fn showing(code: &str) -> SyncEngine {
        let mut alice = engine("alice", Some(code));
        alice.pake_topic = Some(pake_topic(code));
        alice.set_accepting_pairing(true);
        alice
    }

    /// Bob's "init" for `code`, published on that code's topic.
    fn init_for(code: &str) -> (String, Vec<u8>) {
        let init = engine("bob", None).start_handshake(code).unwrap();
        (pake_topic(code), init)
    }

    /// Feed one published payload into `to` as if gossipsub delivered it.
    fn deliver(
        to: &mut SyncEngine,
        from: &str,
        (topic, data): (String, Vec<u8>),
        events: &mut Vec<SyncEvent>,
    ) -> Option<(String, Vec<u8>)> {
        let msg = serde_json::from_slice(&data).unwrap();
        to.handle_pake_msg(from.to_string(), topic, msg, events)
    }

    /// Bob types `typed` and his init lands on Alice's cached topic.
    /// Messages are pumped by hand until neither side replies. Returns both
    /// sides' events and every message that went over the wire.
    fn pair_with(
        alice: &mut SyncEngine,
        bob: &mut SyncEngine,
        typed: &str,
    ) -> (Vec<SyncEvent>, Vec<SyncEvent>, Vec<Vec<u8>>) {
        let (mut events_a, mut events_b, mut wire) = (Vec::new(), Vec::new(), Vec::new());
        let init = bob.start_handshake(typed).unwrap();
        let mut next = alice.pake_topic.clone().map(|topic| (topic, init));
        let mut to_alice = true;
        while let Some(msg) = next.take() {
            wire.push(msg.1.clone());
            next = if to_alice {
                deliver(alice, "bob", msg, &mut events_a)
            } else {
                deliver(bob, "alice", msg, &mut events_b)
            };
            to_alice = !to_alice;
        }
        (events_a, events_b, wire)
    }

    fn pair(alice: &mut SyncEngine, typed: &str) -> (Vec<SyncEvent>, Vec<SyncEvent>) {
        let (events_a, events_b, _) = pair_with(alice, &mut engine("bob", None), typed);
        (events_a, events_b)
    }

    fn paired_with(events: &[SyncEvent]) -> Option<&str> {
        events.iter().find_map(|e| match e {
            SyncEvent::HandshakeComplete { peer_name, .. } => Some(peer_name.as_str()),
            _ => None,
        })
    }

    /// True when `alice` neither answers `msg` from `from` nor reports
    /// anything.
    fn ignores(alice: &mut SyncEngine, msg: (String, Vec<u8>), from: &str) -> bool {
        let mut events = Vec::new();
        deliver(alice, from, msg, &mut events).is_none() && events.is_empty()
    }

    /// Run Bob's side with the right code up to his "confirm", which is
    /// returned undelivered while Alice holds his pending session.
    fn bob_confirm(alice: &mut SyncEngine) -> (String, Vec<u8>) {
        let mut bob = engine("bob", None);
        let mut events = Vec::new();
        let init = (
            alice.pake_topic.clone().unwrap(),
            bob.start_handshake(CODE).unwrap(),
        );
        let resp = deliver(alice, "bob", init, &mut events).unwrap();
        deliver(&mut bob, "alice", resp, &mut events).unwrap()
    }

    // REGRESSION: the side showing its code ignored every incoming init,
    // because only the side that typed a code had a pending code set.
    // Each side only reports HandshakeComplete after verifying the other's
    // key confirmation, so both completing proves equal session keys.
    #[test]
    fn the_side_showing_its_code_pairs_with_the_side_typing_it() {
        let (events_a, events_b) = pair(&mut showing(CODE), CODE);
        assert_eq!(paired_with(&events_a), Some("bob"));
        assert_eq!(paired_with(&events_b), Some("alice"));
    }

    #[test]
    fn an_init_is_ignored_while_the_pairing_window_is_closed() {
        let mut alice = showing(CODE);
        alice.set_accepting_pairing(false);
        assert!(ignores(&mut alice, init_for(CODE), "bob"));
    }

    /// The topic is compared against the cached string only: with nothing
    /// cached yet the init is dropped rather than running the KDF.
    #[test]
    fn an_init_before_the_topic_is_cached_is_ignored() {
        let mut alice = engine("alice", Some(CODE));
        assert!(ignores(&mut alice, init_for(CODE), "bob"));
    }

    #[test]
    fn an_init_for_a_code_we_do_not_show_is_ignored() {
        assert!(ignores(&mut showing(CODE), init_for(OTHER), "bob"));
    }

    #[test]
    fn a_wrong_code_never_pairs() {
        let (events_a, events_b) = pair(&mut showing(CODE), OTHER);
        assert_eq!(paired_with(&events_a), None);
        assert_eq!(paired_with(&events_b), None);
    }

    // REGRESSION: both sides sent the same kind of confirmation, so an
    // attacker without the code could send Alice's own confirmation from
    // "resp" straight back as "confirm" and complete the handshake.
    #[test]
    fn reflecting_the_responders_confirm_back_does_not_pair() {
        let mut alice = showing(CODE);
        let mut events = Vec::new();
        let init = (alice.pake_topic.clone().unwrap(), init_for(OTHER).1);
        let (topic, resp) = deliver(&mut alice, "mallory", init, &mut events).unwrap();
        let resp: p2p::PakeMsgPayload = serde_json::from_slice(&resp).unwrap();
        let reflected = p2p::PakeMsgPayload {
            kind: "confirm".to_string(),
            node_name: "mallory".to_string(),
            pake_bytes: Vec::new(),
            confirm: resp.confirm,
            group: None,
        };
        let reflected = serde_json::to_vec(&reflected).unwrap();
        let released = deliver(&mut alice, "mallory", (topic, reflected), &mut events);
        assert!(released.is_none(), "a reflected confirm released the group");
        assert_eq!(paired_with(&events), None);
    }

    // REGRESSION: any peer's "confirm" was checked against the pending
    // session, and a bad one cleared it for the real peer too.
    #[test]
    fn a_confirm_from_another_peer_is_ignored() {
        let mut alice = showing(CODE);
        let confirm = bob_confirm(&mut alice);
        assert!(ignores(&mut alice, confirm.clone(), "mallory"));
        let mut events = Vec::new();
        deliver(&mut alice, "bob", confirm, &mut events);
        assert_eq!(paired_with(&events), Some("bob"));
    }

    #[test]
    fn an_expired_sessions_confirm_is_rejected() {
        let mut alice = showing(CODE);
        let confirm = bob_confirm(&mut alice);
        for pending in alice.pending_responders.values_mut() {
            pending.since -= PENDING_PAIRING_TIMEOUT;
        }
        assert!(ignores(&mut alice, confirm, "bob"));
    }

    #[test]
    fn a_full_pending_table_drops_its_oldest_session() {
        let mut alice = showing(CODE);
        for peer in 0..=MAX_PENDING_PAIRINGS {
            let session = pake::PakeSession {
                shared_key: [0; 32],
            };
            alice.hold_pending(peer.to_string(), session);
        }
        assert_eq!(alice.pending_responders.len(), MAX_PENDING_PAIRINGS);
        assert!(!alice.pending_responders.contains_key("0"));
    }

    #[test]
    fn closing_the_window_clears_pending_sessions() {
        let mut alice = showing(CODE);
        let confirm = bob_confirm(&mut alice);
        alice.set_accepting_pairing(false);
        assert!(alice.pending_responders.is_empty());
        alice.set_accepting_pairing(true);
        assert!(ignores(&mut alice, confirm, "bob"));
    }

    // REGRESSION: the topic the swarm reported was cached whatever code it
    // belonged to, so a late report for a rotated code answered inits on
    // the old code's topic with the new code.
    #[test]
    fn a_topic_reported_for_a_replaced_code_is_ignored() {
        let mut alice = showing(CODE);
        alice.regenerate_pairing_code();
        alice.accept_pake_topic(CODE.to_string(), "old-topic".to_string());
        assert!(alice.pake_topic.is_none());
        let new_code = alice.config.pairing_code.clone().unwrap();
        alice.accept_pake_topic(new_code, "new-topic".to_string());
        assert_eq!(alice.pake_topic.as_deref(), Some("new-topic"));
    }

    #[test]
    fn a_code_pairs_only_once() {
        let mut alice = showing(CODE);
        let (events_a, _) = pair(&mut alice, CODE);
        assert_eq!(paired_with(&events_a), Some("bob"));
        assert_ne!(alice.config.pairing_code.as_deref(), Some(CODE));
        assert!(alice.pake_topic.is_none());
        assert!(ignores(&mut alice, init_for(CODE), "bob"));
    }

    // REGRESSION: one pending slot that ignored new inits let any peer
    // lock out pairing by sending an init every timeout period.
    #[test]
    fn an_attackers_pending_init_does_not_block_another_peer() {
        let mut alice = showing(CODE);
        let mut events = Vec::new();
        let attack = (alice.pake_topic.clone().unwrap(), init_for(OTHER).1);
        assert!(deliver(&mut alice, "mallory", attack, &mut events).is_some());
        let (events_a, _) = pair(&mut alice, CODE);
        assert_eq!(paired_with(&events_a), Some("bob"));
    }

    /// Any LAN peer can subscribe to a sync topic, so delivery is not
    /// gated on it: `to` merges `entry` only when it opens `from`'s seal.
    fn gossip(from: &SyncEngine, to: &mut SyncEngine, entry: CrdtEntry) -> bool {
        let wire = from.seal_for_sync(&entry).unwrap();
        to.accept_sync_msg(&wire, &mut Vec::new());
        to.store.get(&entry.id).is_some()
    }

    // REGRESSION: each node's sync topic came from its own pairing code,
    // so two peers that had just paired never heard each other's entries.
    #[test]
    fn paired_peers_share_a_sync_topic_and_entries() {
        let (mut alice, mut bob) = (showing(CODE), engine("bob", None));
        let alice_secret = alice.config.group_secret;
        let entry = alice.apply_local_change(DataType::Request, "{}".into());
        assert!(
            !gossip(&alice, &mut bob, entry.clone()),
            "unpaired peers share"
        );

        let (events_a, _, _) = pair_with(&mut alice, &mut bob, CODE);
        assert_eq!(paired_with(&events_a), Some("bob"));
        assert_eq!(bob.config.group_secret, alice_secret);
        assert_eq!(bob.sync_topic(), alice.sync_topic());
        assert!(gossip(&alice, &mut bob, entry));
    }

    #[test]
    fn the_group_secret_never_travels_in_the_clear() {
        let (mut alice, mut bob) = (showing(CODE), engine("bob", None));
        let secret = alice.config.group_secret.unwrap().0;
        let (_, _, wire) = pair_with(&mut alice, &mut bob, CODE);
        let msgs: Vec<p2p::PakeMsgPayload> = wire
            .iter()
            .map(|d| serde_json::from_slice(d).unwrap())
            .collect();
        let kinds: Vec<&str> = msgs.iter().map(|m| m.kind.as_str()).collect();
        assert_eq!(kinds, ["init", "resp", "confirm", "group"]);
        // Only the last message, sent after Bob's confirm verified, carries
        // the group, and only sealed.
        assert!(msgs[..3].iter().all(|m| m.group.is_none()));
        assert!(msgs[3].group.is_some());
        for msg in msgs {
            let fields = [Some(msg.pake_bytes), msg.confirm, msg.group];
            for bytes in fields.iter().flatten() {
                assert!(!bytes.windows(32).any(|w| w == secret));
            }
        }
    }

    /// Run a valid handshake up to Alice's "group" message, undelivered.
    fn group_for(alice: &mut SyncEngine, bob: &mut SyncEngine) -> (String, Vec<u8>) {
        let mut events = Vec::new();
        let init = (
            alice.pake_topic.clone().unwrap(),
            bob.start_handshake(CODE).unwrap(),
        );
        let resp = deliver(alice, "bob", init, &mut events).unwrap();
        let confirm = deliver(bob, "alice", resp, &mut events).unwrap();
        deliver(alice, "bob", confirm, &mut events).unwrap()
    }

    // REGRESSION: Bob consumed his pending state on the first "resp" from
    // anyone, before verifying it, so one forged resp on any PAKE topic he
    // listens on spoiled the real one.
    #[test]
    fn a_forged_resp_does_not_spoil_the_real_one() {
        let (mut alice, mut bob) = (showing(CODE), engine("bob", None));
        let mut events = Vec::new();
        let init = (
            alice.pake_topic.clone().unwrap(),
            bob.start_handshake(CODE).unwrap(),
        );
        let (topic, resp) = deliver(&mut alice, "bob", init, &mut events).unwrap();
        let mut forged: p2p::PakeMsgPayload = serde_json::from_slice(&resp).unwrap();
        forged.pake_bytes = pake::pake_initiate(OTHER).0;
        let forged = (topic.clone(), serde_json::to_vec(&forged).unwrap());
        let mut events_b = Vec::new();
        assert!(deliver(&mut bob, "mallory", forged, &mut events_b).is_none());

        let confirm = deliver(&mut bob, "alice", (topic, resp), &mut events_b).unwrap();
        let group = deliver(&mut alice, "bob", confirm, &mut events).unwrap();
        deliver(&mut bob, "alice", group, &mut events_b);
        assert_eq!(paired_with(&events_b), Some("alice"));
        assert!(!failed(&events_b), "a forged resp reported a failure");
    }

    /// A resp that fails to verify is only reported once the init it
    /// answered expires with no valid resp, so a wrong code still shows.
    #[test]
    fn a_wrong_code_reports_a_mismatch_when_the_init_expires() {
        let (mut alice, mut bob) = (showing(CODE), engine("bob", None));
        let (_, events_b, _) = pair_with(&mut alice, &mut bob, OTHER);
        assert!(!failed(&events_b));
        if let Some(pending) = bob.pake_pending.as_mut() {
            pending.since -= PENDING_PAIRING_TIMEOUT;
        }
        let mut events = Vec::new();
        bob.expire_pending_init(&mut events);
        assert!(failed(&events));
        assert!(bob.pake_pending.is_none());
    }

    // REGRESSION: a malformed init reported a failure on the showing side,
    // so any LAN peer could flash a pairing error there.
    #[test]
    fn a_malformed_init_is_ignored_quietly() {
        let mut alice = showing(CODE);
        let (_, init) = init_for(CODE);
        let mut msg: p2p::PakeMsgPayload = serde_json::from_slice(&init).unwrap();
        msg.pake_bytes = vec![1, 2, 3];
        let topic = alice.pake_topic.clone().unwrap();
        let init = (topic, serde_json::to_vec(&msg).unwrap());
        assert!(ignores(&mut alice, init, "mallory"));
    }

    fn failed(events: &[SyncEvent]) -> bool {
        events
            .iter()
            .any(|e| matches!(e, SyncEvent::HandshakeFailed { .. }))
    }

    /// `msg` with its sealed group replaced by `group`.
    fn with_group((topic, data): &(String, Vec<u8>), group: Option<Vec<u8>>) -> (String, Vec<u8>) {
        let mut msg: p2p::PakeMsgPayload = serde_json::from_slice(data).unwrap();
        msg.group = group;
        (topic.clone(), serde_json::to_vec(&msg).unwrap())
    }

    #[test]
    fn a_group_from_another_peer_is_ignored() {
        let (mut alice, mut bob) = (showing(CODE), engine("bob", None));
        let group = group_for(&mut alice, &mut bob);
        assert!(ignores(&mut bob, group.clone(), "mallory"));
        let mut events = Vec::new();
        deliver(&mut bob, "alice", group, &mut events);
        assert_eq!(paired_with(&events), Some("alice"));
        assert_eq!(bob.sync_topic(), alice.sync_topic());
    }

    // REGRESSION: a "group" without a sealed secret still completed the
    // handshake, so it was not authenticated by the session at all.
    #[test]
    fn a_group_without_a_valid_seal_completes_nothing() {
        let (mut alice, mut bob) = (showing(CODE), engine("bob", None));
        let group = group_for(&mut alice, &mut bob);
        assert!(ignores(&mut bob, with_group(&group, None), "alice"));
        assert!(ignores(
            &mut bob,
            with_group(&group, Some(vec![7; 60])),
            "alice"
        ));
        let mut events = Vec::new();
        deliver(&mut bob, "alice", group, &mut events);
        assert_eq!(
            paired_with(&events),
            Some("alice"),
            "the real group still completes"
        );
    }

    #[test]
    fn an_expired_initiator_session_ignores_group() {
        let (mut alice, mut bob) = (showing(CODE), engine("bob", None));
        let group = group_for(&mut alice, &mut bob);
        if let Some((_, pending)) = bob.pending_initiator.as_mut() {
            pending.since -= PENDING_PAIRING_TIMEOUT;
        }
        assert!(ignores(&mut bob, group, "alice"));
    }

    /// A responder that has no group yet starts one rather than sending
    /// an unsealed "group".
    #[test]
    fn a_responder_without_a_group_starts_one_to_share() {
        let (mut alice, mut bob) = (showing(CODE), engine("bob", None));
        alice.config.group_secret = None;
        let (events_a, events_b, _) = pair_with(&mut alice, &mut bob, CODE);
        assert_eq!(paired_with(&events_a), Some("bob"));
        assert_eq!(paired_with(&events_b), Some("alice"));
        assert!(alice.config.group_secret.is_some());
        assert_eq!(bob.config.group_secret, alice.config.group_secret);
    }

    #[test]
    fn a_wrong_code_shares_no_group() {
        let (mut alice, mut bob) = (showing(CODE), engine("bob", None));
        let bob_secret = bob.config.group_secret;
        pair_with(&mut alice, &mut bob, OTHER);
        assert_eq!(bob.config.group_secret, bob_secret);
        assert_ne!(bob.sync_topic(), alice.sync_topic());
    }

    /// Send `count` wrong code inits to Alice's current topic from `peer`
    /// and return how many she answered.
    fn guesses(alice: &mut SyncEngine, peer: &str, count: usize) -> usize {
        let mut events = Vec::new();
        (0..count)
            .filter(|_| {
                let topic = alice.pake_topic.clone().unwrap_or_default();
                let init = (topic, engine(peer, None).start_handshake(OTHER).unwrap());
                deliver(alice, peer, init, &mut events).is_some()
            })
            .count()
    }

    // REGRESSION: every answered init counted toward one shared limit that
    // rotated the code, so one peer spamming inits kept replacing the code
    // under an honest user.
    #[test]
    fn one_spamming_peer_cannot_block_an_honest_peer() {
        let mut alice = showing(CODE);
        let answered = guesses(&mut alice, "mallory", 20);
        assert_eq!(answered, MAX_GUESSES_PER_PEER as usize);
        assert_eq!(alice.config.pairing_code.as_deref(), Some(CODE));
        let (events_a, _) = pair(&mut alice, CODE);
        assert_eq!(paired_with(&events_a), Some("bob"));
    }

    // REGRESSION: the guess budget reset with every window, so a code that
    // was never rotated took unbounded guesses over time.
    #[test]
    fn a_code_answers_at_most_its_guess_budget_whatever_the_timing() {
        let mut alice = showing(CODE);
        let mut answered = 0;
        for _ in 0..2 * MAX_GUESSES_PER_CODE {
            answered += guesses(&mut alice, "mallory", MAX_GUESSES_PER_PEER as usize);
            alice.guesses.start -= GUESS_WINDOW;
        }
        assert_eq!(answered, MAX_GUESSES_PER_CODE as usize);
        assert_ne!(alice.config.pairing_code.as_deref(), Some(CODE), "rotated");
    }

    // REGRESSION: once a window's shared budget was spent every init was
    // refused until the window ended, locking out the honest user too.
    #[test]
    fn after_a_rotation_the_new_code_pairs_at_once() {
        let mut alice = showing(CODE);
        let peers = MAX_GUESSES_PER_CODE as usize;
        let answered: usize = (0..peers)
            .map(|i| guesses(&mut alice, &format!("p{i}"), 1))
            .sum();
        assert_eq!(answered, peers);
        let new_code = alice.config.pairing_code.clone().unwrap();
        assert_ne!(new_code, CODE);
        alice.pake_topic = Some(pake_topic(&new_code));
        assert!(ignores(&mut alice, init_for(CODE), "bob"));
        let (events_a, _) = pair(&mut alice, &new_code);
        assert_eq!(paired_with(&events_a), Some("bob"));
    }

    #[test]
    fn an_honest_pending_session_survives_a_rotation() {
        let mut alice = showing(CODE);
        let confirm = bob_confirm(&mut alice);
        let others = (MAX_GUESSES_PER_CODE - 1) as usize;
        let answered: usize = (0..others)
            .map(|i| guesses(&mut alice, &format!("p{i}"), 1))
            .sum();
        assert_eq!(answered, others);
        assert_ne!(alice.config.pairing_code.as_deref(), Some(CODE), "rotated");
        let mut events = Vec::new();
        deliver(&mut alice, "bob", confirm, &mut events);
        assert_eq!(paired_with(&events), Some("bob"));
    }

    /// Resetting the group revokes earlier pairings: the node moves to a
    /// new key and topic, and a peer still holding the old secret can
    /// neither read its new entries nor get its own accepted.
    #[test]
    fn resetting_the_group_drops_previously_paired_peers() {
        let (mut alice, mut bob) = (showing(CODE), engine("bob", None));
        pair_with(&mut alice, &mut bob, CODE);
        assert_eq!(bob.sync_topic(), alice.sync_topic());
        let old_topic = alice.sync_topic();

        let secret = alice.reset_group();
        assert_eq!(secret, alice.config.group_secret);
        assert_ne!(alice.sync_topic(), old_topic);
        let entry = alice.apply_local_change(DataType::Request, "{}".into());
        assert!(
            !gossip(&alice, &mut bob, entry),
            "a dropped peer still reads"
        );
        let theirs = bob.apply_local_change(DataType::Request, "{}".into());
        assert!(
            !gossip(&bob, &mut alice, theirs),
            "a dropped peer still injects"
        );
    }

    /// No handshake begun before a reset may finish and receive the new
    /// secret, on either side, and the shown code is replaced.
    #[test]
    fn a_handshake_begun_before_a_reset_does_not_complete() {
        let (mut alice, mut bob) = (showing(CODE), engine("bob", None));
        let mut events = Vec::new();
        let init = (
            alice.pake_topic.clone().unwrap(),
            bob.start_handshake(CODE).unwrap(),
        );
        let resp = deliver(&mut alice, "bob", init, &mut events).unwrap();
        let confirm = deliver(&mut bob, "alice", resp, &mut events).unwrap();
        alice.reset_group();
        assert_ne!(alice.config.pairing_code.as_deref(), Some(CODE));
        assert!(
            ignores(&mut alice, confirm, "bob"),
            "responder side finished"
        );

        let (mut alice, mut bob) = (showing(CODE), engine("bob", None));
        let group = group_for(&mut alice, &mut bob);
        bob.reset_group();
        assert!(ignores(&mut bob, group, "alice"), "initiator side finished");
    }

    /// Spend the shown code's whole guess budget from distinct peers, then
    /// cache the new code's topic as the swarm would. Returns the events.
    fn exhaust_code(alice: &mut SyncEngine) -> Vec<SyncEvent> {
        let mut events = Vec::new();
        for i in 0..MAX_GUESSES_PER_CODE {
            let topic = alice.pake_topic.clone().unwrap_or_default();
            let init = (topic, engine("x", None).start_handshake(OTHER).unwrap());
            deliver(alice, &format!("p{i}"), init, &mut events);
        }
        let code = alice.config.pairing_code.clone().unwrap();
        alice.pake_topic = Some(pake_topic(&code));
        events
    }

    #[test]
    fn pairing_pauses_after_repeated_forced_rotations_until_reopened() {
        let paused =
            |events: &[SyncEvent]| events.iter().any(|e| matches!(e, SyncEvent::PairingPaused));
        let mut alice = showing(CODE);
        for round in 1..MAX_FORCED_ROTATIONS {
            assert!(!paused(&exhaust_code(&mut alice)));
            if round == 1 {
                // The rotation after a successful pairing is not forced and
                // must not count toward the pause.
                let code = alice.config.pairing_code.clone().unwrap();
                let (events_a, _) = pair(&mut alice, &code);
                assert!(!paused(&events_a));
                alice.pake_topic = Some(pake_topic(alice.config.pairing_code.as_deref().unwrap()));
            }
        }
        assert!(alice.accepting_pairing);

        assert!(paused(&exhaust_code(&mut alice)));
        assert!(!alice.accepting_pairing);
        let code = alice.config.pairing_code.clone().unwrap();
        assert!(ignores(&mut alice, init_for(&code), "bob"));

        alice.set_accepting_pairing(true);
        let (events_a, _) = pair(&mut alice, &code);
        assert_eq!(
            paired_with(&events_a),
            Some("bob"),
            "reopening resumes pairing"
        );
    }
}
