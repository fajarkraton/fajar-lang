#!/usr/bin/env python3
"""Compare two `fj` binaries over every .fj file under the given roots.

A change to the lexer, the parser or the analyzer can alter the meaning of
programs that already exist. This script shows exactly which ones: it runs one
subcommand of an old and a new `fj` on every .fj file and reports the files
whose result differs.

    scripts/corpus_diff.py dump-ast OLD_FJ NEW_FJ OUT_DIR ROOT [ROOT...]
    scripts/corpus_diff.py check    OLD_FJ NEW_FJ OUT_DIR ROOT [ROOT...]
    scripts/corpus_diff.py run      OLD_FJ NEW_FJ OUT_DIR ROOT [ROOT...]

`dump-ast` compares the parse trees (exit status, error codes, the tree text).
`check` compares the diagnostics (exit status and the error codes reported,
with their counts). `run` executes every program with the interpreter and
compares exit status, error codes and standard output; a program whose
output differs between two runs of the old binary (time, random numbers,
map order) is reported as unstable and not compared. The outputs of
differing files are written to OUT_DIR as NNNN.old / NNNN.new next to
diffs.json; inspect them with `diff -U0`.

Each run is limited in address space (6 GB; 2 GB in `run` mode) and in time
(120 seconds; 10 in `run` mode), so that a runaway compiler or program cannot
exhaust the machine. Programs run in an empty scratch directory with an
empty HOME and no standard input, four at a time. Exit status: 0 when
nothing differs, 1 when something does, 2 on a usage error.

Typical roots: this repository, plus every other repository that holds .fj
sources (the FajarOS kernel in particular). Build the old binary from the
commit before the change:

    git stash && cargo build --release && cp target/release/fj /tmp/fj-old
"""
import collections
import concurrent.futures
import hashlib
import json
import os
import re
import subprocess
import sys
import tempfile

CODE = re.compile(r"\b(?:LE|PE|SE|KE|DE|TE|ME|NE|RE|CE|EE)\d{3}\b")
SKIP_DIRS = {"target", ".git", "node_modules", ".claude"}
LIMITS = {"dump-ast": (6_000_000, 120), "check": (6_000_000, 120), "run": (2_000_000, 10)}


def run(fj, mode, path):
    """Returns (exit status, error-code summary, stdout) of `fj <mode> <path>`."""
    limit_kb, timeout_s = LIMITS[mode]
    try:
        with tempfile.TemporaryDirectory(prefix="fj_corpus_") as scratch:
            result = subprocess.run(
                ["sh", "-c", f'ulimit -v {limit_kb}; exec "$0" "$1" "$2"', fj, mode, path],
                capture_output=True,
                timeout=timeout_s,
                stdin=subprocess.DEVNULL,
                cwd=scratch,
                env={**os.environ, "HOME": scratch},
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


def compare(old, new, mode, path):
    """Returns (path, before, after) when the results differ, (path, None, None)
    when they are the same, and (path, "unstable", None) for a program whose
    output is not the same twice with the old binary."""
    before = run(old, mode, path)
    if mode == "run" and run(old, mode, path) != before:
        return (path, "unstable", None)
    after = run(new, mode, path)
    same_status = before[:2] == after[:2]
    same_text = mode == "check" or (
        hashlib.sha256(before[2]).digest() == hashlib.sha256(after[2]).digest()
    )
    if same_status and same_text:
        return (path, None, None)
    return (path, before, after)


def main(argv):
    if len(argv) < 6 or argv[1] not in LIMITS:
        print(__doc__, file=sys.stderr)
        return 2
    mode, old, new, out = argv[1:5]
    old, new = os.path.abspath(old), os.path.abspath(new)
    files = fj_files([os.path.abspath(root) for root in argv[5:]])
    os.makedirs(out, exist_ok=True)
    diffs = []
    unstable = []
    workers = 4 if mode == "run" else 1
    with concurrent.futures.ThreadPoolExecutor(max_workers=workers) as pool:
        results = list(pool.map(lambda path: compare(old, new, mode, path), files))
    for path, before, after in results:
        if before is None:
            continue
        if before == "unstable":
            unstable.append(path)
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
        json.dump({"different": diffs, "unstable": unstable}, handle, indent=1)
    same = len(files) - len(diffs) - len(unstable)
    print(
        f"{mode}: {len(files)} files, {same} identical, {len(diffs)} different, "
        f"{len(unstable)} unstable (not compared)"
    )
    for entry in diffs:
        print(
            f"  {entry['tag']} {entry['file']}: "
            f"{entry['old_status']} [{entry['old_codes']}] -> "
            f"{entry['new_status']} [{entry['new_codes']}]"
        )
    return 1 if diffs else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
