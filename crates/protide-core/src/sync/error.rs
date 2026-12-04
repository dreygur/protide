//! Errors of the sync engine and its backends.

use std::io;
use std::path::PathBuf;

use thiserror::Error;
use uuid::Uuid;

use super::seal::MAX_SEALED_LEN;

/// Why a sync operation failed. Each variant carries what was being done
/// and on what, so the message the UI shows needs no further context.
#[derive(Debug, Error)]
pub enum SyncError {
    /// The shared sync folder, or its entries directory, could not be made.
    #[error("cannot create the sync folder {path}: {source}")]
    CreateFolder { path: PathBuf, source: io::Error },
    /// The file watcher on the sync folder could not start.
    #[error("cannot watch the sync folder {path}: {source}")]
    WatchFolder {
        path: PathBuf,
        source: notify::Error,
    },
    /// An entry could not be encrypted for the sync folder.
    #[error("cannot seal entry {id} for the sync folder")]
    SealEntry { id: Uuid },
    /// A sealed entry is larger than any peer would read.
    #[error("entry {id} seals to {len} bytes, over the {MAX_SEALED_LEN} byte sync limit")]
    EntryTooLarge { id: Uuid, len: usize },
    /// An entry file could not be written into the sync folder.
    #[error("cannot write the entry file {path}: {source}")]
    WriteEntry { path: PathBuf, source: io::Error },
    /// An entry file could not be removed from the sync folder.
    #[error("cannot delete the entry file {path}: {source}")]
    DeleteEntry { path: PathBuf, source: io::Error },
    /// The live probe socket could not be opened or configured.
    #[error("cannot open the live probe on UDP port {port}: {source}")]
    ProbeSocket { port: u16, source: io::Error },
    /// A live activity broadcast could not be sent.
    #[error("cannot broadcast live activity on UDP port {port}: {source}")]
    Broadcast { port: u16, source: io::Error },
    /// A message could not be serialized before sending.
    #[error("cannot encode the {what}: {source}")]
    Encode {
        what: &'static str,
        source: serde_json::Error,
    },
    /// A background thread of a backend could not be started.
    #[error("cannot start the {thread} thread: {source}")]
    SpawnThread {
        thread: &'static str,
        source: io::Error,
    },
    /// A step of the libp2p node failed. libp2p reports each step with its
    /// own error type, so the detail is kept as its message.
    #[error("P2P {stage} failed: {detail}")]
    Swarm { stage: &'static str, detail: String },
    /// SPAKE2 rejected the peer's handshake message as malformed.
    #[cfg(all(feature = "p2p-sync", feature = "pake-auth"))]
    #[error("the peer's pairing message is malformed: {0:?}")]
    PakeMessage(spake2::Error),
    /// SPAKE2 derived a key of an unexpected length.
    #[cfg(all(feature = "p2p-sync", feature = "pake-auth"))]
    #[error("pairing derived a {0} byte key instead of 32")]
    PakeKeyLength(usize),
    /// The peer proved a different key: it used another pairing code.
    #[error("the peer used a different pairing code")]
    PairingMismatch,
    /// No peer with the same code completed the handshake in time.
    #[error("no peer with this pairing code answered in time")]
    PairingTimedOut,
}
