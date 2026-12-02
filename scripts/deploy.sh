#!/usr/bin/env bash
# Packs the built filemar for Linux into ./dist:
#   filemar-<v>-linux-<arch>.tar.gz     tarball (top folder filemar-<v>/, with SHA256SUMS.txt)
#   filemar-<v>-<arch>.AppImage         when appimagetool is found ($APPIMAGETOOL or PATH)
#   filemar_<v>-1_<debarch>.deb         with --deb (cargo-deb)
#   filemar-update-linux-<arch>.json    update manifest, written last (see docs/releases.md)
# Publishing (Codeberg release or a share) is scripts/publish.py.
#
# Options:
#   --build        run scripts/build.sh --dist first (bumps the patch version unless --minor / --no-bump)
#   --minor        with --build: bump the minor version instead
#   --no-bump      with --build: do not bump the version
#   --notes TEXT   short text about the version, shown in the app's update notification
#   --appimage     the AppImage is required (fail if appimagetool is missing)
#   --deb          also build a .deb package (needs `cargo install cargo-deb`)
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
build=0
build_args=()
notes=""
need_appimage=0
deb=0
while [[ $# -gt 0 ]]; do
    case "$1" in
        --build) build=1 ;;
        --minor | --no-bump) build_args+=("$1") ;;
        --notes)
            [[ $# -ge 2 ]] || { echo "--notes needs a text" >&2; exit 2; }
            notes="$2"
            shift
            ;;
        --appimage) need_appimage=1 ;;
        --deb) deb=1 ;;
        *) echo "unknown option: $1" >&2; exit 2 ;;
    esac
    shift
done
[[ "$build" == 1 || ${#build_args[@]} -eq 0 ]] || { echo "--minor and --no-bump apply only to --build" >&2; exit 2; }

exe="$root/publish/filemar"
if [[ "$build" == 1 ]]; then
    "$root/scripts/build.sh" --dist "${build_args[@]}"
elif [[ ! -x "$exe" ]]; then
    "$root/scripts/build.sh" --dist --no-bump
fi
[[ -x "$exe" ]] || { echo "no program at $exe" >&2; exit 1; }
# Public packages are the fat-LTO build only (build.sh writes the profile it used into publish/.profile).
[[ "$(cat "$root/publish/.profile" 2> /dev/null)" == dist ]] ||
    { echo "publish/ is not a public build: run scripts/build.sh --dist (or deploy.sh --build) first" >&2; exit 1; }

# The package carries the version of the program it holds (build.sh records it), not the one in Cargo.toml.
version="$(cat "$root/publish/.version" 2> /dev/null || true)"
[[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] ||
    { echo "publish/ names no version: run scripts/build.sh --dist (or deploy.sh --build) first" >&2; exit 1; }
declared="$(awk '/^\[workspace\.package\]/{p=1; next} /^\[/{p=0} p && /^version *=/{gsub(/[^0-9.]/, ""); print; exit}' "$root/Cargo.toml")"
# publish.py publishes the version in Cargo.toml: both must agree.
[[ "$declared" == "$version" ]] ||
    { echo "publish/filemar is version $version, Cargo.toml says $declared: build again (--dist --no-bump)" >&2; exit 1; }
arch="$(uname -m)"
case "$arch" in
    amd64) arch=x86_64 ;;
    arm64) arch=aarch64 ;;
esac
target="linux-$arch"

dist="$root/dist"
mkdir -p "$dist"
tarball="filemar-$version-$target.tar.gz"
appimage="filemar-$version-$arch.AppImage"
manifest="filemar-update-$target.json"
# A re-run of the same version replaces its artifacts; other versions stay.
rm -f "$dist/$tarball" "$dist/$appimage" "$dist/$manifest" "$dist"/filemar_"$version"-*.deb

sha() { sha256sum "$1" | cut -d' ' -f1; }
size() { stat -c %s "$1"; }

stage="$(mktemp -d)"
trap 'rm -rf "$stage"' EXIT

# ---- Tarball ----------------------------------------------------------------------------------------------
top="filemar-$version"
mkdir -p "$stage/$top"
install -m 755 "$exe" "$stage/$top/filemar"
install -m 755 "$root/scripts/install.sh" "$stage/$top/install.sh"
install -m 644 "$root/assets/linux/filemar.desktop" "$root/assets/linux/filemar.png" "$stage/$top/"
[[ -f "$root/README.md" ]] && install -m 644 "$root/README.md" "$stage/$top/"
(cd "$stage/$top" && sha256sum filemar install.sh filemar.desktop filemar.png \
    $([[ -f README.md ]] && echo README.md) > SHA256SUMS.txt)
exe_sha="$(sha "$stage/$top/filemar")"
tar --format=gnu --owner=0 --group=0 --numeric-owner -C "$stage" -czf "$dist/$tarball" "$top"
echo "Tarball:  dist/$tarball ($(du -h "$dist/$tarball" | cut -f1))"

# ---- AppImage ---------------------------------------------------------------------------------------------
tool="${APPIMAGETOOL:-$(command -v appimagetool || true)}"
built_appimage=0
if [[ -n "$tool" && -x "$tool" ]]; then
    appdir="$stage/filemar.AppDir"
    mkdir -p "$appdir/usr/bin"
    install -m 755 "$exe" "$appdir/usr/bin/filemar"
    install -m 644 "$root/assets/linux/filemar.desktop" "$root/assets/linux/filemar.png" "$appdir/"
    ln -s filemar.png "$appdir/.DirIcon"
    ln -s usr/bin/filemar "$appdir/AppRun"
    ARCH="$arch" "$tool" --no-appstream "$appdir" "$dist/$appimage"
    chmod 755 "$dist/$appimage"
    built_appimage=1
    echo "AppImage: dist/$appimage ($(du -h "$dist/$appimage" | cut -f1))"
elif [[ "$need_appimage" == 1 ]]; then
    echo "appimagetool not found (set APPIMAGETOOL or put it in PATH)" >&2
    exit 1
else
    echo "Note: appimagetool not found, no AppImage (set APPIMAGETOOL or put it in PATH)."
fi

# ---- .deb -------------------------------------------------------------------------------------------------
if [[ "$deb" == 1 ]]; then
    command -v cargo-deb > /dev/null || { echo "cargo-deb not found (cargo install cargo-deb)" >&2; exit 1; }
    debfile="$(cd "$root" && cargo deb -p filemar --profile dist --no-build --no-strip | tail -n 1)"
    cp "$debfile" "$dist/"
    echo "Package:  dist/$(basename "$debfile")"
fi

# ---- Update manifest (last: it announces the packages above) ---------------------------------------------
json_string() {
    if command -v jq > /dev/null; then
        printf '%s' "$1" | jq -Rs .
    elif command -v python3 > /dev/null; then
        printf '%s' "$1" | python3 -c 'import json, sys; print(json.dumps(sys.stdin.read()))'
    else
        local s="$1"
        s="${s//\\/\\\\}"
        s="${s//\"/\\\"}"
        s="${s//$'\t'/\\t}"
        s="${s//$'\r'/}"
        s="${s//$'\n'/\\n}"
        printf '"%s"' "$s"
    fi
}
tar_sha="$(sha "$dist/$tarball")"
{
    printf '{\n'
    printf '  "version": "%s",\n' "$version"
    printf '  "target": "%s",\n' "$target"
    printf '  "date": "%s",\n' "$(date +%Y-%m-%d)"
    printf '  "notes": %s,\n' "$(json_string "$notes")"
    printf '  "packages": {\n'
    printf '    "tarball": { "url": "%s", "size": %s, "sha256": "%s", "exe": "%s", "exe_sha256": "%s" }' \
        "$tarball" "$(size "$dist/$tarball")" "$tar_sha" "$top/filemar" "$exe_sha"
    if [[ "$built_appimage" == 1 ]]; then
        app_sha="$(sha "$dist/$appimage")"
        printf ',\n    "appimage": { "url": "%s", "size": %s, "sha256": "%s", "exe": "", "exe_sha256": "%s" }' \
            "$appimage" "$(size "$dist/$appimage")" "$app_sha" "$app_sha"
    fi
    printf '\n  }\n}\n'
} > "$dist/$manifest.tmp"
mv "$dist/$manifest.tmp" "$dist/$manifest"
echo "Manifest: dist/$manifest"
echo "Publish with: python3 scripts/publish.py --codeberg   (or --share <folder>)"
