# Hyrplex plugins

The names people can use with `hpx plugin install NAME`, and which GitHub repository each one belongs to.

These are plugins for the Hyrplex CLI. Plugins for the desktop app can't be registered yet. They will be in this same list, and a name can be used only once.

**Registered is not reviewed.** An entry says who owns a name. Hyrplex hasn't checked the code. Read what a plugin asks for before you install it.

## What is here

- `index.json`: the signed list of names, once the first one is published.
- [`sdk/rust`](sdk/rust): the Rust SDK for CLI plugins. You don't need it: a plugin can be a script in any language.
- [`cli/notify`](cli/notify): Hyrplex's own notifications plugin, which tells your phone when an agent needs you. It can't be installed by name yet.

## Register your plugin

1. Publish it in a public repository named `hyrplex-NAME`, with a release.
2. Run `hpx plugin register OWNER/hyrplex-NAME` and send the form it opens.

You do this once. New releases need nothing here.

## Report a plugin

Open an issue with the plugin's name and what it did. Don't include secrets.

A harmful plugin is withdrawn. It can't be installed any more, and copies already installed stop as soon as a computer has the new index.

## License

The code here is under [Apache 2.0](LICENSE). Registered plugins have their own licenses.

## How the list works

`index.json` is signed, and Hyrplex refuses a copy with another signature or an older serial. The latest release of this repository is the one in use. Hyrplex keeps a copy and searches it on your computer: GitHub sees that the file was asked for, never what you typed.
