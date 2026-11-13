#!/usr/bin/env bash
# Builds filemar, its plugin host and filemar's own plugins (release) into ./publish (the plugins in
# publish/plugins/<id>/: they come with filemar, off until turned on). Nothing else: no tests (scripts/test.sh), no
# version change (the version is edited by hand in [workspace.package] of Cargo.toml), no install
# (scripts/install.sh).
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
[[ $# -eq 0 ]] || { echo "build.sh takes no arguments" >&2; exit 2; }

cd "$root"
cargo build --release -p filemar -p filemar-plugin-host

out="$root/publish"
rm -rf "$out"
mkdir -p "$out"
cp "$root/target/release/filemar" "$root/target/release/filemar-plugin-host" "$out/"
python3 "$root/scripts/plugins.py" stage "$out/plugins"
cp "$root/assets/linux/filemar.desktop" "$root/assets/linux/filemar.png" "$root/scripts/install.sh" "$out/"
[[ -f "$root/README.md" ]] && cp "$root/README.md" "$out/"
echo "Done: publish/filemar ($(du -h "$out/filemar" | cut -f1))"
