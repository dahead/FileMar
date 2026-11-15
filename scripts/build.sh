#!/usr/bin/env bash
# Builds filemar, its plugin host and filemar's own plugins (release) into ./publish (the plugins in
# publish/plugins/<id>/: they come with filemar, off until turned on). Nothing else: no tests (scripts/test.sh), no
# version change (the version is edited by hand in [workspace.package] of Cargo.toml), no install
# (scripts/install.sh).
#
#   --dist   build with the profile `dist` (fat LTO, one core, much slower) for a public release; deploy.sh packs
#            only such a build. Without it: the profile `release` (thin LTO) for our own builds and tests.
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
profile=release
case "${1:-}" in
    "") ;;
    --dist) profile=dist ;;
    *) echo "unknown option: $1 (build.sh takes only --dist)" >&2; exit 2 ;;
esac
[[ $# -le 1 ]] || { echo "build.sh takes only --dist" >&2; exit 2; }

cd "$root"
cargo build --profile "$profile" -p filemar -p filemar-plugin-host

out="$root/publish"
rm -rf "$out"
mkdir -p "$out"
cp "$root/target/$profile/filemar" "$root/target/$profile/filemar-plugin-host" "$out/"
python3 "$root/scripts/plugins.py" stage --profile "$profile" "$out/plugins"
# The profile of this build: deploy.sh packs only a `dist` build. Not packed itself.
echo "$profile" > "$out/.profile"
cp "$root/assets/linux/filemar.desktop" "$root/assets/linux/filemar.png" "$root/scripts/install.sh" "$out/"
[[ -f "$root/README.md" ]] && cp "$root/README.md" "$out/"
echo "Done: publish/filemar ($(du -h "$out/filemar" | cut -f1), profile $profile)"
