#!/bin/bash
# Builds filemar.app on a Mac, and packs it for a release. Runs with what macOS and Xcode bring along (bash 3.2, BSD
# tools, Xcode's python3).
#
#   bundle.sh build [release|dist]   builds filemar for Apple Silicon and puts publish/filemar.app together, signed
#                                    ad hoc: without a certificate, but Apple Silicon starts no unsigned program
#   bundle.sh package                packs a `dist` build into dist/filemar-<v>-macos-aarch64.zip and writes the
#                                    update manifest filemar-update-macos-aarch64.json; $NOTES is its short text
set -euo pipefail

root="$(cd "$(dirname "$0")/../.." && pwd)"
publish="$root/publish"
dist="$root/dist"
app="$publish/filemar.app"
triple=aarch64-apple-darwin
target=macos-aarch64
# The first macOS filemar runs on, as Info.plist says too: "Open with" and the Metal shaders need it.
export MACOSX_DEPLOYMENT_TARGET=12.0

die() { echo "$*" >&2; exit 1; }
# The version in [workspace.package] of Cargo.toml.
workspace_version() {
    awk '/^\[workspace\.package\]/{p=1; next} /^\[/{p=0} p && /^version *=/{gsub(/^version *= *"|".*$/, ""); print; exit}' "$root/Cargo.toml"
}
sha() { shasum -a 256 "$1" | cut -d' ' -f1; }

build() {
    local profile="$1"
    case "$profile" in release | dist) ;; *) die "the profile is release or dist, not $profile" ;; esac
    xcrun metal --version > /dev/null 2>&1 || die "Xcode's Metal compiler is missing: install Xcode, start it once, then run
  sudo xcode-select -s /Applications/Xcode.app
  xcodebuild -downloadComponent MetalToolchain   (Xcode 26 and later)"
    local version; version="$(workspace_version)"
    [[ -n "$version" ]] || die "no version in [workspace.package] of Cargo.toml"
    echo "Building filemar $version ($profile) ..."
    (cd "$root" && cargo build --locked --profile "$profile" --target "$triple" -p filemar)

    rm -rf "$publish"
    mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
    cp "${CARGO_TARGET_DIR:-$root/target}/$triple/$profile/filemar" "$app/Contents/MacOS/filemar"
    cp "$root/assets/macos/filemar.icns" "$app/Contents/Resources/"
    cp -R "$root/assets/macos/de.lproj" "$app/Contents/Resources/"
    local info="$app/Contents/Info.plist"
    cp "$root/assets/macos/Info.plist" "$info"
    # macOS takes numbers only: a pre-release shows its number, and the commit count tells its builds apart.
    plutil -replace CFBundleShortVersionString -string "${version%%-*}" "$info"
    plutil -replace CFBundleVersion -string "$(git -C "$root" rev-list --count HEAD)" "$info"
    plutil -lint -s "$info" "$app/Contents/Resources/de.lproj/InfoPlist.strings"
    # codesign refuses files that carry Finder attributes.
    xattr -cr "$app"
    codesign --force --sign - "$app"
    codesign --verify --strict "$app"
    # The profile and version of this build: `package` packs only a `dist` build, under this version.
    echo "$profile" > "$publish/.profile"
    echo "$version" > "$publish/.version"
    echo "Done: publish/filemar.app ($(du -sh "$app" | cut -f1 | tr -d ' ')), version $version, profile $profile"
}

package() {
    [[ -d "$app" && "$(cat "$publish/.profile" 2> /dev/null)" == dist ]] || die "publish/ holds no public build: run make app PROFILE=dist first"
    local version; version="$(cat "$publish/.version")"
    [[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || die "publish/filemar.app is the pre-release $version, not a release"
    [[ "$(workspace_version)" == "$version" ]] || die "publish/filemar.app is version $version, Cargo.toml says $(workspace_version): build it again"
    codesign --verify --strict "$app"
    mkdir -p "$dist"
    local zip="filemar-$version-$target.zip" manifest="filemar-update-$target.json"
    rm -f "$dist/$zip" "$dist/$manifest" "$dist/$manifest.sig"
    ditto -c -k --norsrc --noextattr --noacl --keepParent "$app" "$dist/$zip"
    echo "ZIP:      dist/$zip ($(du -h "$dist/$zip" | cut -f1 | tr -d ' '))"
    # The manifest is written last: it announces the ZIP.
    python3 - "$version" "$target" "$dist/$zip" "$(sha "$dist/$zip")" "$(sha "$app/Contents/MacOS/filemar")" \
        "$dist/$manifest" << 'PY'
import datetime, json, os, sys

version, target, package, sha256, exe_sha256, manifest = sys.argv[1:]
entry = {
    "url": os.path.basename(package),
    "size": os.path.getsize(package),
    "sha256": sha256,
    "exe": "filemar.app/Contents/MacOS/filemar",
    "exe_sha256": exe_sha256,
}
release = {
    "version": version,
    "target": target,
    "date": datetime.date.today().isoformat(),
    "notes": os.environ.get("NOTES", ""),
    # filemar replaces the whole app with this ZIP's: the signature covers every file in it.
    "packages": {"app": entry},
}
with open(manifest + ".tmp", "w", encoding="utf-8") as file:
    json.dump(release, file, ensure_ascii=False, indent=2)
    file.write("\n")
os.replace(manifest + ".tmp", manifest)
PY
    echo "Manifest: dist/$manifest"
    echo "Copy both into dist/ where the release key is, then: make publish"
}

[[ "$(uname -s)" == Darwin ]] || die "filemar.app is built on a Mac"
case "${1:-}" in
    build) build "${2:-release}" ;;
    package) package ;;
    *) die "usage: bundle.sh build [release|dist] | package" ;;
esac
