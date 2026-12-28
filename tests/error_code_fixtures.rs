//! Every error code that has a program prints when `fj` is given that
//! program.
//!
//! `tests/error_codes/<CODE>.fj` is a program whose first line says how
//! to run it (`// RUN: check`, `// RUN: run --vm`). `fj` must fail on it
//! and print `<CODE>`. Which codes of the catalogue have a program, and
//! which are listed in `tests/error_codes/no_program.txt` as having none,
//! is the business of `scripts/audit_error_codes.py`; this test is the
//! proof that a program does what its name says.
//!
//! The coverage of the error codes used to be read from the names of test
//! functions, most of which built the error value in Rust and formatted
//! it (HONEST_AUDIT_V37 tests-quality-3).

mod common;

use common::{Scratch, WATCHDOG, fj_command, in_parallel, run_capped};
use std::path::{Path, PathBuf};

fn directory() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/error_codes")
}

/// The programs: the code that each is named after, and its text.
fn programs() -> Vec<(String, String)> {
    let mut found: Vec<(String, String)> = std::fs::read_dir(directory())
        .expect("tests/error_codes")
        .map(|entry| entry.expect("a directory entry").path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "fj"))
        .map(|path| {
            let code = path
                .file_stem()
                .expect("a name")
                .to_string_lossy()
                .into_owned();
            (
                code,
                std::fs::read_to_string(&path).expect("read a program"),
            )
        })
        .collect();
    found.sort();
    found
}

/// The arguments for `fj` that the first line of a program names.
fn run_line(source: &str) -> Result<Vec<&str>, String> {
    let first = source.lines().next().unwrap_or("");
    let arguments: Vec<&str> = first
        .strip_prefix("// RUN: ")
        .ok_or("the first line must be `// RUN: <arguments for fj>`")?
        .split_whitespace()
        .collect();
    match arguments.first() {
        Some(&"check") | Some(&"run") => Ok(arguments),
        _ => Err(format!("`{first}`: the command must be check or run")),
    }
}

/// Whether `line` is a line of the program that a diagnostic quotes
/// (` 12 | let x = 1`).
fn is_quoted_source(line: &str) -> bool {
    let line = line.trim_start();
    let after_number = line.trim_start_matches(|c: char| c.is_ascii_digit());
    after_number.len() < line.len() && after_number.trim_start().starts_with('|')
}

/// Whether `printed` reports `code`: the code stands in a line that `fj`
/// wrote itself. The lines of the program that a diagnostic quotes do not
/// count: the program for GE000 was the text `GE000: top-level GAT error`,
/// a parse error (PE002) whose diagnostic quoted that line, and it passed
/// as a program that makes `fj` print GE000.
fn reports(printed: &str, code: &str) -> bool {
    printed
        .lines()
        .any(|line| !is_quoted_source(line) && line.contains(code))
}

/// What is wrong with the program for `code`, if anything.
fn problem(index: usize, code: &str, source: &str) -> Option<String> {
    let mut arguments = match run_line(source) {
        Ok(arguments) => arguments,
        Err(why) => return Some(why),
    };
    let dir = Scratch::new(&format!("error_code_{index}"));
    std::fs::write(dir.0.join("program.fj"), source).expect("write a program");
    arguments.push("program.fj");
    let Some(run) = run_capped(&dir, fj_command(&arguments), WATCHDOG) else {
        return Some("did not end".into());
    };
    let printed = format!("{}{}", run.stdout, run.stderr);
    if printed.contains("panicked at") {
        Some("a Rust panic".into())
    } else if run.code == Some(0) {
        Some("fj accepted it".into())
    } else if !reports(&printed, code) {
        let tail: String = printed.trim().chars().rev().take(160).collect::<String>();
        Some(format!(
            "fj failed without printing {code}: …{}",
            tail.chars().rev().collect::<String>().replace('\n', " | ")
        ))
    } else {
        None
    }
}

#[test]
fn a_code_in_a_quoted_line_of_the_program_is_not_a_report() {
    let quoting = "PE002\n\n  x [PE002] expected expression at 2:6\n   ,-[program.fj:2:6]\n \
                   1 | // RUN: check\n 2 | GE000: top-level GAT error\n   :      ^\n";
    assert!(reports(quoting, "PE002"));
    assert!(!reports(quoting, "GE000"));
    // A label under the quoted line is written by fj, and counts.
    let labelled = "RE009\n\n  x RE009: integer overflow\n 3 |     println(abs(m))\n   :             \
                    `-- RE009: integer overflow in -\n";
    assert!(reports(labelled, "RE009"));
    assert!(is_quoted_source(" 12 | let x = 1"));
    assert!(!is_quoted_source("   :      `-- RE009"));
    assert!(!is_quoted_source("RE009"));
}

#[test]
fn every_program_makes_fj_print_the_code_it_is_named_after() {
    let programs = programs();
    assert!(programs.len() >= 60, "{} programs", programs.len());
    let numbered: Vec<(usize, &(String, String))> = programs.iter().enumerate().collect();
    let problems: Vec<String> = in_parallel(&numbered, |(index, (code, source))| {
        problem(*index, code, source).map(|problem| format!("{code}: {problem}"))
    })
    .into_iter()
    .flatten()
    .collect();
    assert!(
        problems.is_empty(),
        "{} of {} programs in tests/error_codes do not print their code:\n{}",
        problems.len(),
        programs.len(),
        problems.join("\n")
    );
}

#[test]
fn the_run_line_of_a_program_is_read() {
    assert_eq!(run_line("// RUN: check\nfn main() {}\n"), Ok(vec!["check"]));
    assert_eq!(
        run_line("// RUN: run --max-memory 16\n"),
        Ok(vec!["run", "--max-memory", "16"])
    );
    assert!(run_line("fn main() {}\n").is_err());
    assert!(run_line("// RUN: build\n").is_err());
    assert!(run_line("// RUN:\n").is_err());
}
