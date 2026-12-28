//! Behavioural gate: every execution path runs the semantic analyzer.
//!
//! HONEST_AUDIT_V37 Phase 0.1 (findings cranelift-2, interp-vm-6, types-1,
//! contexts-ownership-6, backend-matrix-3): `fj run --vm` and the default
//! `fj build` went straight from the parser to code generation, so context
//! isolation, type checking and immutability did not exist on those paths.
//!
//! Each test runs the real `fj` binary on a program the analyzer rejects and
//! requires three things: a failing exit status, the analyzer's error code on
//! stderr, and no program output. One control per fixture proves that the
//! fixture is rejected by the reference path, and one positive control per
//! path proves that a valid program still runs there.
//!
//! Paths that need Cargo features are gated on them, so the whole matrix runs
//! with `cargo test --features native,llvm --test cli_frontend_gate`.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// `@kernel` code may not call `@device` code (KE003).
const KERNEL_CALLS_DEVICE: &str = "\
@device fn infer() -> i64 { 7 }
@kernel fn k() -> i64 { infer() }
fn main() { println(k()) }
";

/// A string is not an `i64` (SE004).
const TYPE_MISMATCH: &str = "\
fn main() {
    let x: i64 = \"not an int\"
    println(x)
}
";

/// Assignment to a binding declared without `mut` (SE007).
const IMMUTABLE_ASSIGN: &str = "\
fn main() {
    let x = 1
    x = 2
    println(x)
}
";

/// A valid program; every path must print 42.
const VALID: &str = "\
fn main() { println(40 + 2) }
";

/// A valid program whose only diagnostic is a warning (unused variable).
const WARNING_ONLY: &str = "\
fn main() {
    let unused = 1
    println(42)
}
";

/// A scratch directory that is removed when the test ends.
struct Scratch(PathBuf);

impl Scratch {
    fn new(test: &str) -> Self {
        let dir =
            std::env::temp_dir().join(format!("fj_frontend_gate_{}_{test}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("create scratch dir");
        Scratch(dir)
    }

    fn write(&self, name: &str, source: &str) -> PathBuf {
        let path = self.0.join(name);
        std::fs::write(&path, source).expect("write fixture");
        path
    }

    #[cfg(any(feature = "native", feature = "llvm"))]
    fn path(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Runs `fj <args...>` with the scratch directory as working directory.
fn fj(dir: &Scratch, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_fj"))
        .args(args)
        .current_dir(&dir.0)
        .env("HOME", &dir.0)
        .stdin(std::process::Stdio::null())
        .output()
        .expect("spawn fj")
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// The program was rejected by the analyzer with `code` and produced no output.
fn assert_rejected(out: &Output, code: &str, forbidden_output: &str) {
    let (stdout, stderr) = (text(&out.stdout), text(&out.stderr));
    assert!(
        !out.status.success(),
        "expected a failing exit status.\nstdout: {stdout}\nstderr: {stderr}"
    );
    assert!(
        stderr.contains(code),
        "expected {code} on stderr.\nstdout: {stdout}\nstderr: {stderr}"
    );
    assert!(
        !stdout.contains(forbidden_output),
        "the rejected program must not produce output.\nstdout: {stdout}"
    );
}

/// The program ran and printed exactly `expected` (plus a newline).
fn assert_prints(out: &Output, expected: &str) {
    let (stdout, stderr) = (text(&out.stdout), text(&out.stderr));
    assert!(
        out.status.success(),
        "expected success.\nstdout: {stdout}\nstderr: {stderr}"
    );
    assert_eq!(stdout.trim(), expected, "stderr: {stderr}");
}

fn file_arg(path: &Path) -> &str {
    path.to_str().expect("utf-8 path")
}

// ── Controls: the reference path rejects each fixture ────────────────────

#[test]
fn interpreter_rejects_kernel_calling_device() {
    let dir = Scratch::new("interp_ke003");
    let file = dir.write("p.fj", KERNEL_CALLS_DEVICE);
    assert_rejected(&fj(&dir, &["run", file_arg(&file)]), "KE003", "7");
}

#[test]
fn interpreter_rejects_type_mismatch() {
    let dir = Scratch::new("interp_se004");
    let file = dir.write("p.fj", TYPE_MISMATCH);
    assert_rejected(&fj(&dir, &["run", file_arg(&file)]), "SE004", "not an int");
}

#[test]
fn interpreter_rejects_assignment_to_immutable() {
    let dir = Scratch::new("interp_se007");
    let file = dir.write("p.fj", IMMUTABLE_ASSIGN);
    assert_rejected(&fj(&dir, &["run", file_arg(&file)]), "SE007", "2");
}

#[test]
fn check_rejects_kernel_calling_device() {
    let dir = Scratch::new("check_ke003");
    let file = dir.write("p.fj", KERNEL_CALLS_DEVICE);
    assert_rejected(&fj(&dir, &["check", file_arg(&file)]), "KE003", "7");
}

// ── Bytecode VM (`fj run --vm`) ───────────────────────────────────────────

#[test]
fn vm_rejects_kernel_calling_device() {
    let dir = Scratch::new("vm_ke003");
    let file = dir.write("p.fj", KERNEL_CALLS_DEVICE);
    assert_rejected(&fj(&dir, &["run", "--vm", file_arg(&file)]), "KE003", "7");
}

#[test]
fn vm_rejects_type_mismatch() {
    let dir = Scratch::new("vm_se004");
    let file = dir.write("p.fj", TYPE_MISMATCH);
    assert_rejected(
        &fj(&dir, &["run", "--vm", file_arg(&file)]),
        "SE004",
        "not an int",
    );
}

#[test]
fn vm_rejects_assignment_to_immutable() {
    let dir = Scratch::new("vm_se007");
    let file = dir.write("p.fj", IMMUTABLE_ASSIGN);
    assert_rejected(&fj(&dir, &["run", "--vm", file_arg(&file)]), "SE007", "2");
}

#[test]
fn vm_runs_a_valid_program() {
    let dir = Scratch::new("vm_valid");
    let file = dir.write("p.fj", VALID);
    assert_prints(&fj(&dir, &["run", "--vm", file_arg(&file)]), "42");
}

#[test]
fn vm_runs_a_program_whose_only_diagnostic_is_a_warning() {
    let dir = Scratch::new("vm_warning");
    let file = dir.write("p.fj", WARNING_ONLY);
    assert_prints(&fj(&dir, &["run", "--vm", file_arg(&file)]), "42");
}

// ── Cranelift: `fj build` (default backend), `--native`, `--jit` ──────────

#[cfg(feature = "native")]
mod native {
    use super::*;

    /// `fj build` must fail and must not leave an executable behind.
    fn assert_build_rejected(dir: &Scratch, source: &str, code: &str) {
        let file = dir.write("p.fj", source);
        let bin = dir.path("p.bin");
        let out = fj(
            dir,
            &[
                "build",
                file_arg(&file),
                "-o",
                bin.to_str().expect("utf-8 path"),
            ],
        );
        assert_rejected(&out, code, "Built");
        assert!(!bin.exists(), "a rejected program must not be linked");
    }

    #[test]
    fn build_rejects_kernel_calling_device() {
        let dir = Scratch::new("build_ke003");
        assert_build_rejected(&dir, KERNEL_CALLS_DEVICE, "KE003");
    }

    #[test]
    fn build_rejects_type_mismatch() {
        let dir = Scratch::new("build_se004");
        assert_build_rejected(&dir, TYPE_MISMATCH, "SE004");
    }

    #[test]
    fn build_rejects_assignment_to_immutable() {
        let dir = Scratch::new("build_se007");
        assert_build_rejected(&dir, IMMUTABLE_ASSIGN, "SE007");
    }

    #[test]
    fn build_links_a_valid_program_that_prints_42() {
        let dir = Scratch::new("build_valid");
        let file = dir.write("p.fj", VALID);
        let bin = dir.path("p.bin");
        let out = fj(
            &dir,
            &[
                "build",
                file_arg(&file),
                "-o",
                bin.to_str().expect("utf-8 path"),
            ],
        );
        assert!(out.status.success(), "build failed: {}", text(&out.stderr));
        let run = Command::new(&bin).output().expect("run built binary");
        assert_eq!(text(&run.stdout).trim(), "42");
    }

    #[test]
    fn run_native_rejects_kernel_calling_device() {
        let dir = Scratch::new("native_ke003");
        let file = dir.write("p.fj", KERNEL_CALLS_DEVICE);
        assert_rejected(
            &fj(&dir, &["run", "--native", file_arg(&file)]),
            "KE003",
            "7",
        );
    }

    #[test]
    fn run_jit_rejects_kernel_calling_device() {
        let dir = Scratch::new("jit_ke003");
        let file = dir.write("p.fj", KERNEL_CALLS_DEVICE);
        assert_rejected(&fj(&dir, &["run", "--jit", file_arg(&file)]), "KE003", "7");
    }
}

// ── LLVM: `fj run --llvm`, `fj build --backend llvm` ──────────────────────

#[cfg(feature = "llvm")]
mod llvm {
    use super::*;

    #[test]
    fn run_llvm_rejects_kernel_calling_device() {
        let dir = Scratch::new("llvm_ke003");
        let file = dir.write("p.fj", KERNEL_CALLS_DEVICE);
        assert_rejected(&fj(&dir, &["run", "--llvm", file_arg(&file)]), "KE003", "7");
    }

    #[test]
    fn build_llvm_rejects_kernel_calling_device() {
        let dir = Scratch::new("build_llvm_ke003");
        let file = dir.write("p.fj", KERNEL_CALLS_DEVICE);
        let bin = dir.path("p.bin");
        let out = fj(
            &dir,
            &[
                "build",
                "--backend",
                "llvm",
                file_arg(&file),
                "-o",
                bin.to_str().expect("utf-8 path"),
            ],
        );
        assert_rejected(&out, "KE003", "Built");
        assert!(!bin.exists(), "a rejected program must not be linked");
    }
}
