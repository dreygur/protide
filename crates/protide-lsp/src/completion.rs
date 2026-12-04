use crate::symbols::utf16_offset_to_byte_offset;
use http_parser::{HttpMethod, set_variable};
use tower_lsp::lsp_types::*;

const ANNOTATION_START: &str = "# @";
const PROTOCOL_PREFIX: &str = "# @protocol";
const DEPENDS_PREFIX: &str = "# @depends";
const VAR_OPEN: &str = "{{";
const VAR_CLOSE: &str = "}}";
/// The header whose values `CONTENT_TYPES` completes, lowercased.
const CONTENT_TYPE_KEY: &str = "content-type:";
/// Values `@protocol` accepts, as the parser spells them.
const PROTOCOLS: [&str; 6] = ["http", "graphql", "websocket", "grpc", "trpc", "socketio"];
const CONTENT_TYPES: [&str; 4] = [
    "application/json",
    "application/x-www-form-urlencoded",
    "multipart/form-data",
    "text/plain",
];
/// Common headers and an example value shown beside each.
const HEADER_NAMES: [(&str, &str); 6] = [
    ("Content-Type", "application/json"),
    ("Authorization", "Bearer <token>"),
    ("Accept", "application/json"),
    ("X-Request-ID", ""),
    ("X-API-Key", ""),
    ("Cache-Control", "no-cache"),
];

fn is_request_line(before: &str) -> bool {
    let upper = before.trim_start().to_uppercase();
    HttpMethod::ALL
        .iter()
        .map(HttpMethod::as_str)
        .any(|m| upper.starts_with(m) || m.starts_with(upper.trim()))
}

fn annotation_completions() -> Vec<CompletionItem> {
    [
        ("@name", "Name this request for chaining"),
        ("@description", "Description for people reading the request"),
        (
            "@protocol",
            "Override protocol (http|graphql|websocket|grpc|trpc|socketio)",
        ),
        (
            "@set",
            "Extract response value to variable: @set var = $.path",
        ),
        ("@depends", "Declare dependency on named request"),
        ("@proto", "Path to .proto file for gRPC"),
        ("@pre-script", "JavaScript run before the request is sent"),
        ("@post-script", "JavaScript run after the response arrives"),
        ("@tests", "JavaScript assertions on the response"),
        (
            "@namespace",
            "Socket.IO namespace; the first is the connection's own, later ones are extra",
        ),
        ("@event", "Socket.IO event Emit sends"),
        ("@ack", "Socket.IO: ask the server to acknowledge each emit"),
        ("@room", "Socket.IO room joined after connecting"),
        (
            "@join-event",
            "Socket.IO event that joins a room (default join)",
        ),
        (
            "@leave-event",
            "Socket.IO event that leaves a room (default leave)",
        ),
        ("@auth", "Socket.IO CONNECT auth JSON object, on one line"),
    ]
    .iter()
    .map(|(label, detail)| CompletionItem {
        label: label.to_string(),
        kind: Some(CompletionItemKind::KEYWORD),
        detail: Some(detail.to_string()),
        ..Default::default()
    })
    .collect()
}

fn protocol_value_completions() -> Vec<CompletionItem> {
    PROTOCOLS
        .iter()
        .map(|v| CompletionItem {
            label: v.to_string(),
            kind: Some(CompletionItemKind::ENUM_MEMBER),
            ..Default::default()
        })
        .collect()
}

fn depends_completions(content: &str) -> Vec<CompletionItem> {
    let Ok(requests) = http_parser::parse(content) else {
        return vec![];
    };
    requests
        .iter()
        .filter_map(|r| r.meta.name.as_deref())
        .map(|name| CompletionItem {
            label: name.to_string(),
            kind: Some(CompletionItemKind::REFERENCE),
            ..Default::default()
        })
        .collect()
}

fn variable_completions(content: &str) -> Vec<CompletionItem> {
    // Names an `@set` defines, then names already used as `{{name}}`.
    let mut vars: Vec<String> = Vec::new();
    for (name, _) in content.lines().filter_map(set_variable) {
        if !vars.iter().any(|v| v == name) {
            vars.push(name.to_string());
        }
    }
    let mut search = content;
    while let Some(open) = search.find(VAR_OPEN) {
        search = &search[open + VAR_OPEN.len()..];
        let Some(close) = search.find(VAR_CLOSE) else {
            break;
        };
        let name = search[..close].trim().to_string();
        if !name.is_empty() && !vars.contains(&name) {
            vars.push(name);
        }
        search = &search[close + VAR_CLOSE.len()..];
    }

    vars.into_iter()
        .map(|name| CompletionItem {
            label: format!("{{{{{}}}}}", name),
            insert_text: Some(name.clone()),
            kind: Some(CompletionItemKind::VARIABLE),
            detail: Some(format!("Variable: {name}")),
            ..Default::default()
        })
        .collect()
}

fn method_completions() -> Vec<CompletionItem> {
    HttpMethod::ALL
        .iter()
        .map(|m| CompletionItem {
            label: m.as_str().to_string(),
            kind: Some(CompletionItemKind::KEYWORD),
            ..Default::default()
        })
        .collect()
}

fn header_name_completions() -> Vec<CompletionItem> {
    HEADER_NAMES
        .iter()
        .map(|(name, value)| CompletionItem {
            label: format!("{name}: {value}"),
            kind: Some(CompletionItemKind::PROPERTY),
            insert_text: Some(format!("{name}: ")),
            ..Default::default()
        })
        .collect()
}

fn header_value_completions(line: &str) -> Vec<CompletionItem> {
    if !line.to_lowercase().contains(CONTENT_TYPE_KEY) {
        return vec![];
    }
    CONTENT_TYPES
        .iter()
        .map(|v| CompletionItem {
            label: v.to_string(),
            kind: Some(CompletionItemKind::VALUE),
            ..Default::default()
        })
        .collect()
}

/// Completions at `pos`: annotation keywords and values, variables, methods,
/// header names and values, depending on what precedes the cursor.
pub(crate) fn complete(content: &str, pos: Position) -> Vec<CompletionItem> {
    let line = content.lines().nth(pos.line as usize).unwrap_or("");
    // `pos.character` counts UTF-16 units, not bytes: slicing the UTF-8 line
    // with it directly panics once a multibyte character precedes the cursor.
    let before = &line[..utf16_offset_to_byte_offset(line, pos.character as usize)];
    let trimmed = before.trim_start();

    if trimmed.starts_with(PROTOCOL_PREFIX) && trimmed.len() > PROTOCOL_PREFIX.len() {
        return protocol_value_completions();
    }
    if trimmed.starts_with(DEPENDS_PREFIX) && trimmed.len() > DEPENDS_PREFIX.len() {
        return depends_completions(content);
    }
    if trimmed.starts_with(ANNOTATION_START) {
        return annotation_completions();
    }
    if let Some(open) = before.rfind(VAR_OPEN)
        && !before[open..].contains(VAR_CLOSE)
    {
        return variable_completions(content);
    }
    if is_request_line(before) {
        return method_completions();
    }
    if before.contains(':') {
        return header_value_completions(before);
    }
    if !before.contains(' ') && !before.starts_with('#') {
        return header_name_completions();
    }
    vec![]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn labels(items: &[CompletionItem]) -> Vec<&str> {
        items.iter().map(|i| i.label.as_str()).collect()
    }

    fn pos(line: u32, character: u32) -> Position {
        Position { line, character }
    }

    #[test]
    fn annotation_prefix_offers_annotation_keywords() {
        let items = complete("# @\n", pos(0, 3));
        assert!(labels(&items).contains(&"@name"));
        assert!(labels(&items).contains(&"@depends"));
        assert!(
            items
                .iter()
                .all(|i| i.kind == Some(CompletionItemKind::KEYWORD))
        );
    }

    #[test]
    fn annotation_prefix_offers_the_socketio_annotations() {
        let items = complete("# @\n", pos(0, 3));
        let labels = labels(&items);
        for label in [
            "@namespace",
            "@event",
            "@ack",
            "@room",
            "@join-event",
            "@leave-event",
            "@auth",
        ] {
            assert!(labels.contains(&label), "{label} missing");
        }
    }

    /// FIXED: the script markers had neither completion nor hover.
    #[test]
    fn script_markers_are_completed_and_documented() {
        let items = complete("# @\n", pos(0, 3));
        for marker in ["@pre-script", "@post-script", "@tests"] {
            assert!(labels(&items).contains(&marker), "{marker} missing");
            let hover = crate::hover::hover_at(&format!("# {marker}\n"), pos(0, 4));
            assert!(hover.is_some(), "{marker} has no hover");
        }
    }

    #[test]
    fn protocol_annotation_offers_protocol_values_not_annotations() {
        let items = complete("# @protocol \n", pos(0, 12));
        let labels = labels(&items);
        assert!(labels.contains(&"graphql"));
        assert!(labels.contains(&"socketio"));
        assert!(!labels.contains(&"@name"));
    }

    #[test]
    fn depends_annotation_offers_names_declared_in_the_document() {
        let content = "\
# @name Login
POST https://example.com/login

###
# @depends \nGET https://example.com/me
";
        let items = complete(content, pos(4, 11));
        assert_eq!(labels(&items), vec!["Login"]);
    }

    #[test]
    fn depends_annotation_on_unparseable_content_yields_nothing_rather_than_panicking() {
        assert!(complete("# @depends x\nnot a request\n", pos(0, 12)).is_empty());
    }

    #[test]
    fn open_braces_offer_variables_from_set_and_from_other_usages() {
        let content = "\
# @set token = $.token
GET https://example.com/a?x={{other}}
GET https://example.com/b?y={{
";
        let items = complete(content, pos(2, 30));
        let labels = labels(&items);
        assert!(labels.contains(&"{{token}}"), "got {labels:?}");
        assert!(labels.contains(&"{{other}}"), "got {labels:?}");
        // The inserted text is the bare name: the `{{` is already typed.
        let token = items.iter().find(|i| i.label == "{{token}}").unwrap();
        assert_eq!(token.insert_text.as_deref(), Some("token"));
    }

    #[test]
    fn closed_braces_do_not_trigger_variable_completion() {
        let items = complete("GET https://x.com?a={{id}}\n", pos(0, 26));
        assert!(!labels(&items).iter().any(|l| l.starts_with("{{")));
    }

    #[test]
    fn a_partial_method_offers_http_methods() {
        let items = complete("GE\n", pos(0, 2));
        assert!(labels(&items).contains(&"GET"));
        assert!(labels(&items).contains(&"OPTIONS"));
    }

    #[test]
    fn a_content_type_header_offers_media_types() {
        let items = complete("Content-Type: \n", pos(0, 14));
        assert!(labels(&items).contains(&"application/json"));
    }

    #[test]
    fn an_unknown_header_offers_no_values() {
        assert!(complete("X-Custom: \n", pos(0, 10)).is_empty());
    }

    #[test]
    fn a_bare_word_offers_common_header_names() {
        let items = complete("Cont\n", pos(0, 4));
        assert!(items.iter().any(|i| i.label.starts_with("Content-Type")));
        // Accepting the item must not type the example value again.
        let ct = items
            .iter()
            .find(|i| i.label.starts_with("Content-Type"))
            .unwrap();
        assert_eq!(ct.insert_text.as_deref(), Some("Content-Type: "));
    }

    #[test]
    fn a_position_past_the_end_of_the_line_does_not_panic() {
        // Every branch must tolerate a character offset beyond the line.
        for line in [
            "# @",
            "# @protocol http",
            "GET https://example.com",
            "Content-Type: application/json",
            "",
        ] {
            let content = format!("{line}\n");
            let _ = complete(&content, pos(0, 9_999));
        }
    }

    #[test]
    fn a_position_past_the_end_of_the_document_does_not_panic() {
        let _ = complete("GET https://example.com\n", pos(500, 3));
    }

    #[test]
    fn a_multibyte_line_does_not_panic_at_any_offset() {
        // `pos.character` is a UTF-16 offset; slicing the UTF-8 line with it
        // directly would land inside a character and panic.
        let line = "GET https://例え.com/日本語?x={{id}}";
        let content = format!("{line}\n");
        let units = line.chars().map(char::len_utf16).sum::<usize>();
        for i in 0..=units + 3 {
            let _ = complete(&content, pos(0, i as u32));
        }
    }
}
