//! Script execution result types

/// Result of running a single test assertion
#[derive(Debug, Clone, Default, serde::Serialize)]
pub struct TestResult {
    /// Test description (from expect chain)
    pub name: String,
    /// Whether the test passed
    pub passed: bool,
    /// Expected value (for display)
    pub expected: String,
    /// Actual value (for display)
    pub actual: String,
}

impl TestResult {
    /// A passing assertion.
    pub fn pass(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            passed: true,
            ..Default::default()
        }
    }

    /// A failing assertion with the values it compared.
    pub fn fail(
        name: impl Into<String>,
        expected: impl Into<String>,
        actual: impl Into<String>,
    ) -> Self {
        Self {
            name: name.into(),
            passed: false,
            expected: expected.into(),
            actual: actual.into(),
        }
    }
}

/// Changes the pre request script made to the request
#[derive(Debug, Clone, Default)]
pub struct ModifiedRequest {
    /// Modified URL (if changed)
    pub url: Option<String>,
    /// Headers to set (key, value pairs)
    pub headers_to_set: Vec<(String, String)>,
    /// Headers to remove (by name)
    pub headers_to_remove: Vec<String>,
    /// Modified body (if changed)
    pub body: Option<String>,
}

/// Script execution error
#[derive(Debug, Clone)]
pub struct ScriptError {
    /// Error message
    pub message: String,
    /// Line number where error occurred (if available)
    pub line: Option<usize>,
}

impl ScriptError {
    /// An error with no known line.
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            line: None,
        }
    }

    /// The same error, pinned to `line` of the script.
    pub fn with_line(mut self, line: usize) -> Self {
        self.line = Some(line);
        self
    }
}

impl std::fmt::Display for ScriptError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.message)?;
        if let Some(line) = self.line {
            write!(f, " (line {})", line)?;
        }
        Ok(())
    }
}

impl std::error::Error for ScriptError {}

/// Outcome of a script that ran to the end. A script that fails comes
/// back as `Err(ScriptError)` instead.
#[derive(Debug, Clone, Default)]
pub struct ScriptOutcome {
    /// Test results (from expect() calls)
    pub test_results: Vec<TestResult>,
    /// Console output (from console.log, etc.)
    pub console_output: Vec<String>,
    /// Request changes, from the pre request script
    pub modified_request: ModifiedRequest,
    /// Environment variable changes (key, value)
    pub env_changes: Vec<(String, String)>,
    /// Environment variables removed; no key is also in `env_changes`.
    pub env_removals: Vec<String>,
}

impl ScriptOutcome {
    /// Apply this script's variable changes and removals to `env`.
    pub fn apply_env(&self, env: &mut std::collections::HashMap<String, String>) {
        for (key, value) in &self.env_changes {
            env.insert(key.clone(), value.clone());
        }
        for key in &self.env_removals {
            env.remove(key);
        }
    }
}
