//! Console entries for what failed: a request, a connection, a file.

use super::*;

/// The verb a failed live connection (WebSocket, Socket.IO) is logged under.
pub(super) const CONNECT_METHOD: &str = "CONNECT";

/// Return an actionable troubleshooting hint for DNS/network failures.
pub(super) fn dns_troubleshoot_hint(err: &str) -> Option<String> {
    let lower = err.to_lowercase();
    if lower.contains("resolve")
        || lower.contains("no such host")
        || lower.contains("dns")
        || lower.contains("name or service not known")
        || lower.contains("nodename nor servname")
        || lower.contains("unable to resolve")
        || lower.contains("failed to lookup")
        || lower.contains("connection refused")
        || lower.contains("network unreachable")
        || lower.contains("timed out")
    {
        Some(
            "1) Verify the hostname spelling in the URL.\n\
             2) Run: nslookup <hostname>  (or dig <hostname>)\n\
             3) Test basic connectivity: ping 8.8.8.8\n\
             4) For private/local hosts, check /etc/hosts or your VPN config.\n\
             5) If using a custom port, confirm the service is running: nc -zv <host> <port>"
                .to_string(),
        )
    } else {
        None
    }
}

/// An error entry for `method` on `target` over `protocol`, with a
/// troubleshooting hint when the error reads as a network failure.
pub(super) fn error_entry(
    protocol: &str,
    method: &str,
    target: &str,
    error: String,
) -> ConsoleEntry {
    ConsoleEntry {
        timestamp: chrono::Local::now(),
        level: LogLevel::Error,
        source: ConsoleEntrySource::Request,
        protocol: protocol.to_string(),
        method: method.to_string(),
        url: target.to_string(),
        status: 0,
        duration_ms: 0,
        troubleshoot_hint: dns_troubleshoot_hint(&error),
        error: Some(error),
        response_body: String::new(),
    }
}

impl RequestPanel {
    /// Add `entry` to the console, when one is connected.
    pub(super) fn log_console(&self, entry: ConsoleEntry, cx: &mut gpui::App) {
        if let Some(console) = &self.console_panel {
            console.update(cx, |panel, cx| panel.log(entry, cx));
        }
    }
}
