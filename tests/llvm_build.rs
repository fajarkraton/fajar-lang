//! `fj build --backend llvm` for a hosted target: the executable it makes.
//!
//! Every test builds a program with the real `fj` binary and runs the
//! result. Before HONEST_AUDIT_V37 (finding llvm-10 and the follow-up to
//! Phase 0):
//!
//! - a program whose `main` has no return type ended with a random exit
//!   status;
//! - an optimized build of a `match` on integers did not link ("relocation
//!   R_X86_64_32S ... can not be used when making a PIE object");
//! - `fj build --release` and `--lto` did not link on a machine without lld;
//! - `--pgo=generate` ended `fj` inside LLVM, and `--pgo=use=` named a pass
//!   that does not exist;
//! - a build wrote and removed `fj_runtime.c`, `fj_runtime.o` and
//!   `<source>.o` next to the source, files of the user included.
//!
//! Each run is a separate, memory-capped process with a watchdog
//! (tests/common/mod.rs). The tests need a C compiler (`cc`), as the build
//! itself does.
//!
//! Run: cargo test --features llvm --test llvm_build

#![cfg(feature = "llvm")]

mod common;

use std::path::{Path, PathBuf};

use common::{Finished, Outcome, Scratch, run_built, run_fj};

/// A program with a call, a loop and a `match` that becomes a lookup table.
const PROGRAM: &str = "fn name(n: i64) -> i64 {
    match n {
        0 => 100,
        1 => 200,
        2 | 3 => 300,
        _ => 999,
    }
}
fn fib(n: i64) -> i64 {
    if n < 2 { n } else { fib(n - 1) + fib(n - 2) }
}
fn main() {
    println(name(0))
    println(name(1))
    println(name(3))
    println(name(42))
    let mut total = 0
    let mut i = 0
    while i < 1000 {
        total = total + i % 7
        i = i + 1
    }
    println(total)
    println(fib(20))
}
";

/// What [`PROGRAM`] prints.
const PROGRAM_OUTPUT: &str = "100\n200\n300\n999\n2997\n6765\n";

/// Writes `source` to `program.fj` in `dir` and runs `fj build <args>
/// program.fj -o out`. Returns the outcome of the build and the path of
/// the executable.
fn build(dir: &Scratch, args: &[&str], source: &str) -> (Outcome, PathBuf) {
    let file = dir.0.join("program.fj");
    std::fs::write(&file, source).expect("write program");
    let exe = dir.0.join("out");
    let mut all: Vec<&str> = vec!["build"];
    all.extend(args);
    all.push(file.to_str().expect("utf-8 path"));
    all.push("-o");
    all.push(exe.to_str().expect("utf-8 path"));
    (run_fj(dir, &all), exe)
}

/// Builds `source` with `args`; the build must succeed. Runs the result.
fn build_and_run(label: &str, args: &[&str], source: &str) -> Finished {
    let dir = Scratch::new(label);
    let (outcome, exe) = build(&dir, args, source);
    match outcome {
        Outcome::Exited { success: true, .. } => {}
        other => panic!("{label}: `fj build {args:?}` failed: {other:?}"),
    }
    run_built(&dir, &exe, &[]).unwrap_or_else(|| panic!("{label}: the program did not end"))
}

/// `fj build <args>` of [`PROGRAM`] must give a program that prints
/// [`PROGRAM_OUTPUT`] and exits with status 0.
fn assert_builds_and_runs(label: &str, args: &[&str]) {
    let done = build_and_run(label, args, PROGRAM);
    assert_eq!(
        done.stdout, PROGRAM_OUTPUT,
        "{label}: {args:?}\n{}",
        done.stderr
    );
    assert_eq!(done.code, Some(0), "{label}: {args:?}");
}

// ── exit status ───────────────────────────────────────────────────────

#[test]
fn a_main_without_a_return_type_exits_with_status_zero() {
    let source = "fn main() {\n    println(\"hi\")\n}\n";
    for (label, args) in [
        ("exit_unit_o0", &["--backend", "llvm"][..]),
        ("exit_unit_o2", &["--backend", "llvm", "--opt-level", "2"]),
    ] {
        let done = build_and_run(label, args, source);
        assert_eq!(done.stdout, "hi\n", "{label}");
        // It was whatever the last call left in a register: 224, 10, 48.
        assert_eq!(done.code, Some(0), "{label}");
    }
}

#[test]
fn a_main_that_computes_without_printing_exits_with_status_zero() {
    let source = "fn main() {\n    let x = 41 + 1\n}\n";
    let done = build_and_run("exit_silent", &["--backend", "llvm"], source);
    assert_eq!(done.code, Some(0));
}

#[test]
fn the_value_of_main_is_the_exit_status() {
    let source = "fn main() -> i64 {\n    println(\"hi\")\n    3\n}\n";
    let done = build_and_run("exit_three", &["--backend", "llvm"], source);
    assert_eq!(done.stdout, "hi\n");
    assert_eq!(done.code, Some(3));
}

// ── optimized, release and LTO builds ─────────────────────────────────

#[test]
fn an_optimized_build_with_a_lookup_table_links_and_runs() {
    for (label, level) in [("opt1", "1"), ("opt2", "2"), ("opt3", "3")] {
        assert_builds_and_runs(label, &["--backend", "llvm", "--opt-level", level]);
    }
}

#[test]
fn a_release_build_links_and_runs() {
    assert_builds_and_runs("release", &["--release"]);
}

#[test]
fn lto_builds_link_and_run() {
    for (label, lto) in [("lto_thin", "--lto=thin"), ("lto_full", "--lto=full")] {
        assert_builds_and_runs(label, &["--backend", "llvm", "--opt-level", "2", lto]);
    }
}

// ── profile-guided optimization ───────────────────────────────────────

/// The `llvm-profdata` of the LLVM that `fj` is built with, if installed.
fn llvm_profdata() -> Option<PathBuf> {
    [
        "/usr/lib/llvm-18/bin/llvm-profdata",
        "/usr/bin/llvm-profdata-18",
    ]
    .iter()
    .map(Path::new)
    .find(|path| path.exists())
    .map(Path::to_path_buf)
}

/// Instrument, run, merge the profile, build with it: the program prints
/// the same at every step. On a machine without the LLVM profile runtime
/// the instrumented build is refused with a message that names it.
#[test]
fn pgo_generate_then_use_gives_the_same_program() {
    let dir = Scratch::new("pgo_round_trip");
    let (outcome, exe) = build(
        &dir,
        &["--backend", "llvm", "--opt-level", "2", "--pgo=generate"],
        PROGRAM,
    );
    match outcome {
        Outcome::Exited { success: true, .. } => {}
        Outcome::Exited { stderr, .. } => {
            assert!(
                stderr.contains("libclang_rt.profile"),
                "an instrumented build may only fail for want of the profile runtime:\n{stderr}"
            );
            return;
        }
        Outcome::TimedOut => panic!("the instrumented build did not end"),
    }

    let done = run_built(&dir, &exe, &[]).expect("the instrumented program ends");
    assert_eq!(done.stdout, PROGRAM_OUTPUT, "{}", done.stderr);
    assert_eq!(done.code, Some(0));
    let raw: Vec<PathBuf> = std::fs::read_dir(&dir.0)
        .expect("read the scratch directory")
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| path.extension().is_some_and(|ext| ext == "profraw"))
        .collect();
    assert_eq!(raw.len(), 1, "one raw profile is written: {raw:?}");

    let Some(profdata) = llvm_profdata() else {
        // Without llvm-profdata the profile cannot be merged here; the
        // instrumented half is tested above.
        return;
    };
    let merged = dir.0.join("program.profdata");
    let status = std::process::Command::new(profdata)
        .arg("merge")
        .arg("-o")
        .arg(&merged)
        .arg(&raw[0])
        .status()
        .expect("run llvm-profdata");
    assert!(status.success(), "llvm-profdata merge failed");

    let use_flag = format!("--pgo=use={}", merged.display());
    let (outcome, exe) = build(
        &dir,
        &["--backend", "llvm", "--opt-level", "2", &use_flag],
        PROGRAM,
    );
    match outcome {
        Outcome::Exited { success: true, .. } => {}
        other => panic!("the build with the profile failed: {other:?}"),
    }
    let done = run_built(&dir, &exe, &[]).expect("the optimized program ends");
    assert_eq!(done.stdout, PROGRAM_OUTPUT, "{}", done.stderr);
    assert_eq!(done.code, Some(0));
}

#[test]
fn pgo_use_of_a_missing_profile_is_an_error_that_names_the_file() {
    let dir = Scratch::new("pgo_missing");
    let (outcome, _) = build(
        &dir,
        &[
            "--backend",
            "llvm",
            "--opt-level",
            "2",
            "--pgo=use=/nonexistent/x.profdata",
        ],
        PROGRAM,
    );
    match outcome {
        Outcome::Exited {
            success: false,
            stderr,
            ..
        } => {
            assert!(stderr.contains("/nonexistent/x.profdata"), "{stderr}");
            assert!(!stderr.contains("unknown pass name"), "{stderr}");
        }
        other => panic!("{other:?}"),
    }
}

// ── intermediate files ────────────────────────────────────────────────

#[test]
fn a_build_leaves_files_named_like_its_intermediates_alone() {
    let dir = Scratch::new("intermediates");
    for name in ["fj_runtime.c", "fj_runtime.o", "program.o", "program.bc"] {
        std::fs::write(dir.0.join(name), "mine").expect("write a file of the user");
    }
    let (outcome, exe) = build(&dir, &["--backend", "llvm"], PROGRAM);
    assert!(
        matches!(outcome, Outcome::Exited { success: true, .. }),
        "{outcome:?}"
    );
    assert!(exe.exists());
    for name in ["fj_runtime.c", "fj_runtime.o", "program.o", "program.bc"] {
        let kept = std::fs::read_to_string(dir.0.join(name)).unwrap_or_default();
        assert_eq!(kept, "mine", "{name} was overwritten or removed");
    }
}
