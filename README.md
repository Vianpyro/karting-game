# karting-game

[![CI](https://github.com/Vianpyro/karting-game/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/Vianpyro/karting-game/actions/workflows/ci.yml)
[![OpenSSF Scorecard](https://api.securityscorecards.dev/projects/github.com/Vianpyro/karting-game/badge)](https://scorecard.dev/viewer/?uri=github.com/Vianpyro/karting-game)

A kart racing game for one to ten players. They share one television with their phones as controllers, or play on their own PCs over the network, or mix both. The name is provisional.

Work follows the order given by the [game design](docs/game-design.md). Today one grey track can be driven with a keyboard or gamepads, alone or in split screen, without items or bots.

```sh
nix develop -c cargo run --release -p game --bin karting
```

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
| `crates/` | Libraries, which do not depend on the game engine |
| `tracks/` | One file per track |
| `fuzz/` | Fuzz targets of the decoders |
| `tests/` | Checks of the repository itself |
| `docs/`, `site/` | Documents and their web page |
| `spikes/` | Throwaway studies that settle a decision |

## Development

`nix develop` provides every tool. Without Nix, Windows and macOS need only the Rust version of `rust-toolchain.toml`. Linux also needs the development files of udev, Wayland and xkbcommon.

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo nextest run --workspace
cargo mutants --workspace --test-tool nextest --output target
cargo run --release -p game --example film -- 2 2560x1440 21 target  # pictures and frame times
bash tests/architecture/boundaries.sh
bash tests/policy/adr.sh origin/main
bash site/build.sh
```

## Licence

[GNU AGPL, version 3 or later](LICENSE).
