#import "../template.typ": adr, validation

== ADR-0023: A fork of wgpu with one commit <adr-0023>

*Status:* accepted on 2026-12-25, to validate.

=== Context

Bevy draws through wgpu. On the target PC of #adr("0019"), one view at 2560 × 1440 with 4x MSAA kept the graphics card busy for 3.8 ms, over the 2.78 ms of a frame. About 2 ms of it was not drawing. Clearing the picture took 1.24 ms, and merging its samples 0.73 ms.

A GeForce card normally does both on compressed memory, for much less. wgpu 30 places every picture in blocks of memory shared with others. When each picture that is drawn on gets memory of its own, both costs nearly vanish on that PC, and the card takes 1.9 ms for the same picture. The likely reason is that the driver compresses only pictures that own their memory. A GeForce RTX 3070 Ti gains nothing and loses nothing.

No setting of wgpu or Bevy asks for this. Smaller shared blocks made no difference, and the development version of wgpu read on 2026-12-25 still shares them.

=== Options considered

#table(
  columns: (3.6cm, 1fr, 1fr),
  stroke: 0.5pt,
  [*Option*], [*Pros*], [*Cons*],
  [Another antialiasing, or none], [No change to wgpu.], [Shows in the picture, which #adr("0014") refuses.],
  [A copy of `wgpu-hal` in this repository], [Builds without another repository.], [2.4 MB of code from others, and the change is hard to tell from the rest.],
  [A fork, as a Git submodule], [The version is pinned.], [Every clone, worktree and workflow has to fetch it, and Cargo pins a commit by itself.],
  [A fork, pinned by Cargo], [One commit on top of a release, ready to be proposed to wgpu.], [The commit moves by hand to each version of wgpu that Bevy takes.],
)

=== Decision

`Cargo.toml` replaces the crates of wgpu with those of `github.com/Vianpyro/wgpu`, pinned to a commit. All ten are replaced, because they only work together. The branch is named after the release it starts from and holds one commit more. With it, wgpu asks the driver which pictures should own their memory, and does as it says. On both GeForce cards the answer is yes for large pictures and no for small ones. `deny.toml` allows no other Git source.

The change is proposed to wgpu. The fork goes away with the first version of Bevy whose wgpu has it.

=== Consequences

- An update of Bevy that brings another wgpu needs a new branch of the fork first. If the versions differ, Cargo warns that the replacement is unused and builds the wgpu of crates.io, so the game works and is only slower.
- `cargo deny` does not match advisories with crates from Git. Those on wgpu and naga have to be followed in their own repository.
- The first build of a machine downloads about 120 MB more.
- The change is in the Vulkan part of wgpu. Direct3D and Metal are as before, and neither has been measured.

#validation("V-0023")[
  On the target PC, the time of the graphics card with one view at 2560 × 1440 differs by less than 0.5 ms with and without MSAA. The game then meets the table of #adr("0019").
]
