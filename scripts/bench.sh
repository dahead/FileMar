#!/usr/bin/env bash
# Runs the filemar benchmarks and compares them with this machine's baseline
# (benchmarks/baseline-<host>.json). Fails if a benchmark is more than 10 % slower.
#
# Options:
#   --save-baseline  store the results as the new baseline instead of comparing
#   --add-new        compare, then add benchmarks missing from the baseline (existing values stay)
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$root"
cargo bench -p filemar-core -p filemar-platform -p filemar-plugin-host --benches
if [[ "${1:-}" == "--save-baseline" ]]; then
    python3 scripts/bench_compare.py --save
elif [[ "${1:-}" == "--add-new" ]]; then
    python3 scripts/bench_compare.py --add-new
else
    python3 scripts/bench_compare.py
fi
