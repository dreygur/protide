use std::collections::HashSet;
use std::sync::Arc;

use gpui::SharedString;
use serde_json::Value;

use super::lines::without_controls;

/// A value drawn on one row: a scalar, or an empty array or object, which
/// has nothing to fold.
#[derive(Clone, Debug)]
pub enum PrimVal {
    Null,
    Bool(bool),
    /// Display string formatted ahead of time, e.g. "42.5". Raw value == display for numbers.
    Num(SharedString),
    /// `display` is the string quoted, its control chars spaces, formatted
    /// ahead of time so drawing allocates nothing. `raw` holds the string
    /// received only when it differs from what `display` quotes.
    Str {
        display: Arc<str>,
        raw: Option<Box<str>>,
    },
    EmptyArr,
    EmptyObj,
}

impl PrimVal {
    /// A string value's text as received, for copying.
    pub fn raw_str(&self) -> Option<&str> {
        let PrimVal::Str { display, raw } = self else {
            return None;
        };
        Some(raw.as_deref().unwrap_or(&display[1..display.len() - 1]))
    }
}

/// What one row of the flattened tree draws. A block's row carries its
/// fold path, the key folds are stored under; a leaf's is derived by
/// `row_path`, so a large document's many leaves stay small.
#[derive(Clone, Debug)]
pub enum RowKind {
    Leaf {
        key: Option<Arc<str>>,
        val: PrimVal,
    },
    Open {
        key: Option<Arc<str>>,
        arr: bool,
        path: String,
    },
    Close {
        arr: bool,
    },
    Folded {
        key: Option<Arc<str>>,
        arr: bool,
        count: usize,
        path: String,
    },
}

/// One row of the flattened tree, at its nesting depth.
#[derive(Clone, Debug)]
pub struct JsonRow {
    pub depth: usize,
    pub kind: RowKind,
}

/// A non empty array or object: the only values `flatten_json` can fold.
fn is_block(value: &Value) -> bool {
    match value {
        Value::Array(arr) => !arr.is_empty(),
        Value::Object(obj) => !obj.is_empty(),
        _ => false,
    }
}

/// The path of child `key` of the block at `path`, a JSON Pointer: `~` and
/// `/` in a key are escaped, so a key holding `/` never names a nested block.
fn child_path(path: &str, key: &str) -> String {
    format!("{path}/{}", key.replace('~', "~0").replace('/', "~1"))
}

/// The path of row `i`: a block's own, a leaf's built from the block it
/// sits in, its key or its index there. A closing row has none.
pub(crate) fn row_path(rows: &[JsonRow], i: usize) -> String {
    let (depth, key) = match &rows[i].kind {
        RowKind::Open { path, .. } | RowKind::Folded { path, .. } => return path.clone(),
        RowKind::Close { .. } => return String::new(),
        RowKind::Leaf { key, .. } => (rows[i].depth, key),
    };
    if depth == 0 {
        return String::new();
    }
    // Rows between a leaf and its block are earlier siblings at its depth,
    // closing rows aside, and what they nest deeper.
    let mut index = 0;
    for row in rows[..i].iter().rev() {
        if row.depth == depth - 1 {
            let RowKind::Open { path, .. } = &row.kind else {
                break;
            };
            return match key {
                Some(key) => child_path(path, key),
                None => child_path(path, &index.to_string()),
            };
        }
        if row.depth == depth && !matches!(row.kind, RowKind::Close { .. }) {
            index += 1;
        }
    }
    String::new()
}

/// Rows `value` flattens to with nothing folded, counted without building them.
pub(crate) fn row_count(value: &Value) -> usize {
    match value {
        Value::Array(arr) if is_block(value) => 2 + arr.iter().map(row_count).sum::<usize>(),
        Value::Object(obj) if is_block(value) => 2 + obj.values().map(row_count).sum::<usize>(),
        _ => 1,
    }
}

/// Adds the fold path of every block below `value`, in the path format
/// `flatten_json` matches against.
pub(crate) fn nested_paths(value: &Value, path: &str, out: &mut HashSet<String>) {
    let mut visit = |child: &Value, child_path: String| {
        if is_block(child) {
            nested_paths(child, &child_path, out);
            out.insert(child_path);
        }
    };
    match value {
        Value::Array(arr) => {
            for (i, item) in arr.iter().enumerate() {
                visit(item, child_path(path, &i.to_string()));
            }
        }
        Value::Object(obj) => {
            for (k, v) in obj {
                visit(v, child_path(path, k));
            }
        }
        _ => {}
    }
}

/// The row of the block at `path`, open or folded.
fn block_start(rows: &[JsonRow], path: &str) -> Option<usize> {
    rows.iter().position(|row| {
        matches!(&row.kind, RowKind::Open { path: p, .. } | RowKind::Folded { path: p, .. } if p == path)
    })
}

/// Rows the block at row `start` spans: through its closing row when open,
/// itself alone when folded.
fn block_len(rows: &[JsonRow], start: usize) -> usize {
    let RowKind::Open { .. } = rows[start].kind else {
        return 1;
    };
    let depth = rows[start].depth;
    rows[start + 1..]
        .iter()
        .position(|row| row.depth == depth && matches!(row.kind, RowKind::Close { .. }))
        .map_or(1, |close| close + 2)
}

/// Folds or unfolds the block at `path` and flattens `value` into `rows`
/// again. Says which rows changed: (first, count before, count after).
pub(crate) fn toggle_fold(
    value: &Value,
    collapsed: &mut HashSet<String>,
    path: String,
    rows: &mut Vec<JsonRow>,
) -> Option<(usize, usize, usize)> {
    let start = block_start(rows, &path);
    let old = start.map(|start| block_len(rows, start));
    if !collapsed.remove(&path) {
        collapsed.insert(path);
    }
    rows.clear();
    flatten_json(value, collapsed, rows);
    let start = start?;
    Some((start, old?, block_len(rows, start)))
}

/// A string value drawn on one row: quoted, its control chars spaces.
fn str_val(s: &str) -> PrimVal {
    let shown = without_controls(s);
    let raw = matches!(shown, std::borrow::Cow::Owned(_)).then(|| s.into());
    PrimVal::Str {
        display: format!("\"{shown}\"").into(),
        raw,
    }
}

/// Builds the rows of one document, sharing each distinct key between the
/// rows that show it.
struct Flatten<'a> {
    collapsed: &'a HashSet<String>,
    rows: &'a mut Vec<JsonRow>,
    keys: HashSet<Arc<str>>,
}

impl Flatten<'_> {
    fn key(&mut self, key: &str) -> Arc<str> {
        if let Some(shared) = self.keys.get(key) {
            return shared.clone();
        }
        let shared: Arc<str> = key.into();
        self.keys.insert(shared.clone());
        shared
    }

    fn push(&mut self, depth: usize, kind: RowKind) {
        self.rows.push(JsonRow { depth, kind });
    }

    fn value(&mut self, value: &Value, depth: usize, key: Option<Arc<str>>, path: &str) {
        let val = match value {
            Value::Null => PrimVal::Null,
            Value::Bool(b) => PrimVal::Bool(*b),
            Value::Number(n) => PrimVal::Num(SharedString::new(n.to_string())),
            Value::String(s) => str_val(s),
            Value::Array(arr) if arr.is_empty() => PrimVal::EmptyArr,
            Value::Object(obj) if obj.is_empty() => PrimVal::EmptyObj,
            Value::Array(_) | Value::Object(_) => return self.block(value, depth, key, path),
        };
        self.push(depth, RowKind::Leaf { key, val });
    }

    fn block(&mut self, value: &Value, depth: usize, key: Option<Arc<str>>, path: &str) {
        let (arr, count) = match value {
            Value::Array(items) => (true, items.len()),
            Value::Object(obj) => (false, obj.len()),
            _ => return,
        };
        let path_owned = path.to_string();
        if self.collapsed.contains(path) {
            let kind = RowKind::Folded {
                key,
                arr,
                count,
                path: path_owned,
            };
            return self.push(depth, kind);
        }
        let kind = RowKind::Open {
            key,
            arr,
            path: path_owned,
        };
        self.push(depth, kind);
        match value {
            Value::Array(items) => {
                for (i, item) in items.iter().enumerate() {
                    self.value(item, depth + 1, None, &child_path(path, &i.to_string()));
                }
            }
            Value::Object(obj) => {
                for (k, v) in obj {
                    let key = self.key(k);
                    self.value(v, depth + 1, Some(key), &child_path(path, k));
                }
            }
            _ => {}
        }
        self.push(depth, RowKind::Close { arr });
    }
}

/// Appends the rows `value` draws to `rows`, so a virtual list can render
/// any slice of a large document. A block whose path is in `collapsed` is
/// one `Folded` row.
pub fn flatten_json(value: &Value, collapsed: &HashSet<String>, rows: &mut Vec<JsonRow>) {
    // Sized up front: grown by doubling, a million rows would keep up to
    // as many again unused. Folds only make the count smaller.
    rows.reserve(row_count(value));
    let mut flatten = Flatten {
        collapsed,
        rows,
        keys: HashSet::new(),
    };
    flatten.value(value, 0, None, "");
    flatten.rows.shrink_to_fit();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows_of(value: &Value, collapsed: &HashSet<String>) -> Vec<JsonRow> {
        let mut rows = Vec::new();
        flatten_json(value, collapsed, &mut rows);
        rows
    }

    fn fold_path(row: &JsonRow) -> Option<&str> {
        match &row.kind {
            RowKind::Open { path, .. } | RowKind::Folded { path, .. } => Some(path),
            _ => None,
        }
    }

    // FIXED: a key holding "/" built the same fold path as two nested keys,
    // so folding {"a/b": ..} folded {"a": {"b": ..}} too.
    #[test]
    fn a_key_with_a_slash_folds_only_its_own_block() {
        let value = serde_json::json!({ "a/b": { "x": 1 }, "a": { "b": { "y": 2 } } });
        let paths: Vec<String> = rows_of(&value, &HashSet::new())
            .iter()
            .filter_map(fold_path)
            .map(str::to_string)
            .collect();
        let unique: HashSet<&String> = paths.iter().collect();
        assert_eq!(unique.len(), paths.len(), "{paths:?}");
    }

    // FIXED: every row of a large document carried its own path, key and
    // two copies of its string, so a 19 MB response's 1.35 million rows
    // held about 260 MB. A leaf's path is now derived from its block.
    #[test]
    fn rows_are_small_and_a_leaf_path_comes_from_its_block() {
        assert!(std::mem::size_of::<JsonRow>() <= 72);

        let value = serde_json::json!({ "a": [1, { "b": "x\ny" }], "c/d": null });
        let rows = rows_of(&value, &HashSet::new());
        let paths: Vec<String> = (0..rows.len())
            .filter(|&i| matches!(rows[i].kind, RowKind::Leaf { .. }))
            .map(|i| row_path(&rows, i))
            .collect();
        assert_eq!(paths, ["/a/0", "/a/1/b", "/c~1d"]);
        assert_eq!(
            row_path(&rows_of(&serde_json::json!(7), &HashSet::new()), 0),
            ""
        );
    }

    // FIXED: keys were drawn raw, so a newline or tab in a key broke the row
    // the way string values were already kept from doing. Copying still
    // yields the key itself.
    #[test]
    fn a_control_char_in_a_key_is_drawn_as_a_space() {
        let value = serde_json::json!({ "a\nb": 1 });
        let rows = rows_of(&value, &HashSet::new());
        assert_eq!(super::super::row_line_text(&rows[1]), "\"a b\": 1");
        let RowKind::Leaf { key, .. } = &rows[1].kind else {
            panic!("the second row is the leaf");
        };
        assert_eq!(key.as_deref(), Some("a\nb"));
    }
}
