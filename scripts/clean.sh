#!/usr/bin/env bash
# Deletes every build output of the repository: all target/ folders (the workspace's and nested ones such as
# tools/vpointer/target), publish/, dist/ and stray *.pdb files. Source files and tracked files are never touched.
# The next build starts from scratch (GPUI is compiled again: minutes, several GB).
#
# Options:
#   --dry-run  list what would be deleted, delete nothing
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
dry_run=0
for arg in "$@"; do
    case "$arg" in
        --dry-run) dry_run=1 ;;
        *) echo "unknown option: $arg" >&2; exit 2 ;;
    esac
done

cd "$root"
targets=()
for dir in publish dist; do
    [[ -e "$dir" ]] && targets+=("$dir")
done
# target/ folders anywhere below the root (not inside .git), without descending into them.
while IFS= read -r -d '' dir; do
    targets+=("${dir#./}")
done < <(find . -path ./.git -prune -o -type d -name target -prune -print0)
# Stray debug symbol files outside the folders above.
while IFS= read -r -d '' file; do
    targets+=("${file#./}")
done < <(find . \( -path ./.git -o -name target -o -path ./publish -o -path ./dist \) -prune -o -type f -name '*.pdb' -print0)

if [[ ${#targets[@]} -eq 0 ]]; then
    echo "Nothing to clean."
    exit 0
fi
for path in "${targets[@]}"; do
    # Only ignored paths are build output; a tracked file or folder named like one is kept.
    if git -C "$root" ls-files --error-unmatch -- "$path" >/dev/null 2>&1; then
        echo "keeping tracked $path"
        continue
    fi
    if [[ $dry_run -eq 1 ]]; then
        echo "would delete $path ($(du -sh -- "$path" | cut -f1))"
    else
        echo "deleting $path ($(du -sh -- "$path" | cut -f1))"
        rm -rf -- "$path"
    fi
done
