#!/bin/bash
# Copies the built disk image under the name the app looks for (update.rs) and writes its
# checksum beside it. Usage: export-mac.sh [folder]
set -euo pipefail
cd "$(dirname "$0")/.."

output=${1:-outputs}
version=$(node -p 'require("./package.json").version')
built="src-tauri/target/release/bundle/dmg/YouTube Downloader_${version}_aarch64.dmg"
name="YouTubeDownloader-$version-macos-arm64.dmg"

[ -f "$built" ] || { echo "Not built yet: $built" >&2; exit 1; }
mkdir -p "$output"
cp "$built" "$output/$name"
cd "$output"
shasum -a 256 "$name" > "$name.sha256"
ls -l "$name" "$name.sha256"
