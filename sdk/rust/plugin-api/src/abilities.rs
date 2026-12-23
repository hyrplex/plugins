//! The ability catalogue: closed, and worded by Hyrplex, never by the
//! plugin. An unknown ability is a parse problem (`deny_unknown_fields`).

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Abilities {
    #[serde(default, skip_serializing_if = "ProjectsLevel::is_none")]
    pub projects: ProjectsLevel,
    #[serde(default, skip_serializing_if = "TerminalsLevel::is_none")]
    pub terminals: TerminalsLevel,
    #[serde(default, skip_serializing_if = "AgentsLevel::is_none")]
    pub agents: AgentsLevel,
    /// DNS names it may reach; `["*"]` is any host.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub network: Vec<String>,
    /// Service actions it may call by name.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub actions: Vec<String>,
}

#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "lowercase")]
pub enum ProjectsLevel {
    #[default]
    None,
    Read,
    Write,
}

impl ProjectsLevel {
    pub fn is_none(&self) -> bool {
        *self == ProjectsLevel::None
    }
}

#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "lowercase")]
pub enum TerminalsLevel {
    #[default]
    None,
    Read,
    Control,
}

impl TerminalsLevel {
    pub fn is_none(&self) -> bool {
        *self == TerminalsLevel::None
    }
}

#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "lowercase")]
pub enum AgentsLevel {
    #[default]
    None,
    /// When one needs the person, finishes or fails; never what it says.
    Read,
}

impl AgentsLevel {
    pub fn is_none(&self) -> bool {
        *self == AgentsLevel::None
    }
}

/// What every plugin may do, asked of no one: the actions its token
/// may call besides its grant.
pub const BASE_ACTIONS: &[&str] = &["plugin.capabilities", "plugin.self"];

/// The line the consent shows for sharing a plugin's skill.
pub const SKILL_LINE: &str = "Share its guide with your agents";

impl Abilities {
    /// Nothing beyond the base.
    pub fn is_base(&self) -> bool {
        *self == Abilities::default()
    }

    /// Normalised: hosts lowercased, both lists sorted and deduplicated.
    pub fn normalised(&self) -> Abilities {
        let mut out = self.clone();
        out.network = out.network.iter().map(|h| h.to_ascii_lowercase()).collect();
        out.network.sort();
        out.network.dedup();
        out.actions.sort();
        out.actions.dedup();
        out
    }

    /// Each ability in the catalogue's words, in a fixed order.
    pub fn lines(&self) -> Vec<String> {
        let a = self.normalised();
        let mut out = Vec::new();
        match a.projects {
            ProjectsLevel::None => {}
            ProjectsLevel::Read => out.push("Read the projects you added and their files".into()),
            ProjectsLevel::Write => out.push(
                "Change files in the projects you added (never Git's hooks or settings)".into(),
            ),
        }
        match a.terminals {
            TerminalsLevel::None => {}
            TerminalsLevel::Read => {
                out.push("See which terminals exist and when they open or exit".into())
            }
            TerminalsLevel::Control => out.push("Open, close and type into terminals".into()),
        }
        if !a.agents.is_none() {
            out.push("See when your agents need you, finish or fail, and in which projects".into());
        }
        for action in &a.actions {
            out.push(format!("Use the Hyrplex action {action}"));
        }
        if a.network == ["*"] {
            out.push("Reach any internet host".into());
        } else if !a.network.is_empty() {
            out.push(format!("Reach {}", a.network.join(", ")));
        }
        out
    }

    /// Whether `self` asks for no more than `granted`.
    pub fn within(&self, granted: &Abilities) -> bool {
        let (a, g) = (self.normalised(), granted.normalised());
        a.projects <= g.projects
            && a.terminals <= g.terminals
            && a.agents <= g.agents
            && a.actions.iter().all(|x| g.actions.contains(x))
            && (g.network == ["*"] || a.network.iter().all(|h| g.network.contains(h)))
    }
}

/// The grant hash: SHA-256 over the
/// normalised abilities and whether the skill is shared.
pub fn grant_hash(abilities: &Abilities, share_skill: bool) -> String {
    let body = serde_json::json!({
        "abilities": abilities.normalised(),
        "shareSkill": share_skill,
    });
    let digest = Sha256::digest(body.to_string().as_bytes());
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base_has_no_lines_and_more_is_worded_by_hyrplex() {
        assert!(Abilities::default().lines().is_empty());
        let a = Abilities {
            projects: ProjectsLevel::Read,
            network: vec!["API.example.com".into(), "api.example.com".into()],
            ..Default::default()
        };
        assert_eq!(
            a.lines(),
            [
                "Read the projects you added and their files",
                "Reach api.example.com"
            ]
        );
    }

    #[test]
    fn within_compares_each_ability() {
        let read = Abilities {
            projects: ProjectsLevel::Read,
            ..Default::default()
        };
        let write = Abilities {
            projects: ProjectsLevel::Write,
            ..Default::default()
        };
        assert!(read.within(&write));
        assert!(!write.within(&read));
        let agents = Abilities {
            agents: AgentsLevel::Read,
            ..Default::default()
        };
        assert!(!agents.within(&Abilities::default()) && agents.within(&agents));
        assert_eq!(agents.lines().len(), 1);
        let host = Abilities {
            network: vec!["a.test".into()],
            ..Default::default()
        };
        assert!(!host.within(&Abilities::default()));
        assert_ne!(
            grant_hash(&host, false),
            grant_hash(&Abilities::default(), false)
        );
        assert_eq!(
            grant_hash(&host, true),
            grant_hash(&host.normalised(), true)
        );
    }
}
