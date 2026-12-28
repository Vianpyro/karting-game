#!/usr/bin/env bash
# Replaces a server by another during a race, with the files that a host takes from the new image.
# bash tests/deploy/handover.sh <old image> <old source> <new image> <new source>
# Each source holds target/debug/examples/racer, a player of that version.
set -euo pipefail

old_image=$1
old_source=$(realpath "$2")
new_image=$3
new_source=$(realpath "$4")
folder=$(mktemp -d)
update=$folder/deploy/update.sh
export COMPOSE_PROJECT_NAME=karting-handover KARTING_PULL=never
export KARTING_WEB=127.0.0.1:18080 KARTING_UDP=127.0.0.1:53391 KARTING_PLAY=127.0.0.1:53391
export KARTING_ORIGIN=https://karts.example KARTING_IMAGE=$old_image
server=http://$KARTING_WEB

in_project() {
  (cd "$(dirname "$update")" && docker compose "$@")
}

close() {
  exec 5>&- 6>&- 7>&- 8>&- || true
  in_project down --timeout 2 > "$folder/down" 2>&1 || cat "$folder/down"
  docker image rm karting-server:broken > /dev/null 2>&1 || true
  rm -r "$folder"
}
trap close EXIT

fail() {
  echo "FAIL  $1"
  tail -n 15 "$folder"/*.log
  in_project logs --tail 40
  exit 1
}

# The last line of a player that is not about the time.
seen() {
  grep -v ^tick "$folder/$1.log" | tail -n 1
}

ticks() {
  grep -c ^tick "$folder/$1.log" || true
}

wait_for() {
  local player=$1 wanted=$2
  for _ in $(seq 150); do
    # shellcheck disable=SC2053 # A pattern.
    [[ $(seen "$player") == $wanted ]] && return
    sleep 0.2
  done
  fail "$player: waited for '$wanted'"
}

play() {
  local source=$1 player=$2
  shift 2
  mkfifo "$folder/$player"
  "$source/target/debug/examples/racer" "$server" "$@" < "$folder/$player" > "$folder/$player.log" 2>&1 &
}

# Of the invitation, which a server and its players must share.
version() {
  sed -n "s/^pub const VERSION: u8 = \([0-9]*\);/\1/p" "$1/crates/protocol/src/invitation.rs"
}

servers() {
  in_project ps --quiet server | wc -l
}

goes_on() {
  local before
  before=$(ticks "$1")
  sleep 3
  [ "$(ticks "$1")" -gt "$before" ] || fail "$1: the race stopped"
  ! grep -q connecting <(tail -n +2 "$folder/$1.log") || fail "$1: the race was cut"
}

old_version=$(version "$old_source")
new_version=$(version "$new_source")
[ -n "$old_version" ] && [ -n "$new_version" ] || fail "a source has no version"

docker run --rm --network none "$new_image" tar -C /srv -c deploy | tar -x -C "$folder"
bash "$update"
play "$old_source" racing
exec 5> "$folder/racing"
play "$old_source" waiting
exec 6> "$folder/waiting"
wait_for racing 'lobby * 1'
wait_for waiting 'lobby * 1'
race=$(seen racing | cut -d ' ' -f 2)
lobby=$(seen waiting)
echo start >&5
wait_for racing 'race *'
goes_on racing
echo "ok    a race and a room are open"

printf 'FROM %s\nCMD ["false"]\n' "$new_image" | docker build --quiet --tag karting-server:broken - > /dev/null
if KARTING_IMAGE=karting-server:broken bash "$update" > "$folder/broken.log" 2>&1; then
  fail "a server that does not start replaced the old one"
fi
[ "$(servers)" = 1 ] || fail "the broken server was not removed"
goes_on racing
[ "$(seen waiting)" = "$lobby" ] || fail "the room did not stay"
echo "ok    a server that does not start changes nothing"

# As left by an update that was interrupted.
in_project up --no-start --no-recreate --no-deps --scale server=2 server > "$folder/extra.log" 2>&1
stopped=$(in_project ps --all --quiet --status created server)
[ -n "$stopped" ] || fail "there is no stopped server"
KARTING_IMAGE=$new_image bash "$update" > "$folder/update.log" 2>&1 &
updating=$!
# Docker may take long to create a container on a busy computer.
until grep -q "new server is ready" "$folder/update.log"; do
  kill -0 "$updating" 2> /dev/null || fail "the update stopped"
  sleep 0.2
done
for _ in $(seq 25); do
  grep -q connecting <(tail -n +2 "$folder/waiting.log") && break
  sleep 0.2
done
grep -q connecting <(tail -n +2 "$folder/waiting.log") || fail "the room did not move"
! docker inspect "$stopped" > /dev/null 2>&1 || fail "the stopped server is used again"
if [ "$old_version" = "$new_version" ]; then
  wait_for waiting "$lobby"
  echo start >&6
  wait_for waiting 'race *'
  echo "ok    the room moved with its code, and races on the new server"
else
  wait_for waiting 'refused Version'
  echo "ok    the players of the room are asked for the new version"
fi

goes_on racing
[ "$(servers)" = 2 ] || fail "the old server did not wait for its race"
play "$old_source" late "$race"
exec 7> "$folder/late"
wait_for late "race $race 2"
play "$new_source" new
exec 8> "$folder/new"
wait_for new 'lobby * 1'
echo "ok    the race goes on, and is still found by its code"

echo lobby >&5
wait "$updating" || fail "the update failed"
[ "$(servers)" = 1 ] || fail "the old server is still there"
if [ "$old_version" = "$new_version" ]; then
  after="lobby $race 2"
else
  after='refused Version'
fi
wait_for racing "$after"
wait_for late "$after"
echo "ok    the old server left after its last race"
