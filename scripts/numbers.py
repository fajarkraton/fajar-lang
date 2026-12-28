#!/usr/bin/env python3
"""The counts that the README and CLAUDE.md state, from the repository itself.

    python3 scripts/numbers.py            print the table
    python3 scripts/numbers.py --write    put it into the documents
    python3 scripts/numbers.py --check    exit 1 when a document says something else

The table stands between `<!-- numbers:begin -->` and `<!-- numbers:end -->`
in each of the documents below. Nothing else in them should state one of
these counts: a count that is typed by hand is wrong after the next
commit (HONEST_AUDIT_V37 RC9: the test total was 16,121 in the README
when about 9,600 tests existed).

The test counts come from `cargo test -- --list`, with default features,
and are those of Linux: a few test files exist only there. `--static`
leaves them out, and with them the count of subcommands, for a check
that needs no build; a table written with `--static` says so.
"""

import argparse
import os
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
DOCUMENTS = ["README.md", "CLAUDE.md"]
BEGIN = "<!-- numbers:begin -->"
END = "<!-- numbers:end -->"


def count(number):
    return f"{number:,}"


def files_below(directory, suffix):
    base = ROOT / directory
    return sorted(path for path in base.rglob("*" + suffix) if path.is_file()) if base.is_dir() else []


def static_rows():
    """The counts that need no build."""
    lib = (ROOT / "src" / "lib.rs").read_text(encoding="utf-8")
    modules = len(re.findall(r"^pub mod \w+", lib, re.MULTILINE))
    sources = files_below("src", ".rs")
    lines = sum(len(path.read_text(encoding="utf-8", errors="replace").splitlines()) for path in sources)
    cargo = (ROOT / "Cargo.toml").read_text(encoding="utf-8")
    features = re.search(r"^\[features\]\n(.*?)(?=^\[|\Z)", cargo, re.MULTILINE | re.DOTALL)
    flags = [
        name
        for name in re.findall(r"^([A-Za-z0-9_-]+)\s*=", features.group(1) if features else "", re.MULTILINE)
        if name != "default"
    ]
    catalogue = (ROOT / "docs" / "ERROR_CODES.md").read_text(encoding="utf-8")
    code = re.compile(r"\b(?:LE|PE|SE|KE|DE|TE|RE|ME|CE|EE|GE|LN|CT|NS)\d{3,4}\b")
    codes = {match for line in catalogue.splitlines() if line.startswith("|") for match in code.findall(line)}
    with_program = {path.stem for path in files_below("tests/error_codes", ".fj")} & codes
    workflows = [path for path in files_below(".github/workflows", ".yml")]
    return [
        ("Modules at the root of the library", count(modules), "`pub mod` in `src/lib.rs`"),
        (
            "Rust source",
            f"about {count(round(lines, -3))} lines in {count(len(sources))} files",
            "`src/**/*.rs`, to the nearest thousand",
        ),
        ("Cargo features", count(len(flags)), "`[features]` in `Cargo.toml`, without `default`"),
        ("Examples", count(len(files_below("examples", ".fj"))), "`examples/**/*.fj`"),
        (
            "Programs of the conformance corpus",
            count(len(files_below("tests/conformance/programs", ".fj"))),
            "`tests/conformance/programs/**/*.fj`",
        ),
        (
            "Error codes",
            f"{count(len(codes))}, of which a program prints {count(len(with_program))}",
            "`docs/ERROR_CODES.md`, `tests/error_codes/*.fj`",
        ),
        ("CI workflows", count(len(workflows)), "`.github/workflows/*.yml`"),
        (
            "Documents at the top level of `docs/`",
            count(len(list((ROOT / "docs").glob("*.md")))),
            "`docs/*.md`",
        ),
    ]


# The colour codes of a terminal. CI sets CARGO_TERM_COLOR=always, and a
# "Running tests/x.rs" line that starts with a colour code was not
# recognised: every count of tests came out as 0.
COLOUR = re.compile(r"\x1b\[[0-9;]*[A-Za-z]")


def cargo(*arguments):
    """Runs cargo and returns what it printed, in the order it printed it,
    without colour codes."""
    done = subprocess.run(
        ["cargo", *arguments],
        cwd=ROOT,
        env=dict(os.environ, CARGO_TERM_COLOR="never"),
        stdout=subprocess.PIPE,
        stderr=subprocess.STDOUT,
        text=True,
    )
    printed = COLOUR.sub("", done.stdout)
    if done.returncode != 0:
        sys.exit(f"cargo {' '.join(arguments)} failed:\n{printed[-2000:]}")
    return printed


def listed_tests(output):
    """The tests of each target in the output of `cargo test -- --list`."""
    targets, current = {}, None
    for line in output.splitlines():
        running = re.match(r"\s*Running (?:unittests )?(\S+)", line)
        if running:
            current = running.group(1)
            targets[current] = 0
        elif line.endswith(": test") and current is not None:
            targets[current] += 1
    return targets


def built_rows():
    """The counts that need a build: the tests and the subcommands."""
    targets = listed_tests(cargo("test", "--lib", "--bins", "--tests", "--", "--list"))
    library = targets.get("src/lib.rs", 0)
    if library == 0:
        sys.exit("numbers: no library tests were found in the output of `cargo test -- --list`")
    integration = {name: tests for name, tests in targets.items() if name.startswith("tests/")}
    docs = sum(1 for line in cargo("test", "--doc", "--", "--list").splitlines() if line.endswith(": test"))
    total = sum(targets.values()) + docs
    usage = cargo("run", "--quiet", "--bin", "fj", "--", "--help")
    commands = re.search(r"^Commands:\n(.*?)(?=^\S|\Z)", usage, re.MULTILINE | re.DOTALL)
    names = re.findall(r"^  (\S+)", commands.group(1) if commands else "", re.MULTILINE)
    subcommands = [name for name in names if name != "help"]
    return [
        ("Library tests", count(library), "`cargo test --lib -- --list`"),
        (
            "Integration tests",
            f"{count(sum(integration.values()))} in {count(len(integration))} files",
            "`cargo test --tests -- --list`, the files of `tests/`",
        ),
        ("Doc tests", count(docs), "`cargo test --doc -- --list`"),
        ("Tests in all", count(total), "default features, on Linux"),
        ("Subcommands of `fj`", count(len(subcommands)), "`fj --help`, without `help`"),
    ]


def table(static_only):
    rows = static_rows() if static_only else built_rows() + static_rows()
    lines = [
        BEGIN,
        "<!-- Generated by `python3 scripts/numbers.py --write`; `--check` fails when it is out of date. -->",
        "",
        "| What | Count | How it is counted |",
        "|---|---|---|",
    ]
    lines += [f"| {what} | {number} | {how} |" for what, number, how in rows]
    if static_only:
        lines += ["", "The counts of tests and of subcommands need a build and are not in this table."]
    lines += ["", END]
    return "\n".join(lines)


def block_of(text):
    """The table in a document, or None."""
    start, end = text.find(BEGIN), text.find(END)
    if start < 0 or end < start:
        return None
    return text[start : end + len(END)]


def rows_of(block):
    """The rows of a table, by what they count."""
    return {
        cells[0]: cells[1]
        for cells in (
            [cell.strip() for cell in line.strip("|").split("|")]
            for line in block.splitlines()
            if line.startswith("| ") and not line.startswith("| What")
        )
        if len(cells) >= 2
    }


def main():
    parser = argparse.ArgumentParser(description="The counts that the documents state.")
    parser.add_argument("--write", action="store_true", help="put the table into the documents")
    parser.add_argument("--check", action="store_true", help="exit 1 when a document says something else")
    parser.add_argument("--static", action="store_true", help="only the counts that need no build")
    arguments = parser.parse_args()

    generated = table(arguments.static)
    if not (arguments.write or arguments.check):
        print(generated)
        return 0

    wrong = []
    for name in DOCUMENTS:
        path = ROOT / name
        text = path.read_text(encoding="utf-8")
        found = block_of(text)
        if found is None:
            wrong.append(f"{name}: no table between {BEGIN} and {END}")
        elif arguments.write:
            path.write_text(text.replace(found, generated), encoding="utf-8")
        else:
            stated, counted = rows_of(found), rows_of(generated)
            for what, number in counted.items():
                if stated.get(what) != number:
                    wrong.append(f"{name}: {what}: the document says {stated.get(what)!r}, counted {number!r}")
    if wrong:
        print("\n".join(wrong))
        print("\nRun `python3 scripts/numbers.py --write`." if arguments.check else "")
        return 1
    print(f"numbers: {'written to' if arguments.write else 'as stated in'} {', '.join(DOCUMENTS)}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
