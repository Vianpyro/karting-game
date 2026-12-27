#!/usr/bin/env bash
# Plays the game in a window with a keyboard and a mouse, with the debug mode open in the lobby and
# in a race. A drawing that the graphics card refuses stops the game.
# xvfb-run --auto-servernum --server-args='-screen 0 1280x720x24' bash tests/smoke/window.sh target/debug/karting
set -euo pipefail

folder=$(mktemp -d)
export XDG_CONFIG_HOME=$folder/config XDG_DATA_HOME=$folder/data NO_COLOR=1
unset WAYLAND_DISPLAY KARTING_SERVER
preferences=$XDG_CONFIG_HOME/grand-petit-prix/debug.toml
reports=$XDG_DATA_HOME/grand-petit-prix/rapports
mkdir -p "$(dirname "$preferences")"
printf '[outils.console]\naffichage = "debug"\nposition = [500.0, 300.0]\n' > "$preferences"

"$1" > "$folder/log" 2>&1 &
game=$!
trap 'kill "$game" 2>/dev/null || true; rm -r "$folder"' EXIT

fail() {
  echo "FAIL  $1"
  tail -n 40 "$folder/log"
  exit 1
}

wait_for() {
  local what=$1
  shift
  for _ in $(seq 120); do
    kill -0 "$game" 2>/dev/null || fail "$what: the game stopped"
    if "$@" > /dev/null 2>&1; then
      echo "ok    $what"
      return
    fi
    sleep 0.5
  done
  fail "$what: nothing after a minute"
}

# Held long enough for a slow frame to see it.
press() {
  xdotool keydown "$1"
  sleep 0.5
  xdotool keyup "$1"
  sleep 0.5
}

write() {
  xdotool mousemove 600 "$1" click 1
  sleep 1
  xdotool key --repeat 10 BackSpace
  xdotool type --delay 100 "$2"
  press Return
}

# The first shapes in 3D can freeze a software renderer for seconds, which loses keys.
until_done() {
  local what=$1 check=$2
  shift 2
  for _ in $(seq 12); do
    "$@"
    for _ in $(seq 10); do
      kill -0 "$game" 2>/dev/null || fail "$what: the game stopped"
      if "$check" > /dev/null; then
        echo "ok    $what"
        return
      fi
      sleep 0.5
    done
  done
  fail "$what: nothing after 12 attempts"
}

# The help fills the console, whose field then stays at the same height.
EMPTY=342
FULL=606

report() { write "$FULL" rapport; }
help_and_report() {
  write "$EMPTY" aide
  report
}
# The first key takes the keyboard back from the console. Then come the mode, the cup and the start.
start_and_report() {
  press Escape
  press space
  press Return
  press Return
  press Return
  report
}
leave_and_report() {
  press Escape
  press Escape
  report
}

kart_is_shown() { grep -A1 '^\[outils.kart\]' "$preferences" | grep '"debug"'; }
files() { find "$reports" -name "$1" 2>/dev/null | wc -l; }
in_race() { [ "$(files course.kart)" -gt 0 ]; }
in_lobby() { [ "$(($(files rapport.json) - $(files course.kart)))" -gt "$before" ]; }

wait_for "the window opens" xdotool search --name '^Grand Petit Prix$'
xdotool search --name '^Grand Petit Prix$' windowfocus --sync
sleep 3

xdotool keydown F3
press k
xdotool keyup F3
wait_for "F3 and a letter show a tool in the lobby" kart_is_shown

before=0
until_done "the console writes a report in the lobby" in_lobby help_and_report

until_done "the console writes a report of the race" in_race start_and_report

before=$(($(files rapport.json) - $(files course.kart)))
until_done "the debug mode stays open back in the lobby" in_lobby leave_and_report

press Escape
press F3
sleep 1
kill -0 "$game" 2>/dev/null || fail "closing the debug mode: the game stopped"
if grep ' ERROR ' "$folder/log"; then
  fail "the game reported errors"
fi
echo "ok    no error reported"
