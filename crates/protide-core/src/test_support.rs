//! Helpers shared by the tests of `protide-core` modules; never built
//! outside tests.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

/// A scratch directory with a unique name under the system temp dir,
/// removed when the guard drops.
///
/// Fixed temp paths are a real hazard here: several tests `remove_dir_all`
/// their scratch directory, so two tests (or two concurrent `cargo test`
/// processes, or a `cargo test` running while the app's own suite runs) that
/// share a name will delete each other's fixtures mid run. The name mixes the
/// process id, a nanosecond timestamp and a counter local to the process, so
/// it is unique both across processes and across threads within one process.
/// Cleanup happens in `Drop`, so a panicking assertion still leaves no litter.
pub struct TempDir(PathBuf);

impl TempDir {
    /// Create the directory; `prefix` names the test that owns it.
    pub fn new(prefix: &str) -> Self {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "{}_{}_{}_{}",
            prefix,
            std::process::id(),
            nanos,
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&path).expect("failed to create test temp dir");
        Self(path)
    }

    /// The directory, which exists until the guard drops.
    pub fn path(&self) -> &Path {
        &self.0
    }

    /// Write `contents` to `name` inside this directory and return the path.
    pub fn write(&self, name: &str, contents: &[u8]) -> PathBuf {
        let path = self.0.join(name);
        std::fs::write(&path, contents).expect("failed to write test fixture");
        path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        // Panicking in drop would abort a test that is already unwinding.
        if let Err(e) = std::fs::remove_dir_all(&self.0)
            && e.kind() != std::io::ErrorKind::NotFound
        {
            eprintln!("could not remove {}: {e}", self.0.display());
        }
    }
}
