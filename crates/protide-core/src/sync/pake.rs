//! SPAKE2 pairing: two peers derive one key from a short pairing code,
//! confirm it, and seal the group secret under it.
#![cfg(all(feature = "p2p-sync", feature = "pake-auth"))]

use chacha20poly1305::aead::{KeyInit, OsRng};
use chacha20poly1305::{ChaCha20Poly1305, Key};
use rand::rngs::StdRng;
use rand::{RngCore, SeedableRng};
use spake2::{Ed25519Group, Identity, Password, Spake2};
use zeroize::{Zeroize, ZeroizeOnDrop, Zeroizing};

use super::error::SyncError;
use super::pairing_code::CODE_SEPARATOR;
use super::seal::{open_bytes, seal_bytes};
use super::types::GroupSecret;

/// SPAKE2 identity of both sides. It binds the derived key to Protide
/// pairing, so it is wire format and never changes.
const PAKE_IDENTITY: &[u8] = b"protide-p2p-pairing";

/// Length of the SPAKE2 session key and of every key derived from it.
const KEY_LEN: usize = 32;

/// Associated data of a sealed group secret. Empty, as every version so
/// far has sealed it: the key is already bound to this use by its context.
const GROUP_SECRET_AAD: &[u8] = b"";

/// Key derivation context of the key that seals the group secret.
const GROUP_KEY_CONTEXT: &str = "protide pairing group secret v1";

/// Length of the seed a responder's SPAKE2 state is drawn from.
const PAKE_SEED_LEN: usize = 32;

/// Seed of a responder's SPAKE2 state, wiped when dropped.
pub type PakeSeed = Zeroizing<[u8; PAKE_SEED_LEN]>;

/// The result of a SPAKE2 handshake: a key two peers derived from a short
/// pairing code without sending the code over the wire. The key is wiped
/// on drop and Debug never prints it.
#[derive(Clone, Zeroize, ZeroizeOnDrop)]
pub struct PakeSession {
    /// Shared symmetric key derived from SPAKE2
    pub shared_key: [u8; KEY_LEN],
}

impl std::fmt::Debug for PakeSession {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("PakeSession(..)")
    }
}

/// Initiate a SPAKE2 handshake (side A).
/// Returns the outbound message to send to the peer.
pub fn pake_initiate(password: &str) -> (Vec<u8>, Spake2<Ed25519Group>) {
    let (state, msg) = Spake2::<Ed25519Group>::start_a(
        &Password::new(password.as_bytes()),
        &Identity::new(PAKE_IDENTITY),
        &Identity::new(PAKE_IDENTITY),
    );
    (msg, state)
}

/// A fresh random seed for `pake_respond`.
pub fn pake_seed() -> PakeSeed {
    let mut seed = Zeroizing::new([0u8; PAKE_SEED_LEN]);
    OsRng.fill_bytes(seed.as_mut());
    seed
}

/// Respond to a SPAKE2 handshake (side B) with the state drawn from
/// `seed`. One seed always gives the same state and message, so the state
/// can be rebuilt for every reply instead of being spent on the first.
/// Returns the outbound message to send back to the initiator.
pub fn pake_respond(password: &str, seed: &PakeSeed) -> (Vec<u8>, Spake2<Ed25519Group>) {
    let (state, msg) = Spake2::<Ed25519Group>::start_b_with_rng(
        &Password::new(password.as_bytes()),
        &Identity::new(PAKE_IDENTITY),
        &Identity::new(PAKE_IDENTITY),
        StdRng::from_seed(**seed),
    );
    (msg, state)
}

/// Finish the SPAKE2 handshake by processing the peer's message.
/// Returns the shared session key, which is the same on both sides only
/// when both used the same code: see `verify_confirm`.
pub fn pake_finish(state: Spake2<Ed25519Group>, peer_msg: &[u8]) -> Result<PakeSession, SyncError> {
    let key_bytes = Zeroizing::new(state.finish(peer_msg).map_err(SyncError::PakeMessage)?);
    let shared_key = <[u8; KEY_LEN]>::try_from(key_bytes.as_slice())
        .map_err(|_| SyncError::PakeKeyLength(key_bytes.len()))?;
    Ok(PakeSession { shared_key })
}

/// Which side of the handshake a key confirmation comes from.
///
/// SPAKE2's `finish()` only checks that the peer's message is a well formed
/// curve point; it never proves both sides derived the same key. Each side
/// therefore sends a value only the holder of that key can compute. The
/// value is bound to the sender's role, so a side never accepts its own
/// confirmation reflected back at it: the initiator (who typed the code)
/// sends the initiator value and the responder (who shows it) the
/// responder value, and each checks the other role's value.
#[derive(Debug, Clone, Copy)]
pub enum Role {
    /// The side that typed the code and sent "init"
    Initiator,
    /// The side that shows the code and answered with "resp"
    Responder,
}

impl Role {
    /// Key derivation context of this role's confirmation value.
    fn confirm_context(self) -> &'static str {
        match self {
            Role::Initiator => "protide pairing confirm initiator",
            Role::Responder => "protide pairing confirm responder",
        }
    }
}

/// Key confirmation value for `role`, derived from the shared key.
fn confirm_value(session: &PakeSession, role: Role) -> blake3::Hash {
    blake3::Hash::from(blake3::derive_key(
        role.confirm_context(),
        &session.shared_key,
    ))
}

/// This side's key confirmation blob, sent to the peer as `role`.
pub fn confirm_blob(session: &PakeSession, role: Role) -> Vec<u8> {
    confirm_value(session, role).as_bytes().to_vec()
}

/// Whether `blob` is the peer's confirmation for `role` under our derived
/// key, i.e. the peer derived the same key and sent it as that role.
/// `blake3::Hash` compares in constant time.
pub fn verify_confirm(session: &PakeSession, role: Role, blob: &[u8]) -> bool {
    <[u8; KEY_LEN]>::try_from(blob)
        .is_ok_and(|bytes| blake3::Hash::from(bytes) == confirm_value(session, role))
}

/// Cipher that seals the group secret, keyed from the shared key under its
/// own context so it is independent of the confirmation values.
fn group_cipher(session: &PakeSession) -> ChaCha20Poly1305 {
    let key = Zeroizing::new(blake3::derive_key(GROUP_KEY_CONTEXT, &session.shared_key));
    ChaCha20Poly1305::new(Key::from_slice(key.as_ref()))
}

/// Seal `secret` for the peer of `session` (ChaCha20Poly1305, random nonce).
pub fn seal_group_secret(session: &PakeSession, secret: &GroupSecret) -> Option<Vec<u8>> {
    seal_bytes(&group_cipher(session), GROUP_SECRET_AAD, &secret.0)
}

/// Open a group secret sealed by the peer, or `None` when the peer derived
/// a different key or the blob was altered.
pub fn open_group_secret(session: &PakeSession, blob: &[u8]) -> Option<GroupSecret> {
    let bytes = open_bytes(&group_cipher(session), GROUP_SECRET_AAD, blob)?;
    <[u8; KEY_LEN]>::try_from(bytes).ok().map(GroupSecret)
}

/// Canonical form of a typed pairing code: lowercase words joined by single
/// separators, so "Amber Otter  river TIGER 482" pairs with the generated
/// code.
pub fn normalize_pairing_code(input: &str) -> String {
    input
        .split(|c: char| c.is_whitespace() || CODE_SEPARATOR.contains(c))
        .filter(|word| !word.is_empty())
        .map(str::to_ascii_lowercase)
        .collect::<Vec<_>>()
        .join(CODE_SEPARATOR)
}

#[cfg(test)]
mod tests {
    use super::super::pairing_code::generate_pairing_code;
    use super::*;

    #[test]
    fn typed_codes_ignore_case_and_spaces_versus_hyphens() {
        let canonical = "amber-otter-river-tiger-482";
        for typed in [
            canonical,
            "Amber Otter River Tiger 482",
            "  AMBER-otter  river - tiger 482\n",
        ] {
            assert_eq!(normalize_pairing_code(typed), canonical, "{typed:?}");
        }
        let code = generate_pairing_code();
        assert_eq!(normalize_pairing_code(&code), code, "already canonical");
    }

    /// REGRESSION: the derived Debug printed the session key.
    #[test]
    fn a_session_never_prints_its_key() {
        let session = PakeSession {
            shared_key: [7; KEY_LEN],
        };
        assert!(!format!("{session:?}").contains("7, 7"));
    }

    /// SPAKE2's `finish()` only checks that the peer's message is a well
    /// formed curve point (spake2 0.4.0), so it reports `Ok` with different
    /// keys when the two codes differ. The engine once took that `Ok` as a
    /// completed pairing; it now requires the `confirm_blob` and
    /// `verify_confirm` round trip, which rejects mismatched codes.
    #[test]
    fn test_key_confirmation_rejects_mismatched_codes() {
        let (msg_a, state_a) = pake_initiate("correct-horse-battery");
        // The peer uses a code unrelated to the real pairing code.
        let (msg_b, state_b) = pake_respond("totally-different-code", &pake_seed());

        let session_a = pake_finish(state_a, &msg_b).unwrap();
        let session_b = pake_finish(state_b, &msg_a).unwrap();

        // Raw SPAKE2 finish() succeeds even though the codes differ, and the
        // resulting keys differ: `.is_ok()` is no proof of a shared secret.
        assert_ne!(session_a.shared_key, session_b.shared_key);

        // Explicit key confirmation must catch the mismatch: each side's
        // confirm blob only verifies under the SAME derived key.
        let confirm_a = confirm_blob(&session_a, Role::Responder);
        let confirm_b = confirm_blob(&session_b, Role::Initiator);

        assert!(
            !verify_confirm(&session_b, Role::Responder, &confirm_a),
            "B must reject A's confirmation blob: different codes were used"
        );
        assert!(
            !verify_confirm(&session_a, Role::Initiator, &confirm_b),
            "A must reject B's confirmation blob: different codes were used"
        );
    }

    /// The happy path: two sides that used the SAME pairing code produce
    /// confirm blobs that verify against each other's session.
    #[test]
    fn test_key_confirmation_accepts_matching_codes() {
        let password = "apple-banana-123";
        let (msg_a, state_a) = pake_initiate(password);
        let (msg_b, state_b) = pake_respond(password, &pake_seed());

        let session_a = pake_finish(state_a, &msg_b).unwrap();
        let session_b = pake_finish(state_b, &msg_a).unwrap();
        assert_eq!(session_a.shared_key, session_b.shared_key);

        let confirm_a = confirm_blob(&session_a, Role::Responder);
        let confirm_b = confirm_blob(&session_b, Role::Initiator);

        assert!(verify_confirm(&session_b, Role::Responder, &confirm_a));
        assert!(verify_confirm(&session_a, Role::Initiator, &confirm_b));

        // A side's own confirmation never passes as the peer's role.
        assert_ne!(confirm_a, confirm_b);
        assert!(!verify_confirm(&session_a, Role::Initiator, &confirm_a));
        assert!(!verify_confirm(&session_b, Role::Responder, &confirm_b));
    }
}
