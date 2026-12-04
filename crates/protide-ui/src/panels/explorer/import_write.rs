//! Writes an import result into a collection directory.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use protide_core::import::ImportResult;
use protide_core::models::{Environment, EnvironmentState};

use super::util::{folder_path, sanitize_filename};

const HTTP_EXT: &str = "http";

fn create_dir(dir: &Path) -> Result<(), String> {
    fs::create_dir_all(dir).map_err(|e| format!("Failed to create {}: {}", dir.display(), e))
}

/// `stem.http`, or `stem_2.http`, `stem_3.http` once that name is taken in
/// this import or already on disk. Keys are lowercased because macOS and
/// Windows file systems ignore case.
fn unique_path(dir: &Path, stem: &str, taken: &mut HashSet<String>) -> PathBuf {
    let mut name = format!("{stem}.{HTTP_EXT}");
    let mut n = 2;
    while dir.join(&name).exists()
        || !taken.insert(dir.join(&name).to_string_lossy().to_lowercase())
    {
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
            Some(Some(folder)) => collection_dir.join(folder_path(folder)),
            _ => collection_dir.to_path_buf(),
        };
        create_dir(&parent)?;
        let path = unique_path(&parent, &stem, &mut taken);
        fs::write(&path, request.to_http())
            .map_err(|e| format!("Failed to write {}: {}", path.display(), e))?;
    }
    Ok(result.requests.len())
}

/// `name`, or `name (imported)`, `name (imported 2)` and so on, whichever
/// no environment uses yet.
fn free_name(state: &EnvironmentState, name: &str) -> String {
    let taken = |n: &str| state.environments.iter().any(|e| e.name == n);
    if !taken(name) {
        return name.to_string();
    }
    (1..)
        .map(|i| match i {
            1 => format!("{name} (imported)"),
            _ => format!("{name} (imported {i})"),
        })
        .find(|n| !taken(n))
        .unwrap_or_default()
}

/// Add imported environments and make the first one active so the imported
/// `{{baseUrl}}` resolves right away. A spec is untrusted, so an existing
/// environment is never changed: a `baseUrl` landing in one would send its
/// secrets to the spec's host. A name clash gets a fresh name instead.
pub(super) fn merge_environments(state: &mut EnvironmentState, imported: &[Environment]) {
    let mut first = None;
    for env in imported {
        let mut env = env.clone();
        env.name = free_name(state, &env.name);
        state.add_environment(env);
        first.get_or_insert(state.environments.len() - 1);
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

    // FIXED: names were only unique within one import, so a file already on
    // disk was overwritten.
    #[test]
    fn an_import_never_overwrites_a_file_on_disk() {
        let tmp = TempDir::new("import-keep");
        let mine = tmp.write("getUser.http", "GET https://mine.test\n");
        let mut result = ImportResult::new();
        result.add_request(named("getUser"));

        assert_eq!(write_requests(&result, tmp.path()), Ok(1));
        assert_eq!(
            fs::read_to_string(&mine).unwrap(),
            "GET https://mine.test\n"
        );
        assert!(tmp.path().join("getUser_2.http").is_file());
    }

    // FIXED: a nested Postman folder "A/B" became one folder "A-B".
    #[test]
    fn a_nested_folder_path_writes_nested_folders() {
        let tmp = TempDir::new("import-nested");
        let mut result = ImportResult::new();
        result.add_request_in_folder(named("getUser"), Some("A/B".to_string()));
        result.add_request_in_folder(named("escape"), Some("../x/./y".to_string()));

        assert_eq!(write_requests(&result, tmp.path()), Ok(2));
        assert!(tmp.path().join("A/B/getUser.http").is_file());
        assert!(tmp.path().join("x/y/escape.http").is_file());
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

    /// FIXED: a spec naming a server after an existing environment put its
    /// `baseUrl` there and made it active, sending that environment's
    /// credentials to the spec's host.
    #[test]
    fn an_import_never_touches_an_existing_environment() {
        let mut state = EnvironmentState::new();
        let prod = |s: &EnvironmentState| {
            let env = s.environments.iter().find(|e| e.name == "Production");
            env.map(|e| e.variables.clone())
        };
        let before = prod(&state);
        assert!(before.as_ref().is_some_and(|v| v.contains_key("api_key")));
        let mut spec = Environment::new("Production");
        spec.set("baseUrl", "https://spec.test");

        merge_environments(&mut state, &[spec.clone()]);
        merge_environments(&mut state, &[spec]);

        assert_eq!(prod(&state), before);
        let active = state.active().unwrap();
        assert_eq!(active.name, "Production (imported 2)");
        assert_eq!(active.get("api_key"), None);
    }
}
