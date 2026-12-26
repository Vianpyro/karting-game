# Spikes

Throwaway code, deleted once the decision it settles is final. Run from the repository root, inside `nix develop`.

Render budget (ADR-0007), with the number of views, the scale, `disc` or `maps`, the seconds measured, the size of the picture and the frames the GPU may lag behind:

```sh
CARGO_TARGET_DIR=target/spike-render cargo run --release --manifest-path spikes/render/Cargo.toml --bin render-spike -- 10 1.0 disc 60 3840x2160 0
```

Generated models (ADR-0006), rendered by Bevy into `target/look`:

```sh
mkdir -p target/models target/look
blender -b --python spikes/models/kart.py -- target/models/kart_a.glb 7 "#ee5b3a" "#f7d774"
blender -b --python spikes/models/kart.py -- target/models/kart_b.glb 3 "#24a39a" "#ff8f6b"
blender -b --python spikes/models/kart.py -- target/models/kart_c.glb 5 "#8a4fd0" "#ffb3c7"
blender -b --python spikes/models/kitchen.py -- target/models/kitchen.glb
CARGO_TARGET_DIR=target/spike-render cargo run --release --manifest-path spikes/render/Cargo.toml --bin look -- "$PWD/target/models" "$PWD/target/look"
```

Sounds with echoes and the grounds that no track has yet (ADR-0025), written into `target/sounds4`:

```sh
CARGO_TARGET_DIR=target/spike-sound cargo run --release --manifest-path spikes/sound/Cargo.toml --bin sound-spike -- target/sounds4
```

The kitchen of the mock-ups drawn by the game (ADR-0027), as pictures in `target/look` and with the time of the graphics card. `night` works in place of `workshop`:

```sh
mkdir -p target/kitchen target/look
blender -b --python spikes/art/scene.py -- workshop target/kitchen 64 export
cargo run --release -p game --example kitchen -- workshop target/kitchen target/look 2560x1440
```
