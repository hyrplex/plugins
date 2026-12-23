//! `hyrplex-plugin.toml`. Strict: an unknown key is a problem the
//! author sees at `hyrplex plugin check`, never silently ignored.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::abilities::Abilities;

/// A plugin's manifest.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    /// The plugin API range it is built for, as a semver requirement
    /// (`0.1`).
    pub api: String,
    /// Lowercase letters, digits and `-`, at most 32 characters; equals the
    /// repository's `hyrplex-<name>`.
    pub name: String,
    /// The plugin's own version (semver).
    pub version: String,
    /// One line, shown in help and the install sheet.
    pub summary: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub license: Option<String>,
    /// The systems it runs on (`macos`, `linux`, `windows`); empty: all.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub os: Vec<Os>,
    /// How it runs: a release binary or a script.
    pub run: Run,
    /// What it asks for beyond the base.
    #[serde(default)]
    pub abilities: Abilities,
    /// What it adds.
    #[serde(default)]
    pub contributes: Contributes,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Os {
    Macos,
    Linux,
    Windows,
}

impl Os {
    /// This system, as a manifest names it.
    pub fn this() -> Option<Os> {
        match std::env::consts::OS {
            "macos" => Some(Os::Macos),
            "linux" => Some(Os::Linux),
            "windows" => Some(Os::Windows),
            _ => None,
        }
    }
}

/// `[run]`: exactly one of `binary = true` or `script = "…"` with an
/// `interpreter`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Run {
    /// A release asset `hyrplex-<name>-<os>-<arch>` for each platform.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub binary: bool,
    /// A file in the repository, run by `interpreter`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub script: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub interpreter: Option<Interpreter>,
}

/// The interpreters a script plugin may name, found on PATH.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Interpreter {
    Sh,
    Bash,
    Python3,
    Node,
    Deno,
    Bun,
    Ruby,
    Luau,
}

impl Interpreter {
    pub fn program(self) -> &'static str {
        match self {
            Interpreter::Sh => "sh",
            Interpreter::Bash => "bash",
            Interpreter::Python3 => "python3",
            Interpreter::Node => "node",
            Interpreter::Deno => "deno",
            Interpreter::Bun => "bun",
            Interpreter::Ruby => "ruby",
            Interpreter::Luau => "luau",
        }
    }
}

/// `[contributes]`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Contributes {
    /// Subcommands: `hyrplex <name> <command>`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub commands: Vec<Command>,
    /// Service actions `plugin.<name>.<id>`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub actions: Vec<Action>,
    /// MCP tools `hyrplex_<tool>`, each bound to one of its actions.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tools: Vec<Tool>,
    /// Event types that start it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub events: Vec<EventSub>,
    /// Its agent skill.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skills: Option<Skills>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Command {
    pub name: String,
    pub summary: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Effect {
    Read,
    Change,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Action {
    pub id: String,
    pub effect: Effect,
    /// A JSON Schema file in the repository; an object schema. None: `{}`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input: Option<String>,
    /// Up to 60,000; 2,000 when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeout_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
}

impl Action {
    pub fn deadline_ms(&self) -> u64 {
        self.timeout_ms
            .unwrap_or(crate::limits::DEADLINE_MS)
            .min(crate::limits::DEADLINE_MAX_MS)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Tool {
    /// Starts `<name>_` (with `-` as `_`); the MCP tool is `hyrplex_<tool>`.
    pub name: String,
    /// One of its actions' ids.
    pub action: String,
    pub description: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EventSub {
    #[serde(rename = "type")]
    pub kind: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Skills {
    /// `skills/hyrplex-<name>`, holding `SKILL.md`.
    pub dir: String,
}

impl Manifest {
    /// Parses the manifest's text. Unknown keys and wrong types are errors.
    pub fn parse(text: &str) -> Result<Manifest, String> {
        toml::from_str(text).map_err(|e| {
            // One line: the reason goes into a sentence.
            let words: Vec<&str> = e.message().split_whitespace().collect();
            words.join(" ")
        })
    }

    /// The prefix its tool names start with: the name, `-` as `_`, then `_`.
    pub fn tool_prefix(&self) -> String {
        format!("{}_", self.name.replace('-', "_"))
    }

    /// An MCP tool's full name.
    pub fn mcp_name(tool: &str) -> String {
        format!("hyrplex_{tool}")
    }

    /// The action a tool calls.
    pub fn action(&self, id: &str) -> Option<&Action> {
        self.contributes.actions.iter().find(|a| a.id == id)
    }

    /// The binary's asset name for `os` and `arch` (gh's `possibleDists`):
    /// `hyrplex-<name>-<os>-<arch>`.
    pub fn asset_name(&self, os: &str, arch: &str) -> String {
        let os = match os {
            "macos" => "darwin",
            other => other,
        };
        let arch = match arch {
            "x86_64" => "amd64",
            "aarch64" => "arm64",
            other => other,
        };
        let exe = if os == "windows" { ".exe" } else { "" };
        format!("hyrplex-{}-{os}-{arch}{exe}", self.name)
    }
}
