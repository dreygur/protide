//! Environments: named sets of `{{variable}}` values a request is sent with.

use crate::storage::{data_file, load_json, save_json};
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use std::ops::Range;
use std::path::Path;

const ENVIRONMENTS_FILE: &str = "environments.json";
const OPEN: &str = "{{";
const CLOSE: &str = "}}";

/// On disk shape of `<workspace>/.protide/environments.json`. The active
/// environment is stored by name so it survives reordering and deletion.
#[derive(Serialize, Deserialize)]
struct EnvironmentsFile {
    environments: Vec<Environment>,
    active: Option<String>,
}

/// An environment containing variables
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Environment {
    /// Environment name
    pub name: String,
    /// Variables in this environment, in the order the user added them.
    pub variables: IndexMap<String, String>,
}

impl Environment {
    /// An environment with no variables.
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            variables: IndexMap::new(),
        }
    }

    /// Get a variable value
    pub fn get(&self, key: &str) -> Option<&String> {
        self.variables.get(key)
    }

    /// Set a variable value
    pub fn set(&mut self, key: impl Into<String>, value: impl Into<String>) {
        self.variables.insert(key.into(), value.into());
    }

    /// Remove a variable, keeping the order of the rest.
    pub fn remove(&mut self, key: &str) {
        self.variables.shift_remove(key);
    }

    /// The name inside a span `variable_spans` returned.
    fn span_name<'a>(input: &'a str, span: &Range<usize>) -> &'a str {
        &input[span.start + OPEN.len()..span.end - CLOSE.len()]
    }

    /// Replace every `{{name}}` this environment defines; unknown ones stay.
    ///
    /// Performs a single scan from left to right over `input`, looking up
    /// each `{{name}}` occurrence directly in `variables`. Substituted values
    /// are copied verbatim into the output and never scanned again, so a
    /// value that itself contains text shaped like `{{...}}` (e.g. one set
    /// via `@set` from a prior response) cannot be expanded a second time,
    /// and the result does not depend on map iteration order.
    pub fn substitute(&self, input: &str) -> String {
        let mut result = String::with_capacity(input.len());
        let mut copied = 0;
        for span in Self::variable_spans(input) {
            result.push_str(&input[copied..span.start]);
            match self.variables.get(Self::span_name(input, &span)) {
                Some(value) => result.push_str(value),
                None => result.push_str(&input[span.clone()]),
            }
            copied = span.end;
        }
        result.push_str(&input[copied..]);
        result
    }

    /// Every variable name referenced in `input`, in order, repeats included.
    pub fn find_variables(input: &str) -> Vec<String> {
        Self::variable_spans(input)
            .iter()
            .map(|span| Self::span_name(input, span).to_string())
            .filter(|name| !name.is_empty())
            .collect()
    }

    /// The byte range of every `{{...}}` reference in `input`, braces
    /// included, found the way `substitute` finds them.
    pub fn variable_spans(input: &str) -> Vec<Range<usize>> {
        let mut spans = Vec::new();
        let mut from = 0;
        while let Some(open) = input[from..].find(OPEN).map(|i| from + i) {
            let inner = open + OPEN.len();
            let Some(close) = input[inner..].find(CLOSE) else {
                break;
            };
            let end = inner + close + CLOSE.len();
            spans.push(open..end);
            from = end;
        }
        spans
    }
}

/// Every environment of a workspace and which one requests use.
#[derive(Debug, Clone, Default)]
pub struct EnvironmentState {
    /// All available environments
    pub environments: Vec<Environment>,
    /// Index of the active environment (None = no environment)
    pub active_index: Option<usize>,
}

impl EnvironmentState {
    /// The environments a new workspace starts with, Development active.
    /// Values that would be secrets start empty.
    pub fn new() -> Self {
        let mut dev = Environment::new("Development");
        dev.set("base_url", "http://localhost:3000");
        dev.set("api_key", "");

        let mut prod = Environment::new("Production");
        prod.set("base_url", "https://api.example.com");
        prod.set("api_key", "");

        Self {
            environments: vec![dev, prod],
            active_index: Some(0),
        }
    }

    /// Load the workspace's environments. A missing or unreadable file yields
    /// the built in defaults so a fresh workspace looks the same as before.
    pub fn load(workspace: &Path) -> Self {
        let Some(file) = load_json::<EnvironmentsFile>(&data_file(workspace, ENVIRONMENTS_FILE))
        else {
            return Self::new();
        };
        let active_index = file
            .active
            .and_then(|name| file.environments.iter().position(|e| e.name == name));
        Self {
            environments: file.environments,
            active_index,
        }
    }

    /// Write the environments and the active environment name for `workspace`.
    pub fn save(&self, workspace: &Path) -> std::io::Result<()> {
        let file = EnvironmentsFile {
            environments: self.environments.clone(),
            active: self.active().map(|e| e.name.clone()),
        };
        save_json(&data_file(workspace, ENVIRONMENTS_FILE), &file)
    }

    /// Get the active environment
    pub fn active(&self) -> Option<&Environment> {
        self.active_index.and_then(|i| self.environments.get(i))
    }

    /// Get the active environment mutably
    pub fn active_mut(&mut self) -> Option<&mut Environment> {
        self.active_index.and_then(|i| self.environments.get_mut(i))
    }

    /// Make `index` active, or none; an index past the end changes nothing.
    pub fn set_active(&mut self, index: Option<usize>) {
        match index {
            Some(i) if i < self.environments.len() => self.active_index = Some(i),
            Some(_) => {}
            None => self.active_index = None,
        }
    }

    /// Add a new environment
    pub fn add_environment(&mut self, env: Environment) {
        self.environments.push(env);
    }

    /// Remove an environment by index. The last one is never removed, and
    /// the active index follows its environment, or falls back to the first.
    pub fn remove_environment(&mut self, index: usize) {
        if index >= self.environments.len() || self.environments.len() <= 1 {
            return;
        }
        self.environments.remove(index);
        self.active_index = match self.active_index {
            Some(active) if active == index => Some(0),
            Some(active) if active > index => Some(active - 1),
            other => other,
        };
    }

    /// Substitute variables in a string using the active environment
    pub fn substitute(&self, input: &str) -> String {
        match self.active() {
            Some(env) => env.substitute(input),
            None => input.to_string(),
        }
    }

    /// Get environment names for display
    pub fn environment_names(&self) -> Vec<&str> {
        self.environments.iter().map(|e| e.name.as_str()).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_substitute_basic() {
        let mut env = Environment::new("test");
        env.set("base_url", "https://api.example.com");
        env.set("token", "abc123");
        assert_eq!(
            env.substitute("{{base_url}}/users"),
            "https://api.example.com/users"
        );
        assert_eq!(env.substitute("Bearer {{token}}"), "Bearer abc123");
        assert_eq!(env.substitute("no vars here"), "no vars here");
    }

    #[test]
    fn test_substitute_leaves_unknown_variable_untouched() {
        let env = Environment::new("test");
        assert_eq!(env.substitute("{{missing}}"), "{{missing}}");
    }

    /// Regression test: a variable's value that itself looks like a
    /// `{{other_var}}` reference (e.g. a value captured via `@set` from a
    /// prior response in a chain) must be substituted in verbatim and must
    /// NOT be expanded again in the same pass, regardless of which order the
    /// variables happen to be stored or iterated in.
    #[test]
    fn test_substitute_does_not_cascade_into_value_containing_variable_syntax() {
        let mut env = Environment::new("test");
        env.set("secret", "LEAKED");
        env.set("token", "{{secret}}");

        let result = env.substitute("Authorization: Bearer {{token}}");
        // {{token}}'s literal value "{{secret}}" must be used verbatim.
        assert_eq!(result, "Authorization: Bearer {{secret}}");

        // Inserting in the opposite order must yield the same result, since
        // one scan never visits substituted output again, whatever the map
        // iteration or insertion order.
        let mut env2 = Environment::new("test");
        env2.set("token", "{{secret}}");
        env2.set("secret", "LEAKED");
        assert_eq!(env2.substitute("Authorization: Bearer {{token}}"), result);
    }

    #[test]
    fn test_substitute_handles_unclosed_braces() {
        let mut env = Environment::new("test");
        env.set("foo", "bar");
        assert_eq!(
            env.substitute("prefix {{foo}} mid {{unterminated"),
            "prefix bar mid {{unterminated"
        );
    }

    #[test]
    fn environments_round_trip_with_the_active_one_restored() {
        let tmp = crate::test_support::TempDir::new("env_round_trip");
        let mut state = EnvironmentState::new();
        let mut staging = Environment::new("Staging");
        staging.set("base_url", "https://staging.test");
        staging.set("token", "s3cret");
        state.add_environment(staging);
        state.set_active(Some(2));
        state.save(tmp.path()).unwrap();

        let back = EnvironmentState::load(tmp.path());
        assert_eq!(
            back.environment_names(),
            ["Development", "Production", "Staging"]
        );
        assert_eq!(back.active_index, Some(2));
        let active = back.active().unwrap();
        assert_eq!(
            active.variables.keys().collect::<Vec<_>>(),
            ["base_url", "token"]
        );
        assert_eq!(active.get("token").map(String::as_str), Some("s3cret"));
    }

    #[test]
    fn no_active_environment_round_trips_as_none() {
        let tmp = crate::test_support::TempDir::new("env_no_active");
        let mut state = EnvironmentState::new();
        state.set_active(None);
        state.save(tmp.path()).unwrap();
        assert_eq!(EnvironmentState::load(tmp.path()).active_index, None);
    }

    #[test]
    fn a_missing_file_loads_the_defaults() {
        let tmp = crate::test_support::TempDir::new("env_missing");
        let back = EnvironmentState::load(tmp.path());
        assert_eq!(back.environment_names(), ["Development", "Production"]);
        assert_eq!(back.active_index, Some(0));
    }

    /// FIXED: new workspaces were seeded with made up keys
    /// (`dev-api-key-123`) that looked like real credentials.
    #[test]
    fn default_environments_seed_no_secret_values() {
        let state = EnvironmentState::new();
        for env in &state.environments {
            assert_eq!(
                env.get("api_key").map(String::as_str),
                Some(""),
                "{}",
                env.name
            );
        }
    }

    #[test]
    fn a_corrupt_file_loads_the_defaults_without_panicking() {
        let tmp = crate::test_support::TempDir::new("env_corrupt");
        std::fs::create_dir_all(tmp.path().join(crate::storage::DATA_DIR)).unwrap();
        for body in ["", "not json", "[]", "{\"environments\":42}", "\0\0"] {
            std::fs::write(data_file(tmp.path(), ENVIRONMENTS_FILE), body).unwrap();
            let back = EnvironmentState::load(tmp.path());
            assert_eq!(
                back.environment_names(),
                ["Development", "Production"],
                "{body:?}"
            );
        }
    }
}
