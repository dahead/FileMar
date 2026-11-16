#!/usr/bin/env bash
# Builds filemar into ./publish. Runs the line-limit check and all tests first; any failure stops the build.
# A public build (--dist) bumps the patch version first (0.1.0 -> 0.1.1); our own builds (profile `release`) never
# bump. When the build fails, Cargo.toml and Cargo.lock are put back, so a failed run uses up no version number.
#
# Options:
#   --no-bump     with --dist: do not bump the version (the second platform of a release, or a rebuild)
#   --minor       with --dist: bump the minor version instead (0.1.3 -> 0.2.0)
#   --skip-tests  run only the line-limit check, not the full test suite
#   --dist        build with the profile `dist` (fat LTO, one core, much slower) for a public release; deploy.sh
#                 packs only such a build. Without it: the profile `release` (thin LTO), without a version bump.
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
manifest="$root/Cargo.toml"
lock="$root/Cargo.lock"
bump=patch
bump_set=""
run_tests=1
profile=release
for arg in "$@"; do
    case "$arg" in
        --no-bump | --minor)
            [[ -z "$bump_set" || "$bump_set" == "$arg" ]] ||
                { echo "--minor and --no-bump exclude each other" >&2; exit 2; }
            bump_set="$arg"
            [[ "$arg" == --minor ]] && bump=minor || bump=none
            ;;
        --skip-tests) run_tests=0 ;;
        --dist) profile=dist ;;
        *) echo "unknown option: $arg" >&2; exit 2 ;;
    esac
done
if [[ "$profile" != dist ]]; then
    [[ -z "$bump_set" ]] || { echo "$bump_set applies only to --dist: other builds never bump" >&2; exit 2; }
    bump=none
fi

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
# Where cargo puts its output (CARGO_TARGET_DIR or build.target-dir may move it away from ./target).
target_dir="$(cargo metadata --format-version 1 --no-deps | grep -o '"target_directory":"[^"]*"' | cut -d'"' -f4)"
[[ -n "$target_dir" ]] || { echo "cargo metadata names no target directory" >&2; exit 1; }

saved=""
done_ok=0
# Cargo.toml and Cargo.lock as they were, put back when the build fails after the bump (also on Ctrl+C).
restore() {
    if [[ "$done_ok" != 1 && -n "$saved" ]]; then
        cp "$saved/Cargo.toml" "$manifest"
        [[ -f "$saved/Cargo.lock" ]] && cp "$saved/Cargo.lock" "$lock"
        echo "Build failed: the version is back at $current." >&2
    fi
    [[ -n "$saved" ]] && rm -rf "$saved"
    return 0
}
trap restore EXIT
trap 'exit 130' INT TERM
if [[ "$bump" != none ]]; then
    saved="$(mktemp -d)"
    cp "$manifest" "$saved/Cargo.toml"
    [[ -f "$lock" ]] && cp "$lock" "$saved/Cargo.lock"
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
cp "$target_dir/$profile/filemar" "$out/"
# The profile and version of this build: deploy.sh packs only a `dist` build, under this version. Not packed.
echo "$profile" > "$out/.profile"
echo "$version" > "$out/.version"
cp "$root/assets/linux/filemar.desktop" "$root/assets/linux/filemar.png" "$out/"
[[ -f "$root/README.md" ]] && cp "$root/README.md" "$out/"
done_ok=1
echo "Done: publish/filemar ($(du -h "$out/filemar" | cut -f1)), version $version, profile $profile"
[[ "$bump" == none ]] || echo "Commit the version $version (Cargo.toml, Cargo.lock)."
