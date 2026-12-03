use std::collections::HashSet;

use gpui::SharedString;
use serde_json::Value;

#[derive(Clone, Debug)]
pub enum PrimVal {
    Null,
    Bool(bool),
    /// Pre-formatted display string, e.g. "42.5". Raw value == display for numbers.
    Num(SharedString),
    /// `raw` is the original JSON string value (used for clipboard copy).
    /// `display` is pre-sanitized and quoted: `"\"hello world\""`.
    Str {
        raw: String,
        display: SharedString,
    },
    EmptyArr,
    EmptyObj,
}

#[derive(Clone, Debug)]
pub enum RowKind {
    Leaf {
        key: Option<String>,
        val: PrimVal,
        path: String,
    },
    Open {
        key: Option<String>,
        arr: bool,
        path: String,
    },
    Close {
        arr: bool,
    },
    Folded {
        key: Option<String>,
        arr: bool,
        count: usize,
        path: String,
    },
}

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
                visit(item, format!("{}/{}", path, i));
            }
        }
        Value::Object(obj) => {
            for (k, v) in obj {
                visit(v, format!("{}/{}", path, k));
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
    flatten_json(value, 0, None, "", collapsed, rows);
    let start = start?;
    Some((start, old?, block_len(rows, start)))
}

pub fn flatten_json(
    value: &Value,
    depth: usize,
    key: Option<String>,
    path: &str,
    collapsed: &HashSet<String>,
    rows: &mut Vec<JsonRow>,
) {
    let leaf_path = path.to_string();
    match value {
        Value::Null => rows.push(JsonRow {
            depth,
            kind: RowKind::Leaf {
                key,
                val: PrimVal::Null,
                path: leaf_path,
            },
        }),
        Value::Bool(b) => rows.push(JsonRow {
            depth,
            kind: RowKind::Leaf {
                key,
                val: PrimVal::Bool(*b),
                path: leaf_path,
            },
        }),
        Value::Number(n) => rows.push(JsonRow {
            depth,
            kind: RowKind::Leaf {
                key,
                val: PrimVal::Num(SharedString::new(n.to_string())),
                path: leaf_path,
            },
        }),
        Value::String(s) => {
            let san: String = s
                .chars()
                .map(|c| if c.is_control() { ' ' } else { c })
                .collect();
            let display = SharedString::new(format!("\"{}\"", san));
            rows.push(JsonRow {
                depth,
                kind: RowKind::Leaf {
                    key,
                    val: PrimVal::Str {
                        raw: s.clone(),
                        display,
                    },
                    path: leaf_path,
                },
            });
        }
        Value::Array(arr) if arr.is_empty() => {
            rows.push(JsonRow {
                depth,
                kind: RowKind::Leaf {
                    key,
                    val: PrimVal::EmptyArr,
                    path: leaf_path,
                },
            });
        }
        Value::Array(arr) => {
            let count = arr.len();
            let p = path.to_string();
            if collapsed.contains(path) {
                rows.push(JsonRow {
                    depth,
                    kind: RowKind::Folded {
                        key,
                        arr: true,
                        count,
                        path: p,
                    },
                });
                return;
            }
            rows.push(JsonRow {
                depth,
                kind: RowKind::Open {
                    key,
                    arr: true,
                    path: p,
                },
            });
            for (i, item) in arr.iter().enumerate() {
                flatten_json(
                    item,
                    depth + 1,
                    None,
                    &format!("{}/{}", path, i),
                    collapsed,
                    rows,
                );
            }
            rows.push(JsonRow {
                depth,
                kind: RowKind::Close { arr: true },
            });
        }
        Value::Object(obj) if obj.is_empty() => {
            rows.push(JsonRow {
                depth,
                kind: RowKind::Leaf {
                    key,
                    val: PrimVal::EmptyObj,
                    path: leaf_path,
                },
            });
        }
        Value::Object(obj) => {
            let count = obj.len();
            let p = path.to_string();
            if collapsed.contains(path) {
                rows.push(JsonRow {
                    depth,
                    kind: RowKind::Folded {
                        key,
                        arr: false,
                        count,
                        path: p,
                    },
                });
                return;
            }
            rows.push(JsonRow {
                depth,
                kind: RowKind::Open {
                    key,
                    arr: false,
                    path: p,
                },
            });
            for (k, v) in obj {
                flatten_json(
                    v,
                    depth + 1,
                    Some(k.clone()),
                    &format!("{}/{}", path, k),
                    collapsed,
                    rows,
                );
            }
            rows.push(JsonRow {
                depth,
                kind: RowKind::Close { arr: false },
            });
        }
    }
}
