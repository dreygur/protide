//! Extract script results from the JS `__storage` object back into Rust.

use rquickjs::{Ctx, Object};

use crate::scripting::context::ScriptContext;
use crate::scripting::results::{ModifiedRequest, ScriptError, ScriptOutcome, TestResult};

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

/// The array stored under `key` in `obj`.
fn array<'js>(obj: &Object<'js>, key: &str) -> Result<rquickjs::Array<'js>, ScriptError> {
    obj.get(key)
        .map_err(|e| ScriptError::new(format!("Script storage has no {key}: {e}")))
}

/// Every string entry of `arr`, in order.
fn strings(arr: &rquickjs::Array<'_>) -> Vec<String> {
    arr.iter::<String>().flatten().collect()
}

/// Build the outcome from the JS `__storage` object, and apply its
/// variable changes to `script_ctx.env` so a later script on the same
/// context sees them.
pub(super) fn extract_results(
    ctx: &Ctx<'_>,
    script_ctx: &mut ScriptContext,
) -> Result<ScriptOutcome, ScriptError> {
    let storage: Object = ctx
        .globals()
        .get("__storage")
        .map_err(|e| ScriptError::new(format!("Failed to get storage: {}", e)))?;

    let test_results = array(&storage, "testResults")?
        .iter::<Object>()
        .flatten()
        .map(|obj| {
            let name: String = obj.get("name").unwrap_or_default();
            if obj.get("passed").unwrap_or(false) {
                return TestResult::pass(name);
            }
            let expected: String = obj.get("expected").unwrap_or_default();
            let actual: String = obj.get("actual").unwrap_or_default();
            TestResult::fail(name, expected, actual)
        })
        .collect();

    let (env_changes, env_removals) = fold_env_ops(&array(&storage, "envOps")?);

    let mods: Object = storage
        .get("requestMods")
        .map_err(|e| ScriptError::new(format!("{}", e)))?;
    let headers_to_set = array(&mods, "headersToSet")?
        .iter::<rquickjs::Array>()
        .flatten()
        .map(|pair| {
            (
                pair.get(0).unwrap_or_default(),
                pair.get(1).unwrap_or_default(),
            )
        })
        .collect();
    let modified_request = ModifiedRequest {
        url: mods.get("url").ok(),
        headers_to_set,
        headers_to_remove: strings(&array(&mods, "headersToRemove")?),
        body: mods.get("body").ok(),
    };

    let outcome = ScriptOutcome {
        test_results,
        console_output: strings(&array(&storage, "consoleOutput")?),
        modified_request,
        env_changes,
        env_removals,
    };
    outcome.apply_env(&mut script_ctx.env);
    Ok(outcome)
}
