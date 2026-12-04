use super::super::request_utils::{url_encode, url_encode_template};
use super::*;
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use protide_core::models::EnvironmentState;
use std::collections::HashMap;

const AUTHORIZATION: &str = "Authorization";

/// Where the Auth tab puts its credential on the wire.
pub(super) enum AuthPart {
    Header(String, String),
    Query(String, String),
}

/// The rows of `rows` that go on the wire, keys and values passed through
/// `substitute`.
pub(super) fn sent_pairs<F>(rows: &[KeyValuePair], substitute: &F) -> Vec<(String, String)>
where
    F: Fn(&str) -> String,
{
    rows.iter()
        .filter(|row| row.is_sent())
        .map(|row| (substitute(&row.key), substitute(&row.value)))
        .collect()
}

/// `url` with `name=value` appended to its query string.
fn append_query(url: String, name: &str, value: &str) -> String {
    let separator = if url.contains('?') { '&' } else { '?' };
    format!("{url}{separator}{name}={value}")
}

impl RequestPanel {
    /// The environments a send fills `{{variables}}` from, when an explorer
    /// is connected.
    pub(super) fn env_state(&self, cx: &gpui::App) -> Option<EnvironmentState> {
        let explorer = self.explorer_panel.as_ref()?;
        Some(explorer.read(cx).env_state().clone())
    }

    /// Fills `{{variables}}` from the active environment; text passes as is
    /// without one. It owns its copy, so a send can move it to a thread.
    pub(super) fn substituter(&self, cx: &gpui::App) -> impl Fn(&str) -> String + 'static {
        let env_state = self.env_state(cx);
        move |s: &str| {
            env_state
                .as_ref()
                .map_or_else(|| s.to_string(), |env| env.substitute(s))
        }
    }

    /// The active environment's variables, which scripts read and change.
    pub(super) fn env_vars(&self, cx: &gpui::App) -> HashMap<String, String> {
        let env_state = self.env_state(cx);
        let active = env_state.as_ref().and_then(|state| state.active());
        active
            .map(|env| env.variables.clone().into_iter().collect())
            .unwrap_or_default()
    }

    /// The Auth tab's credential, its fields passed through `substitute`.
    /// Send and save both read it, so what is saved is what is sent.
    pub(super) fn auth_part<F>(&self, substitute: &F) -> Option<AuthPart>
    where
        F: Fn(&str) -> String,
    {
        match self.auth_type {
            AuthType::None => None,
            AuthType::Bearer => (!self.bearer_token.is_empty()).then(|| {
                let token = substitute(&self.bearer_token);
                AuthPart::Header(AUTHORIZATION.into(), format!("Bearer {token}"))
            }),
            AuthType::Basic => (!self.basic_username.is_empty() || !self.basic_password.is_empty())
                .then(|| {
                    let credentials = format!(
                        "{}:{}",
                        substitute(&self.basic_username),
                        substitute(&self.basic_password)
                    );
                    let encoded = STANDARD.encode(credentials.as_bytes());
                    AuthPart::Header(AUTHORIZATION.into(), format!("Basic {encoded}"))
                }),
            AuthType::ApiKey => {
                let name = substitute(&self.api_key_name);
                let value = substitute(&self.api_key_value);
                if name.is_empty() {
                    return None;
                }
                Some(match self.api_key_location {
                    ApiKeyLocation::Header => AuthPart::Header(name, value),
                    ApiKeyLocation::QueryParam => AuthPart::Query(name, value),
                })
            }
        }
    }

    /// Build auth headers from the current auth configuration.
    /// `substitute` is applied to all field values before use.
    pub(super) fn build_auth_headers<F>(&self, substitute: &F) -> Vec<(String, String)>
    where
        F: Fn(&str) -> String,
    {
        match self.auth_part(substitute) {
            Some(AuthPart::Header(name, value)) => vec![(name, value)],
            _ => Vec::new(),
        }
    }

    /// The enabled headers, keys and values passed through `substitute`.
    pub(super) fn enabled_headers<F>(&self, substitute: &F) -> Vec<(String, String)>
    where
        F: Fn(&str) -> String,
    {
        sent_pairs(&self.headers, substitute)
    }

    /// Every header an HTTP style request sends: the enabled ones, then auth.
    pub(super) fn wire_headers<F>(&self, substitute: &F) -> Vec<(String, String)>
    where
        F: Fn(&str) -> String,
    {
        let mut headers = self.enabled_headers(substitute);
        headers.extend(self.build_auth_headers(substitute));
        headers
    }

    /// Append the API key to `url` when auth sends it as a query parameter.
    pub(super) fn with_auth_query<F>(&self, url: String, substitute: &F) -> String
    where
        F: Fn(&str) -> String,
    {
        match self.auth_part(substitute) {
            Some(AuthPart::Query(name, value)) => {
                append_query(url, &url_encode(&name), &url_encode(&value))
            }
            _ => url,
        }
    }

    /// `url` as a file saves it: the API key query appended with its
    /// `{{variables}}` kept, so a reload still substitutes them.
    pub(super) fn with_saved_auth_query(&self, url: String) -> String {
        match self.auth_part(&|s: &str| s.to_string()) {
            Some(AuthPart::Query(name, value)) => append_query(
                url,
                &url_encode_template(&name),
                &url_encode_template(&value),
            ),
            _ => url,
        }
    }
}
