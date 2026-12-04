//! JavaScript scripting engine for Protide
//!
//! Provides pre-request scripts, post-response scripts, and test assertions.
//!
//! # Example
//!
//! ```ignore
//! let engine = ScriptEngine::new()?;
//! let mut ctx = ScriptContext::new()
//!     .with_request(RequestData::new("GET", "https://api.example.com"))
//!     .with_env(env_vars);
//!
//! // Run pre-request script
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

impl ScriptEngine {
    /// Create a new script engine with the default 5 000 ms execution deadline.
    pub fn new() -> Result<Self, ScriptError> {
        Ok(Self {
            runtime: JsRuntime::new()?,
        })
    }

    /// Create a script engine with a custom deadline - intended for tests only.
    #[cfg(test)]
    pub fn new_with_timeout_ms(timeout_ms: u64) -> Result<Self, ScriptError> {
        Ok(Self {
            runtime: JsRuntime::with_timeout_ms(timeout_ms)?,
        })
    }

    /// Execute a pre-request script
    ///
    /// Pre-scripts can modify the request using:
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
            return Ok(ScriptOutcome::success());
        }
        self.runtime.execute(script, ctx, ScriptType::PreRequest)
    }

    /// Execute a post-response script
    ///
    /// Post-scripts can access the response and set environment variables:
    /// - `response.status`, `response.body`, `response.json()`, etc.
    /// - `env.set(name, value)` to save values for later requests
    pub fn run_post_script(
        &self,
        script: &str,
        ctx: &mut ScriptContext,
    ) -> Result<ScriptOutcome, ScriptError> {
        if script.trim().is_empty() {
            return Ok(ScriptOutcome::success());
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
            return Ok(ScriptOutcome::success());
        }
        self.runtime.execute(script, ctx, ScriptType::Tests)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[test]
    fn test_engine_creation() {
        let engine = ScriptEngine::new();
        assert!(engine.is_ok());
    }

    #[test]
    fn test_empty_script() {
        let engine = ScriptEngine::new().unwrap();
        let mut ctx = ScriptContext::new();
        let result = engine.run_pre_script("", &mut ctx);
        assert!(result.is_ok());
        assert!(result.unwrap().success);
    }

    #[test]
    fn test_console_log() {
        let engine = ScriptEngine::new().unwrap();
        let mut ctx = ScriptContext::new();
        let result = engine.run_pre_script("console.log('hello', 'world')", &mut ctx);
        assert!(result.is_ok());
        let outcome = result.unwrap();
        assert!(outcome.success);
        assert_eq!(outcome.console_output, vec!["hello world"]);
    }

    #[test]
    fn test_env_get_set() {
        let engine = ScriptEngine::new().unwrap();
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
        assert!(outcome.success);
        assert_eq!(outcome.console_output, vec!["value"]);
        assert!(
            outcome
                .env_changes
                .contains(&("new_var".to_string(), "new_value".to_string()))
        );
    }

    #[test]
    fn test_request_modification() {
        let engine = ScriptEngine::new().unwrap();
        let request = RequestData::new("GET", "https://example.com");
        let mut ctx = ScriptContext::new().with_request(request);

        let script = r#"
            request.setHeader('X-Custom', 'test-value');
            request.setUrl('https://modified.com');
        "#;

        let result = engine.run_pre_script(script, &mut ctx);
        assert!(result.is_ok());
        let outcome = result.unwrap();
        assert!(outcome.success);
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
        let engine = ScriptEngine::new().unwrap();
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
        assert!(outcome.success);
        assert!(outcome.console_output.contains(&"200".to_string()));
        assert!(outcome.console_output.contains(&"OK".to_string()));
    }

    #[test]
    fn test_expect_to_be() {
        let engine = ScriptEngine::new().unwrap();
        let mut ctx = ScriptContext::new();
        ctx.set_response(ResponseData::new(200, "OK", "{}".to_string()));

        let script = r#"
            expect(response.status).toBe(200);
            expect(response.status).toBe(404);
        "#;

        let result = engine.run_tests(script, &mut ctx);
        assert!(result.is_ok());
        let outcome = result.unwrap();
        assert!(outcome.success); // Script ran successfully
        assert_eq!(outcome.test_results.len(), 2);
        assert!(outcome.test_results[0].passed); // 200 === 200
        assert!(!outcome.test_results[1].passed); // 200 !== 404
    }

    #[test]
    fn test_expect_not() {
        let engine = ScriptEngine::new().unwrap();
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

    #[test]
    fn test_btoa_atob() {
        let engine = ScriptEngine::new().unwrap();
        let mut ctx = ScriptContext::new();

        let script = r#"
            const encoded = btoa('hello');
            console.log(encoded);
            const decoded = atob(encoded);
            console.log(decoded);
        "#;

        let result = engine.run_pre_script(script, &mut ctx);
        assert!(result.is_ok());
        let outcome = result.unwrap();
        assert!(outcome.success);
        assert_eq!(outcome.console_output[0], "aGVsbG8=");
        assert_eq!(outcome.console_output[1], "hello");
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
        let engine = ScriptEngine::new_with_timeout_ms(1_000).unwrap();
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
        let engine = ScriptEngine::new_with_timeout_ms(30_000).unwrap();
        let mut ctx = ScriptContext::new();
        let result = engine.run_pre_script("const x = 1 + 1;", &mut ctx);
        assert!(result.is_ok());
    }

    /// `env.remove(name)` in a script must actually clear the key from the
    /// persistent environment after execution, not just from the in-script
    /// `globalThis.__envData` mirror.
    #[test]
    fn test_env_remove_propagates_to_context() {
        let engine = ScriptEngine::new().unwrap();
        let mut env = HashMap::new();
        env.insert("secret".to_string(), "shh".to_string());
        env.insert("keep".to_string(), "me".to_string());
        let mut ctx = ScriptContext::new().with_env(env);

        let result = engine.run_pre_script("env.remove('secret');", &mut ctx);
        assert!(result.is_ok());
        assert!(result.unwrap().success);

        assert!(
            !ctx.env.contains_key("secret"),
            "removed key must not persist"
        );
        assert_eq!(ctx.env.get("keep"), Some(&"me".to_string()));
    }

    #[test]
    fn test_atob_decodes_binary_string() {
        let engine = ScriptEngine::new().unwrap();
        let mut ctx = ScriptContext::new();

        let script = r#"
            const decoded = atob('/w==');
            console.log(decoded.length);
            console.log(decoded.charCodeAt(0));
        "#;

        let result = engine.run_pre_script(script, &mut ctx);
        assert!(result.is_ok());
        let outcome = result.unwrap();
        assert!(outcome.success);
        assert_eq!(outcome.console_output[0], "1");
        assert_eq!(outcome.console_output[1], "255");
    }

    #[test]
    fn test_to_equal_key_order_independent() {
        let engine = ScriptEngine::new().unwrap();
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
        let engine = ScriptEngine::new().unwrap();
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
        let engine = ScriptEngine::new().unwrap();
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
        let engine = ScriptEngine::new().unwrap();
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
        let engine = ScriptEngine::new().unwrap();
        let err = engine
            .run_pre_script("throw new Error('bad token');", &mut ScriptContext::new())
            .expect_err("a throw must fail the script");
        assert!(err.to_string().contains("bad token"), "{err}");
    }

    /// REGRESSION: QuickJS had no memory limit, so a script could allocate
    /// until the deadline. 600 MiB in a bounded loop stays safe without it.
    #[test]
    fn a_script_cannot_allocate_past_the_memory_limit() {
        let engine = ScriptEngine::new_with_timeout_ms(30_000).unwrap();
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
        let engine = ScriptEngine::new().unwrap();
        let outcome = engine
            .run_pre_script(
                "console.log(atob(btoa('\\u00ff')) === '\\u00ff');",
                &mut ScriptContext::new(),
            )
            .unwrap();
        assert_eq!(outcome.console_output, vec!["true"]);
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
        let engine = ScriptEngine::new().unwrap();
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
