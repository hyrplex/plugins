//! The plugin's connection to the service: the service API's JSON
//! lines (`hyrplex.api`), plus the plugin side's messages.
//! Unknown fields are ignored on both sides; every line is at most
//! [`crate::limits::MESSAGE_MAX`] bytes.
//!
//! - plugin → service: the [`Hello`] line, then requests `{id, method,
//!   params}` (`call`, `ping`, `plugin.serve`), answered `{id, result}` or
//!   `{id, error}`, and [`Result`] notifications `{method: "result", params}`.
//! - service → plugin: [`Welcome`], then notifications `{method, params}`:
//!   `invoke` ([`Invoke`]), `cancel` ([`Cancel`]), `event` ([`Event`]) and
//!   `shutdown`.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// The protocol a hello names (the service API's).
pub const PROTOCOL: &str = "hyrplex.api";
/// A plugin's client name prefix: `plugin:<id>`.
pub const CLIENT_PREFIX: &str = "plugin:";

/// The first line a plugin sends.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct Hello {
    /// `hyrplex.api`.
    pub hello: String,
    /// The service API version it speaks (`1.x`).
    pub version: String,
    /// `plugin:<id>`.
    pub client: String,
    /// The launch token read from fd 3.
    pub token: String,
}

/// The service's answer to a good hello.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct Welcome {
    pub welcome: String,
    pub version: String,
    pub plugin: WelcomePlugin,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct WelcomePlugin {
    pub id: String,
    pub launch: String,
    /// `run` or `serve`.
    pub mode: String,
    /// Who this launch acts for: `person`, `agent:<id>` or
    /// `background`.
    pub principal: String,
}

/// Service → plugin: run one of its actions (serve mode).
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Invoke {
    pub request_id: u64,
    /// The action's id as the manifest declares it (`issue`).
    pub action: String,
    pub input: Value,
    /// Who the call is for.
    pub principal: String,
    /// Milliseconds until the service gives up and ends the process.
    pub deadline_ms: u64,
}

/// Plugin → service: the answer to an [`Invoke`].
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Result {
    pub request_id: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ok: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refusal: Option<Refusal>,
}

/// A refusal a plugin's action gives.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct Refusal {
    /// UPPER_SNAKE_CASE.
    pub code: String,
    pub message: String,
}

/// Service → plugin: the caller gave up on a request.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Cancel {
    pub request_id: u64,
}

/// Service → plugin: an event it subscribed to. Never terminal bytes.
/// Answered with a [`Result`]; the next one is sent after that.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Event {
    pub request_id: u64,
    #[serde(rename = "type")]
    pub kind: String,
    pub scope: Value,
    pub revision: u64,
    /// Unix ms it happened: it may have waited.
    pub at_ms: u64,
    pub data: Value,
    /// Events dropped before this one because its queue was full.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dropped: Option<u64>,
    /// Milliseconds until the service gives up and ends the process.
    pub deadline_ms: u64,
}

/// `plugin.capabilities`' answer.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct Capabilities {
    pub api: String,
    /// Optional methods this service has.
    pub methods: Vec<String>,
}

/// A request line: `{id, method, params}`.
pub fn request(id: u64, method: &str, params: Value) -> Value {
    serde_json::json!({"id": id, "method": method, "params": params})
}

/// A notification line: `{method, params}`.
pub fn notification(method: &str, params: Value) -> Value {
    serde_json::json!({"method": method, "params": params})
}
