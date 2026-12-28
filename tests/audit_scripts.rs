//! Each script that the gate runs must fail on a tree that is wrong, and
//! pass on one that is right.
//!
//! A checker that cannot fail checks nothing, and none of the audit
//! scripts had an input on which it was shown to fail (HONEST_AUDIT_V37,
//! "Every checker has must-fail fixtures: none for the five audit
//! scripts"). Each test here builds a small tree in a scratch directory,
//! copies the script into it where the script looks for the tree beside
//! itself, and runs it.
//!
//! Unix only: the scripts are Python and bash, which this test starts as
//! `python3` and `bash`. Without them the tests fail; they do not skip.

#![cfg(unix)]

mod common;

use common::Scratch;
use std::path::Path;
use std::process::Command;

const ROOT: &str = env!("CARGO_MANIFEST_DIR");

/// A scratch tree with the given files.
fn tree(label: &str, files: &[(&str, &str)]) -> Scratch {
    let dir = Scratch::new(label);
    for (path, text) in files {
        let file = dir.0.join(path);
        std::fs::create_dir_all(file.parent().expect("a directory")).expect("a directory");
        std::fs::write(file, text).expect("write a file of the tree");
    }
    dir
}

/// Copies `scripts/<name>` of the repository into `dir/scripts/`.
fn with_script(dir: &Scratch, name: &str) {
    let target = dir.0.join("scripts").join(name);
    std::fs::create_dir_all(target.parent().expect("a directory")).expect("a directory");
    std::fs::copy(Path::new(ROOT).join("scripts").join(name), target).expect("copy the script");
}

/// Runs `program` with `arguments` in `cwd`: the exit status and what it
/// printed.
fn run(program: &str, arguments: &[&str], cwd: &Path) -> (Option<i32>, String) {
    let done = Command::new(program)
        .args(arguments)
        .current_dir(cwd)
        .output()
        .unwrap_or_else(|error| panic!("`{program}` is needed for this test: {error}"));
    let printed = format!(
        "{}{}",
        String::from_utf8_lossy(&done.stdout),
        String::from_utf8_lossy(&done.stderr)
    );
    (done.status.code(), printed)
}

// ── scripts/audit_unsafe.py ───────────────────────────────────────────────

fn audit_unsafe(label: &str, file: &str, text: &str) -> (Option<i32>, String) {
    let dir = tree(label, &[(file, text)]);
    with_script(&dir, "audit_unsafe.py");
    run("python3", &["scripts/audit_unsafe.py", "--strict"], &dir.0)
}

#[test]
fn audit_unsafe_fails_on_unsafe_outside_the_allowlist_and_without_a_comment() {
    let block = "pub fn f(p: *const u8) -> u8 {\n    unsafe { *p }\n}\n";
    let (status, printed) = audit_unsafe("unsafe_outside", "src/lexer/mod.rs", block);
    assert_eq!(status, Some(1), "{printed}");
    assert!(printed.contains("outside the §6.4 allowlist"), "{printed}");

    // src/main.rs is on the allowlist; the comment is still required.
    let (status, printed) = audit_unsafe("unsafe_uncommented", "src/main.rs", block);
    assert_eq!(status, Some(1), "{printed}");
    assert!(printed.contains("no SAFETY comment"), "{printed}");

    let commented = "pub fn f(p: *const u8) -> u8 {\n    // SAFETY: the caller gives a valid pointer.\n    unsafe { *p }\n}\n";
    let (status, printed) = audit_unsafe("unsafe_commented", "src/main.rs", commented);
    assert_eq!(status, Some(0), "{printed}");
    assert!(printed.contains("PASS"), "{printed}");
}

// ── scripts/audit_error_codes.py ──────────────────────────────────────────

const CATALOGUE: &str = "# Codes\n\n| Code | Name | Meaning |\n|---|---|---|\n\
                         | SE001 | UndefinedVariable | a name that is not defined |\n\
                         | SE002 | UndefinedFunction | a function that is not defined |\n";

fn audit_error_codes(label: &str, files: &[(&str, &str)]) -> (Option<i32>, String) {
    let mut all = vec![("docs/ERROR_CODES.md", CATALOGUE)];
    all.extend_from_slice(files);
    let dir = tree(label, &all);
    with_script(&dir, "audit_error_codes.py");
    run(
        "python3",
        &["scripts/audit_error_codes.py", "--strict"],
        &dir.0,
    )
}

#[test]
fn audit_error_codes_fails_on_a_code_without_a_program_or_a_reason() {
    let program = (
        "tests/error_codes/SE001.fj",
        "// RUN: check\nfn main() { x }\n",
    );
    let reason = (
        "tests/error_codes/no_program.txt",
        "SE002 no program found\n",
    );

    let (status, printed) = audit_error_codes("codes_gap", &[program]);
    assert_eq!(status, Some(1), "{printed}");
    assert!(
        printed.contains("Gap") && printed.contains("SE002"),
        "{printed}"
    );

    let (status, printed) = audit_error_codes("codes_complete", &[program, reason]);
    assert_eq!(status, Some(0), "{printed}");
    assert!(printed.contains("PASS"), "{printed}");

    // A code with a program and a line: the line is no longer needed.
    let both = (
        "tests/error_codes/no_program.txt",
        "SE001 x\nSE002 no program found\n",
    );
    let (status, printed) = audit_error_codes("codes_both", &[program, both]);
    assert_eq!(status, Some(1), "{printed}");
    assert!(printed.contains("Both"), "{printed}");

    // A program for a code that the catalogue does not have.
    let stray = ("tests/error_codes/SE777.fj", "// RUN: check\n");
    let (status, printed) = audit_error_codes("codes_stray", &[program, reason, stray]);
    assert_eq!(status, Some(1), "{printed}");
    assert!(printed.contains("Not in the catalogue"), "{printed}");
}

// ── scripts/check_version_sync.sh ─────────────────────────────────────────

fn check_version_sync(label: &str, change: (&str, &str)) -> (Option<i32>, String) {
    let mut files = vec![
        (
            "Cargo.toml",
            "[package]\nname = \"x\"\nversion = \"36.0.0\"\nlicense = \"Apache-2.0\"\n",
        ),
        (
            "CLAUDE.md",
            "# x\n\n*CLAUDE.md Version: 36.0 (a release)*\n",
        ),
        ("website/index.html", "<p>Fajar Lang v36.0.0</p>\n"),
        ("packaging/fj.rb", "license \"Apache-2.0\"\n"),
    ];
    files.retain(|(path, _)| *path != change.0);
    files.push(change);
    let dir = tree(label, &files);
    let script = Path::new(ROOT).join("scripts/check_version_sync.sh");
    run("bash", &[script.to_str().expect("a utf-8 path")], &dir.0)
}

#[test]
fn check_version_sync_fails_on_another_version_or_licence() {
    let (status, printed) =
        check_version_sync("sync_good", ("packaging/fj.rb", "license \"Apache-2.0\"\n"));
    assert_eq!(status, Some(0), "{printed}");

    for (label, change, says) in [
        (
            "sync_major",
            ("CLAUDE.md", "*CLAUDE.md Version: 35.0 (a release)*\n"),
            "major",
        ),
        (
            "sync_licence",
            ("packaging/fj.rb", "license \"MIT\"\n"),
            "licence",
        ),
        (
            "sync_website",
            ("website/index.html", "<p>Fajar Lang v21</p>\n"),
            "does not mention",
        ),
    ] {
        let (status, printed) = check_version_sync(label, change);
        assert_eq!(status, Some(1), "{label}: {printed}");
        assert!(
            printed.contains("FAIL") && printed.contains(says),
            "{label}: {printed}"
        );
    }
}

// ── scripts/check_decision_file.sh ────────────────────────────────────────

#[test]
fn check_decision_file_fails_on_a_decision_without_its_sections() {
    let script = Path::new(ROOT).join("scripts/check_decision_file.sh");
    let script = script.to_str().expect("a utf-8 path");
    let complete = Path::new(ROOT).join("docs/decisions/2026-05-07-fjarr-leak-strategy.md");
    let (status, printed) = run(
        "bash",
        &[script, complete.to_str().expect("utf-8")],
        Path::new(ROOT),
    );
    assert_eq!(status, Some(0), "{printed}");

    let dir = tree(
        "decision_incomplete",
        &[(
            "decision.md",
            "# A decision\n\n## Choice\n\nA.\n\n## Rationale\n\nBecause.\n",
        )],
    );
    let (status, printed) = run("bash", &[script, "decision.md"], &dir.0);
    assert_eq!(status, Some(1), "{printed}");
    let (status, _) = run("bash", &[script, "no_such_file.md"], &dir.0);
    assert_eq!(status, Some(1));
}

// ── scripts/numbers.py ────────────────────────────────────────────────────

/// A tree with two modules, one feature, one example, two error codes of
/// which one has a program, and the documents `README.md` and `CLAUDE.md`
/// with the text `table`.
fn numbers(label: &str, arguments: &[&str], table: &str) -> (Option<i32>, String) {
    let dir = tree(
        label,
        &[
            ("src/lib.rs", "pub mod a;\npub mod b;\nmod private;\n"),
            ("src/a.rs", "// one\n// two\n"),
            (
                "Cargo.toml",
                "[package]\nname = \"x\"\n\n[features]\ndefault = []\nnative = []\n",
            ),
            ("examples/one.fj", "println(1)\n"),
            ("docs/ERROR_CODES.md", CATALOGUE),
            ("tests/error_codes/SE001.fj", "// RUN: check\n"),
            ("README.md", table),
            ("CLAUDE.md", table),
        ],
    );
    with_script(&dir, "numbers.py");
    let mut all = vec!["scripts/numbers.py"];
    all.extend_from_slice(arguments);
    let result = run("python3", &all, &dir.0);
    if arguments.contains(&"--write") {
        let written = std::fs::read_to_string(dir.0.join("README.md")).expect("the document");
        return (result.0, written);
    }
    result
}

#[test]
fn numbers_fails_on_a_document_that_states_another_count() {
    let empty = "# x\n\n<!-- numbers:begin -->\n<!-- numbers:end -->\n";
    // What the script writes is what it then accepts.
    let (status, written) = numbers("numbers_write", &["--write", "--static"], empty);
    assert_eq!(status, Some(0), "{written}");
    assert!(
        written.contains("| Modules at the root of the library | 2 |"),
        "{written}"
    );
    assert!(written.contains("| Cargo features | 1 |"), "{written}");
    assert!(written.contains("| Examples | 1 |"), "{written}");
    assert!(
        written.contains("| Error codes | 2, of which a program prints 1 |"),
        "{written}"
    );
    let (status, printed) = numbers("numbers_good", &["--check", "--static"], &written);
    assert_eq!(status, Some(0), "{printed}");

    // Another count, typed by hand.
    let stale = written.replace("| Examples | 1 |", "| Examples | 309 |");
    let (status, printed) = numbers("numbers_stale", &["--check", "--static"], &stale);
    assert_eq!(status, Some(1), "{printed}");
    assert!(
        printed.contains("Examples") && printed.contains("309"),
        "{printed}"
    );

    // A row that is missing, and a document without the table.
    let (status, printed) = numbers("numbers_empty", &["--check", "--static"], empty);
    assert_eq!(status, Some(1), "{printed}");
    let (status, printed) = numbers("numbers_no_table", &["--check", "--static"], "# x\n");
    assert_eq!(status, Some(1), "{printed}");
    assert!(printed.contains("no table"), "{printed}");
}

// ── scripts/support_matrix.py ─────────────────────────────────────────────

/// A corpus of two programs and eight engines, of which the VM differs on
/// one program, with `document` as `docs/SUPPORT_MATRIX.md`.
fn support_matrix(label: &str, argument: &str, document: &str) -> (Option<i32>, String) {
    let tiers = "check tier-1\ninterpreter tier-1\nvm experimental\njit experimental\n\
                 native experimental\nbuild experimental\nllvm experimental\n\
                 build-llvm experimental\n";
    let mut files = vec![
        (
            "tests/conformance/programs/g/prints.fj",
            "// EXPECT: 1\nprintln(1)\n",
        ),
        (
            "tests/conformance/programs/g/stops.fj",
            "// EXPECT-ERROR: RE001\nprintln(1 / 0)\n",
        ),
        ("tests/conformance/tiers.txt", tiers),
        (
            "tests/conformance/baseline/vm.txt",
            "g/prints wrong-output interp-vm-6\n",
        ),
        ("docs/SUPPORT_MATRIX.md", document),
    ];
    for engine in [
        "check",
        "interpreter",
        "jit",
        "native",
        "build",
        "llvm",
        "build-llvm",
    ] {
        let path: &'static str =
            Box::leak(format!("tests/conformance/baseline/{engine}.txt").into_boxed_str());
        files.push((path, "# nothing differs\n"));
    }
    let dir = tree(label, &files);
    with_script(&dir, "support_matrix.py");
    let result = run("python3", &["scripts/support_matrix.py", argument], &dir.0);
    if argument == "--write" {
        let written = std::fs::read_to_string(dir.0.join("docs/SUPPORT_MATRIX.md")).expect("it");
        return (result.0, written);
    }
    result
}

#[test]
fn support_matrix_fails_on_a_document_that_the_corpus_does_not_back() {
    let (status, written) = support_matrix("matrix_write", "--write", "");
    assert_eq!(status, Some(0), "{written}");
    // The VM passes none of the one valid program, and says nothing.
    assert!(
        written.contains("| `vm` | `fj run --vm` | experimental | 0 of 1 | 1 of 1 | 1 | 0 | 0 |"),
        "{written}"
    );
    assert!(
        written.contains("| `interpreter` | `fj run` | tier 1 | 1 of 1 | 1 of 1 | 0 | 0 | 0 |"),
        "{written}"
    );
    let (status, printed) = support_matrix("matrix_good", "--check", &written);
    assert_eq!(status, Some(0), "{printed}");

    // A count typed by hand, and a document that was never generated.
    let stale = written.replace("| 0 of 1 | 1 of 1 | 1 |", "| 1 of 1 | 1 of 1 | 0 |");
    let (status, printed) = support_matrix("matrix_stale", "--check", &stale);
    assert_eq!(status, Some(1), "{printed}");
    let (status, _) = support_matrix("matrix_empty", "--check", "");
    assert_eq!(status, Some(1));
}

// ── scripts/unreferenced_files.py ─────────────────────────────────────────

/// A tree of eleven source files, with `allow` as its list of accepted
/// files. `used.rs` is named by the command line, `holder/inner.rs`
/// through a re-export, and `ext.rs` extends a type of a reached file.
/// `dead.rs` has only its own test, `token_only.rs` is named by a binding
/// that is never read, and `holder/unused_child.rs` is only re-exported.
fn unreferenced(label: &str, allow: &str, argument: &str) -> (Option<i32>, String) {
    let files = [
        (
            "src/main.rs",
            "mod cli;\nfn main() {\n    cli::run::go();\n}\n",
        ),
        ("src/cli/mod.rs", "pub(crate) mod run;\n"),
        (
            "src/cli/run.rs",
            "pub(crate) fn go() {\n    fajar_lang::used::f();\n    \
             let _token = fajar_lang::token_only::T::new();\n}\n",
        ),
        (
            "src/lib.rs",
            "pub mod dead;\npub mod ext;\npub mod holder;\npub mod token_only;\npub mod used;\n",
        ),
        (
            "src/used.rs",
            "use crate::holder::Thing;\npub fn f() {\n    Thing.extra();\n    \
             crate::holder::via_reexport();\n}\n",
        ),
        (
            "src/dead.rs",
            "pub fn nobody() {}\n\n#[cfg(test)]\nmod tests {\n    use super::*;\n    \
             #[test]\n    fn t() {\n        nobody();\n    }\n}\n",
        ),
        (
            "src/token_only.rs",
            "pub struct T;\nimpl T {\n    pub fn new() -> Self {\n        T\n    }\n}\n",
        ),
        (
            "src/holder/mod.rs",
            "mod inner;\nmod unused_child;\npub use inner::via_reexport;\n\
             pub use unused_child::*;\npub struct Thing;\n",
        ),
        ("src/holder/inner.rs", "pub fn via_reexport() {}\n"),
        ("src/holder/unused_child.rs", "pub fn never() {}\n"),
        (
            "src/ext.rs",
            "use crate::holder::Thing;\nimpl Thing {\n    pub fn extra(&self) {}\n}\n",
        ),
        ("scripts/unreferenced_allow.txt", allow),
    ];
    let dir = tree(label, &files);
    with_script(&dir, "unreferenced_files.py");
    let mut arguments = vec!["scripts/unreferenced_files.py"];
    if !argument.is_empty() {
        arguments.push(argument);
    }
    run("python3", &arguments, &dir.0)
}

#[test]
fn unreferenced_files_fails_on_a_file_that_only_its_own_tests_use() {
    let (status, printed) = unreferenced("unref_list", "", "");
    assert_eq!(status, Some(0), "{printed}");
    for dead in [
        "src/dead.rs",
        "src/token_only.rs",
        "src/holder/unused_child.rs",
    ] {
        assert!(printed.contains(dead), "{dead} is not listed:\n{printed}");
    }
    for live in [
        "src/used.rs",
        "src/holder/inner.rs",
        "src/holder/mod.rs",
        "src/ext.rs",
        "src/cli/run.rs",
    ] {
        assert!(!printed.contains(live), "{live} is listed:\n{printed}");
    }
    assert!(
        printed.contains("3 files that no production code names"),
        "{printed}"
    );

    let (status, printed) = unreferenced("unref_check", "", "--check");
    assert_eq!(status, Some(1), "{printed}");
    assert!(
        printed.contains("src/dead.rs: no production code names it"),
        "{printed}"
    );

    // Each of the three accepted, with a reason: the check passes.
    let accepted = "allow dead.rs kept for the test\nallow token_only.rs kept for the test\n\
                    allow holder/unused_child.rs kept for the test\n";
    let (status, printed) = unreferenced("unref_allowed", accepted, "--check");
    assert_eq!(status, Some(0), "{printed}");

    // A line that is not needed, and a line without a reason, are failures.
    let stale = format!("{accepted}allow used.rs it is used\n");
    let (status, printed) = unreferenced("unref_stale", &stale, "--check");
    assert_eq!(status, Some(1), "{printed}");
    assert!(
        printed.contains("`used.rs` is named by production code now"),
        "{printed}"
    );
    let (status, printed) = unreferenced("unref_no_reason", "allow dead.rs\n", "--check");
    assert_ne!(status, Some(0), "{printed}");

    // An entry point is reached, and needs no `allow` line.
    let entry = "entry dead.rs called from outside\nallow token_only.rs kept\n\
                 allow holder/unused_child.rs kept\n";
    let (status, printed) = unreferenced("unref_entry", entry, "--check");
    assert_eq!(status, Some(0), "{printed}");

    let (status, printed) = unreferenced("unref_tokens", "", "--tokens");
    assert_eq!(status, Some(0), "{printed}");
    assert!(
        printed.contains("src/cli/run.rs:3: let _token"),
        "{printed}"
    );
}

// ── scripts/gate.py ───────────────────────────────────────────────────────

#[test]
fn the_gate_checks_its_own_rules() {
    let (status, printed) = run(
        "python3",
        &["scripts/gate.py", "--self-test"],
        Path::new(ROOT),
    );
    assert_eq!(status, Some(0), "{printed}");
    assert!(printed.contains("checks passed"), "{printed}");

    // A step that does not exist is a mistake in the arguments, not a pass.
    let (status, _) = run(
        "python3",
        &["scripts/gate.py", "--only", "no-such-step"],
        Path::new(ROOT),
    );
    assert_eq!(status, Some(2));
}
