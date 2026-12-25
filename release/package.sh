#!/usr/bin/env bash
# Puts a built game in the file players download, with its licences.
# From the repository root: bash release/package.sh linux|macos|windows PROGRAM NOTICES VERSION
set -euo pipefail

system=$1 program=$2 notices=$3 version=$4
out=$PWD/target/package
rm -rf "$out"
folder=$out/karting
mkdir -p "$folder"
cp LICENSE "$folder/LICENSE.txt"
cp "$notices" "$folder/THIRD-PARTY.txt"
cp apps/game/assets/fonts/OFL.txt "$folder/FONT.txt"

case $system in
  linux)
    install -m 755 "$program" "$folder/karting"
    tar -C "$out" -czf "$out/karting-linux.tar.gz" karting
    ;;
  macos)
    app=$folder/Karting.app
    mkdir -p "$app/Contents/MacOS"
    sed "s/VERSION/$version/" release/macos/Info.plist > "$app/Contents/Info.plist"
    install -m 755 "$program" "$app/Contents/MacOS/karting"
    codesign --force --sign - "$app"
    codesign --verify --strict "$app"
    ditto -c -k --keepParent "$folder" "$out/karting-macos.zip"
    ;;
  windows)
    cp "$program" "$folder/karting.exe"
    (cd "$out" && 7z a -bso0 karting-windows.zip karting)
    ;;
  *)
    echo "unknown system: $system" >&2
    exit 2
    ;;
esac
