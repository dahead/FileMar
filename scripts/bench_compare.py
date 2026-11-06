"""Compares the latest criterion results with the stored baseline of this machine.

Reads target/criterion/**/new/estimates.json (median, robust against outliers), writes or compares benchmarks/baseline-<host>.json.
Exit code 1 if any benchmark is more than 10 % slower than its baseline. Benchmarks that look slower are
measured again (up to RETRIES times, the fastest run counts): noise only ever makes runs slower, so a real
regression stays while a noisy run (common on VMs) does not fail the check.

Usage: python scripts/bench_compare.py [--save | --add-new]
  --save     store all results as the new baseline
  --add-new  compare as usual, then add benchmarks missing from the baseline (existing values stay)
"""

import json
import re
import socket
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
CRITERION = ROOT / "target" / "criterion"
BASELINES = ROOT / "benchmarks"
MAX_REGRESSION = 0.10
RETRIES = 2
BENCH_COMMAND = ["cargo", "bench", "-p", "filemar-core", "-p", "filemar-platform", "--benches", "--"]


def latest_results() -> dict[str, float]:
    """Benchmark id -> median time in nanoseconds of the latest run."""
    results = {}
    for estimates in CRITERION.glob("**/new/estimates.json"):
        meta = estimates.parent / "benchmark.json"
        if not meta.exists():
            continue
        bench_id = json.loads(meta.read_text(encoding="utf-8"))["full_id"]
        median = json.loads(estimates.read_text(encoding="utf-8"))["median"]["point_estimate"]
        results[bench_id] = median
    return results


def regressions(results: dict[str, float], baseline: dict[str, float]) -> list[str]:
    return [b for b, now in results.items() if b in baseline and now / baseline[b] - 1 > MAX_REGRESSION]


def remeasure(results: dict[str, float], bench_ids: list[str]) -> None:
    """Runs the given benchmarks again and keeps the faster result per benchmark."""
    pattern = "^(" + "|".join(re.escape(b) for b in bench_ids) + ")$"
    print(f"Measuring again: {', '.join(bench_ids)}")
    subprocess.run(BENCH_COMMAND + [pattern], cwd=ROOT, check=True, stdout=subprocess.DEVNULL)
    for bench_id, value in latest_results().items():
        if bench_id in bench_ids:
            results[bench_id] = min(results[bench_id], value)


def format_time(ns: float) -> str:
    if ns >= 1e6:
        return f"{ns / 1e6:8.2f} ms"
    if ns >= 1e3:
        return f"{ns / 1e3:8.2f} µs"
    return f"{ns:8.1f} ns"


def main() -> int:
    results = latest_results()
    if not results:
        print("No criterion results found - run cargo bench first.")
        return 1
    baseline_file = BASELINES / f"baseline-{socket.gethostname().lower()}.json"
    if "--save" in sys.argv:
        BASELINES.mkdir(exist_ok=True)
        baseline_file.write_text(json.dumps(dict(sorted(results.items())), indent=2) + "\n", encoding="utf-8", newline="\n")
        print(f"Saved {len(results)} results as baseline: {baseline_file.relative_to(ROOT)}")
        return 0
    if not baseline_file.exists():
        print(f"No baseline for this machine yet ({baseline_file.name}); run with --save first.")
        return 1
    baseline = json.loads(baseline_file.read_text(encoding="utf-8"))
    for _ in range(RETRIES):
        suspects = regressions(results, baseline)
        if not suspects:
            break
        remeasure(results, suspects)
    failed = []
    print(f"{'benchmark':40} {'baseline':>11} {'now':>11} {'change':>8}")
    for bench_id in sorted(results):
        now = results[bench_id]
        before = baseline.get(bench_id)
        if before is None:
            print(f"{bench_id:40} {'(new)':>11} {format_time(now)}")
            continue
        change = now / before - 1
        mark = "  REGRESSION" if change > MAX_REGRESSION else ""
        print(f"{bench_id:40} {format_time(before)} {format_time(now)} {change:+7.1%}{mark}")
        if change > MAX_REGRESSION:
            failed.append(bench_id)
    if failed:
        print(f"\n{len(failed)} benchmark(s) more than {MAX_REGRESSION:.0%} slower: {', '.join(failed)}")
        return 1
    print("\nNo regression.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
