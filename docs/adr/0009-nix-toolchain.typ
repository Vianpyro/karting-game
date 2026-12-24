#import "../template.typ": adr, validation

== ADR-0009: Toolchain pinned by a Nix flake <adr-0009>

*Status:* proposed.

=== Context

The build needs Rust, Node, Blender, Typst and the graphics libraries Bevy links to. The reference PC runs NixOS. Its nixpkgs channel provides Rust 1.95, which is older than the 1.97.1 required by Bevy 0.20.1.

=== Options considered

#table(
  columns: (3.4cm, 1fr, 1fr),
  stroke: 0.5pt,
  [*Option*], [*Pros*], [*Cons*],
  [Development container], [Same image on any system.], [Reaching the GPU and the display from a container is extra configuration on NixOS, and the game has to run on the real screen.],
  [Nix flake], [Direct access to the GPU; every version locked; usable in CI.], [Contributors need Nix.],
)

=== Decision

`flake.nix` provides the development shell. Rust comes from an overlay that reads `rust-toolchain.toml`, so the version is written once. CI reads the same `rust-toolchain.toml` for Rust, since it also builds on Windows and macOS, and uses the flake for the documents and the models. Dependencies are locked by `flake.lock`, `Cargo.lock` and `package-lock.json`.

=== Consequences

- Nothing is installed permanently on the PC.
- Developing on Windows or macOS needs only Rust, except for the models.

#validation("V-0009")[
  From a fresh clone, `nix develop` followed by the build command produces a game that opens a window on the reference PC.
]
