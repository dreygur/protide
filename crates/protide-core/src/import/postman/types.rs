//! Postman Collection v2.1 types.

use serde::Deserialize;
use serde_json::Value;

#[derive(Debug, Deserialize)]
pub(super) struct PostmanCollection {
    pub(super) info: Option<PostmanInfo>,
    pub(super) item: Option<Vec<PostmanItem>>,
    pub(super) auth: Option<PostmanAuth>,
    pub(super) variable: Option<Vec<PostmanVariable>>,
}

#[derive(Debug, Deserialize)]
pub(super) struct PostmanInfo {
    pub(super) name: Option<String>,
}

/// A request, or a folder when `item` is set.
#[derive(Debug, Deserialize)]
pub(super) struct PostmanItem {
    pub(super) name: Option<String>,
    pub(super) request: Option<PostmanRequest>,
    pub(super) item: Option<Vec<PostmanItem>>,
    pub(super) event: Option<Vec<PostmanEvent>>,
    pub(super) auth: Option<PostmanAuth>,
}

#[derive(Debug, Deserialize)]
pub(super) struct PostmanRequest {
    pub(super) method: Option<String>,
    pub(super) url: Option<PostmanUrl>,
    pub(super) header: Option<Vec<PostmanHeader>>,
    pub(super) body: Option<PostmanBody>,
    pub(super) description: Option<PostmanDescription>,
    pub(super) auth: Option<PostmanAuth>,
}

#[derive(Debug, Deserialize)]
#[serde(untagged)]
pub(super) enum PostmanUrl {
    String(String),
    Object(PostmanUrlObject),
}

#[derive(Debug, Deserialize)]
pub(super) struct PostmanUrlObject {
    pub(super) raw: Option<String>,
}

#[derive(Debug, Deserialize)]
pub(super) struct PostmanHeader {
    pub(super) key: Option<String>,
    pub(super) value: Option<String>,
    pub(super) disabled: Option<bool>,
}

#[derive(Debug, Deserialize)]
pub(super) struct PostmanBody {
    pub(super) mode: Option<String>,
    pub(super) raw: Option<String>,
    pub(super) urlencoded: Option<Vec<PostmanKeyValue>>,
    pub(super) formdata: Option<Vec<PostmanKeyValue>>,
    pub(super) graphql: Option<PostmanGraphQL>,
}

#[derive(Debug, Deserialize)]
pub(super) struct PostmanKeyValue {
    pub(super) key: Option<String>,
    pub(super) value: Option<String>,
    pub(super) disabled: Option<bool>,
    /// `file` for a formdata file field
    #[serde(rename = "type")]
    pub(super) kind: Option<String>,
}

#[derive(Debug, Deserialize)]
pub(super) struct PostmanGraphQL {
    pub(super) query: Option<String>,
    /// Postman stores the variables as JSON text
    pub(super) variables: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub(super) enum PostmanDescription {
    String(String),
    Object { content: Option<String> },
}

#[derive(Debug, Deserialize)]
pub(super) struct PostmanEvent {
    pub(super) listen: Option<String>,
    pub(super) script: Option<PostmanScript>,
}

#[derive(Debug, Deserialize)]
pub(super) struct PostmanScript {
    pub(super) exec: Option<Vec<String>>,
}

/// Auth of a request, folder or collection; `params` holds the list
/// stored under the key named by `type` (`bearer`, `basic`, `apikey`).
#[derive(Debug, Clone, Deserialize)]
pub(super) struct PostmanAuth {
    #[serde(rename = "type")]
    pub(super) kind: Option<String>,
    pub(super) bearer: Option<Vec<PostmanAuthParam>>,
    pub(super) basic: Option<Vec<PostmanAuthParam>>,
    pub(super) apikey: Option<Vec<PostmanAuthParam>>,
}

#[derive(Debug, Clone, Deserialize)]
pub(super) struct PostmanAuthParam {
    pub(super) key: Option<String>,
    pub(super) value: Option<Value>,
}

#[derive(Debug, Deserialize)]
pub(super) struct PostmanVariable {
    pub(super) key: Option<String>,
    pub(super) value: Option<Value>,
}
