//! JavaScript scripting engine for Protide
//!
//! Provides scripts run before the request and after the response, and
//! test assertions.
//!
//! # Example
//!
//! ```ignore
//! let engine = ScriptEngine::new();
//! let mut ctx = ScriptContext::new()
//!     .with_request(RequestData::new("GET", "https://api.example.com"))
//!     .with_env(env_vars);
//!
//! // Run the pre request script
//! let outcome = engine.run_pre_script("request.setHeader('X-Test', 'value')", &mut ctx)?;
//!
//! // After HTTP request, run tests
//! ctx.set_response(response_data);
//! let outcome = engine.run_tests("expect(response.status).toBe(200)", &mut ctx)?;
//! ```

pub mod context;
pub mod results;
mod runtime;
pub mod trust;

pub use context::{RequestData, ResponseData, ScriptContext};
pub use results::{ScriptError, ScriptOutcome};
use runtime::{JsRuntime, ScriptType};

/// JavaScript scripting engine
pub struct ScriptEngine {
    runtime: JsRuntime,
}

impl Default for ScriptEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl ScriptEngine {
    /// Create a new script engine with the default 5 000 ms execution deadline.
    pub fn new() -> Self {
        Self {
            runtime: JsRuntime::new(),
        }
    }

    /// Create a script engine with a custom deadline, for tests only.
    #[cfg(test)]
    pub fn new_with_timeout_ms(timeout_ms: u64) -> Self {
        Self {
            runtime: JsRuntime::with_timeout_ms(timeout_ms),
        }
    }

    /// Execute the script run before the request is sent.
    ///
    /// It can change the request with:
    /// - `request.setUrl(url)`
    /// - `request.setHeader(name, value)`
    /// - `request.removeHeader(name)`
    /// - `request.setBody(body)`
    /// - `env.set(name, value)`
    pub fn run_pre_script(
        &self,
        script: &str,
        ctx: &mut ScriptContext,
    ) -> Result<ScriptOutcome, ScriptError> {
        if script.trim().is_empty() {
            return Ok(ScriptOutcome::default());
        }
        self.runtime.execute(script, ctx, ScriptType::PreRequest)
    }

    /// Execute the script run on the response.
    ///
    /// It can read the response and set environment variables:
    /// - `response.status`, `response.body`, `response.json()`, etc.
    /// - `env.set(name, value)` to save values for later requests
    pub fn run_post_script(
        &self,
        script: &str,
        ctx: &mut ScriptContext,
    ) -> Result<ScriptOutcome, ScriptError> {
        if script.trim().is_empty() {
            return Ok(ScriptOutcome::default());
        }
        self.runtime.execute(script, ctx, ScriptType::PostResponse)
    }

    /// Execute test assertions
    ///
    /// Tests use the `expect()` API:
    /// - `expect(response.status).toBe(200)`
    /// - `expect(response.body).toContain("success")`
    /// - `expect(response.time).toBeLessThan(1000)`
    pub fn run_tests(
        &self,
        script: &str,
        ctx: &mut ScriptContext,
    ) -> Result<ScriptOutcome, ScriptError> {
        if script.trim().is_empty() {
            return Ok(ScriptOutcome::default());
        }
        self.runtime.execute(script, ctx, ScriptType::Tests)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[test]
    fn test_empty_script() {
        let engine = ScriptEngine::new();
        let mut ctx = ScriptContext::new();
        let outcome = engine.run_pre_script("", &mut ctx).unwrap();
        assert!(outcome.console_output.is_empty());
        assert!(outcome.env_changes.is_empty());
    }

    #[test]
    fn test_console_log() {
        let engine = ScriptEngine::new();
        let mut ctx = ScriptContext::new();
        let result = engine.run_pre_script("console.log('hello', 'world')", &mut ctx);
        assert!(result.is_ok());
        let outcome = result.unwrap();
        assert_eq!(outcome.console_output, vec!["hello world"]);
    }

    #[test]
    fn test_env_get_set() {
        let engine = ScriptEngine::new();
        let mut env = HashMap::new();
        env.insert("existing".to_string(), "value".to_string());
        let mut ctx = ScriptContext::new().with_env(env);

        let script = r#"
            console.log(env.get('existing'));
            env.set('new_var', 'new_value');
        "#;

        let result = engine.run_pre_script(script, &mut ctx);
        assert!(result.is_ok());
        let outcome = result.unwrap();
        assert_eq!(outcome.console_output, vec!["value"]);
        assert!(
            outcome
                .env_changes
                .contains(&("new_var".to_string(), "new_value".to_string()))
        );
    }

    #[test]
    fn test_request_modification() {
        let engine = ScriptEngine::new();
        let request = RequestData::new("GET", "https://example.com");
        let mut ctx = ScriptContext::new().with_request(request);

        let script = r#"
            request.setHeader('X-Custom', 'test-value');
            request.setUrl('https://modified.com');
        "#;

        let result = engine.run_pre_script(script, &mut ctx);
        assert!(result.is_ok());
        let outcome = result.unwrap();
        assert_eq!(
            outcome.modified_request.url,
            Some("https://modified.com".to_string())
        );
        assert!(
            outcome
                .modified_request
                .headers_to_set
                .contains(&("X-Custom".to_string(), "test-value".to_string()))
        );
    }

    #[test]
    fn test_response_access() {
        let engine = ScriptEngine::new();
        let mut ctx = ScriptContext::new();
        ctx.set_response(ResponseData::new(
            200,
            "OK",
            r#"{"message":"success"}"#.to_string(),
        ));

        let script = r#"
            console.log(response.status);
            console.log(response.statusText);
        "#;

        let result = engine.run_post_script(script, &mut ctx);
        assert!(result.is_ok());
        let outcome = result.unwrap();
        assert!(outcome.console_output.contains(&"200".to_string()));
        assert!(outcome.console_output.contains(&"OK".to_string()));
    }

    #[test]
    fn test_expect_to_be() {
        let engine = ScriptEngine::new();
        let mut ctx = ScriptContext::new();
        ctx.set_response(ResponseData::new(200, "OK", "{}".to_string()));

        let script = r#"
            expect(response.status).toBe(200);
            expect(response.status).toBe(404);
        "#;

        let result = engine.run_tests(script, &mut ctx);
        assert!(result.is_ok());
        let outcome = result.unwrap();
        assert_eq!(outcome.test_results.len(), 2);
        assert!(outcome.test_results[0].passed); // 200 === 200
        assert!(!outcome.test_results[1].passed); // 200 !== 404
    }

    #[test]
    fn test_expect_not() {
        let engine = ScriptEngine::new();
        let mut ctx = ScriptContext::new();
        ctx.set_response(ResponseData::new(200, "OK", "{}".to_string()));

        let script = r#"
            expect(response.status).not.toBe(404);
        "#;

        let result = engine.run_tests(script, &mut ctx);
        assert!(result.is_ok());
        let outcome = result.unwrap();
        assert!(outcome.test_results[0].passed);
    }

    /// Verifies that an infinite loop in a user script is interrupted by the
    /// deadline handler and surfaces a meaningful timeout error instead of
    /// blocking the thread indefinitely.
    #[test]
    fn test_script_timeout_infinite_loop() {
        // The deadline only needs to be short enough to keep the test quick;
        // `while(true){}` can never finish, so a generous budget cannot make
        // this flake in the "false failure" direction the way a tight one
        // would if the interrupt handler were checked coarsely under load.
        let engine = ScriptEngine::new_with_timeout_ms(1_000);
        let mut ctx = ScriptContext::new();

        let result = engine.run_pre_script("while(true){}", &mut ctx);

        assert!(result.is_err(), "expected an error from infinite loop");
        let err = result.unwrap_err();
        assert!(
            err.to_string().contains("timed out"),
            "expected timeout message, got: {}",
            err
        );
    }

    /// A script that completes before the deadline must not be rejected.
    /// The budget is deliberately far larger than the work (`1 + 1`) so a
    /// loaded CI box that stalls the thread for a second cannot turn this into
    /// a spurious timeout; it still fails if the deadline mechanism misfires
    /// on a script that does essentially nothing.
    #[test]
    fn test_script_completes_within_deadline() {
        let engine = ScriptEngine::new_with_timeout_ms(30_000);
        let mut ctx = ScriptContext::new();
        let result = engine.run_pre_script("const x = 1 + 1;", &mut ctx);
        assert!(result.is_ok());
    }

    /// `env.remove(name)` must reach the outcome, which is what every
    /// caller applies, not only the in script `__envData` mirror.
    #[test]
    fn env_remove_reaches_the_outcome() {
        let engine = ScriptEngine::new();
        let env = HashMap::from([
            ("secret".to_string(), "shh".to_string()),
            ("keep".to_string(), "me".to_string()),
        ]);
        let mut ctx = ScriptContext::new().with_env(env);
        let outcome = engine
            .run_pre_script("env.remove('secret');", &mut ctx)
            .unwrap();
        assert_eq!(outcome.env_removals, vec!["secret".to_string()]);
        assert!(outcome.env_changes.is_empty());
    }

    #[test]
    fn test_to_equal_key_order_independent() {
        let engine = ScriptEngine::new();
        let mut ctx = ScriptContext::new();

        let script = r#"
            expect({a: 1, b: 2}).toEqual({b: 2, a: 1});
        "#;

        let result = engine.run_tests(script, &mut ctx);
        assert!(result.is_ok());
        let outcome = result.unwrap();
        assert!(outcome.test_results[0].passed);
    }

    #[test]
    fn test_to_equal_nan_vs_null_fails() {
        let engine = ScriptEngine::new();
        let mut ctx = ScriptContext::new();

        let script = r#"
            expect(NaN).toEqual(null);
            expect(NaN).toEqual(NaN);
        "#;

        let result = engine.run_tests(script, &mut ctx);
        assert!(result.is_ok());
        let outcome = result.unwrap();
        assert_eq!(outcome.test_results.len(), 2);
        assert!(!outcome.test_results[0].passed, "NaN must not equal null");
        assert!(
            outcome.test_results[1].passed,
            "NaN must equal NaN (Object.is semantics)"
        );
    }

    /// REGRESSION: a number or object handed to `env.set` or `setHeader`
    /// came back as "", since only real JS strings converted.
    #[test]
    fn non_string_values_are_coerced_to_strings() {
        let engine = ScriptEngine::new();
        let mut ctx = ScriptContext::new().with_request(RequestData::new("GET", "http://h/"));
        let outcome = engine
            .run_pre_script("env.set('id', 7); request.setHeader('X-N', 5);", &mut ctx)
            .unwrap();
        assert_eq!(
            outcome.env_changes,
            vec![("id".to_string(), "7".to_string())]
        );
        assert_eq!(
            outcome.modified_request.headers_to_set,
            vec![("X-N".to_string(), "5".to_string())]
        );
    }

    /// REGRESSION: `env.get` turned a variable holding "" into null.
    #[test]
    fn an_empty_variable_reads_back_empty() {
        let engine = ScriptEngine::new();
        let env = HashMap::from([("empty".to_string(), String::new())]);
        let mut ctx = ScriptContext::new().with_env(env);
        let outcome = engine
            .run_pre_script("console.log(JSON.stringify(env.get('empty')));", &mut ctx)
            .unwrap();
        assert_eq!(outcome.console_output, vec![r#""""#]);
    }

    /// REGRESSION: a thrown error showed only a generic QuickJS message.
    #[test]
    fn a_thrown_error_keeps_its_message() {
        let engine = ScriptEngine::new();
        let err = engine
            .run_pre_script("throw new Error('bad token');", &mut ScriptContext::new())
            .expect_err("a throw must fail the script");
        assert!(err.to_string().contains("bad token"), "{err}");
    }

    /// REGRESSION: QuickJS had no memory limit, so a script could allocate
    /// until the deadline. 600 MiB in a bounded loop stays safe without it.
    #[test]
    fn a_script_cannot_allocate_past_the_memory_limit() {
        let engine = ScriptEngine::new_with_timeout_ms(30_000);
        let script =
            "const a = []; for (let i = 0; i < 600; i++) { a.push(new Uint8Array(1 << 20)); }";
        let err = engine
            .run_pre_script(script, &mut ScriptContext::new())
            .expect_err("allocation past the limit must fail");
        assert!(err.to_string().contains("memory"), "{err}");
    }

    /// REGRESSION: `btoa` encoded UTF8 bytes while `atob` returned Latin1
    /// characters, and neither rejected bad input as browsers do.
    #[test]
    fn btoa_and_atob_follow_browser_semantics() {
        let engine = ScriptEngine::new();
        let outcome = engine
            .run_pre_script(
                "console.log(btoa('hello'), atob('aGVsbG8='), atob(btoa('\\u00ff')) === '\\u00ff');",
                &mut ScriptContext::new(),
            )
            .unwrap();
        assert_eq!(outcome.console_output, vec!["aGVsbG8= hello true"]);
        for bad in ["btoa('\\u20ac')", "atob('@@')"] {
            let err = engine
                .run_pre_script(bad, &mut ScriptContext::new())
                .expect_err(bad);
            assert!(
                err.to_string().contains("btoa") || err.to_string().contains("atob"),
                "{err}"
            );
        }
    }

    #[test]
    fn test_to_equal_undefined_property_differs_from_absent() {
        let engine = ScriptEngine::new();
        let mut ctx = ScriptContext::new();

        let script = r#"
            expect({a: 1, b: undefined}).toEqual({a: 1});
        "#;

        let result = engine.run_tests(script, &mut ctx);
        assert!(result.is_ok());
        let outcome = result.unwrap();
        assert!(
            !outcome.test_results[0].passed,
            "an explicit undefined-valued property must differ from an absent one"
        );
    }
}
