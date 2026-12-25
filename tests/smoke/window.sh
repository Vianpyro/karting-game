#!/usr/bin/env bash
# Plays the game in a window with a keyboard and a mouse, with the debug mode open in the lobby and
# in a race. A drawing that the graphics card refuses stops the game.
# xvfb-run --auto-servernum --server-args='-screen 0 1280x720x24' bash tests/smoke/window.sh target/debug/karting
set -euo pipefail

folder=$(mktemp -d)
export XDG_CONFIG_HOME=$folder/config XDG_DATA_HOME=$folder/data NO_COLOR=1
unset WAYLAND_DISPLAY KARTING_SERVER
preferences=$XDG_CONFIG_HOME/karting/debug.toml
reports=$XDG_DATA_HOME/karting/rapports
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
  xdotool type --delay 100 "$2"
  press Return
}

# The help fills the console, whose field then stays at the same height.
EMPTY=342
FULL=606

kart_is_shown() { grep -A1 '^\[outils.kart\]' "$preferences" | grep '"debug"'; }
races() { find "$reports" -name course.kart | wc -l; }
reports() { find "$reports" -name rapport.json | wc -l; }
report_of_a_race() { [ "$(races)" -eq 1 ]; }
report_without_a_race() {
  [ "$(reports)" -eq 2 ] && [ "$(races)" -eq 1 ]
}

wait_for "the window opens" xdotool search --name '^Karting$'
xdotool search --name '^Karting$' windowfocus --sync
sleep 3

xdotool keydown F3
press k
xdotool keyup F3
wait_for "F3 and a letter show a tool in the lobby" kart_is_shown

press space
press Return
sleep 3
write "$EMPTY" aide
write "$FULL" rapport
wait_for "the console writes a report of the race" report_of_a_race

# The first takes the keyboard back from the console.
press Escape
press Escape
sleep 1
write "$FULL" rapport
wait_for "the debug mode stays open back in the lobby" report_without_a_race

press Escape
press F3
sleep 1
kill -0 "$game" 2>/dev/null || fail "closing the debug mode: the game stopped"
if grep ' ERROR ' "$folder/log"; then
  fail "the game reported errors"
fi
echo "ok    no error reported"
