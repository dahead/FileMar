#!/usr/bin/env bash
# The gate before every commit: runs every check (clippy on the whole workspace with warnings as errors, rustfmt on
# every crate under crates/, the translation check, the architecture check, a debug build) and stops at the first
# failure with its exit code. Only when all pass does it commit what is staged, with the message given, and push the
# current branch to origin and forgejo.
#
# Usage:
#   scripts/gate.sh                 run the checks only
#   scripts/gate.sh "<message>"     run the checks, then commit the staged changes and push to both remotes
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$root"

if [ $# -gt 1 ]; then
    echo "usage: scripts/gate.sh [\"<commit message>\"]" >&2
    exit 2
fi

crates=()
for dir in crates/*/; do
    crates+=(-p "$(basename "$dir")")
done

nice -n 19 cargo clippy --workspace --all-targets --quiet -- -D warnings
cargo fmt "${crates[@]}" -- --check >/dev/null
cargo run -q -p filemar-i18n -- check >/dev/null
cargo run -q -p filemar-arch -- check
nice -n 19 cargo build --quiet
echo "gate: all checks passed"

if [ $# -eq 1 ]; then
    if git diff --cached --quiet; then
        echo "gate: nothing staged, no commit" >&2
        exit 1
    fi
    git commit -q -m "$1"
    git push -q origin HEAD
    git push -q forgejo HEAD
    git log --oneline -1 | cat
fi
