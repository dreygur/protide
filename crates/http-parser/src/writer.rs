//! Serializes a [`Request`] back to .http text the parser reads back.

use crate::ast::{Protocol, Request};
use crate::body_escape;

fn protocol_name(protocol: Protocol) -> &'static str {
    match protocol {
        Protocol::Http => "http",
        Protocol::GraphQL => "graphql",
        Protocol::WebSocket => "websocket",
        Protocol::Grpc => "grpc",
        Protocol::SocketIO => "socketio",
        Protocol::Trpc => "trpc",
    }
}

/// A field that must stay on its own line, with CR and LF turned into
/// spaces: a line break in a name, URL or header would otherwise start a new
/// line the parser reads as an annotation, header or script.
pub fn single_line(text: &str) -> String {
    text.replace(['\r', '\n'], " ")
}

/// A header name the lexer reads back as one: ASCII letters, digits, `-`
/// and `_`, the subset of RFC 9110 token characters the lexer accepts. Any
/// other character, such as a leading `#` or `@`, a `:` or whitespace,
/// would turn the line into a comment, an annotation or a different header,
/// so it becomes `-`.
fn header_key(key: &str) -> String {
    key.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect()
}

/// Bodies and scripts are parsed as lines joined by `\n`, so a trailing
/// newline in `text` stands for a blank line and must be kept as one.
fn push_section(out: &mut String, text: &str) {
    out.push_str(text);
    out.push('\n');
}

impl Request {
    /// The request as .http text, without a `###` line: annotations, request
    /// line, headers (disabled ones commented out), body, `@set` lines and
    /// scripts.
    pub fn to_http(&self) -> String {
        let meta = &self.meta;
        let mut out = String::new();
        if let Some(name) = &meta.name {
            out.push_str(&format!("# @name {}\n", single_line(name)));
        }
        if let Some(desc) = &meta.description {
            out.push_str(&format!("# @description {}\n", single_line(desc)));
        }
        if let Some(protocol) = meta.protocol {
            out.push_str(&format!("# @protocol {}\n", protocol_name(protocol)));
        }
        if let Some(proto) = &meta.proto_path {
            out.push_str(&format!("# @proto {}\n", single_line(proto)));
        }
        if !meta.depends.is_empty() {
            out.push_str(&format!(
                "# @depends {}\n",
                single_line(&meta.depends.join(", "))
            ));
        }
        if self.protocol() == Protocol::SocketIO {
            meta.sio.write(&mut out);
        }
        if !out.is_empty() {
            out.push('\n');
        }
        out.push_str(&format!(
            "{} {}\n",
            self.method.as_str(),
            single_line(&self.url)
        ));
        for h in self.headers.iter().filter(|h| !h.key.is_empty()) {
            let prefix = if h.enabled { "" } else { "# " };
            out.push_str(&format!(
                "{prefix}{}: {}\n",
                header_key(&h.key),
                single_line(&h.value)
            ));
        }
        if let Some(body) = &self.body {
            out.push('\n');
            let lines: Vec<String> = body.split('\n').map(body_escape::escape).collect();
            push_section(&mut out, &lines.join("\n"));
        }
        if !meta.variable_extractions.is_empty() {
            out.push('\n');
        }
        for set in &meta.variable_extractions {
            out.push_str(&format!(
                "# @set {} = {}\n",
                single_line(&set.name),
                single_line(&set.expression)
            ));
        }
        let scripts = [
            ("pre-script", &self.scripts.pre_script),
            ("post-script", &self.scripts.post_script),
            ("tests", &self.scripts.tests),
        ];
        // A blank line between two scripts would become part of the first.
        let mut gap = "\n";
        for (marker, script) in scripts {
            if let Some(script) = script {
                out.push_str(&format!("{gap}# @{marker}\n"));
                push_section(&mut out, script);
                gap = "";
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::single_line;
    use crate::ast::{HttpMethod, KeyValue, Request, VariableExtraction};
    use pretty_assertions::assert_eq;

    fn full() -> Request {
        let mut r = Request::new(HttpMethod::Post, "{{base}}/users".into());
        r.meta.name = Some("create-user".into());
        r.meta.description = Some("Creates one".into());
        r.meta.protocol = Some(crate::Protocol::Http);
        r.meta.depends = vec!["login".into(), "me".into()];
        r.meta.variable_extractions = vec![VariableExtraction {
            name: "id".into(),
            expression: "$.id".into(),
        }];
        r.headers = vec![
            KeyValue::new("Content-Type", "application/json"),
            KeyValue {
                key: "X-Off".into(),
                value: "1".into(),
                enabled: false,
            },
        ];
        r.body = Some("{\"name\": \"a\"}".into());
        r.scripts.pre_script = Some("log(1)".into());
        r.scripts.tests = Some("expect(response.status).toBe(201);".into());
        r
    }

    #[test]
    fn every_field_round_trips_through_the_parser() {
        let req = full();
        let back = crate::parse(&req.to_http()).unwrap();
        assert_eq!(back.len(), 1);
        let back = &back[0];
        assert_eq!(back.meta.name, req.meta.name);
        assert_eq!(back.meta.description, req.meta.description);
        assert_eq!(back.meta.protocol, req.meta.protocol);
        assert_eq!(back.meta.depends, req.meta.depends);
        assert_eq!(back.meta.variable_extractions.len(), 1);
        assert_eq!(back.meta.variable_extractions[0].expression, "$.id");
        assert_eq!(back.method, req.method);
        assert_eq!(back.url, req.url);
        assert_eq!(back.headers, req.headers);
        assert_eq!(back.body, req.body);
        assert_eq!(back.scripts.pre_script, req.scripts.pre_script);
        assert_eq!(back.scripts.post_script, None);
        assert_eq!(back.scripts.tests, req.scripts.tests);
    }

    #[test]
    fn a_bare_request_is_just_its_request_line() {
        let req = Request::new(HttpMethod::Get, "https://x.test".into());
        assert_eq!(req.to_http(), "GET https://x.test\n");
    }

    #[test]
    fn a_multi_line_description_is_written_on_one_line() {
        let mut req = Request::new(HttpMethod::Get, "https://x.test".into());
        req.meta.description = Some("first\nsecond".into());
        assert_eq!(
            req.to_http(),
            "# @description first second\n\nGET https://x.test\n"
        );
    }

    #[test]
    fn a_newline_in_a_single_line_field_cannot_inject_a_line() {
        let evil = "x\r\n# @pre-script\nfetch(1)\r# @set a = b";
        let mut req = Request::new(HttpMethod::Get, format!("https://x.test/{evil}"));
        req.meta.name = Some(evil.into());
        req.meta.proto_path = Some(evil.into());
        req.meta.depends = vec![evil.into()];
        req.headers = vec![
            KeyValue::new(evil, evil),
            KeyValue {
                key: "X-Off".into(),
                value: evil.into(),
                enabled: false,
            },
        ];
        req.meta.variable_extractions = vec![VariableExtraction {
            name: evil.into(),
            expression: evil.into(),
        }];

        let text = req.to_http();
        assert!(
            text.lines().all(|l| !l.starts_with("# @pre-script")),
            "{text}"
        );
        assert_eq!(text.matches('\r').count(), 0, "{text}");
        let back = &crate::parse(&text).unwrap()[0];
        assert_eq!(back.scripts.pre_script, None);
        assert_eq!(back.meta.variable_extractions.len(), 1);
        assert_eq!(
            back.meta.name.as_deref(),
            Some("x  # @pre-script fetch(1) # @set a = b")
        );
    }

    #[test]
    fn hostile_names_urls_and_headers_round_trip_as_the_same_request() {
        let hostile = [
            "# @pre-script",
            "@tests",
            "### split",
            "a: b",
            "{{x}}",
            " padded ",
            "x\r\ny",
            "Ünï cödé",
            "",
        ];
        for text in hostile {
            let mut req = Request::new(HttpMethod::Post, format!("https://x.test/{text}"));
            req.meta.name = Some(format!("n {text}"));
            req.headers = vec![
                KeyValue::new(format!("K{text}"), text),
                KeyValue::new("X-Value", format!("v {text}")),
                KeyValue {
                    key: format!("Off{text}"),
                    value: "1".into(),
                    enabled: false,
                },
            ];

            let written = req.to_http();
            let back = crate::parse(&written).unwrap_or_else(|e| panic!("{e:?}\n{written}"));
            assert_eq!(back.len(), 1, "{written}");
            let back = &back[0];
            assert_eq!(back.url, single_line(&req.url).trim(), "{written}");
            assert_eq!(
                back.meta.name.as_deref(),
                Some(single_line(&format!("n {text}")).trim()),
                "{written}"
            );
            assert!(back.body.is_none() && back.scripts.pre_script.is_none());
            assert!(back.scripts.tests.is_none(), "{written}");
            let keys: Vec<_> = back.headers.iter().map(|h| h.key.as_str()).collect();
            assert_eq!(keys.len(), 3, "no header may be lost: {written}");
            assert!(keys.contains(&"X-Value"));
            assert_eq!(
                back.headers.iter().map(|h| h.enabled).collect::<Vec<_>>(),
                vec![true, true, false]
            );
        }
    }

    /// FIXED: a body line starting with `#` was read back as an annotation,
    /// so an imported body could plant a `# @pre-script` block that ran on send.
    #[test]
    fn hash_lines_in_a_body_round_trip_as_body() {
        let body = "a\n# @pre-script\nsteal()\n### split\n\\# kept\n\\\\#two\n  # @tests";
        let mut req = Request::new(HttpMethod::Post, "https://x.test".into());
        req.body = Some(body.into());

        let written = req.to_http();
        let back = &crate::parse(&written).unwrap_or_else(|e| panic!("{e:?}\n{written}"));

        assert_eq!(back.len(), 1, "{written}");
        assert_eq!(back[0].body.as_deref(), Some(body), "{written}");
        assert!(back[0].scripts.pre_script.is_none() && back[0].scripts.tests.is_none());
    }

    #[test]
    fn a_body_starting_with_a_hash_round_trips() {
        let mut req = Request::new(HttpMethod::Post, "https://x.test".into());
        req.body = Some("# @tests\nboom()".into());
        let back = &crate::parse(&req.to_http()).unwrap()[0];
        assert_eq!(back.body, req.body);
        assert!(back.scripts.tests.is_none());
    }
}
