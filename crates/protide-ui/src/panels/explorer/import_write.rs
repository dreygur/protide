//! Writes an import result into a collection directory.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use protide_core::import::ImportResult;
use protide_core::models::{Environment, EnvironmentState};

use super::util::sanitize_filename;

const HTTP_EXT: &str = "http";

fn create_dir(dir: &Path) -> Result<(), String> {
    fs::create_dir_all(dir).map_err(|e| format!("Failed to create {}: {}", dir.display(), e))
}

/// `stem.http`, or `stem_2.http`, `stem_3.http` once that name is taken in
/// this import. Keys are lowercased because macOS and Windows file systems
/// ignore case.
fn unique_path(dir: &Path, stem: &str, taken: &mut HashSet<String>) -> PathBuf {
    let mut name = format!("{stem}.{HTTP_EXT}");
    let mut n = 2;
    while !taken.insert(dir.join(&name).to_string_lossy().to_lowercase()) {
        name = format!("{stem}_{n}.{HTTP_EXT}");
        n += 1;
    }
    dir.join(name)
}

/// Write every request as its own .http file, grouped into folder
/// subdirectories. Returns how many were written; the first failure stops
/// the import.
pub(super) fn write_requests(
    result: &ImportResult,
    collection_dir: &Path,
) -> Result<usize, String> {
    create_dir(collection_dir)?;
    let mut taken = HashSet::new();
    for (i, request) in result.requests.iter().enumerate() {
        let stem = request
            .meta
            .name
            .as_deref()
            .map(sanitize_filename)
            .unwrap_or_else(|| format!("request-{}", i + 1));
        let parent = match result.request_folders.get(i) {
            Some(Some(folder)) => collection_dir.join(sanitize_filename(folder)),
            _ => collection_dir.to_path_buf(),
        };
        create_dir(&parent)?;
        let path = unique_path(&parent, &stem, &mut taken);
        fs::write(&path, request.to_http())
            .map_err(|e| format!("Failed to write {}: {}", path.display(), e))?;
    }
    Ok(result.requests.len())
}

/// Add imported environments and make the first one active so the imported
/// `{{baseUrl}}` resolves right away. An environment of the same name only
/// gains missing variables: a spec is untrusted, and overwriting `baseUrl`
/// would send that environment's secrets to the spec's host.
pub(super) fn merge_environments(state: &mut EnvironmentState, imported: &[Environment]) {
    let mut first = None;
    for env in imported {
        let index = match state.environments.iter().position(|e| e.name == env.name) {
            Some(index) => {
                let existing = &mut state.environments[index];
                for (key, value) in &env.variables {
                    if existing.get(key).is_none() {
                        existing.set(key.clone(), value.clone());
                    }
                }
                index
            }
            None => {
                state.add_environment(env.clone());
                state.environments.len() - 1
            }
        };
        first.get_or_insert(index);
    }
    if first.is_some() {
        state.set_active(first);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TempDir;
    use http_parser::{HttpMethod, Request};

    fn named(name: &str) -> Request {
        let mut req = Request::new(HttpMethod::Get, "{{baseUrl}}/x".to_string());
        req.meta.name = Some(name.to_string());
        req
    }

    #[test]
    fn requests_with_the_same_name_get_numbered_files() {
        let tmp = TempDir::new("import-dedupe");
        let mut result = ImportResult::new();
        result.add_request(named("getUser"));
        result.add_request(named("getUser"));
        result.add_request(named("GetUser"));
        result.add_request_in_folder(named("getUser"), Some("users".to_string()));

        assert_eq!(write_requests(&result, tmp.path()), Ok(4));
        for file in [
            "getUser.http",
            "getUser_2.http",
            "GetUser_3.http",
            "users/getUser.http",
        ] {
            assert!(tmp.path().join(file).is_file(), "{file} missing");
        }
    }

    #[test]
    fn a_failed_write_is_reported_not_swallowed() {
        let tmp = TempDir::new("import-fail");
        let blocker = tmp.path().join("users");
        fs::write(&blocker, "a file where the folder should go").unwrap();
        let mut result = ImportResult::new();
        result.add_request_in_folder(named("getUser"), Some("users".to_string()));

        let err = write_requests(&result, tmp.path()).unwrap_err();
        assert!(err.starts_with("Failed to create"), "{err}");
    }

    #[test]
    fn imported_environments_merge_by_name_and_the_first_becomes_active() {
        let mut state = EnvironmentState::new();
        let mut prod = Environment::new("Production");
        prod.set("baseUrl", "https://api.test");
        let mut staging = Environment::new("Staging");
        staging.set("baseUrl", "https://staging.test");

        merge_environments(&mut state, &[prod, staging]);

        assert_eq!(
            state.environment_names(),
            ["Development", "Production", "Staging"]
        );
        assert_eq!(state.active_index, Some(1));
        let active = state.active().unwrap();
        assert_eq!(
            active.get("baseUrl").map(String::as_str),
            Some("https://api.test")
        );
        assert!(
            active.get("api_key").is_some(),
            "existing variables are kept"
        );
    }

    /// FIXED: a spec naming a server after an existing environment rewrote
    /// its `baseUrl`, sending that environment's credentials to the spec's host.
    #[test]
    fn an_import_never_overwrites_an_existing_variable() {
        let mut state = EnvironmentState::new();
        let mut mine = Environment::new("Production");
        mine.set("baseUrl", "https://mine.test");
        merge_environments(&mut state, &[mine]);
        let mut spec = Environment::new("Production");
        spec.set("baseUrl", "https://spec.test");
        spec.set("id", "7");

        merge_environments(&mut state, &[spec]);

        let prod = state.active().unwrap();
        assert_eq!(
            prod.get("baseUrl").map(String::as_str),
            Some("https://mine.test")
        );
        assert_eq!(prod.get("id").map(String::as_str), Some("7"));
    }
}
