# filemar – build, install, package and publish (Linux; `make app` and `make app-package` on a Mac).
#
#   make build                  own build (profile `release`, thin LTO) into publish/
#   make run [ARGS=...]         debug build and start
#   make start [ARGS=...]       start the debug build that is there (target/debug/filemar), without building
#   make check                  rustfmt, clippy and the translation check
#   make fmt | make i18n        format the code | re-extract the message ids into the catalogs
#   make icons                  render the program icon's PNGs, Windows ICO and macOS ICNS from assets/icon/*.svg
#                               (resvg, python3)
#   make vptr                   build the virtual mouse for tests in a headless sway into target/tools/vptr
#   make dist [BUMP=...]        public build (profile `dist`, fat LTO) into publish/, sets the release version first
#   make install                install publish/filemar (or target/release/filemar) with menu entry and icon
#   make uninstall              remove it again, with its autostart entry and folder association
#   make package                pack the public build into dist/: tarball, AppImage, .deb, update manifest
#   make app [PROFILE=dist]     Mac: build publish/filemar.app for Apple Silicon (needs Xcode), signed ad hoc
#   make app-package            Mac: pack the public build of filemar.app into dist/: ZIP, update manifest
#   make publish                sign the update manifests and publish dist/ as a GitHub release (or SHARE=dir);
#                               after a GitHub release Cargo.toml goes on to the next version as a pre-release
#   make release [REF=...]      source ZIP and program ZIP of a commit or tag, built from a clean export
#   make sync-maynard           copy GPUI's crates from a maynard checkout into 3rdparty/GPUI/maynard
#   make clean                  delete every build output (target/, publish/, dist/, *.pdb)
#
# Variables:
#   BUMP=patch|minor|none       dist: which part of the version to raise (default patch); from a pre-release
#                               (0.1.23-alpha) patch releases its number (0.1.23), minor the next minor (0.2.0)
#   PRE=alpha|beta              publish: the pre-release suffix of the version after the release (default alpha)
#   SYSTEM=1                    install/uninstall for all users under /usr/local (default when run as root)
#   PREFIX=<dir>                install/uninstall below <dir> (bin/, share/applications/, share/icons/)
#   BIN=<file>                  install: the program to install
#   NODEPS=1                    install: skip the check for the run-time libraries
#   NOTES="text"                package, app-package: short text about the version, shown in the app's update notification
#   APPIMAGE=1                  package: fail without appimagetool ($APPIMAGETOOL or PATH)
#   DEB=1                       package: also build a .deb (needs `cargo install cargo-deb`)
#   SHARE=<dir>                 publish: into a folder used as update source instead of GitHub
#   REPO=owner/name             publish: the GitHub repository (default dahead/FileMar)
#   GITHUB_TOKEN=<token>        publish: GitHub access token (Contents: read and write; default: the token file)
#   FILEMAR_GITHUB_TOKEN=<file> publish: file holding that token (default ~/.config/repo-sync/github-filemar-release.token; then `gh`)
#   FILEMAR_SIGN_KEY=<file>     publish: the release key (default ~/.ssh/filemar-release)
#   REF=<commit|tag> TAG=1      release: what to release (default HEAD) | also create the local tag v<version>
#   SRC_ONLY=1                  release: only the source ZIP
#   MAYNARD=<dir> REV=<commit>  sync-maynard: the maynard checkout (default ../maynard) and commit (default HEAD)
#   DRY_RUN=1                   publish, clean: only print what would happen
#
# Versions: a release is "major.minor.patch"; between two releases Cargo.toml holds the next number as a
# pre-release ("0.1.23-alpha"), so a build after a release does not pass for it.
# A release: `make dist`, commit Cargo.toml and Cargo.lock, `git tag v<version>` and push the tag, then
# `make package NOTES="..."` and `make publish`, then commit the pre-release version it sets.

SHELL := bash
.SHELLFLAGS := -euo pipefail -c
.ONESHELL:
.DEFAULT_GOAL := help
MAKEFLAGS += --no-print-directory

BUMP ?= patch
PRE ?= alpha
REPO ?= dahead/FileMar
REF ?= HEAD
MAYNARD ?= ../maynard
REV ?= HEAD
export NOTES ARGS

ROOT := $(abspath $(dir $(lastword $(MAKEFILE_LIST))))
PUBLISH := $(ROOT)/publish
DIST := $(ROOT)/dist

# Shell helpers every recipe below starts with.
define LIB
root="$(ROOT)"
die() { echo "$$*" >&2; exit 1; }
# The version in [workspace.package] of the Cargo.toml on stdin ("0.1.22", or a pre-release "0.1.23-alpha").
version_of() { awk '/^\[workspace\.package\]/{p=1; next} /^\[/{p=0} p && /^version *=/{sub(/^version *= *"/, ""); sub(/".*$$/, ""); print; exit}'; }
workspace_version() { version_of < "$$root/Cargo.toml"; }
# Whether $$1 is a release version ("major.minor.patch", no pre-release suffix).
is_release() { [[ "$$1" =~ ^[0-9]+\.[0-9]+\.[0-9]+$$ ]]; }
# Writes version $$1 into [workspace.package] of Cargo.toml.
set_version() {
    awk -v v="$$1" '
        /^\[workspace\.package\]/ {p=1; print; next}
        /^\[/ {p=0}
        p && /^version *=/ && !done {print "version = \"" v "\""; done=1; next}
        {print}' "$$root/Cargo.toml" > "$$root/Cargo.toml.tmp"
    mv "$$root/Cargo.toml.tmp" "$$root/Cargo.toml"
}
target_dir() { cargo metadata --format-version 1 --no-deps | jq -r .target_directory; }
machine_arch() { case "$$(uname -m)" in amd64) echo x86_64 ;; arm64) echo aarch64 ;; *) uname -m ;; esac; }
sha() { sha256sum "$$1" | cut -d' ' -f1; }
size() { stat -c %s "$$1"; }
dry() { [[ "$(DRY_RUN)" == 1 ]]; }
endef

.PHONY: help build run start check fmt i18n icons vptr dist install uninstall package app app-package publish release sync-maynard clean

help:
	@sed -n '2,/^$$/p' $(firstword $(MAKEFILE_LIST)) | sed 's/^# \{0,1\}//'

# ---- Development ----------------------------------------------------------------------------------------------

run:
	cargo run -p filemar -- $$ARGS

# Starts what the last debug build left, however old: nothing is compiled.
start:
	@$(LIB)
	bin="$$root/target/debug/filemar"
	[[ -x "$$bin" ]] || die "there is no debug build yet: make run builds and starts one"
	echo "filemar debug build of $$(date -r "$$bin" '+%Y-%m-%d %H:%M')"
	"$$bin" $$ARGS

check:
	cargo fmt -- --check
	cargo clippy --workspace
	cargo run -q -p filemar-i18n -- check

fmt:
	cargo fmt

i18n:
	cargo run -q -p filemar-i18n -- update

# The icon is drawn in two SVGs: filemar.svg for 32 px and up, filemar-small.svg (fewer, bolder shapes) for 16 to
# 24 px. The 256 px PNG serves Linux (menu entry, tray, About page) and the README; the ICO holds every size Windows
# asks for. filemar-macos.svg sets filemar.svg on the plate a macOS icon has; the ICNS holds the sizes the Finder and
# the Dock ask for.
icons:
	@$(LIB)
	command -v resvg > /dev/null || die "resvg is missing"
	src="$$root/assets/icon"; tmp="$$(mktemp -d)"; trap 'rm -rf "$$tmp"' EXIT
	frames=()
	for s in 16 20 24 32 40 48 64 256; do
	    svg="$$src/filemar.svg"; (( s > 24 )) || svg="$$src/filemar-small.svg"
	    resvg -w $$s -h $$s "$$svg" "$$tmp/$$s.png"; frames+=("$$tmp/$$s.png")
	done
	cp "$$tmp/256.png" "$$root/assets/linux/filemar.png"
	cp "$$tmp/256.png" "$$root/assets/readme/logo.png"
	# An ICO of PNG frames (Windows Vista and later), which keeps the 256 px frame small; no indented blocks, as make
	# strips the indentation of recipe lines.
	python3 - "$${frames[@]}" > "$$root/assets/windows/filemar.ico" <<-'PY'
	import struct, sys
	data = [open(f, "rb").read() for f in sys.argv[1:]]
	sizes = [struct.unpack(">II", d[16:24]) for d in data]
	offsets = [6 + 16 * len(data) + sum(len(e) for e in data[:i]) for i in range(len(data))]
	entries = [struct.pack("<BBBBHHII", w % 256, h % 256, 0, 0, 1, 32, len(d), o) for (w, h), d, o in zip(sizes, data, offsets)]
	sys.stdout.buffer.write(struct.pack("<HHH", 0, 1, len(data)) + b"".join(entries) + b"".join(data))
	PY
	mac=()
	for s in 32 64 128 256 512 1024; do
	    resvg -w $$s -h $$s "$$src/filemar-macos.svg" "$$tmp/mac-$$s.png"; mac+=("$$tmp/mac-$$s.png")
	done
	# An ICNS of PNG images: each size under its type, and again as the double resolution of the half size. 16 and
	# 32 px of single resolution are left out (they would need another format): macOS scales a bigger one down.
	mkdir -p "$$root/assets/macos"
	python3 - "$${mac[@]}" > "$$root/assets/macos/filemar.icns" <<-'PY'
	import struct, sys
	types = {32: ["ic11"], 64: ["ic12"], 128: ["ic07"], 256: ["ic13", "ic08"], 512: ["ic14", "ic09"], 1024: ["ic10"]}
	data = [open(f, "rb").read() for f in sys.argv[1:]]
	images = [(t, d) for d in data for t in types[struct.unpack(">I", d[16:20])[0]]]
	body = b"".join(t.encode() + struct.pack(">I", 8 + len(d)) + d for t, d in images)
	sys.stdout.buffer.write(b"icns" + struct.pack(">I", 8 + len(body)) + body)
	PY
	echo "icons written: assets/linux/filemar.png, assets/readme/logo.png, assets/windows/filemar.ico, assets/macos/filemar.icns"

# A virtual mouse for driving filemar by script in a headless sway, which has no input devices of its own:
# `WAYLAND_DISPLAY=<socket> target/tools/vptr W H move X Y click [l|r|m] down up scroll N sleep MS` (W H: the
# output's size). Built from source with the system's C compiler; nothing of it ships.
vptr:
	@$(LIB)
	src="$$root/tools/vptr"; out="$$root/target/tools"; mkdir -p "$$out"
	proto="$$src/wlr-virtual-pointer-unstable-v1.xml"
	wayland-scanner client-header "$$proto" "$$out/wlr-virtual-pointer-unstable-v1.h"
	wayland-scanner private-code "$$proto" "$$out/wlr-virtual-pointer-unstable-v1.c"
	$${CC:-cc} -O1 -Wall -I"$$out" -o "$$out/vptr" "$$src/vptr.c" "$$out/wlr-virtual-pointer-unstable-v1.c" \
	    $$(pkg-config --cflags --libs wayland-client)
	echo "built: target/tools/vptr"

# ---- Builds ---------------------------------------------------------------------------------------------------

build:
	@$(MAKE) _build PROFILE=release BUMP=none

dist:
	@$(MAKE) _build PROFILE=dist BUMP=$(BUMP)

# Builds filemar with $(PROFILE) into publish/, after raising the version by $(BUMP). When the build fails,
# Cargo.toml and Cargo.lock are put back, so a failed run uses up no version number.
_build:
	@$(LIB)
	case "$(BUMP)" in patch | minor | none) ;; *) die "BUMP must be patch, minor or none" ;; esac
	current="$$(workspace_version)"
	[[ "$$current" =~ ^([0-9]+)\.([0-9]+)\.([0-9]+)(-(alpha|beta))?$$ ]] || die "no version in [workspace.package] of Cargo.toml"
	major="$${BASH_REMATCH[1]}"; minor="$${BASH_REMATCH[2]}"; patch="$${BASH_REMATCH[3]}"; pre="$${BASH_REMATCH[5]}"
	# A pre-release already carries the next number: patch releases it, minor raises it unless it is a .0 already.
	case "$(BUMP)" in
	    minor) [[ -n "$$pre" && "$$patch" == 0 ]] || { minor=$$((minor + 1)); patch=0; } ;;
	    patch) [[ -n "$$pre" ]] || patch=$$((patch + 1)) ;;
	esac
	version="$$major.$$minor.$$patch"
	[[ "$(BUMP)" != none ]] || version="$$current"
	saved=""; done_ok=0
	restore() {
	    if [[ "$$done_ok" != 1 && -n "$$saved" ]]; then
	        cp "$$saved/Cargo.toml" "$$root/Cargo.toml"
	        [[ -f "$$saved/Cargo.lock" ]] && cp "$$saved/Cargo.lock" "$$root/Cargo.lock"
	        echo "Build failed: the version is back at $$current." >&2
	    fi
	    [[ -z "$$saved" ]] || rm -rf "$$saved"
	}
	trap restore EXIT
	trap 'exit 130' INT TERM
	if [[ "$(BUMP)" != none ]]; then
	    saved="$$(mktemp -d)"
	    cp "$$root/Cargo.toml" "$$saved/"
	    [[ ! -f "$$root/Cargo.lock" ]] || cp "$$root/Cargo.lock" "$$saved/"
	    set_version "$$version"
	fi
	echo "Building filemar $$version ($(PROFILE)) ..."
	cargo build --profile "$(PROFILE)" -p filemar
	out="$(PUBLISH)"
	rm -rf "$$out"; mkdir -p "$$out"
	cp "$$(target_dir)/$(PROFILE)/filemar" "$$out/"
	cp "$$root/assets/linux/filemar.desktop" "$$root/assets/linux/filemar.png" "$$out/"
	# The profile and version of this build: `make package` packs only a `dist` build, under this version.
	echo "$(PROFILE)" > "$$out/.profile"
	echo "$$version" > "$$out/.version"
	done_ok=1
	echo "Done: publish/filemar ($$(du -h "$$out/filemar" | cut -f1)), version $$version, profile $(PROFILE)"
	[[ "$(BUMP)" == none ]] || echo "Commit the version $$version (Cargo.toml, Cargo.lock)."

# ---- Install --------------------------------------------------------------------------------------------------

# Where install and uninstall put filemar: PREFIX, else /usr/local for SYSTEM=1 or root, else ~/.local.
define INSTALL_DIRS
$(LIB)
if [[ -n "$(PREFIX)" ]]; then
    mode=prefix; bin_dir="$(PREFIX)/bin"; data_dir="$(PREFIX)/share"
elif [[ "$(SYSTEM)" == 1 || "$$(id -u)" == 0 ]]; then
    mode=system; bin_dir=/usr/local/bin; data_dir=/usr/local/share
else
    mode=user; bin_dir="$$HOME/.local/bin"; data_dir="$${XDG_DATA_HOME:-$$HOME/.local/share}"
fi
app_dir="$$data_dir/applications"
icon_dir="$$data_dir/icons/hicolor/256x256/apps"
exe="$$bin_dir/filemar"; desktop="$$app_dir/filemar.desktop"; icon="$$icon_dir/filemar.png"
# Fails early with a clear message instead of halfway through the copy.
writable() {
    local dir="$$1"
    while [[ ! -d "$$dir" ]]; do dir="$$(dirname "$$dir")"; done
    [[ -w "$$dir" ]] || die "no write access to $$1 – run with sudo, or install for the current user"
}
refresh_caches() {
    ! command -v update-desktop-database > /dev/null || update-desktop-database -q "$$app_dir" 2> /dev/null || true
    if command -v gtk-update-icon-cache > /dev/null && [[ -f "$$data_dir/icons/hicolor/index.theme" ]]; then
        gtk-update-icon-cache -q -t "$$data_dir/icons/hicolor" 2> /dev/null || true
    fi
}
endef

install:
	@$(INSTALL_DIRS)
	[[ "$$(uname -s)" == Linux ]] || die "make install is for Linux"
	binary="$(BIN)"
	if [[ -z "$$binary" ]]; then
	    for candidate in "$(PUBLISH)/filemar" "$$root/target/release/filemar"; do
	        [[ -f "$$candidate" ]] && { binary="$$candidate"; break; }
	    done
	fi
	[[ -n "$$binary" && -f "$$binary" ]] || die "no filemar program found: run make build first (or pass BIN=<file>)"
	head -c 4 "$$binary" | grep -q $$'\x7fELF' || die "$$binary is not a Linux program"
	case "$$(od -An -tx1 -j18 -N2 "$$binary" | tr -d ' ')" in 3e00) bin_arch=x86_64 ;; b700) bin_arch=aarch64 ;; *) bin_arch=unknown ;; esac
	[[ "$$bin_arch" == unknown || "$$bin_arch" == "$$(uname -m)" ]] || die "$$binary is built for $$bin_arch, this machine is $$(uname -m)"
	! pgrep -x filemar > /dev/null 2>&1 || echo "Note: filemar is running; the new version is used after it is restarted."
	writable "$$bin_dir"; writable "$$app_dir"; writable "$$icon_dir"
	mkdir -p "$$bin_dir" "$$app_dir" "$$icon_dir"
	# Copy then rename: replaces a running program without "text file busy".
	install -m 755 "$$binary" "$$exe.tmp"
	mv -f "$$exe.tmp" "$$exe"
	echo "program:    $$exe"
	install -m 644 "$$root/assets/linux/filemar.png" "$$icon"
	echo "icon:       $$icon"
	# $$1 as one quoted argument of a desktop entry's Exec key: backslash, double quote, backtick and dollar get a
	# backslash inside the quotes, then every backslash is doubled again for the string value, and `%` becomes `%%`.
	exec_arg() {
	    local s=$$1
	    s=$${s//\\/\\\\}; s=$${s//\"/\\\"}; s=$${s//\`/\\\`}; s=$${s//\$$/\\\$$}; s=$${s//\\/\\\\}; s=$${s//%/%%}
	    printf '"%s"' "$$s"
	}
	# Exec with the full path: ~/.local/bin is not on every desktop's PATH.
	sed "s|^Exec=.*|Exec=$$(exec_arg "$$exe" | sed 's/[&|\\]/\\&/g') %U|" "$$root/assets/linux/filemar.desktop" > "$$desktop.tmp"
	chmod 644 "$$desktop.tmp"
	mv -f "$$desktop.tmp" "$$desktop"
	echo "menu entry: $$desktop"
	refresh_caches
	# Run-time libraries (loaded with dlopen, so the program itself needs none of them to start).
	if [[ "$(NODEPS)" != 1 ]] && command -v ldconfig > /dev/null; then
	    libs="$$(ldconfig -p 2> /dev/null || /sbin/ldconfig -p 2> /dev/null || true)"
	    has() { grep -q "$$1" <<< "$$libs"; }
	    missing=()
	    { has 'libwayland-client\.so' || has 'libX11\.so'; } || missing+=(display)
	    has 'libxkbcommon\.so' || missing+=(xkbcommon)
	    ! has 'libX11\.so' || has 'libxkbcommon-x11\.so' || missing+=(xkbcommon-x11)
	    has 'libvulkan\.so' || missing+=(vulkan)
	    command -v fc-match > /dev/null || missing+=(fontconfig)
	    { command -v curl > /dev/null || command -v wget > /dev/null; } || missing+=(curl)
	    if [[ $${#missing[@]} -gt 0 ]]; then
	        echo
	        echo "Missing on this system: $${missing[*]}"
	        echo "  vulkan is optional (GPU drawing; filemar falls back to the CPU), the others are needed."
	    fi
	fi
	echo
	if [[ "$$mode" == user && ":$$PATH:" != *":$$bin_dir:"* ]]; then
	    echo "Note: $$bin_dir is not on your PATH; the menu entry works, for the shell add it to PATH."
	fi
	if [[ "$$mode" == user ]]; then
	    echo "filemar is installed for $$(id -un) and updates itself (Help → Check for updates)."
	else
	    echo "filemar is installed for all users. Updates: make install with a newer build."
	fi
	echo "To make it the default file manager: Settings → General → \"Open folders with filemar\"."

uninstall:
	@$(INSTALL_DIRS)
	# What filemar set up for the user running this: the autostart entries and "Open folders with filemar"
	# (filemar.desktop as the default for folders in mimeapps.list; it leaves the line, a line left empty goes).
	config="$${XDG_CONFIG_HOME:-$$HOME/.config}"
	for entry in filemar.desktop filemar-restart.desktop; do
	    if [[ -f "$$config/autostart/$$entry" ]]; then
	        rm -f "$$config/autostart/$$entry"
	        echo "removed $$config/autostart/$$entry"
	    fi
	done
	mimeapps="$$config/mimeapps.list"
	if [[ -f "$$mimeapps" ]] && grep -Eq '^inode/directory=(.*;)?filemar\.desktop(;|$$)' "$$mimeapps"; then
	    sed --follow-symlinks -i -E \
	        -e '/^inode\/directory=/{s/(=|;)filemar\.desktop(;|$$)/\1/;/^inode\/directory=;*$$/d}' "$$mimeapps"
	    echo "folders no longer open with filemar ($$mimeapps)"
	fi
	found=0
	for f in "$$exe" "$$desktop" "$$icon"; do
	    if [[ -e "$$f" ]]; then
	        writable "$$(dirname "$$f")"
	        rm -f "$$f"
	        echo "removed $$f"
	        found=1
	    fi
	done
	[[ "$$found" == 1 ]] || { echo "filemar is not installed in $$bin_dir (try SYSTEM=1 or PREFIX=...)"; exit 0; }
	refresh_caches
	echo "filemar is uninstalled. Settings and session stay in $${XDG_CONFIG_HOME:-~/.config}/filemar."

# ---- Packages -------------------------------------------------------------------------------------------------

# Packs the public build of publish/ into dist/:
#   filemar-<v>-linux-<arch>.tar.gz     folder filemar-<v>/ with the program, menu entry, icon and SHA256SUMS.txt
#   filemar-<v>-<arch>.AppImage         when appimagetool is found
#   filemar_<v>-1_<debarch>.deb         with DEB=1
#   filemar-update-linux-<arch>.json    the update manifest, written last: it announces the packages above
package:
	@$(LIB)
	[[ -x "$(PUBLISH)/filemar" ]] || $(MAKE) dist BUMP=none
	# Public packages are the fat-LTO build only.
	[[ "$$(cat "$(PUBLISH)/.profile" 2> /dev/null)" == dist ]] || die "publish/ is not a public build: run make dist first"
	# The package carries the version of the program it holds, which must be the one in Cargo.toml.
	version="$$(cat "$(PUBLISH)/.version" 2> /dev/null || true)"
	[[ -n "$$version" ]] || die "publish/ names no version: run make dist first"
	is_release "$$version" || die "publish/filemar is the pre-release $$version, not a release: run make dist first"
	declared="$$(workspace_version)"
	[[ "$$declared" == "$$version" ]] || die "publish/filemar is version $$version, Cargo.toml says $$declared: make dist BUMP=none"
	arch="$$(machine_arch)"; target="linux-$$arch"
	dist="$(DIST)"; mkdir -p "$$dist"
	tarball="filemar-$$version-$$target.tar.gz"
	appimage="filemar-$$version-$$arch.AppImage"
	manifest="filemar-update-$$target.json"
	# A re-run of the same version replaces its artifacts; other versions stay.
	rm -f "$$dist/$$tarball" "$$dist/$$appimage" "$$dist/$$manifest" "$$dist/$$manifest.sig" "$$dist"/filemar_"$$version"-*.deb
	stage="$$(mktemp -d)"
	trap 'rm -rf "$$stage"' EXIT
	# Tarball
	top="filemar-$$version"
	mkdir -p "$$stage/$$top"
	install -m 755 "$(PUBLISH)/filemar" "$$stage/$$top/filemar"
	install -m 644 "$$root/assets/linux/filemar.desktop" "$$root/assets/linux/filemar.png" "$$stage/$$top/"
	(cd "$$stage/$$top" && sha256sum filemar filemar.desktop filemar.png > SHA256SUMS.txt)
	exe_sha="$$(sha "$$stage/$$top/filemar")"
	tar --format=gnu --owner=0 --group=0 --numeric-owner -C "$$stage" -czf "$$dist/$$tarball" "$$top"
	echo "Tarball:  dist/$$tarball ($$(du -h "$$dist/$$tarball" | cut -f1))"
	# AppImage
	tool="$${APPIMAGETOOL:-$$(command -v appimagetool || true)}"
	built_appimage=0
	if [[ -n "$$tool" && -x "$$tool" ]]; then
	    appdir="$$stage/filemar.AppDir"
	    mkdir -p "$$appdir/usr/bin"
	    install -m 755 "$(PUBLISH)/filemar" "$$appdir/usr/bin/filemar"
	    install -m 644 "$$root/assets/linux/filemar.desktop" "$$root/assets/linux/filemar.png" "$$appdir/"
	    ln -s filemar.png "$$appdir/.DirIcon"
	    ln -s usr/bin/filemar "$$appdir/AppRun"
	    ARCH="$$arch" "$$tool" --no-appstream "$$appdir" "$$dist/$$appimage"
	    chmod 755 "$$dist/$$appimage"
	    built_appimage=1
	    echo "AppImage: dist/$$appimage ($$(du -h "$$dist/$$appimage" | cut -f1))"
	elif [[ "$(APPIMAGE)" == 1 ]]; then
	    die "appimagetool not found (set APPIMAGETOOL or put it in PATH)"
	else
	    echo "Note: appimagetool not found, no AppImage (set APPIMAGETOOL or put it in PATH)."
	fi
	# .deb
	if [[ "$(DEB)" == 1 ]]; then
	    command -v cargo-deb > /dev/null || die "cargo-deb not found (cargo install cargo-deb)"
	    debfile="$$(cd "$$root" && cargo deb -p filemar --profile dist --no-build --no-strip | tail -n 1)"
	    cp "$$debfile" "$$dist/"
	    echo "Package:  dist/$$(basename "$$debfile")"
	fi
	# Update manifest
	tar_sha="$$(sha "$$dist/$$tarball")"
	packages="$$(jq -n --arg url "$$tarball" --argjson size "$$(size "$$dist/$$tarball")" --arg sha "$$tar_sha" \
	    --arg exe "$$top/filemar" --arg exe_sha "$$exe_sha" \
	    '{tarball: {url: $$url, size: $$size, sha256: $$sha, exe: $$exe, exe_sha256: $$exe_sha}}')"
	if [[ "$$built_appimage" == 1 ]]; then
	    app_sha="$$(sha "$$dist/$$appimage")"
	    packages="$$(jq --arg url "$$appimage" --argjson size "$$(size "$$dist/$$appimage")" --arg sha "$$app_sha" \
	        '. + {appimage: {url: $$url, size: $$size, sha256: $$sha, exe: "", exe_sha256: $$sha}}' <<< "$$packages")"
	fi
	jq -n --arg version "$$version" --arg target "$$target" --arg date "$$(date +%Y-%m-%d)" --arg notes "$${NOTES:-}" \
	    --argjson packages "$$packages" \
	    '{version: $$version, target: $$target, date: $$date, notes: $$notes, packages: $$packages}' > "$$dist/$$manifest.tmp"
	mv "$$dist/$$manifest.tmp" "$$dist/$$manifest"
	echo "Manifest: dist/$$manifest"
	echo "Publish with: make publish   (or make publish SHARE=<folder>)"

# filemar.app and its release ZIP, on a Mac. The work is in a script: macOS brings GNU make 3.81, which runs every line
# of a recipe in a shell of its own, and bash 3.2.
app:
	@"$(ROOT)/tools/macos/bundle.sh" build "$(or $(PROFILE),release)"

app-package:
	@"$(ROOT)/tools/macos/bundle.sh" package

# ---- Publish --------------------------------------------------------------------------------------------------

# Publishes every target found in dist/ for the version in Cargo.toml: its packages first, then the signature of its
# update manifest and the manifest last, so a client never sees a manifest whose packages are not complete yet.
# The manifest is signed with the release key (an Ed25519 SSH key, ssh-keygen -Y sign, namespace filemar-update);
# filemar takes only an update whose signature verifies with a key of assets/update-key.pub. A GitHub release is
# made only on a tag v<version> that is already pushed there. Assets of other targets are never touched, so Windows
# and Linux builds can be published into the same release from different machines.
publish:
	@$(LIB)
	command -v jq > /dev/null || die "jq is not installed"
	command -v ssh-keygen > /dev/null || die "ssh-keygen is not installed (OpenSSH)"
	version="$$(workspace_version)"
	is_release "$$version" || die "Cargo.toml is at the pre-release $$version, not a release: publish only a release (make dist, make package)"
	case "$(PRE)" in alpha | beta) ;; *) die "PRE must be alpha or beta" ;; esac
	dist="$(DIST)"
	keys_file="$$root/assets/update-key.pub"
	key="$${FILEMAR_SIGN_KEY:-$$HOME/.ssh/filemar-release}"
	work="$$(mktemp -d)"
	trap 'rm -rf "$$work"' EXIT
	# The targets: their manifests, each checked against the packages in dist/.
	manifests=(); packages=()
	for m in "$$dist"/filemar-update-*.json; do
	    [[ -f "$$m" ]] || continue
	    name="$$(basename "$$m")"
	    [[ "$$name" =~ ^filemar-update-([a-z0-9_]+-[a-z0-9_]+)\.json$$ ]] || continue
	    t="$${BASH_REMATCH[1]}"
	    [[ "$$(jq -r .target "$$m")" == "$$t" ]] || die "$$name: its target does not match its name ($$t)"
	    v="$$(jq -r .version "$$m")"
	    [[ "$$v" == "$$version" ]] || { echo "skipping $$name: version $$v, not $$version"; continue; }
	    n=0
	    while IFS=$$'\t' read -r kind url psize psha; do
	        p="$$dist/$$url"
	        [[ -f "$$p" ]] || die "$$name: $$kind package $$url is missing in dist/"
	        [[ "$$(size "$$p")" == "$$psize" && "$$(sha "$$p")" == "$${psha,,}" ]] || die "$$name: $$url does not match the manifest (size or SHA-256)"
	        packages+=("$$p"); n=$$((n + 1))
	    done < <(jq -r '.packages | to_entries[] | [.key, .value.url, .value.size, .value.sha256] | @tsv' "$$m")
	    [[ "$$n" -gt 0 ]] || die "$$name announces no package"
	    manifests+=("$$m")
	done
	[[ $${#manifests[@]} -gt 0 ]] || die "no update manifest for version $$version in dist/: run make package first"
	echo "filemar $$version: $${manifests[*]##*/}"
	# Signed before anything is published: without the release key nothing is published half.
	grep -E '^ssh-ed25519 ' "$$keys_file" | awk '{print "filemar namespaces=\"filemar-update\" " $$1 " " $$2}' > "$$work/allowed_signers"
	[[ -s "$$work/allowed_signers" ]] || die "assets/update-key.pub holds no key: filemar would refuse this update"
	for m in "$${manifests[@]}"; do
	    echo "sign $$(basename "$$m")"
	    dry && continue
	    [[ -f "$$key" ]] || die "the release key $$key does not exist: copy it there or set FILEMAR_SIGN_KEY (new key: ssh-keygen -t ed25519 -C \"filemar releases\" -f ~/.ssh/filemar-release)"
	    rm -f "$$m.sig"
	    ssh-keygen -Y sign -q -f "$$key" -n filemar-update "$$m"
	    ssh-keygen -Y verify -f "$$work/allowed_signers" -I filemar -n filemar-update -s "$$m.sig" < "$$m" > /dev/null 2>&1 \
	        || { rm -f "$$m.sig"; die "$$(basename "$$m") was signed with a key that is not in assets/update-key.pub"; }
	done
	if [[ -n "$(SHARE)" ]]; then
	    share="$(SHARE)"
	    dry || mkdir -p "$$share"
	    for p in "$${packages[@]}"; do
	        echo "copy $$(basename "$$p") -> $$share"
	        dry && continue
	        cp "$$p" "$$share/"
	        [[ "$$(sha "$$share/$$(basename "$$p")")" == "$$(sha "$$p")" ]] || die "the copy in $$share is corrupt (SHA-256 does not match)"
	    done
	    for m in "$${manifests[@]}"; do
	        name="$$(basename "$$m")"
	        echo "copy $$name.sig, $$name -> $$share (last)"
	        dry && continue
	        # A manifest published again goes first: until the new one is there, clients find no manifest (an
	        # unreachable source) instead of the old manifest beside the new signature (an invalid signature).
	        rm -f "$$share/$$name"
	        for f in "$$m.sig" "$$m"; do cp "$$f" "$$share/$$(basename "$$f").tmp"; mv -f "$$share/$$(basename "$$f").tmp" "$$share/$$(basename "$$f")"; done
	    done
	    # Only now, as the manifests point to the new version: packages of the same targets in other versions go.
	    [[ -d "$$share" ]] || exit 0
	    for m in "$${manifests[@]}"; do
	        t="$$(jq -r .target "$$m")"; arch="$${t#*-}"
	        for f in "$$share"/filemar-*; do
	            name="$$(basename "$$f")"
	            [[ -f "$$f" && "$$name" != filemar-update-* && "$$name" != *"-$$version-"* ]] || continue
	            [[ "$$name" == *"-$$t."* || ( "$$t" == linux-* && "$$name" == *"-$$arch.AppImage" ) ]] || continue
	            echo "remove old $$name"
	            dry || rm -f "$$f" || echo "warning: cannot remove $$name"
	        done
	    done
	    exit 0
	fi
	# GitHub (REST API); assets are uploaded to its own host.
	api="https://api.github.com/repos/$(REPO)"
	uploads="https://uploads.github.com/repos/$(REPO)"
	tag="v$$version"
	token="$${GITHUB_TOKEN:-}"
	token_file="$${FILEMAR_GITHUB_TOKEN:-$$HOME/.config/repo-sync/github-filemar-release.token}"
	[[ -n "$$token" || ! -f "$$token_file" ]] || token="$$(tr -d '[:space:]' < "$$token_file")"
	[[ -n "$$token" ]] || ! command -v gh > /dev/null || token="$$(gh auth token 2> /dev/null || true)"
	[[ -n "$$token" ]] || dry || die "no GitHub access token (repository permission Contents: read and write): put it into $$token_file (chmod 600), set GITHUB_TOKEN, or log in with gh auth login"
	auth=(); [[ -z "$$token" ]] || auth=(-H "Authorization: Bearer $$token")
	# GET that answers nothing on 404.
	get() {
	    local code
	    code="$$(curl -sS -o "$$work/body" -w '%{http_code}' "$${auth[@]}" -H 'Accept: application/vnd.github+json' "$$api$$1")"
	    [[ "$$code" == 404 ]] && return 0
	    [[ "$$code" == 2?? ]] || die "GET $$1: HTTP $$code $$(head -c 500 "$$work/body")"
	    cat "$$work/body"
	}
	call() { curl -fsS "$${auth[@]}" -H 'Accept: application/vnd.github+json' "$$@"; }
	release="$$(get "/releases/tags/$$tag")"
	if [[ -z "$$release" ]]; then
	    # The release is made on the tag of the built commit: without it, GitHub would tag the tip of main.
	    if [[ -z "$$(get "/git/ref/tags/$$tag")" ]]; then
	        git -C "$$root" rev-parse --verify --quiet "refs/tags/$$tag^{commit}" > /dev/null || die "the tag $$tag exists neither in $(REPO) on GitHub nor here: tag the built commit first (git tag $$tag <commit>)"
	        echo "push the tag $$tag to $(REPO)"
	        # The token reaches git through the environment, not the command line, where other users could read it.
	        dry || FILEMAR_PUSH_TOKEN="$$token" GIT_TERMINAL_PROMPT=0 git -C "$$root" -c credential.helper= \
	            -c credential.helper='!f() { echo username=x-access-token; echo "password=$$FILEMAR_PUSH_TOKEN"; }; f' \
	            push "https://github.com/$(REPO).git" "refs/tags/$$tag" || die "cannot push the tag $$tag to $(REPO)"
	    fi
	    notes="$$(jq -rs 'map(.notes // "") | map(select(. != "")) | .[0] // ""' "$${manifests[@]}")"
	    echo "create release $$tag in $(REPO) (on the tag $$tag)"
	    if dry; then release='{"id": 0, "assets": []}'; else
	        release="$$(jq -n --arg tag "$$tag" --arg name "filemar $$version" --arg body "$$notes" \
	            '{tag_name: $$tag, name: $$name, body: $$body}' \
	            | call -X POST -H 'Content-Type: application/json' --data-binary @- "$$api/releases")"
	    fi
	else
	    echo "release $$tag exists (id $$(jq -r .id <<< "$$release"))"
	fi
	id="$$(jq -r .id <<< "$$release")"
	assets="$$(jq -c '[(.assets // [])[] | {name, id}]' <<< "$$release")"
	delete() {
	    local aid
	    aid="$$(jq -r --arg n "$$1" 'map(select(.name == $$n)) | .[0].id // empty' <<< "$$assets")"
	    [[ -n "$$aid" ]] || return 0
	    echo "remove asset $$1"
	    dry || call -X DELETE "$$api/releases/assets/$$aid" > /dev/null
	    assets="$$(jq -c --arg n "$$1" 'map(select(.name != $$n))' <<< "$$assets")"
	}
	upload() {
	    local name; name="$$(basename "$$1")"
	    delete "$$name"
	    echo "upload asset $$name ($$(size "$$1") bytes)"
	    dry || call -X POST -H 'Content-Type: application/octet-stream' --data-binary "@$$1" "$$uploads/releases/$$id/assets?name=$$name" > /dev/null
	}
	for p in "$${packages[@]}"; do upload "$$p"; done
	for m in "$${manifests[@]}"; do
	    delete "$$(basename "$$m")"
	    upload "$$m.sig"
	    upload "$$m"
	done
	echo "done: $$(jq -r '.html_url // ""' <<< "$$release")"
	# The release is out: Cargo.toml goes on to the next number as a pre-release, so a build from now on does not
	# pass for this release.
	IFS=. read -r major minor patch <<< "$$version"
	next="$$major.$$minor.$$((patch + 1))-$(PRE)"
	echo "Cargo.toml goes on to $$next"
	dry && exit 0
	set_version "$$next"
	cargo update --workspace --offline --quiet
	echo "Commit the version $$next (Cargo.toml, Cargo.lock)."

# ---- Release ZIPs ---------------------------------------------------------------------------------------------

# Release ZIPs from a git commit or tag (exactly what is committed, never uncommitted changes):
#   dist/filemar-<v>-src.zip            the source of that commit (git archive)
#   dist/filemar-<v>-linux-<arch>.zip   folder filemar-<v>/ with the program, menu entry, icon and SHA256SUMS.txt
release:
	@$(LIB)
	cd "$$root"
	ref="$(REF)"
	commit="$$(git rev-parse --verify --quiet "$$ref^{commit}")" || die "unknown commit or tag: $$ref"
	if [[ "$$ref" == HEAD && -n "$$(git status --porcelain --untracked-files=no)" ]]; then
	    die "the working tree has uncommitted changes – commit them first (the release is built from the commit)"
	fi
	version="$$(git show "$$commit:Cargo.toml" | version_of)"
	[[ -n "$$version" ]] || die "no version in [workspace.package] of $$ref"
	is_release "$$version" || die "$$ref is at the pre-release $$version, not a release"
	echo "filemar $$version from $$ref ($$(git rev-parse --short "$$commit"))"
	if [[ "$(TAG)" == 1 ]]; then
	    name="v$$version"
	    if existing="$$(git rev-parse --verify --quiet "refs/tags/$$name^{commit}")"; then
	        [[ "$$existing" == "$$commit" ]] || die "tag $$name already exists on another commit"
	        echo "tag $$name exists already"
	    else
	        git tag -a "$$name" -m "filemar $$version" "$$commit"
	        echo "created tag $$name (push it with: git push origin $$name)"
	    fi
	fi
	dist="$(DIST)"; mkdir -p "$$dist"
	top="filemar-$$version"
	git archive --format=zip --prefix="$$top/" -o "$$dist/$$top-src.zip" "$$commit"
	echo "Source:   dist/$$top-src.zip ($$(du -h "$$dist/$$top-src.zip" | cut -f1))"
	[[ "$(SRC_ONLY)" != 1 ]] || exit 0
	stage="$$(mktemp -d)"
	trap 'rm -rf "$$stage"' EXIT
	git archive --format=tar --prefix=src/ "$$commit" | tar -x -C "$$stage"
	# Own target folder: keeps the build cache between releases without mixing with the working tree's builds.
	export CARGO_TARGET_DIR="$$root/target/release-export"
	# Public ZIPs use the fat-LTO profile `dist`; commits from before it existed have only `release`.
	profile=release
	! grep -q '^\[profile\.dist\]' "$$stage/src/Cargo.toml" || profile=dist
	# The export has no .git: the build number of the commit comes in from here.
	export FILEMAR_BUILD="$$(git rev-list --count "$$commit") ($$(git rev-parse --short=7 "$$commit"))"
	echo "Building ..."
	(cd "$$stage/src" && cargo build --profile "$$profile" --locked -p filemar)
	zip_name="filemar-$$version-linux-$$(machine_arch).zip"
	pkg="$$stage/pkg/$$top"
	mkdir -p "$$pkg"
	install -m 755 "$$CARGO_TARGET_DIR/$$profile/filemar" "$$pkg/filemar"
	install -m 644 "$$stage/src/assets/linux/filemar.desktop" "$$stage/src/assets/linux/filemar.png" "$$pkg/"
	(cd "$$pkg" && sha256sum filemar filemar.desktop filemar.png > SHA256SUMS.txt)
	rm -f "$$dist/$$zip_name"
	(cd "$$stage/pkg" && zip -qr -X "$$dist/$$zip_name" "$$top")
	echo "Program:  dist/$$zip_name ($$(du -h "$$dist/$$zip_name" | cut -f1))"

# ---- GPUI -----------------------------------------------------------------------------------------------------

# Every crate of maynard that filemar's Cargo.lock names (gpui, gpui_platform, gpui_color_dialog and their
# dependencies, for all targets). A crate GPUI starts to depend on fails filemar's build with "no matching package";
# add it here.
MAYNARD_CRATES := crates/bench_metrics crates/gpui crates/gpui_color_dialog crates/gpui_focus crates/gpui_gltf crates/gpui_macros crates/gpui_platform \
    crates/gpui_platform_apple crates/gpui_platform_ios crates/gpui_platform_linux crates/gpui_platform_macos \
    crates/gpui_platform_web crates/gpui_platform_windows crates/gpui_popup crates/gpui_popup_menu \
    crates/gpui_renderer_d3d11 crates/gpui_renderer_metal crates/gpui_renderer_wgpu crates/gpui_scheduler crates/gpui_scroll_area \
    crates/gpui_shared_string crates/gpui_text_input crates/gpui_util crates/http_client crates/refineable crates/sum_tree
# Workspace members: the crates plus the ones nested inside them.
MAYNARD_MEMBERS := $(MAYNARD_CRATES) crates/refineable/derive_refineable

# Replaces 3rdparty/GPUI/maynard with the crates of a maynard commit (only committed, tracked files), symlinks turned
# into plain files (for Windows checkouts; gpui's README.md links to GPUI's own, which is copied for it and then
# replaced by the README written below), and a small workspace Cargo.toml made from maynard's.
sync-maynard:
	@$(LIB)
	maynard="$(abspath $(MAYNARD))"
	crates=($(MAYNARD_CRATES)); members=($(MAYNARD_MEMBERS))
	[[ -d "$$maynard/.git" ]] || die "no maynard checkout at $$maynard (pass MAYNARD=<dir>)"
	commit="$$(git -C "$$maynard" rev-parse --verify "$(REV)^{commit}")"
	if [[ "$(REV)" == HEAD && -n "$$(git -C "$$maynard" status --porcelain -- "$${crates[@]}")" ]]; then
	    echo "warning: maynard has uncommitted changes in these crates; only committed files are copied" >&2
	fi
	dest="$$root/3rdparty/GPUI/maynard"
	rm -rf "$$dest"; mkdir -p "$$dest"
	git -C "$$maynard" archive --format=tar "$$commit" -- "$${crates[@]}" LICENSE-APACHE README.md | tar -x -C "$$dest"
	while IFS= read -r -d '' link; do
	    target="$$(readlink -f "$$link")"; rm "$$link"; cp "$$target" "$$link"
	done < <(find "$$dest" -type l -print0)
	member_lines="$$(printf '    "%s",\n' "$${members[@]}")"
	git -C "$$maynard" show "$$commit:Cargo.toml" | awk -v members="$$member_lines" '
	    /^\[/ { skip = ($$0 ~ /^\[(patch|profile)[].]/ || $$0 ~ /^\[workspace\.metadata/) }
	    skip { next }
	    /^members = \[/ { print "members = ["; print members; print "]"; in_members = 1; next }
	    in_members { if ($$0 ~ /^\]/) in_members = 0; next }
	    /^default-members/ { next }
	    { print }' > "$$dest/Cargo.toml"
	short="$$(git -C "$$maynard" rev-parse --short=12 "$$commit")"
	cat > "$$dest/README.md" <<-EOF
	# maynard

	filemar's fork of [GPUI](https://github.com/zed-industries/gpui), the UI framework from Zed, under the
	Apache License 2.0. These are the $${#members[@]} crates filemar builds on, copied unchanged from maynard
	commit \`$$short\` by \`make sync-maynard\`. maynard is GPUI's repository with filemar's own commits on
	top: changes are made and committed there, then copied here again, never edited in this folder.

	The \`Cargo.toml\` here is a small workspace of its own (excluded from filemar's), so the crates'
	shared \`workspace = true\` settings resolve as in GPUI.
	EOF
	echo "copied $${#members[@]} crates of maynard $$short into 3rdparty/GPUI/maynard"

# ---- Clean ----------------------------------------------------------------------------------------------------

# Every build output: all target/ folders, publish/, dist/ and stray *.pdb files; tracked files are never touched.
clean:
	@$(LIB)
	cd "$$root"
	targets=()
	for dir in publish dist; do [[ ! -e "$$dir" ]] || targets+=("$$dir"); done
	while IFS= read -r -d '' p; do targets+=("$${p#./}"); done \
	    < <(find . -path ./.git -prune -o -type d -name target -prune -print0)
	while IFS= read -r -d '' p; do targets+=("$${p#./}"); done \
	    < <(find . \( -path ./.git -o -name target -o -path ./publish -o -path ./dist \) -prune -o -type f -name '*.pdb' -print0)
	[[ $${#targets[@]} -gt 0 ]] || { echo "Nothing to clean."; exit 0; }
	for p in "$${targets[@]}"; do
	    if git ls-files --error-unmatch -- "$$p" > /dev/null 2>&1; then echo "keeping tracked $$p"; continue; fi
	    if dry; then echo "would delete $$p ($$(du -sh -- "$$p" | cut -f1))"
	    else echo "deleting $$p ($$(du -sh -- "$$p" | cut -f1))"; rm -rf -- "$$p"; fi
	done
