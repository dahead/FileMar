#!/usr/bin/env bash
# Copies the GPUI crates filemar builds on from a checkout of maynard (filemar's fork of Zed's GPUI, kept with
# Zed's full history) into 3rdparty/GPUI/maynard/, where filemar's Cargo.toml uses them as path dependencies.
# Changes to GPUI are made and committed in the maynard repository; this script then brings them over, so the
# copy is never edited by hand.
#
# What it does:
#   - exports the crates below from a maynard commit (git archive: only committed, tracked files) and replaces
#     the previous copy completely;
#   - turns symlinks (the crates' LICENSE-APACHE) into plain files, so Windows checkouts work;
#   - writes a small workspace Cargo.toml from maynard's: the crates' shared `workspace = true` dependencies,
#     package fields and lints stay, the member list is only these crates, and profiles and patches (which only
#     a root workspace uses) are left out;
#   - records the commit in 3rdparty/GPUI/maynard/README.md.
#
# Usage: scripts/sync-maynard.sh [--maynard <dir>] [--rev <commit>]
#   --maynard <dir>  the maynard checkout (default: ../maynard next to this repository)
#   --rev <commit>   the maynard commit to copy (default: HEAD)
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
maynard="$root/../maynard"
rev="HEAD"
while [[ $# -gt 0 ]]; do
    case "$1" in
        --maynard) maynard="$2"; shift 2 ;;
        --rev) rev="$2"; shift 2 ;;
        *) echo "unknown option: $1" >&2; exit 2 ;;
    esac
done

# Every crate of maynard that filemar's Cargo.lock names (gpui, gpui_platform and their dependencies, for all
# targets). A crate GPUI starts to depend on fails filemar's build with "no matching package"; add it here.
crates=(
    crates/collections
    crates/gpui
    crates/gpui_apple
    crates/gpui_linux
    crates/gpui_macos
    crates/gpui_macros
    crates/gpui_platform
    crates/gpui_shared_string
    crates/gpui_util
    crates/gpui_web
    crates/gpui_wgpu
    crates/gpui_windows
    crates/http_client
    crates/media
    crates/refineable
    crates/scheduler
    crates/sum_tree
    crates/util_macros
    crates/zlog
    crates/ztracing
    crates/ztracing_macro
    tooling/perf
)
# Workspace members: the crates plus the ones nested inside them.
members=("${crates[@]}" crates/refineable/derive_refineable)

[[ -d "$maynard/.git" ]] || { echo "no maynard checkout at $maynard (use --maynard <dir>)" >&2; exit 1; }
commit="$(git -C "$maynard" rev-parse --verify "$rev^{commit}")"
if [[ "$rev" == "HEAD" && -n "$(git -C "$maynard" status --porcelain -- "${crates[@]}")" ]]; then
    echo "warning: maynard has uncommitted changes in these crates; only committed files are copied" >&2
fi

dest="$root/3rdparty/GPUI/maynard"
rm -rf "$dest"
mkdir -p "$dest"
git -C "$maynard" archive --format=tar "$commit" -- "${crates[@]}" LICENSE-APACHE | tar -x -C "$dest"

# Symlinks become copies of their targets.
while IFS= read -r -d '' link; do
    target="$(readlink -f "$link")"
    rm "$link"
    cp "$target" "$link"
done < <(find "$dest" -type l -print0)

# The workspace manifest: maynard's, with only these members and without profiles, patches and metadata.
member_lines="$(printf '    "%s",\n' "${members[@]}")"
git -C "$maynard" show "$commit:Cargo.toml" | awk -v members="$member_lines" '
    /^\[/ {
        skip = ($0 ~ /^\[(patch|profile)[].]/ || $0 ~ /^\[workspace\.metadata/)
    }
    skip { next }
    /^members = \[/ { print "members = ["; print members; print "]"; in_members = 1; next }
    in_members { if ($0 ~ /^\]/) in_members = 0; next }
    /^default-members/ { next }
    { print }
' > "$dest/Cargo.toml"

short="$(git -C "$maynard" rev-parse --short=12 "$commit")"
cat > "$dest/README.md" <<EOF
# maynard

filemar's fork of GPUI, the UI framework of [Zed](https://github.com/zed-industries/zed), under the
Apache License 2.0. These are the ${#members[@]} crates filemar builds on, copied unchanged from maynard
commit \`$short\` by \`scripts/sync-maynard.sh\`. maynard keeps Zed's full history: changes are
made and committed there, then copied here by running the script again, never edited in this folder.

The \`Cargo.toml\` here is a small workspace of its own (excluded from filemar's), so the crates'
shared \`workspace = true\` settings resolve as in Zed.
EOF

echo "copied ${#members[@]} crates of maynard $short into ${dest#"$root/"}"
