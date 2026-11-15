#!/usr/bin/env bash
# Makes release ZIPs from a git commit or tag (exactly what is committed, never uncommitted changes):
#   dist/filemar-<v>-linux-<arch>.zip   folder filemar-<v>/ with filemar, filemar-plugin-host, install.sh,
#                                       filemar.desktop, filemar.png, README.md, filemar's own plugins in
#                                       plugins/<id>/, SHA256SUMS.txt – users unpack it and run ./install.sh
#   dist/filemar-<v>-src.zip            the source code of that commit (git archive)
# The version is the one in [workspace.package] of that commit's Cargo.toml (edited by hand).
# Nothing is pushed or published; the update manifest and Codeberg upload stay with deploy.sh / publish.py.
#
#   ./scripts/release.sh                 release HEAD (the working tree must be clean)
#   ./scripts/release.sh v0.3.0          release an existing tag (or any commit)
#   ./scripts/release.sh --tag           also create the local tag v<version> on that commit
#
# Options:
#   --tag          create the annotated tag v<version> (local; push it yourself: git push origin v<version>)
#   --skip-tests   do not run the tests before building
#   --src-only     only the source ZIP, no build
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
ref=HEAD
tag=0
run_tests=1
build=1
while [[ $# -gt 0 ]]; do
    case "$1" in
        --tag) tag=1 ;;
        --skip-tests) run_tests=0 ;;
        --src-only) build=0 ;;
        -h | --help) sed -n '2,17p' "${BASH_SOURCE[0]}" | sed 's/^# \{0,1\}//'; exit 0 ;;
        -*) echo "unknown option: $1 (see --help)" >&2; exit 2 ;;
        *) ref="$1" ;;
    esac
    shift
done

cd "$root"
commit="$(git rev-parse --verify --quiet "$ref^{commit}")" || { echo "unknown commit or tag: $ref" >&2; exit 1; }
if [[ "$ref" == HEAD ]] && [[ -n "$(git status --porcelain --untracked-files=no)" ]]; then
    echo "the working tree has uncommitted changes – commit them first (the release is built from the commit)" >&2
    exit 1
fi
version="$(git show "$commit:Cargo.toml" \
    | awk '/^\[workspace\.package\]/{p=1; next} /^\[/{p=0} p && /^version *=/{gsub(/[^0-9.]/, ""); print; exit}')"
[[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || { echo "no version in [workspace.package] of $ref" >&2; exit 1; }
short="$(git rev-parse --short "$commit")"
echo "filemar $version from $ref ($short)"

if [[ "$tag" == 1 ]]; then
    name="v$version"
    if existing="$(git rev-parse --verify --quiet "refs/tags/$name^{commit}")"; then
        [[ "$existing" == "$commit" ]] || { echo "tag $name already exists on another commit" >&2; exit 1; }
        echo "tag $name exists already"
    else
        git tag -a "$name" -m "filemar $version" "$commit"
        echo "created tag $name (push it with: git push origin $name)"
    fi
fi

dist="$root/dist"
mkdir -p "$dist"
top="filemar-$version"
src_zip="filemar-$version-src.zip"
git archive --format=zip --prefix="$top/" -o "$dist/$src_zip" "$commit"
echo "Source:   dist/$src_zip ($(du -h "$dist/$src_zip" | cut -f1))"
[[ "$build" == 1 ]] || exit 0

# ---- Build from a clean export of the commit ---------------------------------------------------------------
stage="$(mktemp -d)"
trap 'rm -rf "$stage"' EXIT
git archive --format=tar --prefix=src/ "$commit" | tar -x -C "$stage"
# Own target folder: keeps the build cache between releases without mixing with the working tree's builds.
export CARGO_TARGET_DIR="$root/target/release-export"
if [[ "$run_tests" == 1 ]]; then
    echo "Running all tests ..."
    (cd "$stage/src" && cargo test -q --workspace --locked)
fi
echo "Building ..."
# The plugin host ships next to filemar (commits from before the plugin API have none).
packages=(-p filemar)
files=(filemar)
if [[ -d "$stage/src/crates/filemar-plugin-host" ]]; then
    packages+=(-p filemar-plugin-host)
    files+=(filemar-plugin-host)
fi
# Public ZIPs use the fat-LTO profile `dist`; commits from before it existed have only `release`.
profile=release
grep -q '^\[profile\.dist\]' "$stage/src/Cargo.toml" && profile=dist
(cd "$stage/src" && cargo build --profile "$profile" --locked "${packages[@]}")

arch="$(uname -m)"
case "$arch" in
    amd64) arch=x86_64 ;;
    arm64) arch=aarch64 ;;
esac
zip_name="filemar-$version-linux-$arch.zip"
pkg="$stage/pkg/$top"
mkdir -p "$pkg"
for file in "${files[@]}"; do
    install -m 755 "$CARGO_TARGET_DIR/$profile/$file" "$pkg/$file"
done
installer="$stage/src/scripts/install.sh"
[[ -f "$installer" ]] || installer="$root/scripts/install.sh" # commits from before install.sh existed
install -m 755 "$installer" "$pkg/install.sh"
install -m 644 "$stage/src/assets/linux/filemar.desktop" "$stage/src/assets/linux/filemar.png" \
    "$stage/src/README.md" "$pkg/"
# filemar's own plugins come with it (commits before scripts/plugins.py could stage them have none).
plugin_files=()
if [[ -f "$stage/src/scripts/plugins.py" ]] && grep -q '"stage"' "$stage/src/scripts/plugins.py"; then
    echo "Building the plugins ..."
    stage_args=(stage "$pkg/plugins")
    grep -q '"--profile"' "$stage/src/scripts/plugins.py" && stage_args=(stage --profile "$profile" "$pkg/plugins")
    (cd "$stage/src" && python3 scripts/plugins.py "${stage_args[@]}")
    mapfile -t plugin_files < <(cd "$pkg" && find plugins -type f | LC_ALL=C sort)
fi
(cd "$pkg" && sha256sum "${files[@]}" install.sh filemar.desktop filemar.png README.md "${plugin_files[@]}" \
    > SHA256SUMS.txt)

rm -f "$dist/$zip_name"
# zip keeps the executable bits; bsdtar and Python's zipfile do too, for systems without zip.
if command -v zip > /dev/null; then
    (cd "$stage/pkg" && zip -qr -X "$dist/$zip_name" "$top")
elif command -v bsdtar > /dev/null; then
    (cd "$stage/pkg" && bsdtar -a -cf "$dist/$zip_name" "$top")
else
    (cd "$stage/pkg" && python3 -m zipfile -c "$dist/$zip_name" "$top")
fi
echo "Program:  dist/$zip_name ($(du -h "$dist/$zip_name" | cut -f1))"
echo "Users install it with: unzip $zip_name && cd $top && ./install.sh"
