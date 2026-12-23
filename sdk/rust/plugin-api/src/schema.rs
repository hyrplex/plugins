//! The published documents, generated from this crate's types:
//! the manifest's JSON Schema and the wire's OpenRPC description. Both are
//! pinned by golden files in `schema/` (`tests/schema.rs`); an SDK
//! generates its types from them.

use schemars::JsonSchema;
use serde_json::{Value, json};

use crate::manifest::Manifest;
use crate::wire;

/// The golden files' names.
pub const MANIFEST_SCHEMA_FILE: &str = "hyrplex-plugin-manifest.schema.json";
pub const OPENRPC_FILE: &str = "hyrplex-plugin.openrpc.json";

fn schema_of<T: JsonSchema>() -> Value {
    let generator = schemars::generate::SchemaSettings::draft2020_12().into_generator();
    generator.into_root_schema_for::<T>().to_value()
}

/// `hyrplex plugin schema --manifest`.
pub fn manifest_schema() -> Value {
    let mut s = schema_of::<Manifest>();
    s["$id"] = json!("https://hyrplex.dev/schemas/hyrplex-plugin-manifest.schema.json");
    s["title"] = json!("hyrplex-plugin.toml");
    s
}

fn method(name: &str, summary: &str, params: Vec<(&str, Value)>, result: Option<Value>) -> Value {
    let params: Vec<Value> = params
        .into_iter()
        .map(|(n, schema)| json!({"name": n, "required": true, "schema": schema}))
        .collect();
    let mut m =
        json!({"name": name, "summary": summary, "params": params, "paramStructure": "by-name"});
    if let Some(r) = result {
        m["result"] = json!({"name": "result", "schema": r});
    }
    m
}

/// `hyrplex plugin schema`: the wire methods as OpenRPC.
pub fn openrpc() -> Value {
    let refusal = schema_of::<wire::Refusal>();
    json!({
        "openrpc": "1.3.2",
        "info": {
            "title": "Hyrplex plugin API",
            "version": crate::API_VERSION,
            "description": "A plugin's connection to the Hyrplex service: the service API's JSON lines (hyrplex.api), ready made on fd 4 (HYRPLEX_API=fd:4) and opened with a hello carrying the launch token read once from fd 3. A plugin started with --hyrplex-serve says hello and sends plugin.serve within 5 s. Requests are {id, method, params}; notifications are {method, params}. Unknown fields are ignored on both sides; every line is at most 4 MiB.",
        },
        "x-hello": schema_of::<wire::Hello>(),
        "x-welcome": schema_of::<wire::Welcome>(),
        "methods": [
            method("call", "Plugin → service: run a service action its grant names (plugin.capabilities and plugin.self always).",
                vec![("action", json!({"type": "string"})), ("input", json!({"type": "object"}))], Some(json!(true))),
            method("ping", "Plugin → service: answers {}.", vec![], Some(json!({"type": "object"}))),
            method("plugin.serve", "Plugin → service: ready to answer invoke (serve mode only).", vec![], Some(json!({"type": "object"}))),
            method("result", "Plugin → service (notification): the answer to an invoke.",
                vec![("result", schema_of::<wire::Result>())], None),
            method("invoke", "Service → plugin (notification): run one of its actions for a principal before the deadline.",
                vec![("invoke", schema_of::<wire::Invoke>())], None),
            method("cancel", "Service → plugin (notification): the caller gave up on a request.",
                vec![("cancel", schema_of::<wire::Cancel>())], None),
            method("event", "Service → plugin (notification): an event it subscribed to; never terminal bytes.",
                vec![("event", schema_of::<wire::Event>())], None),
            method("shutdown", "Service → plugin (notification): exit within 2 s or the process group is ended.", vec![], None),
        ],
        "components": {
            "schemas": {
                "Refusal": refusal,
                "Capabilities": schema_of::<wire::Capabilities>(),
            }
        }
    })
}
