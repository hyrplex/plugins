//! The notifications plugin for tests in other packages: Cargo names a
//! binary's path only to its own package's tests, so this says where the
//! built `hyrplex-notify` is (beside the running test, as
//! `hpx_daemon_bin::path` finds the daemon), and where its manifest folder
//! is. `cargo test --workspace` builds it: this package has a test.

use std::path::{Path, PathBuf};

/// The built `hyrplex-notify` for this test run.
pub fn path() -> PathBuf {
    let exe = std::env::current_exe().expect("the test knows its own path");
    let name = format!("hyrplex-notify{}", std::env::consts::EXE_SUFFIX);
    exe.ancestors()
        .skip(1)
        .take(6)
        .map(|dir| dir.join(&name))
        .find(|bin| bin.is_file())
        .unwrap_or_else(|| {
            panic!(
                "no {name} above {}: build it with `cargo build -p hpx-plugin-notify` (or run `cargo test --workspace`)",
                exe.display()
            )
        })
}

/// The plugin's folder: its `hyrplex-plugin.toml`.
pub fn folder() -> &'static Path {
    Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/plugin"))
}
