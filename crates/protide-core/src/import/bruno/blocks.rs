//! Splits a .bru file into blocks and reads their `key: value` lines.

use http_parser::KeyValue;

/// Bruno's prefix for a disabled entry.
const DISABLED: char = '~';

/// Split `key: value` on the first colon. Skips blank lines and `#` comments.
pub(super) fn split_kv(line: &str) -> Option<(String, String)> {
    let trimmed = line.trim();
    if trimmed.is_empty() || trimmed.starts_with('#') {
        return None;
    }
    let (k, v) = trimmed.split_once(':')?;
    Some((k.trim().to_string(), v.trim().to_string()))
}

/// First value for `key` among a block's lines.
pub(super) fn find_value(lines: &[String], key: &str) -> Option<String> {
    lines
        .iter()
        .filter_map(|l| split_kv(l))
        .find_map(|(k, v)| (k == key).then_some(v))
}

/// An enabled `Authorization` header with `value`.
pub(super) fn auth_header(value: String) -> KeyValue {
    KeyValue {
        key: "Authorization".to_string(),
        value,
        enabled: true,
    }
}

/// Collect `key: value` lines, keeping entries Bruno marks disabled with
/// `~` as disabled ones.
pub(super) fn collect_kv(lines: &[String], out: &mut Vec<KeyValue>) {
    for (k, v) in lines.iter().filter_map(|l| split_kv(l)) {
        out.push(KeyValue {
            key: k.trim_start_matches(DISABLED).to_string(),
            value: v,
            enabled: !k.starts_with(DISABLED),
        });
    }
}

/// Braces outside quotes on a line, as (opening, closing), so a script's
/// string literals do not end its block.
fn count_unquoted_braces(line: &str) -> (i32, i32) {
    let mut opens = 0i32;
    let mut closes = 0i32;
    let mut quote: Option<char> = None;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\\' if quote.is_some() => {
                chars.next();
            }
            '\'' | '"' | '`' if quote == Some(c) => quote = None,
            '\'' | '"' | '`' if quote.is_none() => quote = Some(c),
            '{' if quote.is_none() => opens += 1,
            '}' if quote.is_none() => closes += 1,
            _ => {}
        }
    }
    (opens, closes)
}

/// The block name a `name {` line opens. Bruno names hold no spaces, which
/// tells them apart from a JS line like `if (x) {`.
fn block_opener(trimmed: &str) -> Option<String> {
    let name = trimmed.strip_suffix('{')?.trim();
    (!name.is_empty() && !name.contains(' ')).then(|| name.to_string())
}

/// Every top level block as its name and inner lines, in file order.
pub(super) fn parse_blocks(content: &str) -> Vec<(String, Vec<String>)> {
    let mut blocks: Vec<(String, Vec<String>)> = Vec::new();
    let mut current_name: Option<String> = None;
    let mut current_lines: Vec<String> = Vec::new();
    let mut depth = 0i32;

    for line in content.lines() {
        let Some(name) = &current_name else {
            current_name = block_opener(line.trim());
            current_lines.clear();
            depth = 1;
            continue;
        };
        let (opens, closes) = count_unquoted_braces(line);
        depth += opens - closes;
        if depth > 0 {
            current_lines.push(line.to_string());
            continue;
        }
        // The block closed, possibly with content before `}` on this line
        blocks.push((name.clone(), std::mem::take(&mut current_lines)));
        current_name = None;
    }

    // A block left open at EOF (truncated file, or a missing closing brace)
    // must still be emitted: dropping it silently loses whatever it held.
    if let Some(name) = current_name {
        blocks.push((name, current_lines));
    }

    blocks
}
