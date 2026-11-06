#!/usr/bin/env bash
# Runs the filemar benchmarks and compares them with this machine's baseline
# (benchmarks/baseline-<host>.json). Fails if a benchmark is more than 10 % slower.
#
# Options:
#   --save-baseline  store the results as the new baseline instead of comparing
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$root"
cargo bench -p filemar-core --bench listing
if [[ "${1:-}" == "--save-baseline" ]]; then
    python3 scripts/bench_compare.py --save
else
    python3 scripts/bench_compare.py
fi
