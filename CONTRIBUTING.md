# Contributing

- **Register or report a plugin:** open an [issue](https://github.com/hyrplex/plugins/issues/new/choose), not a pull request.
- **Security problems:** don't open an issue. See [SECURITY.md](SECURITY.md).
- **Bugs in the SDK or the notifications plugin:** open an issue, or send a pull request for a small fix.
- **Larger changes, and anything that changes what a plugin can do:** open an issue first. The other half is in the [main repository](https://github.com/hyrplex/hyrplex).

## Pull requests

Keep the change to one thing, add a test that fails without it, and run:

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

- The automatic checks start after a maintainer has looked at your change, each time you update it.
- We squash your pull request into one commit with your name on it.
- We develop this code together with Hyrplex and publish our own changes here as larger commits. Your change is carried into that work and stays in later versions.
- You're responsible for what you submit, also when an agent wrote it. Read and test it yourself.

Be kind: see the [code of conduct](CODE_OF_CONDUCT.md).

## License

By contributing, you agree that your contribution is under the [Apache License 2.0](LICENSE).
