#!/usr/bin/env python3
"""Compare two `fj` binaries over every .fj file under the given roots.

A change to the lexer, the parser or the analyzer can alter the meaning of
programs that already exist. This script shows exactly which ones: it runs one
subcommand of an old and a new `fj` on every .fj file and reports the files
whose result differs.

    scripts/corpus_diff.py dump-ast OLD_FJ NEW_FJ OUT_DIR ROOT [ROOT...]
    scripts/corpus_diff.py check    OLD_FJ NEW_FJ OUT_DIR ROOT [ROOT...]

`dump-ast` compares the parse trees (exit status, error codes, the tree text).
`check` compares the diagnostics (exit status and the error codes reported,
with their counts). The outputs of differing files are written to OUT_DIR as
NNNN.old / NNNN.new next to diffs.json; inspect them with `diff -U0`.

Each run is limited to 6 GB of address space and 120 seconds, so that a
runaway compiler cannot exhaust the machine. Exit status: 0 when nothing
differs, 1 when something does, 2 on a usage error.

Typical roots: this repository, plus every other repository that holds .fj
sources (the FajarOS kernel in particular). Build the old binary from the
commit before the change:

    git stash && cargo build --release && cp target/release/fj /tmp/fj-old
"""
import collections
import hashlib
import json
import os
import re
import subprocess
import sys

CODE = re.compile(r"\b(?:LE|PE|SE|KE|DE|TE|ME|NE|RE|CE|EE)\d{3}\b")
SKIP_DIRS = {"target", ".git", "node_modules"}
LIMIT_KB = 6_000_000
TIMEOUT_S = 120


def run(fj, mode, path):
    """Returns (exit status, error-code summary, stdout) of `fj <mode> <path>`."""
    try:
        result = subprocess.run(
            ["sh", "-c", f'ulimit -v {LIMIT_KB}; exec "$0" "$1" "$2"', fj, mode, path],
            capture_output=True,
            timeout=TIMEOUT_S,
        )
    except subprocess.TimeoutExpired:
        return ("timeout", "", b"")
    text = result.stderr.decode("utf-8", "replace") + result.stdout.decode("utf-8", "replace")
    counts = collections.Counter(CODE.findall(text))
    summary = ",".join(f"{code}x{n}" for code, n in sorted(counts.items()))
    return (result.returncode, summary, result.stdout)


def fj_files(roots):
    """Every .fj file under `roots`, sorted."""
    found = []
    for root in roots:
        for directory, subdirs, names in os.walk(root):
            subdirs[:] = [d for d in subdirs if d not in SKIP_DIRS]
            found += [os.path.join(directory, n) for n in names if n.endswith(".fj")]
    return sorted(found)


def main(argv):
    if len(argv) < 6 or argv[1] not in ("dump-ast", "check"):
        print(__doc__, file=sys.stderr)
        return 2
    mode, old, new, out = argv[1:5]
    files = fj_files(argv[5:])
    os.makedirs(out, exist_ok=True)
    diffs = []
    for path in files:
        before, after = run(old, mode, path), run(new, mode, path)
        same_status = before[:2] == after[:2]
        same_text = mode == "check" or (
            hashlib.sha256(before[2]).digest() == hashlib.sha256(after[2]).digest()
        )
        if same_status and same_text:
            continue
        tag = f"{len(diffs):04d}"
        with open(os.path.join(out, tag + ".old"), "wb") as handle:
            handle.write(before[2])
        with open(os.path.join(out, tag + ".new"), "wb") as handle:
            handle.write(after[2])
        diffs.append(
            {
                "tag": tag,
                "file": path,
                "old_status": before[0],
                "new_status": after[0],
                "old_codes": before[1],
                "new_codes": after[1],
            }
        )
    with open(os.path.join(out, "diffs.json"), "w") as handle:
        json.dump(diffs, handle, indent=1)
    print(f"{mode}: {len(files)} files, {len(files) - len(diffs)} identical, {len(diffs)} different")
    for entry in diffs:
        print(
            f"  {entry['tag']} {entry['file']}: "
            f"{entry['old_status']} [{entry['old_codes']}] -> "
            f"{entry['new_status']} [{entry['new_codes']}]"
        )
    return 1 if diffs else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
