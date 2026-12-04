//! The initiator's side of the PAKE handshake (Bob, who typed the code):
//! send "init", verify Alice's "resp", open the group she releases.
#![cfg(all(feature = "p2p-sync", feature = "pake-auth"))]

use std::time::Instant;

use zeroize::Zeroizing;

use super::handshake::{KIND_CONFIRM, KIND_INIT, PendingInit, PendingSession};
use super::pake::Role;
use super::*;

impl SyncEngine {
    /// Begin a handshake as Bob for `code`: store the B side state and
    /// return the serialised "init" payload to publish on the code's topic.
    pub(crate) fn start_handshake(&mut self, code: &str) -> Result<Vec<u8>, SyncError> {
        let seed = pake::pake_seed();
        let (msg_b, _) = pake::pake_respond(code, &seed);
        self.pake_pending = Some(PendingInit {
            code: Zeroizing::new(code.to_string()),
            seed,
            since: Instant::now(),
        });
        let payload = p2p::PakeMsgPayload {
            kind: KIND_INIT.to_string(),
            node_name: self.config.node_name.clone(),
            pake_bytes: msg_b,
            confirm: None,
            group: None,
        };
        serde_json::to_vec(&payload).map_err(|source| SyncError::Encode {
            what: "pairing message",
            source,
        })
    }

    /// We are Bob: finish with Alice's message, then verify her
    /// confirmation blob before trusting the handshake. Only once that
    /// verifies do we send our own confirmation, and keep the session to
    /// open the group Alice releases once she verified it.
    pub(super) fn on_resp(
        &mut self,
        from: String,
        topic: String,
        pake_bytes: &[u8],
        confirm: Option<&[u8]>,
    ) -> Option<(String, Vec<u8>)> {
        let pending = self.pake_pending.as_ref()?;
        let (_, state_b) = pake::pake_respond(&pending.code, &pending.seed);
        let session_b = match pake::pake_finish(state_b, pake_bytes) {
            Ok(session) => session,
            Err(e) => {
                info!("[PAKE] Bad 'resp' from peer {}: {}", from, e);
                return None;
            }
        };
        if !confirm.is_some_and(|blob| pake::verify_confirm(&session_b, Role::Responder, blob)) {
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
        self.reply(topic, KIND_CONFIRM, Vec::new(), Some(confirm_b), None)
    }

    /// We are Bob: Alice verified our confirm and released her group
    /// secret, sealed. Only the peer whose "resp" we verified counts; a
    /// seal that fails to open under that key was tampered with.
    pub(super) fn on_group(
        &mut self,
        from: String,
        node_name: String,
        group: Option<&[u8]>,
        events: &mut Vec<SyncEvent>,
    ) -> Option<(String, Vec<u8>)> {
        let (peer, pending) = self.pending_initiator.as_ref()?;
        if *peer != from || !pending.is_live() {
            return None;
        }
        // The sealed secret is what authenticates this message: a
        // missing or unopenable one leaves the session for the real
        // "group" and reports nothing.
        let Some(secret) = group.and_then(|blob| pake::open_group_secret(&pending.session, blob))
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
}
