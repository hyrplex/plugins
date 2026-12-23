# Rust SDK for Hyrplex CLI plugins

- `plugin-sdk`: connects your program to Hyrplex, answers tool calls and hears events.
- `plugin-api`: the manifest, the messages and their schemas, and the checks `hpx plugin check` runs.

The interface is early (0.1). A new minor version may change anything until 1.0, so name the exact commit you build with:

```toml
[dependencies]
hyrplex-plugin-sdk = { git = "https://github.com/hyrplex/plugins", rev = "COMMIT" }
```

```rust
use hyrplex_plugin_sdk::{Plugin, serving};

fn main() -> Result<(), String> {
    let mut plugin = Plugin::connect()?;
    if serving() {
        // Started for an agent's tool call: answer until Hyrplex ends it.
        return plugin.serve(|call| Ok(serde_json::json!({ "echo": call.input })));
    }
    println!("{}", plugin.call("plugin.self", serde_json::json!({})).map_err(|e| e.message)?);
    Ok(())
}
```

A complete plugin that uses it: [`cli/notify`](../../cli/notify).

The code is developed in Hyrplex's own repository and copied here. Please open an issue rather than a pull request.
