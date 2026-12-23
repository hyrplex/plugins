//! The Hyrplex plugin API: what a CLI plugin declares and
//! how it talks to the service.
//!
//! - [`manifest`]: `hyrplex-plugin.toml`, strict for authors
//!   (`deny_unknown_fields`).
//! - [`abilities`]: the closed ability catalogue, worded by Hyrplex.
//! - [`wire`]: the messages on the service connection, tolerant of
//!   unknown fields.
//! - [`check`]: the static conformance check `hyrplex plugin check` runs,
//!   and the install validation.
//! - [`schema`]: the published JSON Schema and OpenRPC documents,
//!   generated from these types and pinned by golden files.
//!
//! This crate is the contract: it never depends on the core, the kernel or
//! a feature, so an SDK can use it alone. Before 1.0 a
//! minor version may change anything; from 1.0 it only adds.

pub mod abilities;
pub mod check;
pub mod manifest;
pub mod schema;
pub mod wire;

pub use abilities::{Abilities, ProjectsLevel, TerminalsLevel};
pub use check::{Problem, check_folder, check_manifest};
pub use manifest::{Contributes, Manifest, Run};

/// The plugin API this Hyrplex implements: `major.minor.patch`.
pub const API_VERSION: &str = "0.1.0";

/// The manifest's file name, at the repository root.
pub const MANIFEST_FILE: &str = "hyrplex-plugin.toml";

/// The argument a plugin is started with to serve actions, tools and events.
pub const SERVE_ARG: &str = "--hyrplex-serve";

/// The file descriptor the launch token is read from, once, at start.
pub const TOKEN_FD: i32 = 3;

/// The file descriptor of the plugin's connection to the service: the
/// launcher connects and hands it over, so a fenced plugin needs no socket
/// of its own. `HYRPLEX_API` reads `fd:4`.
pub const API_FD: i32 = 4;

/// The environment the plugin gets, beside `HOME`, `PATH`, the locale,
/// `TMPDIR` and, in run mode, `TERM`.
pub const ENV_ID: &str = "HYRPLEX_PLUGIN_ID";
pub const ENV_DATA: &str = "HYRPLEX_PLUGIN_DATA";
pub const ENV_API: &str = "HYRPLEX_API";

/// Limits every implementation keeps.
pub mod limits {
    /// The longest plugin name.
    pub const NAME_MAX: usize = 32;
    /// Every wire message.
    pub const MESSAGE_MAX: usize = 4 * 1024 * 1024;
    /// A serve process says hello within this.
    pub const CONNECT_MS: u64 = 5_000;
    /// An `invoke` deadline by default, and the most an action may declare.
    pub const DEADLINE_MS: u64 = 2_000;
    pub const DEADLINE_MAX_MS: u64 = 60_000;
    /// An event's handler has this long.
    pub const EVENT_MS: u64 = 30_000;
    /// Events waiting for one plugin; the oldest are dropped.
    pub const EVENTS_MAX: usize = 256;
    /// An event that waited longer is dropped: it is old news.
    pub const EVENT_AGE_MS: u64 = 5 * 60 * 1000;
    /// After `shutdown` the process group is killed after this.
    pub const SHUTDOWN_MS: u64 = 2_000;
    /// A serve process exits after this long without a request.
    pub const IDLE_MS: u64 = 10 * 60 * 1000;
    /// Serve processes at once.
    pub const SERVE_MAX: usize = 8;
    /// Crashes or deadline kills within [`CRASH_WINDOW_MS`] that stop it.
    pub const CRASH_MAX: usize = 3;
    pub const CRASH_WINDOW_MS: u64 = 5 * 60 * 1000;
    /// Resident memory over this ends the process (a crash).
    pub const RSS_MAX: u64 = 1024 * 1024 * 1024;
    /// A SKILL.md.
    pub const SKILL_MAX: usize = 32 * 1024;
    /// Archive bounds.
    pub const FILES_MAX: usize = 5_000;
    pub const SOURCE_MAX: u64 = 20 * 1024 * 1024;
    pub const BINARY_MAX: u64 = 100 * 1024 * 1024;
    /// Network hosts one plugin may name.
    pub const HOSTS_MAX: usize = 32;
    /// A plugin's stderr kept for `hyrplex plugin logs`.
    pub const LOG_MAX: usize = 256 * 1024;
    /// A launch token's life at most.
    pub const TOKEN_LIFE_MS: u64 = 24 * 60 * 60 * 1000;
}

/// Whether a range also takes the next early version, which may differ in
/// anything: before 1.0 a plugin names the one it was built for.
pub fn too_wide(range: &str) -> bool {
    let ours = semver::Version::parse(API_VERSION).expect("a valid version");
    let next = semver::Version::new(0, ours.minor + 1, 0);
    ours.major == 0 && semver::VersionReq::parse(range).is_ok_and(|r| r.matches(&next))
}

/// Whether this Hyrplex fits a manifest's `api` range.
pub fn api_fits(range: &str) -> Result<bool, String> {
    let req = semver::VersionReq::parse(range).map_err(|e| e.to_string())?;
    let ours = semver::Version::parse(API_VERSION).expect("a valid version");
    Ok(req.matches(&ours))
}
