#!/usr/bin/env bash
# Prints the version HEAD deserves, or nothing when players would see no change since the last one.
# Until 1.0.0, a breaking change only raises the second number.
# From a clone with its whole history: bash release/version.sh
set -euo pipefail

last=$(git describe --tags --abbrev=0 --match 'v[0-9]*' 2>/dev/null || true)

level=none
while IFS= read -r -d '' message; do
  subject=${message%%$'\n'*}
  type=${subject%%[(!:]*}
  if [[ ${subject%%:*} == *! ]] || grep -qE '^BREAKING[ -]CHANGE: ' <<<"$message"; then
    level=breaking
    break
  fi
  case $type in
    feat) level=feature ;;
    build | fix | perf | refactor | revert) [ "$level" = feature ] || level=fix ;;
  esac
done < <(git log -z --no-merges --full-history --format=%B "${last:+$last..}HEAD" -- \
  apps crates tracks Cargo.lock Cargo.toml rust-toolchain.toml)

[ "$level" != none ] || exit 0
[ -n "$last" ] || { echo 0.1.0; exit 0; }

IFS=. read -r major minor patch <<<"${last#v}"
[ "$level$major" != breaking0 ] || level=feature
case $level in
  breaking) echo "$((major + 1)).0.0" ;;
  feature) echo "$major.$((minor + 1)).0" ;;
  fix) echo "$major.$minor.$((patch + 1))" ;;
esac
