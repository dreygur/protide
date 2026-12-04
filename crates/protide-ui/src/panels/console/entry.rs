use protide_core::codegen::{self, CodegenRequest, Language};

/// Severity tier for a console log entry.
#[derive(Clone, Debug, Copy, PartialEq, Eq, Default)]
pub enum LogLevel {
    #[default]
    Info,
    Debug,
    Warn,
    Error,
}

/// Where a console entry originated.
#[derive(Clone, Debug, Copy, PartialEq, Eq, Default)]
pub enum ConsoleEntrySource {
    #[default]
    Request,
    Script,
    System,
    Team,
}

#[derive(Clone, Debug)]
pub struct ConsoleEntry {
    pub timestamp: chrono::DateTime<chrono::Local>,
    pub level: LogLevel,
    pub source: ConsoleEntrySource,
    pub protocol: String,
    pub method: String,
    pub url: String,
    pub status: u16,
    pub duration_ms: u64,
    pub error: Option<String>,
    pub response_body: String,
    /// Actionable troubleshooting steps shown in the context menu for DNS / IO errors.
    pub troubleshoot_hint: Option<String>,
}

/// The protocol column of a system diagnostic.
const SYS_PROTOCOL: &str = "SYS";

impl ConsoleEntry {
    /// An entry that is only a message: no request, status or timing.
    fn message(
        level: LogLevel,
        source: ConsoleEntrySource,
        protocol: String,
        message: impl Into<String>,
    ) -> Self {
        Self {
            timestamp: chrono::Local::now(),
            level,
            source,
            protocol,
            method: String::new(),
            url: message.into(),
            status: 0,
            duration_ms: 0,
            error: None,
            response_body: String::new(),
            troubleshoot_hint: None,
        }
    }

    /// An entry for a team event: a peer joined or left, or the sync status changed.
    pub fn team(message: impl Into<String>) -> Self {
        Self::message(
            LogLevel::Info,
            ConsoleEntrySource::Team,
            String::new(),
            message,
        )
    }

    /// Build an entry for a failed `@set` chaining extraction, so a
    /// JSONPath that doesn't resolve is visible instead of silently leaving
    /// the target variable stale.
    pub fn extraction_error(message: impl Into<String>) -> Self {
        Self::message(
            LogLevel::Error,
            ConsoleEntrySource::Request,
            String::new(),
            message,
        )
    }

    /// Build a warning about a request: about to be sent, or cancelled.
    pub fn warning(message: impl Into<String>) -> Self {
        Self {
            level: LogLevel::Warn,
            ..Self::extraction_error(message)
        }
    }

    /// Build a system diagnostic entry (P2P internals: mDNS, PAKE, DHT, listen addr)
    pub fn system(message: impl Into<String>) -> Self {
        Self::message(
            LogLevel::Debug,
            ConsoleEntrySource::System,
            SYS_PROTOCOL.to_string(),
            message,
        )
    }

    /// Build a cURL command from this entry (headers are not stored). The
    /// shared generator quotes for the shell, so a pasted URL never runs code.
    pub fn as_curl(&self) -> String {
        let request = CodegenRequest::new(&self.method, &self.url);
        codegen::generate(&request, Language::Curl)
    }

    /// Full error detail string suitable for clipboard copy.
    pub fn error_details(&self) -> String {
        let mut out = format!(
            "[{}] {} {}",
            self.timestamp.format("%H:%M:%S"),
            self.method,
            self.url
        );
        if self.status > 0 {
            out.push_str(&format!("\nStatus: {}", self.status));
        }
        if let Some(e) = &self.error {
            out.push_str(&format!("\nError: {}", e));
        }
        if let Some(hint) = &self.troubleshoot_hint {
            out.push_str(&format!("\n\nTroubleshooting:\n{}", hint));
        }
        out
    }
}

#[cfg(test)]
mod classification_tests {
    use super::*;

    fn request_entry(status: u16, error: Option<&str>) -> ConsoleEntry {
        ConsoleEntry {
            timestamp: chrono::Local::now(),
            level: LogLevel::Info,
            source: ConsoleEntrySource::Request,
            protocol: "HTTP".to_string(),
            method: "GET".to_string(),
            url: "https://x.test/a".to_string(),
            status,
            duration_ms: 12,
            error: error.map(str::to_string),
            response_body: String::new(),
            troubleshoot_hint: None,
        }
    }

    #[test]
    fn the_helper_constructors_pick_the_right_level_and_source() {
        let team = ConsoleEntry::team("peer joined");
        assert_eq!(team.source, ConsoleEntrySource::Team);
        assert_eq!(team.level, LogLevel::Info);

        let system = ConsoleEntry::system("mDNS listening");
        assert_eq!(system.source, ConsoleEntrySource::System);
        assert_eq!(system.level, LogLevel::Debug);
        assert_eq!(system.protocol, "SYS");

        let extraction = ConsoleEntry::extraction_error("$.a did not match");
        assert_eq!(extraction.source, ConsoleEntrySource::Request);
        assert_eq!(extraction.level, LogLevel::Error);
        assert_eq!(extraction.url, "$.a did not match");
    }

    #[test]
    fn error_details_include_every_field_that_is_present() {
        let mut e = request_entry(503, Some("connection reset"));
        e.troubleshoot_hint = Some("Check the host is reachable".to_string());
        let details = e.error_details();
        assert!(details.contains("GET https://x.test/a"), "{details}");
        assert!(details.contains("Status: 503"), "{details}");
        assert!(details.contains("Error: connection reset"), "{details}");
        assert!(details.contains("Troubleshooting:"), "{details}");
        assert!(details.contains("Check the host is reachable"), "{details}");
    }

    #[test]
    fn error_details_omit_the_fields_that_are_absent() {
        // Status 0 means "never got a response", so printing "Status: 0" would
        // be a lie, and an absent error/hint must not leave empty labels behind.
        let details = request_entry(0, None).error_details();
        assert!(!details.contains("Status:"), "{details}");
        assert!(!details.contains("Error:"), "{details}");
        assert!(!details.contains("Troubleshooting:"), "{details}");
    }

    #[test]
    fn the_curl_snippet_carries_the_method_and_url() {
        let mut entry = request_entry(200, None);
        entry.method = "POST".to_string();
        assert_eq!(
            entry.as_curl(),
            "curl \\\n  -X 'POST' \\\n  'https://x.test/a'"
        );
    }

    // FIXED: the URL sat in double quotes, so a pasted `$(cmd)` ran `cmd`.
    #[test]
    fn the_curl_snippet_quotes_the_url_for_the_shell() {
        let mut entry = request_entry(200, None);
        entry.url = "https://x.test/$(id)?q='a'".to_string();
        assert_eq!(
            entry.as_curl(),
            "curl \\\n  'https://x.test/$(id)?q='\\''a'\\'''"
        );
    }

    #[test]
    fn a_multibyte_url_survives_both_copy_helpers() {
        let mut e = request_entry(500, Some("エラー"));
        e.url = "https://x.test/日本語?q=🎉".to_string();
        assert!(e.as_curl().contains("https://x.test/日本語?q=🎉"));
        assert!(e.error_details().contains("エラー"));
    }
}
