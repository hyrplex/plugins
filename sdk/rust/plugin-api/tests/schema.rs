//! The published schemas equal the golden files
//! in `schema/`. A deliberate change is written with `HPX_BLESS=1`.

use std::path::Path;

use hyrplex_plugin_api::schema;

fn pinned(file: &str, live: serde_json::Value) {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("schema")
        .join(file);
    let text = format!("{}\n", serde_json::to_string_pretty(&live).unwrap());
    if std::env::var_os("HPX_BLESS").is_some() {
        std::fs::write(&path, &text).unwrap();
        return;
    }
    let golden = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("{}: {e}; write it with HPX_BLESS=1", path.display()));
    assert_eq!(
        golden, text,
        "{file} differs from the types: a minor version only adds; bless a deliberate change with HPX_BLESS=1"
    );
}

#[test]
fn manifest_schema_is_pinned() {
    pinned(schema::MANIFEST_SCHEMA_FILE, schema::manifest_schema());
}

#[test]
fn openrpc_is_pinned() {
    pinned(schema::OPENRPC_FILE, schema::openrpc());
}
