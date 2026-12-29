# Grand Petit Prix

[![CI](https://github.com/Vianpyro/karting-game/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/Vianpyro/karting-game/actions/workflows/ci.yml)
[![OpenSSF Scorecard](https://api.securityscorecards.dev/projects/github.com/Vianpyro/karting-game/badge)](https://scorecard.dev/viewer/?uri=github.com/Vianpyro/karting-game)

A kart racing game for one to ten players. They share one television with their phones as controllers, or play on their own PCs over the network, or mix both.

Work follows the order given by the [game design](docs/game-design.md). Today one grey track can be driven with a keyboard, gamepads or phones, alone, in split screen or over the network, without items or bots.

```sh
nix develop -c bash models/build.sh  # the karts, again after a change in models/
nix develop -c cargo run --release -p game --bin karting
```

F3 opens the debug mode, and F3 with a letter shows one of its tools. A pin beside a value, such as the frame rate or the ping, keeps it on screen once the debug mode is closed. Its reports hold the race, the last messages and the description of the computer, but no name or address. A development build can also pause, go back, move karts and tune the driving:

```sh
nix develop -c cargo run --release -p game --bin karting --features workshop
```

### Phones

Phones need the server, which delivers their page and pairs them with the game. It runs behind a reverse proxy that terminates HTTPS, forwards WebSockets and sets `X-Real-IP`.

```sh
docker run -p 53281:53281/udp --read-only --cap-drop ALL -e KARTING_ORIGIN=https://karts.example ghcr.io/vianpyro/karting-server
KARTING_SERVER=https://karts.example nix develop -c cargo run --release -p game --bin karting
```

A published game uses `https://gpp.thevhome.com` unless `KARTING_SERVER` gives another address. A development build has no server by default.

The lobby then shows a QR code. Phones reach the game directly over the local network when the firewall of the PC accepts UDP on ports 53282 to 53285. Otherwise, or from a guest network or mobile data, they go through the server, on UDP port 53281. The lobby says which phones do, since their input takes longer.

### Races over the network

The same server runs the races. Stations reach it over UDP on port 53281, which the router and the firewall have to let in. `KARTING_PLAY` gives them another address, such as `play.karts.example:53281`. The server looks that name up for the phones, so it needs a DNS that gives its public address. It also asks `github.com` for the newest release, to tell the games that are late.

With `KARTING_SERVER` set, the menu can create a room and shows its code, or join the room of a friend with theirs. F2 and F4 do the same from the keyboard. The Karts button opens the shelves where each player takes a kart, then a driver, and Select on a gamepad opens them from anywhere in the menu. Each PC may bring several players, up to ten in the room, and the race starts once every player has voted for a cup or is ready. In the settings, the one that opened the room can decide alone instead.

### A server of your own

[`deploy/compose.yaml`](deploy/compose.yaml) runs the server so that a new version can replace it during races. The image holds the `deploy` folder that goes with it. Put the public address in a `.env` file there, and have the reverse proxy forward HTTPS to port 8080 of the same machine.

```sh
docker run --rm --pull always ghcr.io/vianpyro/karting-server tar -C /srv -c deploy | tar -x
echo 'KARTING_ORIGIN=https://karts.example' > deploy/.env
bash deploy/update.sh
```

Run the first and the last command again for each new version. New rooms open on the new server at once, and waiting rooms move there with their code. The old server ends its races, for 15 minutes at most, and is then removed. A plain `docker compose up` may replace both at once, which cuts every race.

## Documentation

Published at <https://vianpyro.github.io/karting-game/>.

| Document | Contents |
|---|---|
| [Game design](docs/game-design.md) | What the game does, and the build order |
| [Architecture](https://vianpyro.github.io/karting-game/architecture.html) | Components, types and protocols |
| [Decision records](https://vianpyro.github.io/karting-game/adr.html) | Why each technical choice was made |

## Layout

| Path | Contents |
|---|---|
| `apps/game` | The game, built with Bevy |
| `apps/controller` | The phone page, in TypeScript |
| `apps/server` | The server, and its container |
| `deploy/` | What a host needs to run the server and replace it |
| `crates/` | Libraries, which do not depend on the game engine |
| `tracks/` | One file per track |
| `models/` | Blender scripts of the karts and their drivers |
| `fuzz/` | Fuzz targets of the decoders |
| `tests/` | Checks of the repository itself |
| `release/` | The files players download, and their version |
| `docs/`, `site/` | Documents and their web page |
| `spikes/` | Throwaway studies that settle a decision |

## Development

`nix develop` provides every tool. Without Nix, Windows and macOS need only the Rust version of `rust-toolchain.toml`. Linux also needs the development files of ALSA, udev, Wayland and xkbcommon. The game is built from `target/models/toys.glb`, which `models/build.sh` makes with Blender 5.3. Each run of the CI also keeps this file as its artifact `models`.

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo clippy --workspace --all-targets --features game/workshop -- -D warnings
cargo nextest run --workspace --features game/workshop
cargo mutants --workspace --exclude 'apps/game/**' --test-tool nextest --output target
cargo mutants --package game --features workshop --test-tool nextest --output target
cargo run --release -p game --example film -- 2 2560x1440 21 target  # pictures and frame times
cargo run --release -p game --example film -- 1 1920x1080 9 target Performances  # with the debug mode open
cargo run --release -p game --example film -- 1 2560x1440 21 target no-msaa  # without a part of the picture, to know its cost
cargo run --release -p game --example film -- 1 2560x1440 21 target passes  # with the time of the graphics card in each pass
cargo run --release -p game --example film -- 10 1920x1080 9 target inputs  # with what each driver presses
cargo run --release -p game --example film -- 1 2560x1440 21 target night  # by night; flat for plain colours, road-lights or no-lights for the headlights
xvfb-run --auto-servernum --server-args='-screen 0 1280x720x24' bash tests/smoke/window.sh target/debug/karting  # the game in a window
cargo run --release -p prediction --example cost  # time of a tick, and of a correction
bash tests/architecture/boundaries.sh
bash tests/policy/adr.sh origin/main
bash tests/policy/version.sh
bash site/build.sh
```

The phone page has its own checks, in `apps/controller`. The browser tests need the server and a station without a game.

```sh
npm ci && npm run check && npm test && npm run build
cargo build -p server && cargo build -p net --features station --example station
npm run e2e -- --project chromium
```

`cargo nextest run -p protocol` writes the types that the page shares with the Rust side.

## Licence

[GNU AGPL, version 3 or later](LICENSE).
