//! Differential tests: the LLVM backend against the interpreter.
//!
//! Every test hands one Fajar Lang program to the real `fj` binary twice:
//! `fj run` (the interpreter, the reference) and `fj run --llvm` (LLVM JIT).
//! Both must exit successfully and print the stated text. The older
//! `llvm_e2e_tests.rs` builds ASTs by hand and only ever used plain `=`,
//! which is how the defects below reached users (HONEST_AUDIT_V37 Phase 0.2:
//! llvm-1, llvm-2, llvm-3, backend-matrix-1).
//!
//! Each run is a separate process with a watchdog, because the failure modes
//! of a miscompile are a loop that never ends and a crash: in-process, the
//! first would hang the suite and the second would take the whole test binary
//! down. On Unix the child also gets an address-space limit.
//!
//! Programs print their result and return 0 from `main`, so that nothing
//! depends on how a backend reports `main`'s return value.
//!
//! Run: cargo test --features llvm --test llvm_differential

#![cfg(feature = "llvm")]

use std::io::Read;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// Hang detector for one run. The programs below finish in milliseconds; a
/// run that is still going after this long is looping forever. This is not a
/// performance assertion (CLAUDE.md §6.7): it is several thousand times the
/// expected run time.
const WATCHDOG: Duration = Duration::from_secs(60);

/// Address-space limit for a child, in kB (Unix only). A debug `fj` needs
/// about 0.7 GB just to start.
const CHILD_MEM_KB: u64 = 4_000_000;

/// What one run of `fj` did.
#[derive(Debug)]
enum Outcome {
    /// The process ended by itself.
    Exited {
        success: bool,
        stdout: String,
        stderr: String,
    },
    /// The watchdog killed it.
    TimedOut,
}

/// A scratch directory that is removed when the test ends.
struct Scratch(PathBuf);

impl Scratch {
    fn new(label: &str) -> Self {
        let dir = std::env::temp_dir().join(format!(
            "fj_llvm_differential_{}_{label}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).expect("create scratch dir");
        Scratch(dir)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Builds the command `fj <args...>`, memory-capped on Unix.
fn fj_command(args: &[&str]) -> Command {
    let fj = env!("CARGO_BIN_EXE_fj");
    if cfg!(unix) {
        let mut cmd = Command::new("sh");
        cmd.arg("-c")
            .arg(format!("ulimit -v {CHILD_MEM_KB}; exec \"$0\" \"$@\""))
            .arg(fj)
            .args(args);
        cmd
    } else {
        let mut cmd = Command::new(fj);
        cmd.args(args);
        cmd
    }
}

/// Runs `fj run [mode] <program>` in `dir` under the watchdog.
fn run(dir: &Scratch, mode: Option<&str>, source: &str) -> Outcome {
    let file = dir.0.join("program.fj");
    std::fs::write(&file, source).expect("write program");
    let file = file.to_str().expect("utf-8 path");
    let mut args = vec!["run"];
    args.extend(mode);
    args.push(file);
    run_fj(dir, &args)
}

/// Runs `fj <args...>` in `dir` under the watchdog.
fn run_fj(dir: &Scratch, args: &[&str]) -> Outcome {
    let mut child = fj_command(args)
        .current_dir(&dir.0)
        .env("HOME", &dir.0)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn fj");

    let started = Instant::now();
    let status = loop {
        match child.try_wait().expect("poll fj") {
            Some(status) => break status,
            None if started.elapsed() > WATCHDOG => {
                let _ = child.kill();
                let _ = child.wait();
                return Outcome::TimedOut;
            }
            None => std::thread::sleep(Duration::from_millis(5)),
        }
    };

    let mut stdout = String::new();
    let mut stderr = String::new();
    if let Some(mut pipe) = child.stdout.take() {
        let _ = pipe.read_to_string(&mut stdout);
    }
    if let Some(mut pipe) = child.stderr.take() {
        let _ = pipe.read_to_string(&mut stderr);
    }
    Outcome::Exited {
        success: status.success(),
        stdout,
        stderr,
    }
}

/// `engine` must have exited successfully and printed `expected`.
fn assert_prints(engine: &str, outcome: Outcome, expected: &str) {
    match outcome {
        Outcome::TimedOut => panic!(
            "{engine}: still running after {WATCHDOG:?} (a loop that never ends?); expected {expected:?}"
        ),
        Outcome::Exited {
            success,
            stdout,
            stderr,
        } => {
            assert!(
                success,
                "{engine}: failed; expected {expected:?}.\nstdout: {stdout}\nstderr: {stderr}"
            );
            assert_eq!(
                stdout.trim(),
                expected,
                "{engine}: wrong output.\nstderr: {stderr}"
            );
        }
    }
}

/// The interpreter and the LLVM JIT must both print `expected`.
fn assert_both(label: &str, source: &str, expected: &str) {
    let dir = Scratch::new(label);
    assert_prints("interpreter (reference)", run(&dir, None, source), expected);
    assert_prints("LLVM JIT", run(&dir, Some("--llvm"), source), expected);
}

/// The LLVM JIT alone must print `expected`. For programs whose interpreter
/// run would take too long to serve as a reference; `expected` is then
/// derived by hand in the test.
fn assert_llvm(label: &str, source: &str, expected: &str) {
    let dir = Scratch::new(label);
    assert_prints("LLVM JIT", run(&dir, Some("--llvm"), source), expected);
}

/// Wraps statements into `fn main() -> i64 { <body> 0 }`.
fn main_with(body: &str) -> String {
    format!("fn main() -> i64 {{\n{body}\n    0\n}}\n")
}

// ── Compound assignment (llvm-1) ──────────────────────────────────────────

/// `let mut s: i64 = <start>; s <op> <rhs>; println(s)`.
fn compound_on_local(label: &str, start: i64, op: &str, rhs: i64, expected: &str) {
    let body = format!("    let mut s: i64 = {start}\n    s {op} {rhs}\n    println(s)");
    assert_both(label, &main_with(&body), expected);
}

#[test]
fn add_assign_adds_to_a_local() {
    compound_on_local("add_assign", 10, "+=", 5, "15");
}

#[test]
fn sub_assign_subtracts_from_a_local() {
    compound_on_local("sub_assign", 10, "-=", 3, "7");
}

#[test]
fn mul_assign_multiplies_a_local() {
    compound_on_local("mul_assign", 6, "*=", 7, "42");
}

#[test]
fn div_assign_divides_a_local() {
    compound_on_local("div_assign", 45, "/=", 4, "11");
}

#[test]
fn rem_assign_keeps_the_remainder() {
    compound_on_local("rem_assign", 45, "%=", 7, "3");
}

#[test]
fn bit_and_assign_masks_a_local() {
    compound_on_local("and_assign", 12, "&=", 10, "8");
}

#[test]
fn bit_or_assign_sets_bits_of_a_local() {
    compound_on_local("or_assign", 12, "|=", 3, "15");
}

#[test]
fn bit_xor_assign_toggles_bits_of_a_local() {
    compound_on_local("xor_assign", 12, "^=", 10, "6");
}

#[test]
fn shl_assign_shifts_a_local_left() {
    compound_on_local("shl_assign", 3, "<<=", 4, "48");
}

#[test]
fn shr_assign_shifts_a_local_right() {
    compound_on_local("shr_assign", 48, ">>=", 3, "6");
}

#[test]
fn add_assign_accumulates_in_a_loop() {
    assert_both(
        "add_assign_loop",
        &main_with(
            "    let mut s: i64 = 0\n    let mut i: i64 = 0\n    while i < 5 {\n        s += i\n        i += 1\n    }\n    println(s)",
        ),
        "10",
    );
}

#[test]
fn add_assign_updates_an_array_element() {
    assert_both(
        "add_assign_index",
        &main_with("    let mut a = [1, 2, 3]\n    a[1] += 10\n    println(a[1])"),
        "12",
    );
}

#[test]
fn add_assign_updates_a_struct_field() {
    let source = format!(
        "struct P {{ x: i64, y: i64 }}\n{}",
        main_with("    let mut p = P { x: 5, y: 1 }\n    p.x += 100\n    println(p.x)")
    );
    assert_both("add_assign_field", &source, "105");
}

#[test]
fn plain_assignment_still_replaces_the_value() {
    assert_both(
        "plain_assign",
        &main_with("    let mut s: i64 = 10\n    s = 5\n    println(s)"),
        "5",
    );
}

// ── Logical not (llvm-2) ──────────────────────────────────────────────────

const IS_EVEN: &str = "fn is_even(n: i64) -> bool { n % 2 == 0 }\n";

#[test]
fn not_negates_a_true_bool_returned_by_a_call() {
    let source = format!(
        "{IS_EVEN}{}",
        main_with("    if !is_even(4) { println(1) } else { println(2) }")
    );
    assert_both("not_call_true", &source, "2");
}

#[test]
fn not_negates_a_false_bool_returned_by_a_call() {
    let source = format!(
        "{IS_EVEN}{}",
        main_with("    if !is_even(3) { println(1) } else { println(2) }")
    );
    assert_both("not_call_false", &source, "1");
}

#[test]
fn not_negates_a_comparison() {
    assert_both(
        "not_comparison",
        &main_with("    let n: i64 = 4\n    if !(n > 10) { println(1) } else { println(2) }"),
        "1",
    );
}

// ── Match guards (llvm-2) ─────────────────────────────────────────────────

#[test]
fn match_guard_on_a_binding_pattern_is_evaluated() {
    let source = format!(
        "fn sign(x: i64) -> i64 {{\n    match x {{\n        n if n < 0 => -1,\n        0 => 0,\n        _ => 1,\n    }}\n}}\n{}",
        main_with("    println(sign(5) * 100 + sign(0) * 10 + sign(-7))")
    );
    assert_both("match_guard", &source, "99");
}

// ── Block scope (llvm verifier, missed item 1) ────────────────────────────

#[test]
fn a_let_inside_a_block_does_not_replace_the_outer_binding() {
    assert_both(
        "block_scope",
        &main_with(
            "    let x: i64 = 1\n    if x == 1 {\n        let x: i64 = 2\n        println(x)\n    }\n    println(x)",
        ),
        "2\n1",
    );
}

// ── Integers narrower than 64 bits (llvm-3) ───────────────────────────────

#[test]
fn a_negative_i32_local_stays_negative() {
    assert_both(
        "i32_negative",
        &main_with("    let b: i32 = -1\n    if b < 0 { println(1) } else { println(2) }"),
        "1",
    );
}

#[test]
fn narrow_locals_do_not_overwrite_their_neighbours() {
    assert_both(
        "narrow_locals",
        &main_with(
            "    let a: i64 = 7\n    let b: i32 = -1\n    let c: i64 = 9\n    let d: u8 = 200\n    let e: i64 = 11\n    println(a * 10000 + c * 100 + e)",
        ),
        "70911",
    );
}

#[test]
fn narrow_struct_fields_keep_their_values() {
    // Fields are initialised last-to-first: a store wider than its field
    // then lands on a field that was already written.
    let source = format!(
        "struct S {{ a: u8, b: u8, c: u32 }}\n{}",
        main_with(
            "    let s = S { c: 3, b: 2, a: 1 }\n    let x: i64 = s.a as i64\n    let y: i64 = s.b as i64\n    let z: i64 = s.c as i64\n    println(x * 100 + y * 10 + z)",
        )
    );
    assert_both("narrow_fields", &source, "123");
}

#[test]
fn a_negative_i32_local_prints_as_negative() {
    assert_both(
        "i32_print",
        &main_with("    let b: i32 = -5\n    println(b)"),
        "-5",
    );
}

#[test]
fn a_u8_local_keeps_values_above_127() {
    assert_both(
        "u8_print",
        &main_with("    let d: u8 = 200\n    println(d)"),
        "200",
    );
}

#[test]
fn an_i32_parameter_and_return_value_keep_their_sign() {
    let source = format!(
        "fn lower(x: i32) -> i32 {{ x - 10 }}\n{}",
        main_with("    let r: i32 = lower(3)\n    println(r)\n    println(lower(-1))")
    );
    assert_both("i32_param_return", &source, "-7\n-11");
}

#[test]
fn a_cast_to_i8_wraps_and_keeps_the_sign() {
    assert_both(
        "cast_i8",
        &main_with("    let x: i64 = 200\n    println(x as i8)"),
        "-56",
    );
}

#[test]
fn a_cast_to_u8_wraps_to_the_low_byte() {
    assert_both(
        "cast_u8",
        &main_with("    let x: i64 = 300\n    println(x as u8)"),
        "44",
    );
}

// ── Stack slots are allocated once per function (llvm-8) ──────────────────

#[test]
fn a_let_inside_a_long_loop_does_not_exhaust_the_stack() {
    // 4,000,000 iterations with three `let`s. One stack slot per executed
    // `let` would need 96 MB of stack. Sum of i for i in 0..4_000_000.
    assert_llvm(
        "let_in_loop",
        &main_with(
            "    let mut total: i64 = 0\n    let mut i: i64 = 0\n    while i < 4000000 {\n        let a: i64 = i\n        let b: i64 = a + 1\n        let c: i64 = b - 1\n        total = total + c\n        i = i + 1\n    }\n    println(total)",
        ),
        "7999998000000",
    );
}

#[test]
fn a_match_inside_a_long_loop_does_not_exhaust_the_stack() {
    // 4,000,000 iterations, each with one `match`: 1,000,000 zeros, 1,000,000
    // tens and 2,000,000 ones.
    let source = format!(
        "fn weight(k: i64) -> i64 {{\n    match k {{\n        0 => 0,\n        1 => 10,\n        _ => 1,\n    }}\n}}\n{}",
        main_with(
            "    let mut total: i64 = 0\n    let mut i: i64 = 0\n    while i < 4000000 {\n        let w: i64 = match i % 4 {\n            0 => 0,\n            1 => 10,\n            _ => 1,\n        }\n        total = total + w + weight(0)\n        i = i + 1\n    }\n    println(total)"
        )
    );
    assert_llvm("match_in_loop", &source, "12000000");
}

// ── Bare-metal mode fails loudly (baremetal-1) ────────────────────────────
//
// With `--no-std` the backend used to compile what it could not lower into
// nothing: an unresolved method call became the constant 0 and an
// assignment to a target it did not understand became no code at all.

/// `fj build --backend llvm --no-std` must fail and name `needle`. The linker
/// is replaced by `true`, so that only code generation decides the outcome.
#[cfg(unix)]
fn assert_nostd_build_rejected(label: &str, source: &str, needle: &str) {
    let dir = Scratch::new(label);
    let file = dir.0.join("program.fj");
    std::fs::write(&file, source).expect("write program");
    let out = dir.0.join("program.elf");
    let outcome = run_fj(
        &dir,
        &[
            "build",
            "--backend",
            "llvm",
            "--no-std",
            "--linker",
            "true",
            file.to_str().expect("utf-8 path"),
            "-o",
            out.to_str().expect("utf-8 path"),
        ],
    );
    match outcome {
        Outcome::TimedOut => panic!("fj build did not finish"),
        Outcome::Exited {
            success,
            stdout,
            stderr,
        } => {
            assert!(
                !success,
                "the build must fail instead of dropping the construct.\nstdout: {stdout}\nstderr: {stderr}"
            );
            assert!(
                stderr.contains(needle),
                "expected {needle:?} on stderr.\nstdout: {stdout}\nstderr: {stderr}"
            );
        }
    }
}

#[cfg(unix)]
#[test]
fn nostd_build_rejects_a_method_call_it_cannot_resolve() {
    assert_nostd_build_rejected(
        "nostd_method",
        "@kernel fn alen() -> i64 {\n    let a: [i64; 4] = [1, 2, 3, 4]\n    a.len()\n}\n@kernel fn kernel_main() { 0 }\n",
        "unresolved method call",
    );
}

#[cfg(unix)]
#[test]
fn nostd_build_rejects_an_assignment_it_cannot_lower() {
    assert_nostd_build_rejected(
        "nostd_static_field",
        "struct State { x: i64 }\nstatic mut G: State = State { x: 0 }\n@kernel fn set() -> i64 {\n    G.x = 5\n    0\n}\n@kernel fn kernel_main() { 0 }\n",
        "cannot assign to field",
    );
}
