#!/usr/bin/env bash
# Makes target/models/toys.glb, which the game is built from. Needs the Blender of the flake.
# From the repository root: bash models/build.sh
set -euo pipefail

blender --background --python-exit-code 1 --python models/build.py -- target/models/toys.glb |
  grep triangles
