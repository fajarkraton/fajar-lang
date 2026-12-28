//! Canary tests that exercise the same public API as each fuzz target
//! in `fuzz/fuzz_targets/`. These run on stable Rust in normal CI so we
//! catch API drift without needing `cargo +nightly fuzz build`.
//!
//! If a fuzz target's body code is wrong, the corresponding canary will
//! fail to compile or panic — surfacing the bug 60+ seconds before the
//! actual fuzz run would.
//!
//! P4.C3 of FAJAR_LANG_PERFECTION_PLAN.

use fajar_lang::analyzer;
use fajar_lang::analyzer::polonius::{FactGenerator, PoloniusSolver};
use fajar_lang::lexer;
use fajar_lang::parser;
use fajar_lang::vm::compiler::Compiler;

const SAMPLE_SOURCE: &str = "fn main() -> i64 { let x = 1\nlet y = 2\nx + y }";

#[test]
fn canary_fuzz_codegen_api() {
    // Mirror fuzz/fuzz_targets/fuzz_codegen.rs body.
    let tokens = lexer::tokenize(SAMPLE_SOURCE).expect("lex");
    let program = parser::parse(tokens).expect("parse");
    let _ = analyzer::analyze(&program);
    let _chunk = Compiler::new().compile(&program);
}

#[test]
fn canary_fuzz_borrow_api() {
    // Mirror fuzz/fuzz_targets/fuzz_borrow.rs body.
    let tokens = lexer::tokenize(SAMPLE_SOURCE).expect("lex");
    let program = parser::parse(tokens).expect("parse");
    let facts = FactGenerator::new().generate(&program);
    let _result = PoloniusSolver::with_max_iterations(200).solve(&facts);
}

#[test]
fn canary_fuzz_async_api() {
    // Mirror fuzz/fuzz_targets/fuzz_async.rs body. Wraps body in async fn.
    let body = "let _ = 1";
    let source = format!("async fn _fuzz_async_target() {{ {body} }}");
    let tokens = lexer::tokenize(&source).expect("lex");
    let program = parser::parse(tokens).expect("parse");
    let _ = analyzer::analyze(&program);
}

/// Mirror of fuzz/fuzz_targets/fuzz_interpreter.rs: the input runs on a
/// thread whose stack size is declared to the interpreter.
fn interpreter_target(source: String) -> Result<(), String> {
    const STACK_BYTES: usize = 64 * 1024 * 1024;
    std::thread::Builder::new()
        .stack_size(STACK_BYTES)
        .spawn(move || {
            fajar_lang::interpreter::budget::declare_thread_stack(STACK_BYTES);
            let mut interp = fajar_lang::interpreter::Interpreter::new_capturing();
            interp
                .eval_source(&source)
                .map(|_| ())
                .map_err(|e| format!("{e:?}"))
        })
        .expect("spawn")
        .join()
        .expect("the interpreter panicked")
}

#[test]
fn canary_fuzz_interpreter_takes_deep_and_long_input() {
    // These inputs are larger than the 4,096 bytes the target used to
    // accept, and each of them ended the process before HONEST_AUDIT_V37
    // Phase 0.9. Now they are errors, or they run.
    let deep_blocks = format!("fn main() {}", "{ ".repeat(5_000) + &"} ".repeat(5_000));
    let long_chain = format!("let x = 1{}", " + 1".repeat(20_000));
    let deep_parens = format!("let x = {}1{}", "(".repeat(9_000), ")".repeat(9_000));
    for source in [deep_blocks, long_chain, deep_parens] {
        let error = interpreter_target(source).expect_err("too deep");
        assert!(error.contains("TooDeeplyNested"), "{error}");
    }

    // Recursion from deep inside an expression: RE003, not a dead thread.
    let recursion = format!(
        "fn down(n: i64) -> i64 {{ if n == 0 {{ return 0 }}\n down(n - 1){} }}\ndown(100000)",
        " + 1".repeat(200)
    );
    let error = interpreter_target(recursion).expect_err("stack");
    assert!(error.contains("StackOverflow"), "{error}");

    // A long but flat program runs.
    let flat = "let a = 1\n".repeat(6_000);
    assert!(flat.len() > 4096);
    interpreter_target(flat).expect("a long flat program runs");
}

#[test]
fn canary_fuzz_codegen_does_not_panic_on_garbage() {
    // Garbage input must NOT panic at any pipeline stage.
    let inputs = ["", "@@@@", "fn", "fn f() { let x = }", "0xZZ"];
    for src in &inputs {
        if let Ok(tokens) = lexer::tokenize(src) {
            if let Ok(program) = parser::parse(tokens) {
                let _ = analyzer::analyze(&program);
                let _ = Compiler::new().compile(&program);
            }
        }
    }
}

#[test]
fn canary_fuzz_borrow_does_not_panic_on_garbage() {
    let inputs = ["", "fn f() {}", "fn f() { let x = 1\nlet r = &x\nx }"];
    for src in &inputs {
        if let Ok(tokens) = lexer::tokenize(src) {
            if let Ok(program) = parser::parse(tokens) {
                let facts = FactGenerator::new().generate(&program);
                let _ = PoloniusSolver::with_max_iterations(200).solve(&facts);
            }
        }
    }
}

#[test]
fn canary_fuzz_async_does_not_panic_on_garbage() {
    let bodies = ["", "@@@", "let x = 1", "let _ = something().await"];
    for body in &bodies {
        let source = format!("async fn _t() {{ {body} }}");
        if let Ok(tokens) = lexer::tokenize(&source) {
            if let Ok(program) = parser::parse(tokens) {
                let _ = analyzer::analyze(&program);
            }
        }
    }
}
