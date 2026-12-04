use base64::Engine;
use base64::engine::general_purpose::STANDARD;

/// Path every Engine.IO server listens on unless told otherwise.
const SOCKETIO_PATH: &str = "/socket.io";
/// Query parameters the client needs on the upgrade, with their values.
const ENGINEIO_QUERY: [(&str, &str); 2] = [("EIO", "4"), ("transport", "websocket")];

/// `url` with an `http`/`https` scheme swapped for `ws`/`wss`, any case.
fn ws_scheme(url: &str) -> String {
    for (from, to) in [("https://", "wss://"), ("http://", "ws://")] {
        if url
            .get(..from.len())
            .is_some_and(|p| p.eq_ignore_ascii_case(from))
        {
            return format!("{to}{}", &url[from.len()..]);
        }
    }
    url.to_string()
}

/// Convert a base URL (http/https) to the Engine.IO WebSocket endpoint. The
/// Socket.IO path is added unless the URL already names it, and a user's
/// query parameters stay, with the Engine.IO ones added when missing.
pub(super) fn build_ws_url(base_url: &str) -> String {
    let (path, query) = base_url
        .trim()
        .split_once('?')
        .unwrap_or((base_url.trim(), ""));
    let path = ws_scheme(path.trim_end_matches('/'));
    let path = if path.contains(SOCKETIO_PATH) {
        path
    } else {
        format!("{path}{SOCKETIO_PATH}")
    };
    let mut params: Vec<String> = query
        .split('&')
        .filter(|p| !p.is_empty())
        .map(str::to_string)
        .collect();
    for (key, value) in ENGINEIO_QUERY {
        if !params.iter().any(|p| p.split('=').next() == Some(key)) {
            params.push(format!("{key}={value}"));
        }
    }
    format!("{path}/?{}", params.join("&"))
}

/// `namespace` with the leading slash a CONNECT needs; blank means the
/// default namespace.
pub(super) fn normalize_namespace(namespace: &str) -> String {
    let ns = namespace.trim();
    if ns.starts_with('/') {
        ns.to_string()
    } else {
        format!("/{ns}")
    }
}

/// Parse the CONNECT auth text. Socket.IO servers reject any auth payload
/// that is not an object, so that is checked here rather than on the wire.
pub(super) fn parse_auth(raw: Option<&str>) -> Result<Option<serde_json::Value>, String> {
    let Some(raw) = raw else {
        return Ok(None);
    };
    let value: serde_json::Value =
        serde_json::from_str(raw).map_err(|e| format!("Invalid auth JSON: {e}"))?;
    if !value.is_object() {
        return Err("Auth must be a JSON object".to_string());
    }
    Ok(Some(value))
}

/// Encode a Socket.IO CONNECT packet for a namespace, with its auth object.
pub(super) fn encode_sio_connect(namespace: &str, auth: Option<&serde_json::Value>) -> String {
    let auth = auth.map(|a| a.to_string()).unwrap_or_default();
    if namespace == "/" {
        format!("0{auth}")
    } else {
        format!("0{namespace},{auth}")
    }
}

/// Encode a Socket.IO DISCONNECT packet for a namespace.
pub(super) fn encode_sio_disconnect(namespace: &str) -> String {
    if namespace == "/" {
        "1".to_string()
    } else {
        format!("1{namespace},")
    }
}

/// Render `s` as a JSON string literal, escaping quotes, backslashes and
/// control characters.
fn json_string(s: &str) -> String {
    serde_json::Value::String(s.to_string()).to_string()
}

/// Encode a Socket.IO EVENT packet (type 2).
///
/// A blank `payload` encodes an event with no argument (`["name"]`); emitting
/// `["name",]` instead would be malformed JSON and servers drop the connection.
/// A payload that is not valid JSON is sent as a JSON string argument, which is
/// what typing a bare word into the payload box means; splicing it in raw would
/// produce a malformed frame the server silently drops.
pub(super) fn encode_sio_event(
    namespace: &str,
    event_name: &str,
    payload: &str,
    ack_id: Option<u32>,
) -> String {
    let trimmed = payload.trim();
    let data = if trimmed.is_empty() {
        format!("[{}]", json_string(event_name))
    } else {
        let arg = if serde_json::from_str::<serde_json::Value>(trimmed).is_ok() {
            trimmed.to_string()
        } else {
            json_string(trimmed)
        };
        format!("[{},{}]", json_string(event_name), arg)
    };
    let ack_str = ack_id.map(|id| id.to_string()).unwrap_or_default();
    if namespace == "/" {
        format!("2{}{}", ack_str, data)
    } else {
        format!("2{},{}{}", namespace, ack_str, data)
    }
}

/// Return (eio_type_char, rest) for an Engine.IO raw message.
pub(super) fn parse_eio_type(raw: &str) -> Option<(char, &str)> {
    let c = raw.chars().next()?;
    Some((c, &raw[c.len_utf8()..]))
}

/// Parse a Socket.IO packet. Returns (ptype, namespace, ack_id, data_slice).
pub(super) fn parse_sio_header(raw: &str) -> Option<(u8, String, Option<u32>, &str)> {
    let ptype = raw.chars().next()?.to_digit(10)? as u8;
    let rest = &raw[1..];

    let (namespace, after_ns) = if rest.starts_with('/') {
        // Namespace ends at ',' or (for DISCONNECT) at end of string
        if let Some(pos) = rest.find(',') {
            (rest[..pos].to_string(), &rest[pos + 1..])
        } else {
            (rest.to_string(), "")
        }
    } else {
        ("/".to_string(), rest)
    };

    // Optional ack id: leading digits before the first non-digit (e.g. '[')
    let digit_end = after_ns
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(after_ns.len());
    let (ack_id, data) = if digit_end > 0 {
        (
            after_ns[..digit_end].parse::<u32>().ok(),
            &after_ns[digit_end..],
        )
    } else {
        (None, after_ns)
    };

    Some((ptype, namespace, ack_id, data))
}

/// Extract (event_name, payload) from a Socket.IO event JSON array.
pub(super) fn parse_event_array(json: &str) -> Option<(String, String)> {
    let arr: serde_json::Value = serde_json::from_str(json).ok()?;
    let arr = arr.as_array()?;
    let name = arr.first()?.as_str()?.to_string();
    let payload = match &arr[1..] {
        [] => "null".to_string(),
        [one] => one.to_string(),
        many => serde_json::Value::Array(many.to_vec()).to_string(),
    };
    Some((name, payload))
}

/// Split a BINARY_EVENT or BINARY_ACK packet (`51-["evt",...]`) into its
/// attachment count and the same packet without the count, which then
/// parses like any other. `None` for any other packet type.
pub(super) fn split_attachments(raw: &str) -> Option<(usize, String)> {
    let ptype = raw.get(..1).filter(|t| *t == "5" || *t == "6")?;
    let rest = &raw[1..];
    let (count, after) = rest.split_once('-')?;
    Some((count.parse().ok()?, format!("{ptype}{after}")))
}

/// Swap every `{"_placeholder":true,"num":n}` in `data` for attachment `n`
/// as a base64 string, so the event shows as plain JSON.
pub(super) fn fill_placeholders(data: &str, attachments: &[Vec<u8>]) -> String {
    fn fill(value: &mut serde_json::Value, attachments: &[Vec<u8>]) {
        let num = value
            .get("_placeholder")
            .and_then(|_| value.get("num"))
            .and_then(serde_json::Value::as_u64)
            .and_then(|n| usize::try_from(n).ok());
        if let Some(bytes) = num.and_then(|n| attachments.get(n)) {
            *value = serde_json::Value::String(STANDARD.encode(bytes));
            return;
        }
        match value {
            serde_json::Value::Array(items) => items.iter_mut().for_each(|v| fill(v, attachments)),
            serde_json::Value::Object(map) => map.values_mut().for_each(|v| fill(v, attachments)),
            _ => {}
        }
    }
    let Ok(mut value) = serde_json::from_str::<serde_json::Value>(data) else {
        return data.to_string();
    };
    fill(&mut value, attachments);
    value.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Inputs a hostile or buggy server could put on the wire. No codec
    /// function may panic on any of them - a panic in the reader task would
    /// take down the whole app, not just the connection.
    const ADVERSARIAL: &[&str] = &[
        "",
        "4",
        "42",
        "2",
        "2/",
        "2/,",
        "2/admin",
        "2/admin,",
        "2/admin,7",
        "42[",
        "42[\"unterminated",
        "2[\"a\",{\"b\":]",
        "9999999999999999999999[\"x\"]",
        "2/admin,99999999999999999999[\"x\"]",
        "\u{1f600}",
        "2\u{1f600}",
        "4\u{feff}0",
        "2/日本語,[\"イベント\",{\"k\":\"値\"}]",
        "٤2[\"x\"]",
        "-1[\"x\"]",
        "2[]",
        "2[null]",
        "2[123]",
        "2{\"not\":\"an array\"}",
        "\n\r\0",
    ];

    #[test]
    fn codec_never_panics_on_adversarial_input() {
        for raw in ADVERSARIAL {
            let _ = parse_eio_type(raw);
            let _ = parse_sio_header(raw);
            let _ = parse_event_array(raw);
            let _ = build_ws_url(raw);
            let _ = encode_sio_event(raw, raw, raw, Some(7));
            let _ = encode_sio_connect(raw, None);
            let _ = encode_sio_disconnect(raw);
            let _ = normalize_namespace(raw);
            let _ = parse_auth(Some(raw));
        }
    }

    /// Truncating a valid frame at every byte boundary must never panic and
    /// must never mis-slice a multi-byte character.
    #[test]
    fn parsing_truncated_frames_never_panics() {
        let full = "42/日本,7[\"イベント\",{\"k\":\"値\"}]";
        for end in 0..=full.len() {
            if !full.is_char_boundary(end) {
                continue;
            }
            let partial = &full[..end];
            let _ = parse_eio_type(partial);
            let _ = parse_sio_header(partial);
        }
    }

    // ── build_ws_url ─────────────────────────────────────────────────────────

    #[test]
    fn build_ws_url_keeps_path_and_appends_engineio_query() {
        assert_eq!(
            build_ws_url("http://localhost:3000/base"),
            "ws://localhost:3000/base/socket.io/?EIO=4&transport=websocket"
        );
    }

    #[test]
    fn build_ws_url_leaves_explicit_socketio_path_alone() {
        let explicit = "wss://example.com/socket.io/?EIO=4&transport=websocket";
        assert_eq!(build_ws_url(explicit), explicit);
    }

    /// REGRESSION: a query on the base URL ended up before the appended
    /// path, and an explicit `/socket.io/` path lost the EIO query.
    #[test]
    fn build_ws_url_keeps_user_query_and_adds_engineio_query() {
        assert_eq!(
            build_ws_url("https://h.io/app?token=t"),
            "wss://h.io/app/socket.io/?token=t&EIO=4&transport=websocket"
        );
        assert_eq!(
            build_ws_url("http://h.io/socket.io/"),
            "ws://h.io/socket.io/?EIO=4&transport=websocket"
        );
    }

    // ── encode ───────────────────────────────────────────────────────────────

    #[test]
    fn encode_connect_default_and_custom_namespace() {
        assert_eq!(encode_sio_connect("/", None), "0");
        assert_eq!(encode_sio_connect("/admin", None), "0/admin,");
    }

    /// The event name is embedded in a hand-built JSON string, so quotes and
    /// backslashes must be escaped or the frame is unparsable.
    #[test]
    fn encode_event_escapes_name() {
        let frame = encode_sio_event("/", r#"we"ird\name"#, "1", None);
        assert_eq!(frame, r#"2["we\"ird\\name",1]"#);
        assert!(serde_json::from_str::<serde_json::Value>(&frame[1..]).is_ok());
    }

    /// An empty payload (the user left the payload box blank) must produce a
    /// zero-argument event, not the malformed `["evt",]`.
    #[test]
    fn encode_event_with_blank_payload_is_valid_json() {
        for blank in ["", "   ", "\n"] {
            let frame = encode_sio_event("/", "evt", blank, None);
            assert_eq!(frame, r#"2["evt"]"#);
            let parsed: serde_json::Value =
                serde_json::from_str(&frame[1..]).expect("frame data must be valid JSON");
            assert_eq!(parsed, serde_json::json!(["evt"]));
        }
    }

    #[test]
    fn encode_event_with_blank_payload_keeps_namespace_and_ack() {
        assert_eq!(
            encode_sio_event("/admin", "evt", "", Some(3)),
            r#"2/admin,3["evt"]"#
        );
    }

    /// REGRESSION: a payload that is not valid JSON used to be spliced into the
    /// frame unchanged, producing a malformed packet (`2["evt",hello]`) that a
    /// Socket.IO server rejects, usually by closing the connection with no
    /// visible error.
    ///
    /// FIXED: a non-JSON payload is now encoded as a JSON string argument, so
    /// the frame is always parseable and a bare word arrives as that word.
    #[test]
    fn encode_event_with_non_json_payload_should_not_produce_malformed_frame() {
        let frame = encode_sio_event("/", "evt", "hello", None);
        serde_json::from_str::<serde_json::Value>(&frame[1..])
            .expect("frame data must be valid JSON");
        assert_eq!(frame, r#"2["evt","hello"]"#);
    }

    /// Every payload a user can type must produce a parseable frame, and a
    /// non-JSON one must survive the round trip as the string it looked like.
    #[test]
    fn encode_event_quotes_non_json_payloads_and_preserves_json_ones() {
        let cases = [
            ("hello", r#""hello""#),
            ("he said \"hi\"", r#""he said \"hi\"""#),
            ("{unclosed", r#""{unclosed""#),
            ("2026-07-26", r#""2026-07-26""#),
            ("日本 🎉", r#""日本 🎉""#),
            // Valid JSON of every shape is passed through untouched.
            ("42", "42"),
            ("null", "null"),
            ("true", "true"),
            (r#""already a string""#, r#""already a string""#),
            (r#"{"a":1}"#, r#"{"a":1}"#),
            ("[1,2,3]", "[1,2,3]"),
        ];
        for (payload, expected_arg) in cases {
            let frame = encode_sio_event("/", "evt", payload, None);
            assert_eq!(frame, format!(r#"2["evt",{}]"#, expected_arg));
            let (name, parsed) = parse_event_array(&frame[1..]).expect("event array parses");
            assert_eq!(name, "evt");
            assert_eq!(
                serde_json::from_str::<serde_json::Value>(&parsed).expect("payload JSON"),
                serde_json::from_str::<serde_json::Value>(expected_arg).expect("payload JSON"),
            );
        }
    }

    // ── round-trip ───────────────────────────────────────────────────────────

    #[test]
    fn event_round_trips_through_header_and_array_parsers() {
        let cases: [(&str, &str, &str, Option<u32>); 4] = [
            ("/", "chat", r#"{"msg":"hi"}"#, None),
            ("/admin", "kick", r#""user1""#, Some(5)),
            ("/", "unicode", r#"{"t":"héllo — 日本 🎉"}"#, Some(0)),
            ("/ns", "with,comma", r#"[1,2,3]"#, Some(4_294_967_295)),
        ];
        for (ns, name, payload, ack) in cases {
            let frame = encode_sio_event(ns, name, payload, ack);
            let (ptype, parsed_ns, parsed_ack, data) =
                parse_sio_header(&frame).expect("header parses");
            assert_eq!(ptype, 2, "frame: {frame}");
            assert_eq!(parsed_ns, ns, "frame: {frame}");
            assert_eq!(parsed_ack, ack, "frame: {frame}");

            let (parsed_name, parsed_payload) =
                parse_event_array(data).expect("event array parses");
            assert_eq!(parsed_name, name, "frame: {frame}");
            assert_eq!(
                serde_json::from_str::<serde_json::Value>(&parsed_payload).expect("payload JSON"),
                serde_json::from_str::<serde_json::Value>(payload).expect("payload JSON"),
                "frame: {frame}"
            );
        }
    }

    // ── parse_eio_type ───────────────────────────────────────────────────────

    #[test]
    fn parse_eio_type_splits_first_char() {
        assert_eq!(parse_eio_type("4hello"), Some(('4', "hello")));
        assert_eq!(parse_eio_type("2"), Some(('2', "")));
        assert_eq!(parse_eio_type(""), None);
    }

    /// The split must be by character, not byte, or a multi-byte leading
    /// character would slice mid-codepoint.
    #[test]
    fn parse_eio_type_handles_multibyte_leading_char() {
        assert_eq!(parse_eio_type("é4"), Some(('é', "4")));
    }

    // ── parse_sio_header ─────────────────────────────────────────────────────

    #[test]
    fn parse_sio_header_rejects_non_digit_packet_type() {
        assert_eq!(parse_sio_header(""), None);
        assert_eq!(parse_sio_header("x[\"a\"]"), None);
        assert_eq!(parse_sio_header("٤[\"a\"]"), None);
    }

    #[test]
    fn parse_sio_header_disconnect_namespace_without_comma() {
        let (ptype, ns, ack, data) = parse_sio_header("1/admin").expect("parses");
        assert_eq!((ptype, ns.as_str(), ack, data), (1, "/admin", None, ""));
    }

    #[test]
    fn parse_sio_header_connect_payload_is_not_read_as_ack() {
        let (ptype, ns, ack, data) = parse_sio_header(r#"0{"sid":"abc"}"#).expect("parses");
        assert_eq!(ptype, 0);
        assert_eq!(ns, "/");
        assert_eq!(ack, None);
        assert_eq!(data, r#"{"sid":"abc"}"#);
    }

    /// An ack id too large for `u32` must degrade to "no ack id" rather than
    /// panicking or swallowing the payload.
    #[test]
    fn parse_sio_header_overflowing_ack_id_is_dropped_not_fatal() {
        let (ptype, ns, ack, data) =
            parse_sio_header("299999999999999999999[\"x\"]").expect("parses");
        assert_eq!(ptype, 2);
        assert_eq!(ns, "/");
        assert_eq!(ack, None);
        assert_eq!(data, "[\"x\"]");
    }

    // ── parse_event_array ────────────────────────────────────────────────────

    #[test]
    fn parse_event_array_rejects_malformed_and_wrong_shapes() {
        assert_eq!(parse_event_array(""), None);
        assert_eq!(parse_event_array("["), None);
        assert_eq!(parse_event_array("[]"), None);
        assert_eq!(
            parse_event_array("[123]"),
            None,
            "event name must be a string"
        );
        assert_eq!(parse_event_array("[null,1]"), None);
        assert_eq!(parse_event_array(r#"{"a":1}"#), None, "not an array");
    }

    /// REGRESSION: every argument after the first was dropped. One argument
    /// is still shown bare; several are shown as their JSON array.
    #[test]
    fn parse_event_array_keeps_every_argument() {
        let (name, payload) = parse_event_array(r#"["evt",{"a":1},"extra"]"#).expect("parses");
        assert_eq!(name, "evt");
        assert_eq!(payload, r#"[{"a":1},"extra"]"#);
        let (_, single) = parse_event_array(r#"["evt",{"a":1}]"#).expect("parses");
        assert_eq!(single, r#"{"a":1}"#);
        let (_, none) = parse_event_array(r#"["ping"]"#).expect("parses");
        assert_eq!(none, "null");
    }

    #[test]
    fn parse_event_array_preserves_unicode() {
        let (name, payload) = parse_event_array(r#"["イベント","héllo 🎉"]"#).expect("parses");
        assert_eq!(name, "イベント");
        assert_eq!(payload, r#""héllo 🎉""#);
    }
}
