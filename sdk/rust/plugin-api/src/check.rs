//! The static conformance check: what `hyrplex plugin check` says
//! about a folder, and what install validates before anything is kept.
//! Each problem names where it is (`contributes.tools[1].name`).

use std::path::Path;

use serde::Serialize;

use crate::limits;
use crate::manifest::{Effect, Manifest};

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Problem {
    pub path: String,
    pub message: String,
}

impl std::fmt::Display for Problem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.path, self.message)
    }
}

fn problem(out: &mut Vec<Problem>, path: impl Into<String>, message: impl Into<String>) {
    out.push(Problem {
        path: path.into(),
        message: message.into(),
    });
}

/// The event types a v1 plugin may subscribe to, and the ability each
/// needs. Terminal events are lifecycle facts only.
pub const EVENT_TYPES: &[(&str, &str)] = &[
    ("terminals.opened", "terminals"),
    ("terminals.exited", "terminals"),
    ("terminals.focus", "terminals"),
    ("projects.changed", "projects"),
    (AGENT_EVENT, "agents"),
];

/// An agent needs the person, finished or failed. The one event delivered
/// so far: the others' abilities can't be granted yet.
pub const AGENT_EVENT: &str = "agents.state";

/// A plugin name: lowercase letters, digits and `-`, at most 32,
/// starting with a letter or digit.
pub fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= limits::NAME_MAX
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        && !name.starts_with('-')
        && !name.ends_with('-')
}

fn valid_id(id: &str, max: usize, extra: &[u8]) -> bool {
    !id.is_empty()
        && id.len() <= max
        && id.as_bytes()[0].is_ascii_lowercase()
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || extra.contains(&b))
}

/// A DNS host name, lowercase, or `*`.
pub fn valid_host(host: &str) -> bool {
    // Never an address (a numeric last label, `0x7f.1`) or a name for this
    // computer or its network.
    let last = host.rsplit('.').next().unwrap_or_default();
    let address = last.starts_with("0x") || last.bytes().all(|b| b.is_ascii_digit());
    host == "*"
        || (!address
            && !matches!(last, "localhost" | "local")
            && host.len() <= 253
            && host.split('.').count() >= 2
            && host.split('.').all(|l| {
                !l.is_empty()
                    && l.len() <= 63
                    && !l.starts_with('-')
                    && !l.ends_with('-')
                    && l.bytes()
                        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
            }))
}

/// A relative path inside the repository: no `..`, no absolute path.
fn inside(path: &str) -> bool {
    let p = Path::new(path);
    !path.is_empty()
        && p.is_relative()
        && p.components()
            .all(|c| matches!(c, std::path::Component::Normal(_)))
}

/// Parses and checks a manifest on its own (everything but the files it
/// names). Answers the manifest when it parses.
pub fn check_manifest(text: &str) -> (Option<Manifest>, Vec<Problem>) {
    let mut out = Vec::new();
    let manifest = match Manifest::parse(text) {
        Ok(m) => m,
        Err(e) => {
            problem(&mut out, crate::MANIFEST_FILE, e.trim().to_string());
            return (None, out);
        }
    };
    let m = &manifest;
    if let Err(e) = crate::api_fits(&m.api) {
        problem(&mut out, "api", format!("not a version range: {e}"));
    } else if crate::too_wide(&m.api) {
        problem(
            &mut out,
            "api",
            "the plugin API is early and its next version can differ: name one version, such as \"0.1\"",
        );
    }
    if !valid_name(&m.name) {
        problem(
            &mut out,
            "name",
            format!(
                "use lowercase letters, digits and -, at most {} characters",
                limits::NAME_MAX
            ),
        );
    }
    if semver::Version::parse(&m.version).is_err() {
        problem(&mut out, "version", "use a semantic version such as 1.2.0");
    }
    if m.summary.trim().is_empty() || m.summary.chars().count() > 120 {
        problem(
            &mut out,
            "summary",
            "write one line of at most 120 characters",
        );
    }
    if m.summary.chars().any(char::is_control) {
        problem(&mut out, "summary", "no control characters");
    }
    match (&m.run.binary, &m.run.script, &m.run.interpreter) {
        (true, None, None) => {}
        (false, Some(script), Some(_)) => {
            if !inside(script) {
                problem(&mut out, "run.script", "a path inside the repository");
            }
        }
        (false, Some(_), None) => problem(
            &mut out,
            "run.interpreter",
            "a script names its interpreter: sh, bash, python3, node, deno, bun, ruby or luau",
        ),
        _ => problem(
            &mut out,
            "run",
            "set binary = true, or script = \"<path>\" with interpreter",
        ),
    }
    let a = &m.abilities;
    if a.network.len() > limits::HOSTS_MAX {
        problem(
            &mut out,
            "abilities.network",
            format!("at most {} hosts", limits::HOSTS_MAX),
        );
    }
    for (i, h) in a.network.iter().enumerate() {
        if !valid_host(h) || (h == "*" && a.network.len() > 1) {
            problem(
                &mut out,
                format!("abilities.network[{i}]"),
                "a DNS name such as api.example.com, or [\"*\"] alone",
            );
        }
    }
    for (i, action) in a.actions.iter().enumerate() {
        if !valid_id(action, 64, b"._-") {
            problem(
                &mut out,
                format!("abilities.actions[{i}]"),
                "an action id such as agents.list",
            );
        }
    }
    let c = &m.contributes;
    let mut seen = std::collections::HashSet::new();
    for (i, cmd) in c.commands.iter().enumerate() {
        if !valid_name(&cmd.name) {
            problem(
                &mut out,
                format!("contributes.commands[{i}].name"),
                "lowercase letters, digits and -",
            );
        }
        if !seen.insert(("command", cmd.name.clone())) {
            problem(
                &mut out,
                format!("contributes.commands[{i}].name"),
                "declared twice",
            );
        }
        if cmd.summary.trim().is_empty() || cmd.summary.chars().any(char::is_control) {
            problem(
                &mut out,
                format!("contributes.commands[{i}].summary"),
                "one line",
            );
        }
    }
    for (i, action) in c.actions.iter().enumerate() {
        let at = format!("contributes.actions[{i}]");
        if !valid_id(&action.id, 32, b"_-") {
            problem(
                &mut out,
                format!("{at}.id"),
                "lowercase letters, digits, _ and -, starting with a letter",
            );
        }
        if !seen.insert(("action", action.id.clone())) {
            problem(&mut out, format!("{at}.id"), "declared twice");
        }
        if let Some(t) = action.timeout_ms
            && (t == 0 || t > limits::DEADLINE_MAX_MS)
        {
            problem(
                &mut out,
                format!("{at}.timeout_ms"),
                format!("between 1 and {}", limits::DEADLINE_MAX_MS),
            );
        }
        if let Some(input) = &action.input
            && !inside(input)
        {
            problem(
                &mut out,
                format!("{at}.input"),
                "a path inside the repository",
            );
        }
    }
    let prefix = m.tool_prefix();
    for (i, tool) in c.tools.iter().enumerate() {
        let at = format!("contributes.tools[{i}]");
        if !tool.name.starts_with(&prefix) {
            problem(
                &mut out,
                format!("{at}.name"),
                format!("must start with \"{prefix}\""),
            );
        }
        if !valid_id(&tool.name, 64 - "hyrplex_".len(), b"_") {
            problem(
                &mut out,
                format!("{at}.name"),
                "lowercase letters, digits and _",
            );
        }
        if !seen.insert(("tool", tool.name.clone())) {
            problem(&mut out, format!("{at}.name"), "declared twice");
        }
        match m.action(&tool.action) {
            None => problem(
                &mut out,
                format!("{at}.action"),
                format!("no action \"{}\" in contributes.actions", tool.action),
            ),
            Some(a) if a.effect != Effect::Read => problem(
                &mut out,
                format!("{at}.action"),
                "agents see read-effect tools only in plugin API 1.0",
            ),
            Some(_) => {}
        }
        if tool.description.trim().is_empty() || tool.description.len() > 1024 {
            problem(
                &mut out,
                format!("{at}.description"),
                "one to 1,024 characters",
            );
        }
    }
    for (i, e) in c.events.iter().enumerate() {
        let at = format!("contributes.events[{i}].type");
        match EVENT_TYPES.iter().find(|(t, _)| *t == e.kind) {
            None => problem(
                &mut out,
                at,
                format!(
                    "one of {}",
                    EVENT_TYPES
                        .iter()
                        .map(|(t, _)| *t)
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
            ),
            Some((_, "terminals")) if a.terminals.is_none() => {
                problem(&mut out, at, "needs abilities.terminals = \"read\"")
            }
            Some((_, "projects")) if a.projects.is_none() => {
                problem(&mut out, at, "needs abilities.projects = \"read\"")
            }
            Some((_, "agents")) if a.agents.is_none() => {
                problem(&mut out, at, "needs abilities.agents = \"read\"")
            }
            Some(_) => {}
        }
    }
    if let Some(skills) = &c.skills {
        let want = format!("skills/hyrplex-{}", m.name);
        if skills.dir.trim_end_matches('/') != want {
            problem(
                &mut out,
                "contributes.skills.dir",
                format!("must be \"{want}\""),
            );
        }
        if c.tools.is_empty() {
            problem(
                &mut out,
                "contributes.skills",
                "a skill is anchored to one of its tools; declare a tool",
            );
        }
    }
    (Some(manifest), out)
}

/// Front matter of a SKILL.md: `---\nkey: value\n…\n---\n` and the body.
fn front_matter(text: &str) -> Option<(Vec<(&str, &str)>, &str)> {
    let (front, body) = text.strip_prefix("---\n")?.split_once("\n---\n")?;
    let fields = front
        .lines()
        .filter_map(|l| l.split_once(':'))
        .map(|(k, v)| (k.trim(), v.trim()))
        .collect();
    Some((fields, body))
}

/// Checks a skill file for `manifest`.
pub fn check_skill(manifest: &Manifest, text: &[u8], out: &mut Vec<Problem>) {
    let at = format!("skills/hyrplex-{}/SKILL.md", manifest.name);
    if text.len() > limits::SKILL_MAX {
        problem(out, &at, format!("at most {} bytes", limits::SKILL_MAX));
        return;
    }
    let Ok(text) = std::str::from_utf8(text) else {
        problem(out, &at, "UTF-8 text");
        return;
    };
    let Some((fields, body)) = front_matter(text) else {
        problem(
            out,
            &at,
            "starts with front matter (---, name, description, version, tool, ---)",
        );
        return;
    };
    let field = |k: &str| fields.iter().find(|(key, _)| *key == k).map(|(_, v)| *v);
    let name = format!("hyrplex-{}", manifest.name);
    if field("name") != Some(name.as_str()) {
        problem(out, format!("{at}: name"), format!("must be {name}"));
    }
    if field("description").is_none_or(str::is_empty) {
        problem(out, format!("{at}: description"), "one line");
    }
    if field("version")
        .and_then(|v| v.parse::<u32>().ok())
        .is_none_or(|v| v == 0)
    {
        problem(out, format!("{at}: version"), "a whole number from 1");
    }
    let tools: Vec<String> = manifest
        .contributes
        .tools
        .iter()
        .map(|t| Manifest::mcp_name(&t.name))
        .collect();
    if !field("tool").is_some_and(|t| tools.iter().any(|x| x == t)) {
        problem(
            out,
            format!("{at}: tool"),
            format!("names one of its MCP tools: {}", tools.join(", ")),
        );
    }
    if body.trim().is_empty() {
        problem(out, &at, "has guidance after the front matter");
    }
}

/// Checks an action's input schema file: JSON, an object schema.
pub fn check_input_schema(path: &str, bytes: &[u8], out: &mut Vec<Problem>) {
    match serde_json::from_slice::<serde_json::Value>(bytes) {
        Err(e) => problem(out, path, format!("not JSON: {e}")),
        Ok(v) if v["type"] != "object" => {
            problem(out, path, "an input schema has \"type\": \"object\"")
        }
        Ok(_) => {}
    }
}

/// Everything `hyrplex plugin check <folder>` says: the manifest,
/// the files it names, and the release workflow's asset names.
pub fn check_folder(folder: &Path) -> Vec<Problem> {
    let mut out = Vec::new();
    let file = folder.join(crate::MANIFEST_FILE);
    let text = match std::fs::read_to_string(&file) {
        Ok(t) => t,
        Err(_) => {
            problem(&mut out, crate::MANIFEST_FILE, "missing");
            return out;
        }
    };
    let (manifest, mut problems) = check_manifest(&text);
    out.append(&mut problems);
    let Some(m) = manifest else { return out };
    if let Some(script) = &m.run.script
        && inside(script)
        && !folder.join(script).is_file()
    {
        problem(
            &mut out,
            "run.script",
            format!("{script} is not in the folder"),
        );
    }
    for (i, action) in m.contributes.actions.iter().enumerate() {
        if let Some(input) = action.input.as_deref().filter(|p| inside(p)) {
            match std::fs::read(folder.join(input)) {
                Ok(bytes) => check_input_schema(input, &bytes, &mut out),
                Err(_) => problem(
                    &mut out,
                    format!("contributes.actions[{i}].input"),
                    format!("{input} is not in the folder"),
                ),
            }
        }
    }
    if let Some(skills) = &m.contributes.skills
        && inside(&skills.dir)
    {
        match std::fs::read(folder.join(&skills.dir).join("SKILL.md")) {
            Ok(bytes) => check_skill(&m, &bytes, &mut out),
            Err(_) => problem(
                &mut out,
                "contributes.skills.dir",
                format!("{}/SKILL.md is missing", skills.dir),
            ),
        }
    }
    // A release workflow that names assets names them the way install looks
    // for them (gh's precompiled naming).
    if m.run.binary
        && let Ok(entries) = std::fs::read_dir(folder.join(".github/workflows"))
    {
        let want = format!("hyrplex-{}-", m.name);
        for entry in entries.flatten() {
            let path = entry.path();
            let Ok(text) = std::fs::read_to_string(&path) else {
                continue;
            };
            let names_assets = text.contains("hyrplex-") && text.contains("-darwin-");
            if names_assets && !text.contains(&want) {
                problem(
                    &mut out,
                    format!(".github/workflows/{}", entry.file_name().to_string_lossy()),
                    format!("release assets are named {want}<os>-<arch>"),
                );
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOOD: &str = r#"
api = "0.1"
name = "jira"
version = "1.2.0"
summary = "Jira issues for Hyrplex"
[run]
binary = true
[[contributes.commands]]
name = "sync"
summary = "Sync issues"
[[contributes.actions]]
id = "issue"
effect = "read"
[[contributes.tools]]
name = "jira_issue"
action = "issue"
description = "Read one issue"
"#;

    #[test]
    fn a_good_manifest_has_no_problems() {
        let (m, problems) = check_manifest(GOOD);
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(
            m.unwrap().asset_name("macos", "aarch64"),
            "hyrplex-jira-darwin-arm64"
        );
    }

    /// The reason goes into a sentence, so it is one line.
    #[test]
    fn a_table_given_twice_is_one_line() {
        let (m, problems) = check_manifest(&format!("{GOOD}[run]\nbinary = true\n"));
        assert!(m.is_none());
        assert!(problems[0].message.contains("duplicate"), "{problems:?}");
        assert!(!problems[0].message.contains('\n'), "{problems:?}");
    }

    #[test]
    fn each_listed_problem_is_named_by_its_path() {
        let cases: &[(&str, &str, &str)] = &[
            ("name = \"jira\"", "name = \"Jira!\"", "name"),
            (
                "name = \"jira_issue\"",
                "name = \"issue\"",
                "contributes.tools[0].name",
            ),
            (
                "action = \"issue\"",
                "action = \"nope\"",
                "contributes.tools[0].action",
            ),
            ("binary = true", "binary = true\nscript = \"x\"", "run"),
            ("api = \"0.1\"", "api = \"one\"", "api"),
            ("api = \"0.1\"", "api = \"*\"", "api"),
        ];
        for (from, to, path) in cases {
            let (_, problems) = check_manifest(&GOOD.replace(from, to));
            assert!(
                problems.iter().any(|p| p.path == *path),
                "{to}: {problems:?}"
            );
        }
        let (_, problems) = check_manifest(&format!("{GOOD}\n[abilities]\nfiles = \"all\"\n"));
        assert!(
            problems[0].message.contains("unknown field"),
            "{problems:?}"
        );
        let (_, problems) = check_manifest(&format!(
            "{GOOD}\n[[contributes.events]]\ntype = \"terminals.exited\"\n"
        ));
        assert!(problems.iter().any(|p| p.message.contains("terminals")));
    }

    #[test]
    fn hosts_and_names() {
        assert!(valid_host("api.example.com") && valid_host("*"));
        for h in ["127.0.0.1", "127.1", "1.0x7f", "a.localhost", "mac.local"] {
            assert!(!valid_host(h), "{h}");
        }
        assert!(!valid_host("localhost") && !valid_host("-a.b") && !valid_host("A.b"));
        assert!(valid_name("my-tool") && !valid_name("-x") && !valid_name(&"a".repeat(33)));
    }
}
