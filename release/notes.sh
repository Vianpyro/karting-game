#!/usr/bin/env bash
# Prints the notes of a version: what players see, then how to start the game.
# From a clone with its whole history: bash release/notes.sh
set -euo pipefail

last=$(git describe --tags --abbrev=0 --match 'v[0-9]*' 2>/dev/null || true)

section() {
  local lines
  lines=$(git log --no-merges --full-history --reverse --format=%s "${last:+$last..}HEAD" -- apps crates tracks |
    sed -nE "s/^$2(\([^)]*\))?!?: (.)(.*)/- \U\2\E\3/p")
  [ -z "$lines" ] || printf '## %s\n\n%s\n\n' "$1" "$lines"
}

section New feat
section Faster perf
section Fixed fix
cat "$(dirname "$0")/install.md"
