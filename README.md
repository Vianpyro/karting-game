# karting-game

A kart racing game for one television and one to ten players, who drive with their phones. Working title.

The project is at the design stage. The only code is in `spikes/`, throwaway studies that settle the decisions marked "to validate".

| Document | Contents |
|---|---|
| [`docs/game-design.md`](docs/game-design.md) | What the game does, and the build order |
| [`docs/architecture.typ`](docs/architecture.typ) | Components, types and protocol |
| [`docs/adr/`](docs/adr/) | Why each technical choice was made |

Build the documents:

```sh
nix develop
mkdir -p target
typst compile --root . docs/pdf/adr.typ target/adr.pdf
typst compile --root . docs/pdf/architecture.typ target/architecture.pdf
```
