//! Reads and writes in a shared sync folder, whose contents are not
//! trusted: nothing planted there may redirect a write, block a read or
//! make this node load without bound.

use std::fs;
#[cfg(not(unix))]
use std::io::ErrorKind;
use std::io::{Read, Write};
use std::path::Path;

use tracing::debug;

use super::seal::MAX_SEALED_LEN;

/// Write `data` to a file that must not exist yet. Creating it exclusively
/// never follows a link someone planted at `path`.
pub(super) fn write_new(path: &Path, data: &[u8]) -> std::io::Result<()> {
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)?;
    file.write_all(data)
}

/// Open `path` for reading without following a link at it and, on unix,
/// without waiting: a FIFO opens at once instead of blocking for a writer.
/// Checking the path first and opening after would leave a window to swap
/// the file, so callers check the opened handle instead.
fn open_untrusted(path: &Path) -> std::io::Result<fs::File> {
    let mut options = fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    #[cfg(not(unix))]
    if fs::symlink_metadata(path)?.file_type().is_symlink() {
        return Err(ErrorKind::InvalidInput.into());
    }
    options.open(path)
}

/// The bytes of the regular file at `path`, read at most one byte past
/// `MAX_SEALED_LEN` so an oversized file is caught without loading it.
fn read_capped(path: &Path) -> std::io::Result<Option<Vec<u8>>> {
    let file = open_untrusted(path)?;
    let meta = file.metadata()?;
    if !meta.is_file() || meta.len() > MAX_SEALED_LEN as u64 {
        return Ok(None);
    }
    let mut data = Vec::new();
    let cap = MAX_SEALED_LEN as u64 + 1;
    file.take(cap).read_to_end(&mut data)?;
    Ok((data.len() <= MAX_SEALED_LEN).then_some(data))
}

/// The bytes of the regular file at `path`, or `None` for a link, device,
/// FIFO, anything over `MAX_SEALED_LEN`, or a file that cannot be read,
/// which is logged: sync skips it and carries on with the rest.
pub(super) fn read_regular(path: &Path) -> Option<Vec<u8>> {
    match read_capped(path) {
        Ok(data) => data,
        Err(e) => {
            debug!("[FileSync] Cannot read {}: {}", path.display(), e);
            None
        }
    }
}
