//! The same program on every engine.
//!
//! Every test hands one Fajar Lang program to the real `fj` binary once per
//! engine this build contains: the interpreter (the reference), the bytecode
//! VM, and with the `native` and `llvm` features Cranelift and LLVM. All of
//! them must print the stated text, or all of them must refuse the program.
//!
//! The lexer, parser and analyzer are shared by every engine, so a front-end
//! defect shows up everywhere at once. That is how the defects below went
//! unnoticed: each engine agreed with the others (HONEST_AUDIT_V37 Phase 0.3:
//! frontend-2, frontend-3, frontend-4).
//!
//! The harness (separate memory-capped process, watchdog) is in
//! `tests/common/mod.rs`.
//!
//! Run: cargo test --test engine_differential
//!      cargo test --features native,llvm --test engine_differential

mod common;

use common::{assert_all_engines_print, assert_all_engines_reject};

// ── return / break / continue in a match arm (frontend-2) ─────────────────
//
// `X => return v` used to be parsed as the bare expression `v`: the function
// did not return and execution went on after the match. `X => break` and
// `X => continue` were syntax errors.

/// HONEST_AUDIT_V37, repro row 8.
#[test]
fn return_in_a_match_arm_returns_from_the_function() {
    assert_all_engines_print(
        "arm_return",
        "fn f(x: i64) -> i64 {\n    match x {\n        0 => return 100,\n        _ => {}\n    }\n    7\n}\nfn main() {\n    println(f(0))\n    println(f(1))\n}\n",
        "100\n7",
    );
}

#[test]
fn return_in_an_arm_of_a_match_that_yields_a_value() {
    assert_all_engines_print(
        "arm_return_value",
        "fn f(x: i64) -> i64 {\n    let v = match x {\n        0 => return 100,\n        _ => 7\n    }\n    v + 1\n}\nfn main() {\n    println(f(0))\n    println(f(1))\n}\n",
        "100\n8",
    );
}

#[test]
fn return_in_a_block_arm_of_a_match_that_yields_a_value() {
    assert_all_engines_print(
        "arm_block_return_value",
        "fn f(x: i64) -> i64 {\n    let v = match x {\n        0 => { return 100 }\n        _ => 7\n    }\n    v + 1\n}\nfn main() {\n    println(f(0))\n    println(f(1))\n}\n",
        "100\n8",
    );
}

/// 1 + 2 + 4 + 5: the loop skips 3 and stops at 6.
#[test]
fn break_and_continue_in_match_arms_control_the_enclosing_loop() {
    assert_all_engines_print(
        "arm_break_continue",
        "fn sum() -> i64 {\n    let mut i = 0\n    let mut s = 0\n    while i < 10 {\n        i = i + 1\n        match i {\n            3 => continue,\n            6 => break,\n            _ => {}\n        }\n        s = s + i\n    }\n    s\n}\nfn main() {\n    println(sum())\n}\n",
        "12",
    );
}

// ── a line that starts with a prefix operator (frontend-3) ────────────────
//
// `let a = count()` followed by a line `-1` used to be parsed as
// `let a = count() - 1`, so the function lost its result.

/// HONEST_AUDIT_V37, repro row 9.
#[test]
fn a_negative_literal_on_its_own_line_is_the_result_of_the_function() {
    assert_all_engines_print(
        "newline_minus_after_let",
        "fn count() -> i64 {\n    41\n}\nfn g() -> i64 {\n    let a = count()\n    -1\n}\nfn main() {\n    println(g())\n}\n",
        "-1",
    );
}

#[test]
fn a_negative_literal_after_a_call_statement_is_not_subtracted_from_it() {
    assert_all_engines_print(
        "newline_minus_after_call",
        "fn count() -> i64 {\n    41\n}\nfn h() -> i64 {\n    count()\n    -1\n}\nfn main() {\n    println(h())\n}\n",
        "-1",
    );
}

#[test]
fn a_spaced_minus_at_the_start_of_a_line_continues_the_expression() {
    assert_all_engines_print(
        "newline_minus_spaced",
        "fn d(a: i64, b: i64) -> i64 {\n    let r = a\n        - b\n    r\n}\nfn main() {\n    println(d(10, 3))\n}\n",
        "7",
    );
}

// ── malformed and out-of-range literals (frontend-4) ──────────────────────
//
// `0b102` used to be read as `0b10` followed by `2`, `0o18` as `0o1` and
// `8`, `123abc` as `123` and the name `abc`: a mistyped digit silently gave
// another value.

#[test]
fn a_binary_literal_with_a_digit_outside_its_radix_is_rejected() {
    assert_all_engines_reject(
        "literal_bad_binary",
        "fn main() {\n    println(0b102)\n}\n",
        "LE004",
    );
}

#[test]
fn an_octal_literal_with_a_digit_outside_its_radix_is_rejected() {
    assert_all_engines_reject(
        "literal_bad_octal",
        "fn main() {\n    println(0o18)\n}\n",
        "LE004",
    );
}

#[test]
fn a_number_directly_followed_by_a_name_is_rejected() {
    assert_all_engines_reject(
        "literal_glued_name",
        "fn main() {\n    let abc = 1\n    let x = 123abc\n    println(x + abc)\n}\n",
        "LE004",
    );
}

/// The specification shows `42i32`; suffixes are not implemented, and until
/// they are the literal must not be read as `42` followed by the name `i32`.
#[test]
fn a_type_suffix_on_a_literal_is_rejected() {
    assert_all_engines_reject(
        "literal_suffix",
        "fn main() {\n    let x = 42i32\n    println(x)\n}\n",
        "LE004",
    );
}

#[test]
fn a_float_literal_too_large_for_f64_is_rejected() {
    assert_all_engines_reject(
        "literal_float_overflow",
        "fn main() {\n    let x = 1e999\n    println(x)\n}\n",
        "LE006",
    );
}

/// The smallest `i64` can only be written as a negated literal that is one
/// above the largest: this form must keep working.
#[test]
fn the_smallest_i64_can_be_written_as_a_negated_literal() {
    assert_all_engines_print(
        "literal_i64_min",
        "fn main() {\n    let a = -9223372036854775808\n    println(a)\n}\n",
        "-9223372036854775808",
    );
}

/// The interpreter (the reference) wraps when it negates the smallest i64;
/// the bytecode VM panicked in debug builds.
#[test]
fn negating_the_smallest_i64_at_run_time_wraps_on_every_engine() {
    assert_all_engines_print(
        "negate_i64_min",
        "fn main() {\n    let x = -9223372036854775807 - 1\n    println(-x)\n}\n",
        "-9223372036854775808",
    );
}
