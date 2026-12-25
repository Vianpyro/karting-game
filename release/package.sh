#!/usr/bin/env bash
# Puts a built game in the file players download, with its licences.
# From the repository root: bash release/package.sh linux|macos|windows PROGRAM NOTICES VERSION
set -euo pipefail

system=$1 program=$2 notices=$3 version=$4
out=$PWD/target/package
rm -rf "$out"
folder=$out/grand-petit-prix
mkdir -p "$folder"
cp LICENSE "$folder/LICENSE.txt"
cp "$notices" "$folder/THIRD-PARTY.txt"
cp apps/game/assets/fonts/OFL.txt "$folder/FONT.txt"

case $system in
  linux)
    install -m 755 "$program" "$folder/grand-petit-prix"
    tar -C "$out" -czf "$out/grand-petit-prix-linux.tar.gz" grand-petit-prix
    ;;
  macos)
    app="$folder/Grand Petit Prix.app"
    mkdir -p "$app/Contents/MacOS"
    sed "s/VERSION/$version/" release/macos/Info.plist > "$app/Contents/Info.plist"
    install -m 755 "$program" "$app/Contents/MacOS/grand-petit-prix"
    codesign --force --sign - "$app"
    codesign --verify --strict "$app"
    ditto -c -k --keepParent "$folder" "$out/grand-petit-prix-macos.zip"
    ;;
  windows)
    cp "$program" "$folder/grand-petit-prix.exe"
    (cd "$out" && 7z a -bso0 grand-petit-prix-windows.zip grand-petit-prix)
    ;;
  *)
    echo "unknown system: $system" >&2
    exit 2
    ;;
esac
