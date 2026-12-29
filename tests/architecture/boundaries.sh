#!/usr/bin/env bash
# Compares the crate graph with the dependencies the architecture allows, listed below.
# From the repository root: bash tests/architecture/boundaries.sh
set -euo pipefail

declare -A allowed=(
  [input]=""
  [track]=""
  [protocol]="input sim track"
  [bots]="input sim track"
  [director]="bots input shapes sim sound track"
  [session]="input sim track"
  [authority]="bots input protocol session sim track"
  [prediction]="bots input protocol sim track authority session"
  [sim]="input track"
  [shapes]="sound track"
  [sound]=""
  [replay]="input sim track"
  [net]="authority input net prediction protocol session sim track"
  [server]="net track"
  [game]="authority bots director prediction input net protocol replay shapes sim sound track"
)
# Crates that only one component may use.
declare -A owner=([bevy]=game [rodio]=game [quinn]=net [str0m]=net [axum]=net [tokio-tungstenite]=net [reqwest]=net)

failed=0
fail() { echo "FAIL  $1"; failed=1; }

metadata=$(cargo metadata --format-version 1 --no-deps --locked)
mapfile -t members < <(jq -r '.packages[].name' <<<"$metadata")

for member in "${members[@]}"; do
  if [ -z "${allowed[$member]+set}" ]; then
    fail "$member is not in the list of tests/architecture/boundaries.sh"
    continue
  fi
  while read -r dependency; do
    # A crate names itself to turn on a feature in its own tests.
    [ -n "$dependency" ] && [ "$dependency" != "$member" ] || continue
    if [[ " ${members[*]} " == *" $dependency "* && " ${allowed[$member]} " != *" $dependency "* ]]; then
      fail "$member may not depend on $dependency"
    fi
    if [ -n "${owner[$dependency]:-}" ] && [ "${owner[$dependency]}" != "$member" ]; then
      fail "$member may not use $dependency, which belongs to ${owner[$dependency]}"
    fi
  done < <(jq -r --arg name "$member" '.packages[] | select(.name == $name) | .dependencies[].name' <<<"$metadata")
done

[ "$failed" -eq 0 ] && echo "ok    boundaries of ${#members[@]} crates"
exit "$failed"
