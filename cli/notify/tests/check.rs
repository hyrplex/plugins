//! The plugin passes the static check.

#[test]
fn it_passes_plugin_check() {
    let problems = hyrplex_plugin_api::check::check_folder(hpx_plugin_notify::folder());
    assert!(problems.is_empty(), "{problems:?}");
    assert!(hpx_plugin_notify::path().is_file());
}
