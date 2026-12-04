//! The JSON files Protide keeps in its config folder (session, prefs, last
//! paths). A save writes a temp file and renames it over the old one, so a
//! crash or a full disk never leaves a half written file behind.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use serde::Serialize;
use serde::de::DeserializeOwned;
use tracing::warn;

/// Folder inside the OS config folder that holds every file.
const APP_DIR: &str = "protide";

/// The OS config folder.
#[cfg(not(test))]
fn config_root() -> Option<PathBuf> {
    dirs::config_dir()
}

#[cfg(test)]
thread_local! {
    /// Each test thread's own config folder, so no test reads or writes the
    /// user's real files and no two tests share one.
    static TEST_CONFIG: crate::test_support::TempDir = crate::test_support::TempDir::new("config");
}

/// The test thread's config folder.
#[cfg(test)]
fn config_root() -> Option<PathBuf> {
    Some(TEST_CONFIG.with(|dir| dir.path().to_path_buf()))
}

/// `name` inside Protide's config folder, `None` when the OS has none.
pub(crate) fn config_file(name: &str) -> Option<PathBuf> {
    config_root().map(|dir| dir.join(APP_DIR).join(name))
}

/// The value at `file`. A missing, unreadable or malformed file yields the
/// default, never an error and never a panic. Only a missing file goes
/// unlogged: it is the normal first run.
pub(crate) fn load<T: DeserializeOwned + Default>(file: &Path) -> T {
    let text = match std::fs::read_to_string(file) {
        Ok(text) => text,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return T::default(),
        Err(e) => {
            warn!("could not read {}: {e}", file.display());
            return T::default();
        }
    };
    serde_json::from_str(&text).unwrap_or_else(|e| {
        warn!("ignoring malformed {}: {e}", file.display());
        T::default()
    })
}

/// A temp path beside `file`, unique per call, so two saves running at once
/// never write the same temp file.
fn temp_beside(file: &Path) -> PathBuf {
    static SEQ: AtomicU64 = AtomicU64::new(0);
    let seq = SEQ.fetch_add(1, Ordering::Relaxed);
    let mut name = file.file_name().unwrap_or_default().to_os_string();
    name.push(format!(".{}.{seq}.tmp", std::process::id()));
    file.with_file_name(name)
}

/// Writes `text` to `file` through a temp file and a rename. On failure the
/// old file is left as it was and the temp file is removed.
fn write_atomic(file: &Path, text: &str) -> io::Result<()> {
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let temp = temp_beside(file);
    let written = std::fs::write(&temp, text).and_then(|()| std::fs::rename(&temp, file));
    if written.is_err()
        && let Err(e) = std::fs::remove_file(&temp)
        && e.kind() != io::ErrorKind::NotFound
    {
        warn!("Could not remove {}: {e}", temp.display());
    }
    written
}

/// Saves `value` as JSON at `file`. A failure is logged; the old file stays.
pub(crate) fn save<T: Serialize>(file: &Path, value: &T) {
    let written = serde_json::to_string(value)
        .map_err(io::Error::other)
        .and_then(|text| write_atomic(file, &text));
    if let Err(e) = written {
        warn!("Could not save {}: {e}", file.display());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TempDir;

    type Map = std::collections::HashMap<String, String>;

    // FIXED: saves wrote the file in place and dropped every error, so a
    // failed write left a truncated file and nobody heard of it.
    #[test]
    fn a_failed_save_reports_it_and_leaves_no_temp_file() {
        let tmp = TempDir::new("json-store-fail");
        // A non empty folder where the file goes: the rename cannot replace it.
        let file = tmp.join("prefs.json");
        std::fs::create_dir_all(file.join("held")).unwrap();

        assert!(write_atomic(&file, "{}").is_err());
        let left: Vec<_> = std::fs::read_dir(tmp.path()).unwrap().collect();
        assert_eq!(left.len(), 1, "only the folder in the way remains");
    }

    /// Every way a file goes bad (missing, a folder in its place, cut short
    /// mid write, not JSON, the wrong shape, not UTF 8) loads the default.
    #[test]
    fn a_bad_file_loads_the_default() {
        let tmp = TempDir::new("json-store-bad");
        assert!(load::<Map>(&tmp.join("missing.json")).is_empty());
        assert!(load::<Map>(tmp.path()).is_empty(), "a folder in its place");
        for (name, body) in [
            ("garbage.json", "}{"),
            ("truncated.json", "{\"a\": \"b"),
            ("empty.json", ""),
            ("whitespace.json", "  \n\t "),
            ("string.json", "\"just a string\""),
            ("array.json", "[1,2,3]"),
            ("null.json", "null"),
            ("wrong-value.json", "{\"a\": 42}"),
            ("nul.json", "\0\0\0"),
        ] {
            let file = tmp.write(name, body);
            assert!(load::<Map>(&file).is_empty(), "{name}");
        }
        let binary = tmp.join("binary.json");
        std::fs::write(&binary, [0xffu8, 0xfe, 0x00, 0x80]).unwrap();
        assert!(load::<Map>(&binary).is_empty(), "not UTF 8");
    }

    /// A save makes the folders it needs, and a shorter save leaves nothing
    /// of the longer one before it.
    #[test]
    fn a_save_makes_its_folders_and_replaces_the_file() {
        let tmp = TempDir::new("json-store-save");
        let file = tmp.join("a").join("b").join("prefs.json");
        let long: Map = [("a", "1"), ("b", "2")]
            .map(|(k, v)| (k.into(), v.into()))
            .into();
        save(&file, &long);
        save(&file, &Map::from([("a".to_string(), "1".to_string())]));
        assert_eq!(load::<Map>(&file).len(), 1);
    }
}
