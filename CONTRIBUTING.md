# Contributing

Bug reports and ideas are welcome as issues. Vulnerabilities follow [`SECURITY.md`](SECURITY.md). Agree on the approach in an issue before writing anything beyond a small fix.

1. Enter the development shell with `nix develop`, or install the Rust version of `rust-toolchain.toml`.
2. Enable the commit hook with `git config core.hooksPath .githooks`. Messages follow [Conventional Commits](https://www.conventionalcommits.org/).
3. Run the checks listed in the README before opening a pull request.

A change of architecture is decided in a record under [`docs/adr/`](docs/adr/). An accepted record is not edited. A new one supersedes it.

Models, sounds and tracks must be original, or carry a licence that allows them here. Nothing may come from an existing game.

Contributions are published under the project's licence, the GNU AGPL version 3 or later.
