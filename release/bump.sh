#!/usr/bin/env bash
# Writes a version in the manifest of the workspace and in both lock files.
# From the repository root: bash release/bump.sh VERSION
set -euo pipefail

sed -i "/^\[workspace\.package\]/,/^\[/s/^version = .*/version = \"$1\"/" Cargo.toml
grep -qxF "version = \"$1\"" Cargo.toml
cargo update --workspace
# The fuzz targets have their own lock file, which holds the versions of the crates too.
cargo update --workspace --manifest-path fuzz/Cargo.toml
