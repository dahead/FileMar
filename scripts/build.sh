#!/usr/bin/env bash
# Builds filemar and its plugin host (release) into ./publish and bumps the minor version (0.1.0 -> 0.2.0).
# Runs the line-limit check and all tests first; any failure stops the build.
#
# Options:
#   --no-bump     do not bump the version
#   --patch       bump the patch version only (0.1.0 -> 0.1.1)
#   --skip-tests  run only the line-limit check, not the full test suite
#   --install     afterwards install the build for the current user (publish/install.sh, see its --help)
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
manifest="$root/Cargo.toml"
bump=minor
run_tests=1
install=0
for arg in "$@"; do
    case "$arg" in
        --no-bump) bump=none ;;
        --patch) bump=patch ;;
        --skip-tests) run_tests=0 ;;
        --install) install=1 ;;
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
cargo build --release -p filemar -p filemar-plugin-host

out="$root/publish"
rm -rf "$out"
mkdir -p "$out"
cp "$root/target/release/filemar" "$root/target/release/filemar-plugin-host" "$out/"
cp "$root/assets/linux/filemar.desktop" "$root/assets/linux/filemar.png" "$root/scripts/install.sh" "$out/"
[[ -f "$root/README.md" ]] && cp "$root/README.md" "$out/"
echo "Done: publish/filemar ($(du -h "$out/filemar" | cut -f1)), version $version"
if [[ "$install" == 1 ]]; then
    "$out/install.sh" --user
fi
