#!/usr/bin/env python3
"""Every error code of docs/ERROR_CODES.md has a program that makes fj print
it, or a line that says why it has none.

    tests/error_codes/<CODE>.fj        a program; its first line says how to run it
    tests/error_codes/no_program.txt   <CODE> <reason>, for a code without one

This script does the bookkeeping. tests/error_code_fixtures.rs runs each
program and fails when fj does not print the code.

Usage:
    python3 scripts/audit_error_codes.py             # report
    python3 scripts/audit_error_codes.py --strict    # exit 1 when the books are wrong

The books are wrong when a catalogued code has neither a program nor a
line (a gap), when it has both, and when a program or a line names a code
that the catalogue does not have.

Until HONEST_AUDIT_V37 (tests-quality-3) the coverage was read from the
names of the functions in tests/error_code_coverage.rs: a function called
coverage_se003_... counted for SE003 whatever it did, and most of them
built the error value in Rust and formatted it.
"""
import argparse
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
CATALOG = ROOT / "docs" / "ERROR_CODES.md"
FIXTURES = ROOT / "tests" / "error_codes"

CODE_RE = re.compile(r"\b(LE|PE|SE|KE|DE|TE|RE|ME|CE|EE|GE|LN|CT|NS)\d{3,4}\b")


def extract_catalog(path: Path) -> tuple[set[str], set[str]]:
    """The codes in the tables of the catalogue, and those of them whose
    row says that the code is not emitted (forward-compat)."""
    text = path.read_text(encoding="utf-8")
    all_codes: set[str] = set()
    forward_compat: set[str] = set()
    for line in text.splitlines():
        if not line.startswith("|"):
            continue
        codes_in_line = {m.group(0) for m in CODE_RE.finditer(line)}
        if not codes_in_line:
            continue
        all_codes |= codes_in_line
        if "forward-compat" in line.lower() or "metadata only" in line.lower():
            forward_compat |= codes_in_line
    ln_block_match = re.search(
        r"## 11\. Linear Type Errors.*?(?=\n## )", text, flags=re.DOTALL
    )
    if ln_block_match and "forward-compat" in ln_block_match.group(0).lower():
        forward_compat |= {c for c in all_codes if c.startswith("LN")}
    for m in re.finditer(r"\|\s*(\w+)\s*\|.*forward-compat", text, re.IGNORECASE):
        c = m.group(1)
        if CODE_RE.fullmatch(c):
            forward_compat.add(c)
    return all_codes, forward_compat


def programs(directory: Path) -> set[str]:
    """The codes that have a program."""
    return {path.stem for path in directory.glob("*.fj")}


def without_program(directory: Path) -> dict[str, str]:
    """The codes that are listed as having no program, with the reason."""
    listed: dict[str, str] = {}
    path = directory / "no_program.txt"
    if not path.exists():
        return listed
    for number, line in enumerate(path.read_text(encoding="utf-8").splitlines(), 1):
        if not line.strip() or line.startswith("#"):
            continue
        code, _, reason = line.partition(" ")
        if not reason.strip():
            raise SystemExit(f"{path}:{number}: a line is `<code> <reason>`: {line}")
        if code in listed:
            raise SystemExit(f"{path}:{number}: {code} is listed twice")
        listed[code] = reason.strip()
    return listed


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--strict", action="store_true", help="exit 1 when the books are wrong")
    parser.add_argument("--verbose", action="store_true", help="list the codes without a program")
    args = parser.parse_args()

    cataloged, _ = extract_catalog(CATALOG)
    with_program = programs(FIXTURES)
    listed = without_program(FIXTURES)

    gap = cataloged - with_program - set(listed)
    both = with_program & set(listed)
    unknown = (with_program | set(listed)) - cataloged

    print(f"cataloged:         {len(cataloged)}")
    print(f"with a program:    {len(with_program & cataloged)}")
    print(f"without a program: {len(set(listed) & cataloged)} (tests/error_codes/no_program.txt)")
    print(f"gap:               {len(gap)}")
    if args.verbose:
        for code in sorted(listed):
            print(f"  {code}: {listed[code]}")
    for title, codes in (
        ("Gap (neither a program nor a line)", gap),
        ("Both a program and a line (remove the line)", both),
        ("Not in the catalogue", unknown),
    ):
        if codes:
            print(f"\n{title}:")
            for code in sorted(codes):
                print(f"  - {code}")

    if args.strict and (gap or both or unknown):
        print(
            "\nFAIL: write tests/error_codes/<CODE>.fj, or say in "
            "tests/error_codes/no_program.txt why there is none.",
            file=sys.stderr,
        )
        return 1
    if not (gap or both or unknown):
        print("PASS")
    return 0


if __name__ == "__main__":
    sys.exit(main())
