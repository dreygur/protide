//! Extract script results from the JS `__storage` object back into Rust.

use rquickjs::{Ctx, Object};

use crate::scripting::context::ScriptContext;
use crate::scripting::results::{ScriptError, ScriptOutcome, TestResult};

/// Replay the script's ordered `env.set` / `env.remove` calls into the final
/// state of each key: `(sets, removals)`, disjoint, each in the order of the
/// key's last call. Applying both in any order gives the script's result.
fn fold_env_ops(ops: &rquickjs::Array) -> (Vec<(String, String)>, Vec<String>) {
    let mut sets: Vec<(String, String)> = Vec::new();
    let mut removals: Vec<String> = Vec::new();
    for op in ops.iter::<rquickjs::Array>().flatten() {
        let kind: String = op.get(0).unwrap_or_default();
        let key: String = op.get(1).unwrap_or_default();
        sets.retain(|(k, _)| *k != key);
        removals.retain(|k| *k != key);
        match kind.as_str() {
            "set" => sets.push((key, op.get(2).unwrap_or_default())),
            _ => removals.push(key),
        }
    }
    (sets, removals)
}

/// Extract results from JS `__storage` back into the Rust `ScriptContext`.
pub(super) fn extract_results(
    ctx: &Ctx<'_>,
    script_ctx: &mut ScriptContext,
) -> Result<ScriptOutcome, ScriptError> {
    let globals = ctx.globals();

    let storage: Object = globals
        .get("__storage")
        .map_err(|e| ScriptError::new(format!("Failed to get storage: {}", e)))?;

    // Console output
    let console_arr: rquickjs::Array = storage
        .get("consoleOutput")
        .map_err(|e| ScriptError::new(format!("{}", e)))?;
    let mut console_output = Vec::new();
    for i in 0..console_arr.len() {
        if let Ok(s) = console_arr.get::<String>(i) {
            console_output.push(s);
        }
    }
    script_ctx.console_output = console_output.clone();

    // Test results
    let test_arr: rquickjs::Array = storage
        .get("testResults")
        .map_err(|e| ScriptError::new(format!("{}", e)))?;
    let mut test_results = Vec::new();
    for i in 0..test_arr.len() {
        if let Ok(obj) = test_arr.get::<Object>(i) {
            let passed: bool = obj.get("passed").unwrap_or(false);
            let name: String = obj.get("name").unwrap_or_default();
            let expected: String = obj.get("expected").unwrap_or_default();
            let actual: String = obj.get("actual").unwrap_or_default();
            if passed {
                test_results.push(TestResult::pass(&name));
            } else {
                test_results.push(TestResult::fail(&name, &expected, &actual));
            }
        }
    }
    script_ctx.test_results = test_results.clone();

    let ops: rquickjs::Array = storage
        .get("envOps")
        .map_err(|e| ScriptError::new(format!("{}", e)))?;
    let (env_changes, env_removals) = fold_env_ops(&ops);
    script_ctx.env_changes = env_changes.clone();

    // Request modifications
    let mods: Object = storage
        .get("requestMods")
        .map_err(|e| ScriptError::new(format!("{}", e)))?;

    let url: Option<String> = mods.get("url").ok();
    script_ctx.modified_request.url = url.clone();

    let headers_arr: rquickjs::Array = mods
        .get("headersToSet")
        .unwrap_or_else(|_| rquickjs::Array::new(ctx.clone()).unwrap());
    let mut headers_to_set = Vec::new();
    for i in 0..headers_arr.len() {
        if let Ok(pair) = headers_arr.get::<rquickjs::Array>(i) {
            let key: String = pair.get(0).unwrap_or_default();
            let value: String = pair.get(1).unwrap_or_default();
            headers_to_set.push((key, value));
        }
    }
    script_ctx.modified_request.headers_to_set = headers_to_set;

    let remove_arr: rquickjs::Array = mods
        .get("headersToRemove")
        .unwrap_or_else(|_| rquickjs::Array::new(ctx.clone()).unwrap());
    let mut headers_to_remove = Vec::new();
    for i in 0..remove_arr.len() {
        if let Ok(s) = remove_arr.get::<String>(i) {
            headers_to_remove.push(s);
        }
    }
    script_ctx.modified_request.headers_to_remove = headers_to_remove;

    let body: Option<String> = mods.get("body").ok();
    script_ctx.modified_request.body = body;

    let outcome = ScriptOutcome {
        success: true,
        error: None,
        test_results,
        console_output,
        modified_request: script_ctx.modified_request.clone(),
        env_changes,
        env_removals,
    };
    outcome.apply_env(&mut script_ctx.env);
    Ok(outcome)
}
