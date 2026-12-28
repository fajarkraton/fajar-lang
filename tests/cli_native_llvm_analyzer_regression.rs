//! v35.6.x B-δ regression: lock in that every code-executing or code-emitting
//! CLI path runs the analyzer pre-pass before dispatching to a backend.
//!
//! Background — see `docs/archive/V35_6_LAYER_RECONCILIATION_B0_FINDINGS.md` and
//! `docs/HONEST_AUDIT_V37.md` (Phase 0.1).
//!
//! Before B-δ, `cmd_run_native` and `cmd_run_llvm` did
//! `lex → parse → compile_program` with no analyzer pass. V37 found the same
//! hole in `cmd_run_vm` and `cmd_build_native` (the default `fj build`). All of
//! them now obtain their program from the shared front end in
//! `src/cli/util.rs` (`front_end` / `check_source`: lex, parse, analyze).
//!
//! This file is a source-text tripwire that runs with default features: it
//! fires if one of those functions stops calling the shared front end. It is
//! not the proof that the analyzer runs; the behavioural proof is
//! `tests/cli_frontend_gate.rs`, which runs the real binary on rejected
//! programs (its Cranelift and LLVM cases need `--features native,llvm`).

use std::fs;
use std::path::PathBuf;

fn read_cli(file: &str) -> String {
    // REFACTOR_2026_07 Phase 2: the cmd_* handlers moved from src/main.rs
    // to src/cli/; the guard follows them.
    let mut path = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    path.push("src/cli");
    path.push(file);
    fs::read_to_string(&path).unwrap_or_else(|e| panic!("read src/cli/{file}: {e}"))
}

/// Extracts the body of a `fn <name>(...) -> ExitCode { ... }` from main.rs.
/// Returns the substring from the function's opening `{` to the matching `}`.
fn extract_fn_body(src: &str, fn_name: &str) -> String {
    let needle = format!("fn {fn_name}(");
    let start = src
        .find(&needle)
        .unwrap_or_else(|| panic!("{fn_name} not found"));
    let brace_start = src[start..]
        .find('{')
        .unwrap_or_else(|| panic!("no opening brace after fn {fn_name}"))
        + start;
    let mut depth = 0i32;
    let bytes = src.as_bytes();
    for (offset, &b) in bytes[brace_start..].iter().enumerate() {
        match b {
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    return src[brace_start..=brace_start + offset].to_string();
                }
            }
            _ => {}
        }
    }
    panic!("unbalanced braces in fn {fn_name}");
}

/// Asserts that `fn_name` in `src/cli/<file>` goes through the shared front end.
fn assert_uses_front_end(file: &str, fn_name: &str, call: &str) {
    let body = extract_fn_body(&read_cli(file), fn_name);
    assert!(
        body.contains(call),
        "fn {fn_name} (src/cli/{file}) must obtain its program from `{call}...)`, \
         the shared front end that runs the analyzer. A path that lexes and \
         parses by itself can skip the analyzer, which is how `fj run --vm` and \
         the default `fj build` executed programs that `fj check` rejects \
         (docs/HONEST_AUDIT_V37.md, Phase 0.1)."
    );
}

#[test]
fn cmd_run_native_calls_analyze() {
    assert_uses_front_end("run.rs", "cmd_run_native", "front_end(");
}

#[test]
fn cmd_run_llvm_calls_analyze() {
    assert_uses_front_end("run.rs", "cmd_run_llvm", "front_end(");
}

#[test]
fn cmd_run_vm_calls_analyze() {
    assert_uses_front_end("run.rs", "cmd_run_vm", "front_end(");
}

#[test]
fn cmd_run_jit_calls_analyze() {
    assert_uses_front_end("run.rs", "cmd_run_jit", "front_end(");
}

#[test]
fn cmd_build_native_calls_analyze() {
    assert_uses_front_end("build.rs", "cmd_build_native", "check_source(");
}

#[test]
fn cmd_build_llvm_calls_analyze() {
    assert_uses_front_end("build.rs", "cmd_build_llvm", "check_source(");
}

#[test]
fn shared_front_end_calls_the_analyzer() {
    let util = read_cli("util.rs");
    let body = extract_fn_body(&util, "check_source");
    assert!(
        body.contains("analyze_file(&program"),
        "check_source (src/cli/util.rs) must call analyze_file(&program, ..)"
    );
    // analyze_file hands the program to the analyzer, with the directory of
    // the source file so that imported files are found and checked.
    let body = extract_fn_body(&util, "analyze_file");
    assert!(
        body.contains("analyze_with(") && body.contains("source_dir"),
        "analyze_file (src/cli/util.rs) must call analyze_with with the source directory"
    );
}

#[test]
fn analyzer_rejects_kernel_with_tensor_op() {
    // Sanity-check the underlying analyzer invariant that the two cli tests
    // above depend on: a @kernel function that calls tensor_zeros should
    // produce KE002 (TensorInKernel).
    let src = r#"
        @kernel fn boot() -> i64 {
            let t = tensor_zeros(2, 3)
            0
        }
        fn main() -> i64 { boot() }
    "#;
    let tokens = fajar_lang::lexer::tokenize(src).expect("lex");
    let program = fajar_lang::parser::parse(tokens).expect("parse");
    let errs = fajar_lang::analyzer::analyze(&program)
        .expect_err("@kernel + tensor_zeros must fail analysis");
    let found_ke002 = errs.iter().any(|e| format!("{e}").contains("KE002"));
    assert!(
        found_ke002,
        "expected KE002 (TensorInKernel) error, got: {:?}",
        errs.iter().map(|e| format!("{e}")).collect::<Vec<_>>()
    );
}

#[test]
fn analyzer_rejects_device_with_raw_pointer() {
    // Companion to the above for the @device path covered by cmd_run_llvm /
    // cmd_run_native's analyzer pre-pass.
    let src = r#"
        @device fn infer() -> i64 {
            let p = mem_alloc(8, 8)
            0
        }
        fn main() -> i64 { infer() }
    "#;
    let tokens = fajar_lang::lexer::tokenize(src).expect("lex");
    let program = fajar_lang::parser::parse(tokens).expect("parse");
    let errs = fajar_lang::analyzer::analyze(&program)
        .expect_err("@device + mem_alloc must fail analysis");
    let found_de001 = errs.iter().any(|e| format!("{e}").contains("DE001"));
    assert!(
        found_de001,
        "expected DE001 (RawPointerInDevice) error, got: {:?}",
        errs.iter().map(|e| format!("{e}")).collect::<Vec<_>>()
    );
}
