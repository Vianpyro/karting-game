#!/usr/bin/env bash
# Checks the version and the notes that a history gives, in a repository made for it.
# From the repository root: bash tests/policy/version.sh
set -euo pipefail

scripts=$PWD/release
folder=$(mktemp -d)
trap 'rm -rf "$folder"' EXIT
cd "$folder"
export GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_SYSTEM=/dev/null
export GIT_AUTHOR_NAME=test GIT_AUTHOR_EMAIL=test@example.invalid
export GIT_COMMITTER_NAME=test GIT_COMMITTER_EMAIL=test@example.invalid
git init -q
mkdir apps docs

commit() {
  echo "$2" >> "$1/file"
  git add .
  git commit -qm "$2"
}
expect() {
  local got
  got=$(bash "$scripts/version.sh")
  [ "$got" = "$1" ] || { echo "FAIL  after \"$(git log -1 --format=%s)\": \"$got\", not \"$1\""; exit 1; }
}

commit docs "docs: describe the game"
expect ""
commit apps "feat: drive"
expect 0.1.0
git tag v0.1.0
expect ""
commit apps "test: drive further"
commit docs "feat: draw a kart"
expect ""
commit apps "build(deps): update crates"
expect 0.1.1
commit apps "feat(game): drift"
commit apps "fix(game): stop at the wall"
expect 0.2.0
notes=$(bash "$scripts/notes.sh")
[[ $notes == *$'## New\n\n- Drift\n\n## Fixed\n\n- Stop at the wall\n\n## Installing'* ]] ||
  { echo "FAIL  notes:"; echo "$notes"; exit 1; }
git tag v0.2.0
git switch -qc side
commit apps "fix: brake"
git switch -q -
commit docs "docs: explain"
git merge -q --no-ff -m "Merge branch 'side'" side
expect 0.2.1
commit apps "feat!: change the messages"
expect 0.3.0
git tag v1.9.3
commit apps "$(printf 'refactor: read tracks again\n\nBREAKING CHANGE: old tracks are refused')"
expect 2.0.0

echo "ok    versions"
