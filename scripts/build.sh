#!/usr/bin/env bash
# Builds filemar (release) into ./publish and bumps the patch version (0.1.0 -> 0.1.1).
# Runs the line-limit check and all tests first; any failure stops the build.
#
# Options:
#   --no-bump     do not bump the version
#   --minor       bump the minor version instead (0.1.3 -> 0.2.0)
#   --skip-tests  run only the line-limit check, not the full test suite
#   --dist        build with the profile `dist` (fat LTO, one core, much slower) for a public release; deploy.sh
#                 packs only such a build. Without it: the profile `release` (thin LTO) for our own builds.
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
manifest="$root/Cargo.toml"
bump=patch
run_tests=1
profile=release
for arg in "$@"; do
    case "$arg" in
        --no-bump) bump=none ;;
        --minor) bump=minor ;;
        --skip-tests) run_tests=0 ;;
        --dist) profile=dist ;;
        *) echo "unknown option: $arg" >&2; exit 2 ;;
    esac
done

# The version lives in [workspace.package] of the top-level Cargo.toml.
current="$(awk '/^\[workspace\.package\]/{p=1; next} /^\[/{p=0} p && /^version *=/{gsub(/[^0-9.]/, ""); print; exit}' "$manifest")"
if [[ ! "$current" =~ ^([0-9]+)\.([0-9]+)\.([0-9]+)$ ]]; then
    echo "no version found in [workspace.package] of $manifest" >&2
    exit 1
fi
major="${BASH_REMATCH[1]}"
minor="${BASH_REMATCH[2]}"
patch="${BASH_REMATCH[3]}"
case "$bump" in
    minor) minor=$((minor + 1)); patch=0 ;;
    patch) patch=$((patch + 1)) ;;
esac
version="$major.$minor.$patch"

cd "$root"
echo "Checking the 600-line limit ..."
cargo test -q -p filemar-core --test loc_limit
if [[ "$run_tests" == 1 ]]; then
    echo "Running all tests ..."
    cargo test -q --workspace
fi
if [[ "$bump" != none ]]; then
    # Replace only the version line inside [workspace.package].
    awk -v v="$version" '
        /^\[workspace\.package\]/ {p=1; print; next}
        /^\[/ {p=0}
        p && /^version *=/ && !done {print "version = \"" v "\""; done=1; next}
        {print}' "$manifest" > "$manifest.tmp"
    mv "$manifest.tmp" "$manifest"
fi
echo "Building filemar $version ..."
cargo build --profile "$profile" -p filemar

out="$root/publish"
rm -rf "$out"
mkdir -p "$out"
cp "$root/target/$profile/filemar" "$out/"
# The profile of this build: deploy.sh packs only a `dist` build. Not packed itself.
echo "$profile" > "$out/.profile"
cp "$root/assets/linux/filemar.desktop" "$root/assets/linux/filemar.png" "$out/"
[[ -f "$root/README.md" ]] && cp "$root/README.md" "$out/"
echo "Done: publish/filemar ($(du -h "$out/filemar" | cut -f1)), version $version, profile $profile"
