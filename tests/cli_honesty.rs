//! Commands that cannot do their work say so and fail.
//!
//! Several `fj` subcommands printed a result they had not computed and
//! exited with status 0: `fj verify` reported every function as verified,
//! `fj bootstrap` a fixed PASS, `fj audit` "0 vulnerabilities found" without
//! an advisory source, `fj update` overwrote `fj.lock` with two comment
//! lines, `fj install` created an empty directory for a package that does
//! not exist, `fj build --target wasm32-wasi-p2` wrote the same bytes for
//! every program, `fj build --security` could not link or did nothing, and
//! `fj bench` printed timings for code that failed (HONEST_AUDIT_V37
//! module-honesty-1, -3, -4, -6, -7, tooling-2, -6, -7).
//!
//! Until the work exists, each of them prints "not implemented" (or the
//! real error) and exits with a failing status, and leaves no artefact.
//!
//! Run: cargo test --test cli_honesty

mod common;

use common::{Outcome, Scratch, run_fj};

/// Runs `fj <args>` in `dir` and returns (exit success, stdout, stderr).
fn fj(dir: &Scratch, args: &[&str]) -> (bool, String, String) {
    match run_fj(dir, args) {
        Outcome::TimedOut => panic!("fj {args:?} did not finish"),
        Outcome::Exited {
            success,
            stdout,
            stderr,
        } => (success, stdout, stderr),
    }
}

/// Asserts that `fj <args>` fails and says that the work is not implemented.
fn assert_not_implemented(dir: &Scratch, args: &[&str]) -> (String, String) {
    let (success, stdout, stderr) = fj(dir, args);
    assert!(
        !success,
        "fj {args:?} must fail.\nstdout: {stdout}\nstderr: {stderr}"
    );
    assert!(
        stderr.contains("not implemented"),
        "fj {args:?} must say that it is not implemented.\nstdout: {stdout}\nstderr: {stderr}"
    );
    (stdout, stderr)
}

/// Writes `name` with `content` into `dir` and returns its path as text.
fn write(dir: &Scratch, name: &str, content: &str) -> String {
    let path = dir.0.join(name);
    std::fs::write(&path, content).expect("write");
    path.to_str().expect("utf-8 path").to_string()
}

/// A project file with one dependency.
const FJ_TOML: &str =
    "[package]\nname = \"app\"\nversion = \"0.1.0\"\n\n[dependencies]\nfj-math = \"1.0.0\"\n";

// ── fj verify (module-honesty-1, tooling-2) ───────────────────────────────

/// HONEST_AUDIT_V37, repro row 14: a function that overflows was reported
/// as "All 2 conditions verified ... Memory safety: PASS".
#[test]
fn verify_does_not_claim_that_an_overflowing_function_is_verified() {
    let dir = Scratch::new("honesty_verify");
    let file = write(
        &dir,
        "add.fj",
        "fn add(a: i64, b: i64) -> i64 { a + b }\nfn main() { println(add(9223372036854775807, 1)) }\n",
    );
    for format in ["text", "json", "smtlib2"] {
        let (stdout, stderr) = assert_not_implemented(&dir, &["verify", "--format", format, &file]);
        let all = format!("{stdout}{stderr}").to_lowercase();
        for claim in ["verified", "pass", "proven safe"] {
            let honest = all.replace("not verified", "").replace("not proven", "");
            assert!(
                !honest.contains(claim),
                "fj verify --format {format} still claims '{claim}':\n{stdout}{stderr}"
            );
        }
    }
}

#[test]
fn verify_still_reports_what_the_analyzer_finds() {
    let dir = Scratch::new("honesty_verify_errors");
    let file = write(
        &dir,
        "bad.fj",
        "fn main() {\n    let x: i64 = \"oops\"\n}\n",
    );
    let (success, _, stderr) = fj(&dir, &["verify", &file]);
    assert!(!success);
    assert!(stderr.contains("SE004"), "{stderr}");
}

// ── fj bootstrap (module-honesty-7) ───────────────────────────────────────

#[test]
fn bootstrap_does_not_print_a_fixed_pass() {
    let dir = Scratch::new("honesty_bootstrap");
    let (stdout, stderr) = assert_not_implemented(&dir, &["bootstrap"]);
    let all = format!("{stdout}{stderr}");
    assert!(!all.contains("PASS") && !all.contains("success"), "{all}");
}

// ── package commands (module-honesty-4, tooling-6) ────────────────────────

#[test]
fn audit_does_not_report_zero_vulnerabilities_without_checking() {
    let dir = Scratch::new("honesty_audit");
    write(&dir, "fj.toml", FJ_TOML);
    let (stdout, stderr) = assert_not_implemented(&dir, &["audit"]);
    assert!(
        !format!("{stdout}{stderr}").contains("0 vulnerabilities"),
        "{stdout}{stderr}"
    );
}

#[test]
fn update_does_not_overwrite_the_lock_file() {
    let dir = Scratch::new("honesty_update");
    write(&dir, "fj.toml", FJ_TOML);
    let lock = "# real lock\n[[package]]\nname = \"fj-math\"\nversion = \"1.0.0\"\n";
    write(&dir, "fj.lock", lock);
    assert_not_implemented(&dir, &["update"]);
    assert_eq!(
        std::fs::read_to_string(dir.0.join("fj.lock")).expect("read lock"),
        lock,
        "fj update must leave fj.lock alone"
    );
}

#[test]
fn install_of_a_package_that_does_not_exist_fails_and_creates_nothing() {
    let dir = Scratch::new("honesty_install");
    write(&dir, "fj.toml", FJ_TOML);
    let (success, stdout, stderr) = fj(&dir, &["install", "no-such-package-zzz"]);
    assert!(!success, "stdout: {stdout}\nstderr: {stderr}");
    assert!(!stdout.contains("Installed"), "{stdout}");
    assert!(
        !dir.0.join("packages").join("no-such-package-zzz").exists(),
        "an empty package directory was created"
    );
}

/// Without a registry, `fj search` listed built-in package names with
/// versions that exist nowhere.
#[test]
fn search_without_a_registry_fails_instead_of_listing_packages() {
    let dir = Scratch::new("honesty_search");
    let (success, stdout, stderr) = fj(&dir, &["search", "math"]);
    assert!(!success, "stdout: {stdout}\nstderr: {stderr}");
    assert!(!stdout.contains("fj-math"), "{stdout}");
    assert!(stderr.contains("registry"), "{stderr}");
}

/// Without a registry, `fj yank` printed "Yanked ..." and exited 0.
#[test]
fn yank_without_a_registry_fails_instead_of_reporting_success() {
    let dir = Scratch::new("honesty_yank");
    std::fs::create_dir_all(dir.0.join(".fj")).expect("mkdir");
    write(&dir, ".fj/credentials", "token = \"t\"\n");
    let (success, stdout, stderr) = fj(&dir, &["yank", "--version", "1.0.0", "fj-math"]);
    assert!(!success, "stdout: {stdout}\nstderr: {stderr}");
    assert!(!stdout.contains("Yanked"), "{stdout}");
    assert!(stderr.contains("registry"), "{stderr}");
}

/// `fj sbom` listed the packages of a `Cargo.lock`, which is not where an
/// fj project keeps its dependencies, under a fixed timestamp.
#[test]
fn sbom_does_not_list_the_wrong_dependencies() {
    let dir = Scratch::new("honesty_sbom");
    write(&dir, "fj.toml", FJ_TOML);
    write(
        &dir,
        "Cargo.lock",
        "[[package]]\nname = \"left-pad-rs\"\nversion = \"9.9.9\"\n",
    );
    let (stdout, stderr) = assert_not_implemented(&dir, &["sbom"]);
    assert!(
        !format!("{stdout}{stderr}").contains("left-pad-rs"),
        "{stdout}{stderr}"
    );
}

// ── fj build (module-honesty-3, -6) ───────────────────────────────────────

#[test]
fn build_for_webassembly_writes_nothing_and_fails() {
    let dir = Scratch::new("honesty_wasm");
    let file = write(&dir, "hello.fj", "fn main() { println(1) }\n");
    let out = dir.0.join("hello.wasm");
    for target in ["wasm32-wasi-p2", "wasm32-wasip2"] {
        assert_not_implemented(
            &dir,
            &[
                "build",
                "--target",
                target,
                &file,
                "-o",
                out.to_str().expect("utf-8 path"),
            ],
        );
        assert!(!out.exists(), "{target}: an output file was written");
    }
}

#[test]
fn build_with_security_hardening_fails_instead_of_pretending() {
    let dir = Scratch::new("honesty_security");
    let file = write(&dir, "hello.fj", "fn main() { println(1) }\n");
    let out = dir.0.join("hello.bin");
    assert_not_implemented(
        &dir,
        &[
            "build",
            "--security",
            &file,
            "-o",
            out.to_str().expect("utf-8 path"),
        ],
    );
    assert!(!out.exists(), "an output file was written");
}

// ── fj bench (tooling-7) ──────────────────────────────────────────────────

#[test]
fn bench_fails_on_code_that_does_not_compile() {
    let dir = Scratch::new("honesty_bench_compile");
    let file = write(
        &dir,
        "bench.fj",
        "fn work() -> i64 {\n    let x: i64 = \"oops\"\n    x\n}\n",
    );
    let (success, stdout, stderr) = fj(&dir, &["bench", &file]);
    assert!(!success, "stdout: {stdout}\nstderr: {stderr}");
    assert!(stderr.contains("SE004"), "{stderr}");
    assert!(!stdout.contains("/iter"), "a timing was printed:\n{stdout}");
}

#[test]
fn bench_fails_when_a_benchmark_ends_in_a_run_time_error() {
    let dir = Scratch::new("honesty_bench_runtime");
    let file = write(
        &dir,
        "bench.fj",
        "fn boom() -> i64 {\n    let xs = [1, 2, 3]\n    let i = len(xs) + 4\n    xs[i]\n}\n",
    );
    let (success, stdout, stderr) = fj(&dir, &["bench", &file]);
    assert!(!success, "stdout: {stdout}\nstderr: {stderr}");
    assert!(stderr.contains("RE010"), "{stderr}");
    assert!(!stdout.contains("/iter"), "a timing was printed:\n{stdout}");
}

#[test]
fn bench_still_times_code_that_works() {
    let dir = Scratch::new("honesty_bench_ok");
    let file = write(
        &dir,
        "bench.fj",
        "fn sum_to_hundred() -> i64 {\n    let mut s = 0\n    let mut i = 0\n    while i < 100 {\n        s = s + i\n        i = i + 1\n    }\n    s\n}\n",
    );
    let (success, stdout, stderr) = fj(&dir, &["bench", &file]);
    assert!(success, "stdout: {stdout}\nstderr: {stderr}");
    assert!(
        stdout.contains("sum_to_hundred") && stdout.contains("/iter"),
        "{stdout}"
    );
}
