#!/usr/bin/env bash
# Starts the server, or replaces it by the newest image. New rooms open on the new server at once.
# The old one ends its races, for 15 minutes at most, and is then removed.
set -euo pipefail
cd "$(dirname "$0")"

# Seconds. The old server gives its last rooms away a little before.
readonly PATIENCE=960

status() {
  docker exec "$1" wget -qO- http://127.0.0.1:8080/status 2> /dev/null || true
}

wait_for() {
  local seconds=$1
  shift
  for _ in $(seq "$seconds"); do
    if "$@"; then
      return 0
    fi
    sleep 1
  done
  return 1
}

is_leaving() {
  [[ $(status "$1") == *'"leaving":true'* ]]
}

is_done() {
  [[ $(status "$1") == '{"rooms":0,"phones":0,"leaving":true}' ]]
}

remove() {
  docker rm --force "$1" > /dev/null
}

# Compose would start these again beside the new one, and the last to start gets the new rooms.
for container in $(docker compose ps --all --quiet --status exited --status created --status dead server); do
  remove "$container"
done
mapfile -t old < <(docker compose ps --quiet server)
docker compose up --detach --no-recreate --no-deps front
if [ ${#old[@]} -eq 0 ]; then
  docker compose up --detach --no-deps --wait server
  echo "The server is ready."
  exit
fi

undo() {
  local container
  for container in $(docker compose ps --all --quiet server); do
    if [[ " ${old[*]} " != *" $container "* ]]; then
      docker logs --tail 20 "$container" >&2 || true
      remove "$container"
    fi
  done
  echo "$1. The old server goes on." >&2
  exit 1
}

docker compose up --detach --no-recreate --no-deps --wait --wait-timeout 60 --scale "server=$((${#old[@]} + 1))" server ||
  undo "The new server does not start"
for container in "${old[@]}"; do
  wait_for 20 is_leaving "$container" || undo "The front does not know the new server"
done
echo "The new server is ready. The old one ends its races."
for container in "${old[@]}"; do
  wait_for "$PATIENCE" is_done "$container" || echo "The old server is removed after its last call."
  remove "$container"
done
echo "The old server is removed."
