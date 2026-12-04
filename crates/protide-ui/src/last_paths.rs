//! Persists the last-used directory for each file dialog across sessions.
//! Stored as a JSON map in ~/.config/protide/last_paths.json.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::json_store;

/// File name in the config folder.
const FILE: &str = "last_paths.json";

fn load() -> HashMap<String, PathBuf> {
    json_store::config_file(FILE)
        .map(|p| json_store::load(&p))
        .unwrap_or_default()
}

fn save(map: &HashMap<String, PathBuf>) {
    let Some(path) = json_store::config_file(FILE) else {
        return;
    };
    json_store::save(&path, map);
}

/// The directory to remember for `path`: itself when it is a directory,
/// otherwise its parent. `None` when neither yields a usable directory.
fn dir_of(path: &Path) -> Option<PathBuf> {
    if path.is_dir() {
        return Some(path.to_path_buf());
    }
    path.parent()
        .filter(|p| !p.as_os_str().is_empty())
        .map(Path::to_path_buf)
}

/// Returns the last directory used for `key`, or `None` if never set.
pub fn last_dir(key: &str) -> Option<PathBuf> {
    load().remove(key)
}

/// Records the directory of `path` as the last used for `key`.
pub fn save_last_dir(key: &str, path: &Path) {
    let Some(dir) = dir_of(path) else { return };
    let mut map = load();
    map.insert(key.to_string(), dir);
    save(&map);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TempDir;

    #[test]
    fn round_trips_through_disk() {
        let tmp = TempDir::new("last-paths");
        let file = tmp.join("last_paths.json");
        let mut map = HashMap::new();
        map.insert("open_folder".to_string(), PathBuf::from("/a/b"));
        json_store::save(&file, &map);
        assert_eq!(json_store::load::<HashMap<String, PathBuf>>(&file), map);
    }

    #[test]
    fn creates_missing_parent_directories() {
        let tmp = TempDir::new("last-paths-mkdir");
        let file = tmp.join("nested").join("deep").join("last_paths.json");
        json_store::save(&file, &HashMap::<String, PathBuf>::new());
        assert!(file.exists(), "a save must create intermediate dirs");
    }

    #[test]
    fn missing_file_loads_empty() {
        let tmp = TempDir::new("last-paths-missing");
        assert!(json_store::load::<HashMap<String, PathBuf>>(&tmp.join("nope.json")).is_empty());
    }

    #[test]
    fn corrupt_file_loads_empty_without_panicking() {
        let tmp = TempDir::new("last-paths-corrupt");
        for (name, body) in [
            ("garbage.json", "not json at all"),
            ("truncated.json", "{\"open_folder\": \"/a/b"),
            ("empty.json", ""),
            ("wrong-schema.json", "[1, 2, 3]"),
            ("wrong-value.json", "{\"open_folder\": 42}"),
            ("nul.json", "\0\0\0"),
        ] {
            let file = tmp.write(name, body);
            assert!(
                json_store::load::<HashMap<String, PathBuf>>(&file).is_empty(),
                "{name} should load as empty"
            );
        }
    }

    #[test]
    fn a_directory_is_remembered_as_itself() {
        let tmp = TempDir::new("last-paths-dir");
        assert_eq!(dir_of(tmp.path()), Some(tmp.path().to_path_buf()));
    }

    #[test]
    fn a_file_is_remembered_as_its_parent() {
        let tmp = TempDir::new("last-paths-file");
        let file = tmp.write("req.http", "GET /");
        assert_eq!(dir_of(&file), Some(tmp.path().to_path_buf()));
    }

    #[test]
    fn a_nonexistent_path_falls_back_to_its_parent() {
        let tmp = TempDir::new("last-paths-new");
        // A "Save as" target that has not been written yet still has a usable dir.
        assert_eq!(
            dir_of(&tmp.join("new.http")),
            Some(tmp.path().to_path_buf())
        );
    }

    // FIXED: `dir_of` used to hand back the *empty* path for a bare relative
    // filename, because `Path::new("x.http").parent()` is `Some("")`. That empty
    // path was then persisted and later fed to `AsyncFileDialog::set_directory`,
    // pointing the next dialog at nothing instead of falling back to $HOME.
    #[test]
    fn a_bare_filename_has_no_usable_directory() {
        assert_eq!(dir_of(Path::new("request.http")), None);
    }

    #[test]
    fn the_filesystem_root_has_no_parent() {
        assert_eq!(dir_of(Path::new("/")), Some(PathBuf::from("/")));
    }
}
