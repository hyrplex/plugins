# Hyrplex plugin index

The names people can use with `hpx plugin install NAME`, and which GitHub repository each one belongs to.

**Registered is not reviewed.** An entry says who owns a name. Hyrplex hasn't checked the code. Read what a plugin asks for before you install it.

## Register your plugin

1. Publish it in a public repository named `hyrplex-NAME`, with a release.
2. Run `hpx plugin register OWNER/hyrplex-NAME` and send the form it opens.

You do this once. New releases need nothing here.

## Report a plugin

Open an issue with the plugin's name and what it did. Don't include secrets.

A harmful plugin is withdrawn. It can't be installed any more, and copies already installed stop as soon as a computer has the new index.

## How it works

`index.json` is signed, and Hyrplex refuses a copy with another signature or an older serial. The latest release of this repository is the one in use. Hyrplex keeps a copy and searches it on your computer: GitHub sees that the file was asked for, never what you typed.
