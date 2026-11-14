#!/usr/bin/env bash
# Checks a checkout of filemar on Linux in one go, e.g. after a git pull: formatting, clippy, all tests, a build,
# and the functional self-tests (docs/bench-mode.md) in a headless sway, never on the desktop.
# Every step runs (a step that needs a failed one is skipped); the summary at the end lists them, and the exit
# code is 0 only when all passed. Windows: scripts\test.ps1 with the same steps.
#
#   ./scripts/test.sh                    everything, debug build
#   ./scripts/test.sh --pull --release   git pull first, self-test the release build
#   ./scripts/test.sh --quick            no build and no self-test (formatting, clippy, tests)
#   ./scripts/test.sh --groups plugins   only these self-test groups
#
# Options:
#   --pull           git pull --ff-only first (stops when that is not possible; nothing is discarded)
#   --release        build and self-test the release build (default: debug)
#   --quick          only formatting, clippy and the tests
#   --no-selftest    everything except the self-test
#   --groups LIST    self-test groups, comma separated (default: every functional group, see docs/bench-mode.md)
#   --no-tests       skip formatting, clippy and the tests (build and self-test only)
#   --heap-profile   heap profile of the self-test (implies --release): built with dhat and symbols; dhat-heap.json
#                    and the largest allocation sites (heap-gmax.txt, heap-end.txt) go to the result folder
#   --cross          also run clippy on the platform crate for Windows (rustup target x86_64-pc-windows-msvc)
#   --timeout MIN    the self-test is stopped after MIN minutes (default 30)
# The results (log, screenshots) go to target/selftest/<date-time>/.
set -uo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
pull=0
profile=debug
selftest=1
build=1
cross=0
tests=1
heap=0
timeout_min=30
all_groups="fileops,groups,sessions,rename,zip,typeahead,network,shell,show,memory,plugins,keyboard,reload,windows,exit"
groups="$all_groups"
while [[ $# -gt 0 ]]; do
    case "$1" in
        --pull) pull=1 ;;
        --release) profile=release ;;
        --quick) build=0; selftest=0 ;;
        --no-selftest) selftest=0 ;;
        --cross) cross=1 ;;
        --no-tests) tests=0 ;;
        --heap-profile) heap=1; profile=release ;;
        --groups | --timeout)
            [[ $# -ge 2 ]] || { echo "$1 needs a value" >&2; exit 2; }
            [[ "$1" == --groups ]] && groups="$2" || timeout_min="$2"
            shift
            ;;
        -h | --help) sed -n '2,23p' "${BASH_SOURCE[0]}" | sed 's/^# \{0,1\}//'; exit 0 ;;
        *) echo "unknown option: $1 (see --help)" >&2; exit 2 ;;
    esac
    shift
done
[[ "$timeout_min" =~ ^[0-9]+$ ]] || { echo "--timeout needs minutes" >&2; exit 2; }

cd "$root"
names=()
results=()
started=$SECONDS

# step NAME COMMAND...: runs the command, records passed / FAILED with the time it took.
step() {
    local name="$1" t0=$SECONDS
    shift
    printf '\n\033[36m==> %s\033[0m\n' "$name"
    if "$@"; then
        results+=("passed  ($((SECONDS - t0)) s)")
    else
        results+=("FAILED  ($((SECONDS - t0)) s)")
    fi
    names+=("$name")
}

skip() {
    names+=("$1")
    results+=("skipped ($2)")
}

last_ok() { [[ "${results[-1]}" == passed* ]]; }

# ---- Git ------------------------------------------------------------------------------------------------------
if [[ "$pull" == 1 ]]; then
    if [[ -n "$(git status --porcelain --untracked-files=no)" ]]; then
        echo "uncommitted changes – not pulling (commit or stash them first):" >&2
        git status --short --untracked-files=no >&2
        exit 1
    fi
    git pull --ff-only || { echo "git pull --ff-only failed – resolve it by hand, nothing was changed" >&2; exit 1; }
fi
echo "filemar $(git rev-parse --abbrev-ref HEAD) at $(git log -1 --format='%h %s')"
[[ -z "$(git status --porcelain --untracked-files=no)" ]] || echo "note: the working tree has uncommitted changes"

# ---- Static checks and tests ----------------------------------------------------------------------------------
if [[ "$tests" == 1 ]]; then
    step "Formatting" cargo fmt --all --check
    step "Clippy" cargo clippy -q --workspace --all-targets -- -D warnings
    if [[ "$cross" == 1 ]]; then
        step "Clippy (platform crate for Windows)" \
            cargo clippy -q --target x86_64-pc-windows-msvc -p filemar-platform -- -D warnings
        # The Windows tests too: a dev-dependency (alloca) compiles C with MSVC's <malloc.h>; clang-cl with a
        # one-line stand-in for that header is enough to check them (nothing is linked).
        if command -v clang-cl >/dev/null && command -v llvm-lib >/dev/null; then
            stub="$root/target/cross-stub"
            mkdir -p "$stub"
            printf '#pragma once\n#define _alloca __builtin_alloca\n' >"$stub/malloc.h"
            step "Clippy (platform crate's tests for Windows)" env CC_x86_64_pc_windows_msvc=clang-cl \
                AR_x86_64_pc_windows_msvc=llvm-lib CFLAGS_x86_64_pc_windows_msvc="-I$stub" \
                cargo clippy -q --target x86_64-pc-windows-msvc -p filemar-platform --tests -- -D warnings
        else
            skip "Clippy (platform crate's tests for Windows)" "needs clang-cl and llvm-lib"
        fi
    fi
    step "Tests (incl. the 600-line limit)" cargo test -q --workspace --no-fail-fast
else
    skip "Formatting, clippy, tests" "--no-tests"
fi

# ---- Build ----------------------------------------------------------------------------------------------------
build_all() {
    local flags=()
    [[ "$profile" == release ]] && flags=(--release)
    if [[ "$heap" == 1 ]]; then
        CARGO_PROFILE_RELEASE_STRIP=false CARGO_PROFILE_RELEASE_DEBUG=line-tables-only cargo build "${flags[@]}" \
            -p filemar -p filemar-plugin-host --no-default-features --features filemar/dhat-heap || return 1
    else
        cargo build "${flags[@]}" -p filemar -p filemar-plugin-host || return 1
    fi
    # The fault plugin and the fixture of API 0.9 drive the self-test group "plugins"; filemar looks for their debug
    # builds.
    local plugin
    for plugin in fault-plugin vfs-plugin; do
        cargo build -q --manifest-path "crates/filemar-plugin-host/tests/$plugin/Cargo.toml" \
            --target-dir "target/$plugin" || return 1
    done
}
if [[ "$build" == 1 ]]; then
    step "Build ($profile)" build_all
else
    skip "Build" "--quick"
fi

# ---- Self-test ------------------------------------------------------------------------------------------------
out="$root/target/selftest/$(date +%Y%m%d-%H%M%S)"
log="$out/selftest.log"

selftest_run() {
    command -v sway > /dev/null || { echo "the self-test needs sway (headless compositor) – install it" >&2; return 1; }
    mkdir -p "$out"
    local headless="$root/scripts/headless.sh" state own_sway=0
    state="$("$headless" dir)" || return 1
    if ! { [[ -f "$state/sway.pid" ]] && kill -0 "$(cat "$state/sway.pid")" 2> /dev/null; }; then
        "$headless" start || return 1
        own_sway=1
    fi
    "$headless" kill
    FILEMAR_HEADLESS_BIN="$root/target/$profile/filemar" FILEMAR_BENCH="$log" FILEMAR_BENCH_ONLY="$groups" \
        "$headless" run --fresh || return 1
    local pid deadline=$((SECONDS + timeout_min * 60)) timed_out=0
    pid="$(cat "$state/filemar.pid")"
    echo "self-test running: $groups (log: $log)"
    while kill -0 "$pid" 2> /dev/null; do
        if ((SECONDS > deadline)); then
            timed_out=1
            "$headless" kill
            break
        fi
        sleep 2
    done
    cp "$state/filemar.log" "$out/stderr.log" 2> /dev/null || true
    [[ "$own_sway" == 1 ]] && "$headless" stop
    [[ "$heap" == 1 ]] && save_heap_profile
    [[ "$timed_out" == 0 ]] || { echo "FAILED: the self-test was still running after $timeout_min min" | tee -a "$log"; return 1; }
    evaluate
}

# Moves dhat-heap.json (written into the current folder) to the result folder and lists the largest sites.
save_heap_profile() {
    [[ -f "$root/dhat-heap.json" ]] || { echo "no dhat-heap.json written" >&2; return 0; }
    mv "$root/dhat-heap.json" "$out/"
    for when in gmax end; do
        python3 "$root/scripts/dhat_top.py" "$out/dhat-heap.json" "$when" 25 6 > "$out/heap-$when.txt"
    done
    echo
    echo "Heap at the peak (all in $out/heap-gmax.txt / heap-end.txt):"
    head -40 "$out/heap-gmax.txt"
}

# Passes when the log has group summaries and no FAILED line.
evaluate() {
    [[ -s "$log" ]] || { echo "no self-test log – filemar did not start? see $out/stderr.log" >&2; return 1; }
    echo
    grep -E '^.+: [0-9]+ passed, [0-9]+ failed' "$log" || true
    # The dhat build has no mimalloc: its memory budget lines say nothing.
    local ignore='^$'
    [[ "$heap" == 1 ]] && ignore='budget'
    local failed
    failed="$(grep -w FAILED "$log" | grep -cv "$ignore")"
    if [[ "$failed" != 0 ]]; then
        echo
        grep -w FAILED "$log" | grep -v "$ignore"
        echo "$failed failed check(s), details in $log"
        return 1
    fi
    grep -qE ': [0-9]+ passed' "$log" || { echo "no group finished – see $log and $out/stderr.log" >&2; return 1; }
}

if [[ "$selftest" == 0 ]]; then
    skip "Self-test" "not requested"
elif ! last_ok; then
    skip "Self-test" "the build failed"
else
    [[ "$groups" == "$all_groups" ]] && label="all groups" || label="$groups"
    step "Self-test ($label)" selftest_run
fi

# ---- Summary --------------------------------------------------------------------------------------------------
echo
echo "Summary ($(((SECONDS - started) / 60)) min $(((SECONDS - started) % 60)) s):"
status=0
for i in "${!names[@]}"; do
    printf '  %-48s %s\n' "${names[$i]}" "${results[$i]}"
    [[ "${results[$i]}" == FAILED* ]] && status=1
done
[[ -d "$out" ]] && echo "Self-test results: $out"
exit "$status"
