#!/usr/bin/env bash
set -euo pipefail
cd "$SRC/karting-game"

# Lets the stable Rust of the project take the flags of the sanitizers.
unset RUSTUP_TOOLCHAIN
export RUSTC_BOOTSTRAP=1
cargo fuzz build --release --debug-assertions

for target in $(cargo fuzz list); do
  cp "fuzz/target/x86_64-unknown-linux-gnu/release/$target" "$OUT/"
done
zip -j "$OUT/track_file_seed_corpus.zip" tracks/*.toml
