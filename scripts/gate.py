#!/usr/bin/env python3
"""The gate: every check of this repository behind one command.

    python3 scripts/gate.py                  the tier `full`
    python3 scripts/gate.py --tier quick     what to run before a commit
    python3 scripts/gate.py --only fmt,clippy
    python3 scripts/gate.py --list           the steps and the tiers

Each step prints one line: PASS, FAIL or SKIP. SKIP is not PASS: a step
that could not do its work (a tool is missing, a test printed a `SKIP:`
note and returned) is a SKIP, and a run with a SKIP and no FAIL ends as
INCOMPLETE. Exit status: 0 PASS, 1 FAIL, 3 INCOMPLETE (2 is a mistake in
the arguments).

The logs of the steps are in target/gate/. Environment that cargo reads
applies as usual (CARGO_NET_OFFLINE, CARGO_BUILD_JOBS). The steps that
build with `--features native,llvm` need LLVM 18 and use the target
directory target/full, so that they do not rebuild what the others built.
The release build keeps both features when LLVM is there, because the
FajarOS Makefile uses target/release/fj to build the kernel.
"""

import argparse
import os
import re
import shutil
import subprocess
import sys
import time

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
LOGS = os.path.join(ROOT, "target", "gate")

PASS, FAIL, SKIP = "PASS", "FAIL", "SKIP"

# The engine and command-line tests that CI runs with both code generators.
ENGINE_TESTS = [
    "conformance",
    "engine_differential",
    "llvm_differential",
    "llvm_build",
    "llvm_e2e_tests",
    "vm_honesty",
    "resource_limits",
    "cli_frontend_gate",
    "cli_honesty",
    "fmt_cli",
    "cli_native_llvm_analyzer_regression",
]

SELFHOST_TESTS = [
    "selfhost_stage1_full",
    "selfhost_stage2_reproducibility",
    "selfhost_phase17_self_compile",
    # Its one test is `#[ignore]`d for the default suite (it needs valgrind
    # and half a minute) and was run by nothing. This step runs it.
    "selfhost_fjarr_leak_baseline",
]

# A test that cannot do its work says so on a line that starts like this,
# and returns. The test runner reports it as passed; the gate does not.
SKIP_NOTE = re.compile(r"^\s*(SKIP|SKIPPED|skipping)\b[: ]", re.MULTILINE)


class Result:
    """How a step ended: PASS, FAIL or SKIP, and why when it is not PASS."""

    def __init__(self, status, note=""):
        self.status = status
        self.note = note


def skip_notes(text):
    """The lines of test output that say a test skipped its work."""
    return [
        line.strip()
        for line in text.splitlines()
        if SKIP_NOTE.match(line)
    ]


def llvm_prefix():
    """Where LLVM 18 is, or None."""
    prefix = os.environ.get("LLVM_SYS_181_PREFIX")
    if prefix:
        return prefix
    config = shutil.which("llvm-config-18")
    if not config:
        return None
    done = subprocess.run([config, "--prefix"], capture_output=True, text=True)
    return done.stdout.strip() if done.returncode == 0 else None


def run(name, commands, env=None):
    """Runs `commands` in turn with their output in the log of the step.

    FAIL at the first command that fails. SKIP when all passed and the
    output has a skip note of a test.
    """
    log_path = os.path.join(LOGS, name + ".log")
    child_env = dict(os.environ, **(env or {}))
    with open(log_path, "w", encoding="utf-8", errors="replace") as log:
        for command in commands:
            log.write("$ " + " ".join(command) + "\n")
            log.flush()
            try:
                done = subprocess.run(
                    command, cwd=ROOT, env=child_env, stdout=log, stderr=subprocess.STDOUT
                )
            except FileNotFoundError:
                return Result(SKIP, f"`{command[0]}` is not installed")
            if done.returncode != 0:
                where = os.path.relpath(log_path, ROOT)
                return Result(FAIL, f"exit status {done.returncode}: {' '.join(command)} (log: {where})")
    with open(log_path, encoding="utf-8", errors="replace") as log:
        notes = skip_notes(log.read())
    if notes:
        shown = "; ".join(sorted(set(notes))[:3])
        return Result(SKIP, f"{len(notes)} tests skipped their work: {shown}")
    return Result(PASS)


def log_tail(name, lines=40):
    """The end of the log of a step, for the report of a failure."""
    try:
        with open(os.path.join(LOGS, name + ".log"), encoding="utf-8", errors="replace") as log:
            tail = log.read().splitlines()[-lines:]
    except OSError:
        return ""
    return "\n".join("    | " + line for line in tail)


def cargo_test(*arguments):
    """`cargo test`, with what passing tests printed, to find skip notes."""
    return ["cargo", "test", *arguments, "--", "--show-output"]


def with_engines(name, commands):
    """A step that needs both code generators."""
    prefix = llvm_prefix()
    if prefix is None:
        return Result(SKIP, "LLVM 18 was not found (llvm-config-18 or LLVM_SYS_181_PREFIX)")
    env = {
        "LLVM_SYS_181_PREFIX": prefix,
        "CARGO_TARGET_DIR": os.path.join(ROOT, "target", "full"),
    }
    return run(name, commands, env)


def step_fmt(name):
    return run(name, [["cargo", "fmt", "--", "--check"]])


def step_clippy(name):
    return run(name, [["cargo", "clippy", "--all-targets", "--", "-D", "warnings"]])


def step_audit_unsafe(name):
    return run(name, [[sys.executable, "scripts/audit_unsafe.py", "--strict"]])


def step_audit_error_codes(name):
    return run(name, [[sys.executable, "scripts/audit_error_codes.py", "--strict"]])


def step_version_sync(name):
    return run(name, [["bash", "scripts/check_version_sync.sh"]])


def step_test_lib(name):
    return run(name, [cargo_test("--lib")])


def step_test(name):
    return run(name, [cargo_test()])


def step_stress(name):
    command = ["cargo", "test", "--lib", "--", "--test-threads=64"]
    return run(name, [command] * 5)


def step_engines_clippy(name):
    command = ["cargo", "clippy", "--features", "native,llvm", "--all-targets", "--", "-D", "warnings"]
    return with_engines(name, [command])


def step_engines_test(name):
    targets = [argument for test in ENGINE_TESTS for argument in ("--test", test)]
    return with_engines(
        name,
        [
            cargo_test("--features", "native,llvm", "--lib"),
            cargo_test("--features", "native,llvm", *targets),
        ],
    )


def step_selfhost(name):
    """The compiler written in fj compiles itself, with a release build."""
    prefix = llvm_prefix()
    features = ["--features", "native,llvm"] if prefix else []
    env = {"LLVM_SYS_181_PREFIX": prefix} if prefix else {}
    targets = [argument for test in SELFHOST_TESTS for argument in ("--test", test)]
    command = [
        "cargo", "test", "--release", *features, *targets,
        "--", "--test-threads=1", "--include-ignored", "--show-output",
    ]
    return run(name, [command], env)


def step_numbers_static(name):
    return run(name, [[sys.executable, "scripts/numbers.py", "--check", "--static"]])


def step_numbers(name):
    return run(name, [[sys.executable, "scripts/numbers.py", "--check"]])


def step_unreferenced_files(name):
    return run(name, [[sys.executable, "scripts/unreferenced_files.py", "--check"]])


def step_support_matrix(name):
    return run(name, [[sys.executable, "scripts/support_matrix.py", "--check"]])


def step_self_test(name):
    return run(name, [[sys.executable, os.path.join("scripts", "gate.py"), "--self-test"]])


# name, what it checks, the function
STEPS = [
    ("gate-self-test", "the rules of this gate, on results that are made up", step_self_test),
    ("fmt", "cargo fmt -- --check", step_fmt),
    ("clippy", "cargo clippy --all-targets -- -D warnings", step_clippy),
    ("audit-unsafe", "every `unsafe` is on the allowlist and has a SAFETY comment", step_audit_unsafe),
    ("audit-error-codes", "every error code has a program that prints it, or a stated reason", step_audit_error_codes),
    ("version-sync", "one version and one licence in every file that states them", step_version_sync),
    ("unreferenced-files", "every source file is named by code that fj reaches", step_unreferenced_files),
    ("support-matrix", "docs/SUPPORT_MATRIX.md is what the conformance baselines say", step_support_matrix),
    ("numbers-static", "the counts in README.md and CLAUDE.md that need no build", step_numbers_static),
    ("test-lib", "cargo test --lib", step_test_lib),
    ("test", "cargo test: library, integration and doc tests, the conformance corpus, the examples", step_test),
    ("numbers", "every count in README.md and CLAUDE.md, the tests among them", step_numbers),
    ("stress", "the library tests five times with 64 threads", step_stress),
    ("engines-clippy", "clippy with --features native,llvm", step_engines_clippy),
    ("engines-test", "library, conformance and command-line tests on every engine", step_engines_test),
    ("selfhost", "the fj compiler compiles itself (release build)", step_selfhost),
]

TIERS = {
    "quick": [
        "gate-self-test", "fmt", "clippy", "audit-unsafe", "audit-error-codes", "version-sync",
        "unreferenced-files", "support-matrix", "numbers-static", "test-lib",
    ],
    "full": [name for name, _, _ in STEPS if name not in ("test-lib", "numbers-static")],
}


def summarize(tier, results, not_run):
    """The last line of a run and its exit status.

    `results` is a list of (step, Result). PASS only when every step
    passed: one SKIP makes the run INCOMPLETE, one FAIL makes it FAIL.
    """
    by_status = {status: [step for step, result in results if result.status == status] for status in (PASS, FAIL, SKIP)}
    parts = []
    if by_status[FAIL]:
        parts.append(f"{len(by_status[FAIL])} failed ({', '.join(by_status[FAIL])})")
    if by_status[SKIP]:
        parts.append(f"{len(by_status[SKIP])} skipped ({', '.join(by_status[SKIP])})")
    parts.append(f"{len(by_status[PASS])} passed")
    if by_status[FAIL]:
        verdict, status = "FAIL", 1
    elif by_status[SKIP]:
        verdict, status = "INCOMPLETE (SKIP is not PASS)", 3
    elif not results:
        verdict, status = "FAIL", 1
        parts = ["no step was run"]
    else:
        verdict, status = "PASS", 0
    line = f"GATE {tier}: {verdict}: {', '.join(parts)}"
    if not_run:
        line += f"\n  not part of this run: {', '.join(not_run)}"
    return line, status


def self_test():
    """The rules of the gate, checked on results that are made up."""
    def verdict(*statuses):
        results = [(f"s{i}", Result(status)) for i, status in enumerate(statuses)]
        return summarize("t", results, [])

    checks = [
        (verdict(PASS, PASS)[1], 0),
        (verdict(PASS, SKIP)[1], 3),
        (verdict(SKIP)[1], 3),
        (verdict(PASS, FAIL)[1], 1),
        (verdict(SKIP, FAIL)[1], 1),
        (verdict()[1], 1),
        (verdict(PASS, PASS)[0].startswith("GATE t: PASS:"), True),
        (verdict(PASS, SKIP)[0].startswith("GATE t: INCOMPLETE"), True),
        (verdict(SKIP, FAIL)[0].startswith("GATE t: FAIL:"), True),
        (skip_notes("test a ... ok\nSKIP: qemu-aarch64 not found\n  skipping: valgrind not on PATH\n"),
         ["SKIP: qemu-aarch64 not found", "skipping: valgrind not on PATH"]),
        (skip_notes("test lexer_comments_skipped ... ok\nfn skip_whitespace\nno skips here\n"), []),
        (sorted(TIERS["quick"]) == sorted(set(TIERS["quick"])), True),
        (all(step in dict((name, 1) for name, _, _ in STEPS) for tier in TIERS.values() for step in tier), True),
    ]
    failed = [index for index, (got, wanted) in enumerate(checks) if got != wanted]
    if failed:
        for index in failed:
            print(f"self-test {index}: got {checks[index][0]!r}, wanted {checks[index][1]!r}")
        return 1
    print(f"gate self-test: {len(checks)} checks passed")
    return 0


def main():
    parser = argparse.ArgumentParser(description="Run the checks of this repository.")
    parser.add_argument("--tier", default="full", choices=sorted(TIERS))
    parser.add_argument("--only", help="comma-separated steps to run in place of a tier")
    parser.add_argument("--list", action="store_true", help="print the steps and the tiers")
    parser.add_argument("--self-test", action="store_true", help="check the rules of the gate itself")
    arguments = parser.parse_args()

    if arguments.self_test:
        return self_test()
    known = {name: function for name, _, function in STEPS}
    if arguments.list:
        for name, what, _ in STEPS:
            print(f"{name:18} {what}")
        for tier, steps in TIERS.items():
            print(f"tier {tier}: {', '.join(steps)}")
        return 0
    if arguments.only:
        tier, wanted = "custom", arguments.only.split(",")
        unknown = [step for step in wanted if step not in known]
        if unknown:
            parser.error(f"no such step: {', '.join(unknown)} (see --list)")
    else:
        tier, wanted = arguments.tier, TIERS[arguments.tier]

    os.makedirs(LOGS, exist_ok=True)
    print(f"gate: {tier}, {len(wanted)} steps, logs in target/gate/", flush=True)
    results = []
    for name in wanted:
        started = time.monotonic()
        result = known[name](name)
        seconds = time.monotonic() - started
        note = f"  {result.note}" if result.note else ""
        print(f"{result.status}  {name:18} {seconds:7.1f}s{note}", flush=True)
        if result.status == FAIL:
            print(log_tail(name), flush=True)
        results.append((name, result))
    not_run = [name for name, _, _ in STEPS if name not in wanted]
    line, status = summarize(tier, results, not_run)
    print(line)
    return status


if __name__ == "__main__":
    sys.exit(main())
