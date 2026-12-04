//! Splits a .bru file into blocks and reads their `key: value` lines.

use http_parser::KeyValue;

/// First value for `key` among a block's lines.
pub(super) fn find_value(lines: &[String], key: &str) -> Option<String> {
    lines
        .iter()
        .filter_map(|l| split_kv(l))
        .find_map(|(k, v)| (k == key).then_some(v))
}

pub(super) fn auth_header(value: String) -> KeyValue {
    KeyValue {
        key: "Authorization".to_string(),
        value,
        enabled: true,
    }
}

/// Collect `key: value` lines, honouring Bruno's `~` disabled-entry prefix.
pub(super) fn collect_kv(lines: &[String], out: &mut Vec<KeyValue>) {
    for line in lines {
        if let Some((k, v)) = split_kv(line) {
            out.push(KeyValue {
                key: k.trim_start_matches('~').to_string(),
                value: v,
                enabled: !k.starts_with('~'),
            });
        }
    }
}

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
            '\'' | '"' | '`' => {
                if quote == Some(c) {
                    quote = None;
                } else if quote.is_none() {
                    quote = Some(c);
                }
            }
            '{' if quote.is_none() => opens += 1,
            '}' if quote.is_none() => closes += 1,
            _ => {}
        }
    }
    (opens, closes)
}

pub(super) fn parse_blocks(content: &str) -> Vec<(String, Vec<String>)> {
    let mut blocks: Vec<(String, Vec<String>)> = Vec::new();
    let mut current_name: Option<String> = None;
    let mut current_lines: Vec<String> = Vec::new();
    let mut depth = 0i32;

    for line in content.lines() {
        let trimmed = line.trim();

        if current_name.is_none() {
            // Block opener: "blockname {" (Bruno identifiers never contain spaces other than before `{`)
            if let Some(block_name) = trimmed.strip_suffix('{').map(|s| s.trim().to_string())
                && !block_name.is_empty()
                && !block_name.contains(' ')
            // guard against JS lines like "if (x) {"
            {
                current_name = Some(block_name);
                current_lines.clear();
                depth = 1;
            }
        } else {
            let (opens, closes) = count_unquoted_braces(line);
            depth += opens - closes;

            if depth <= 0 {
                // Block closed (the closing `}` may have been on this line)
                blocks.push((current_name.take().unwrap(), current_lines.clone()));
                current_lines.clear();
                depth = 0;
            } else {
                current_lines.push(line.to_string());
            }
        }
    }

    // A block left open at EOF (truncated file, or a missing closing brace)
    // must still be emitted - dropping it silently loses whatever it held.
    if let Some(name) = current_name.take() {
        blocks.push((name, current_lines));
    }

    blocks
}

/// Split `key: value` on the first colon. Skips blank lines and `#` comments.
pub(super) fn split_kv(line: &str) -> Option<(String, String)> {
    let trimmed = line.trim();
    if trimmed.is_empty() || trimmed.starts_with('#') {
        return None;
    }
    let (k, v) = trimmed.split_once(':')?;
    Some((k.trim().to_string(), v.trim().to_string()))
}
