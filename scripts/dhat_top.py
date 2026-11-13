#!/usr/bin/env python3
"""Top allocation sites of a dhat heap profile (feature `dhat-heap`, set up in crates/filemar/src/allocator.rs).

    python3 scripts/dhat_top.py dhat-heap.json [end|gmax|total] [count] [frames]

Groups the bytes still allocated at the end (default), at the peak, or allocated in total by call stack, skipping
allocator and std frames, and prints the largest sites with their first filemar/GPUI frames.
"""
import json
import sys
from collections import defaultdict

# Frames in the allocator, std and generic containers say nothing about who owns the memory.
SKIP_LOC = ("(dhat-", "(alloc/", "(core/", "(std/", "(src/", "(stable/", "(hashbrown-", "(smallvec-", "(filemar/src/main.rs")


def frames(ftbl, fs, depth):
    out = []
    for i in fs:
        # Windows builds name their source files with backslashes.
        name = ftbl[i].split(": ", 1)[-1].replace("\\", "/")
        if any(loc in name for loc in SKIP_LOC) or name == "[root]":
            continue
        out.append(name[:150])
        if len(out) >= depth:
            break
    return tuple(out)


def main():
    data = json.load(open(sys.argv[1]))
    key = {"end": "eb", "gmax": "gb", "total": "tb"}[sys.argv[2] if len(sys.argv) > 2 else "end"]
    count = int(sys.argv[3]) if len(sys.argv) > 3 else 25
    depth = int(sys.argv[4]) if len(sys.argv) > 4 else 3
    sites = defaultdict(int)
    for pp in data["pps"]:
        sites[frames(data["ftbl"], pp["fs"], depth)] += pp[key]
    total = sum(sites.values())
    print(f"{key}: {total / 1048576:.1f} MiB")
    for stack, b in sorted(sites.items(), key=lambda kv: -kv[1])[:count]:
        print(f"{b / 1048576:8.2f} MiB")
        for f in stack:
            print(f"            {f}")


if __name__ == "__main__":
    main()
