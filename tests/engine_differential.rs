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

use common::{
    Engine, Scratch, assert_all_engines_print, assert_all_engines_reject, assert_engines_print,
    assert_rejects, run,
};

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

/// Negating the smallest `i64` is an overflow, like `0 - x`: RE009 on the
/// interpreter (the reference) and on the bytecode VM. The interpreter
/// used to wrap around to the same negative number, and the VM panicked in
/// debug builds.
///
/// The two code generators have no overflow checks at all (HONEST_AUDIT_V37
/// llvm-5, backend-matrix-4) and still print the wrapped number.
#[test]
fn negating_the_smallest_i64_at_run_time_is_an_overflow() {
    let source = "fn main() {\n    let x = -9223372036854775807 - 1\n    println(-x)\n}\n";
    let dir = Scratch::new("negate_i64_min");
    for engine in [Engine::Interpreter, Engine::Vm] {
        assert_rejects(engine.name(), run(&dir, engine.flag(), source), "RE009");
    }
}

// ══ Interpreter: places, scopes and closures (HONEST_AUDIT_V37 Phase 0.4) ══
//
// The interpreter is the reference engine. Values in it are plain values, so
// an assignment to a part of a variable and a method that changes its
// receiver must store the changed value back into the variable. They did so
// only for the simplest forms and silently dropped the change otherwise
// (interp-vm-1, interp-vm-3). Leaving a loop body with `break` or `continue`
// left the interpreter in the scope of the body (interp-vm-4), and a closure
// that outlived its block found its captured variables set to null
// (interp-vm-5).
//
// Each test names the engines that agree with the reference today, so that
// they keep agreeing. The others differ for their own reasons, which the
// audit lists per backend: the VM and the two code generators do not run
// most programs with struct methods and collection methods, and Cranelift
// has no block scopes (cranelift-5). `--jit` is left out because it falls
// back to the interpreter for these programs.

/// The interpreter alone.
const REFERENCE: &[Engine] = &[Engine::Interpreter];

/// The engines that keep block scopes apart.
const SCOPED: &[Engine] = &[Engine::Interpreter, Engine::Vm, Engine::Llvm];

/// Every engine.
const ALL: &[Engine] = &[
    Engine::Interpreter,
    Engine::Vm,
    Engine::CraneliftJit,
    Engine::CraneliftNative,
    Engine::Llvm,
];

/// Wraps statements into `fn main() { <body> }`.
fn main_of(body: &str) -> String {
    format!("fn main() {{\n{body}\n}}\n")
}

/// The counter used by the `&mut self` tests.
const COUNTER: &str = "struct C { n: i64 }\nimpl C {\n    fn inc(&mut self) {\n        self.n = self.n + 1\n    }\n    fn bump(&mut self) -> i64 {\n        self.n = self.n + 1\n        self.n - 1\n    }\n    fn twice(&mut self) {\n        self.inc()\n        self.inc()\n    }\n    fn bumped(self) -> i64 {\n        self.n = self.n + 1\n        self.n\n    }\n}\n";

// ── scope after break / continue (interp-vm-4) ────────────────────────────

#[test]
fn a_variable_shadowed_in_a_loop_body_is_restored_after_break() {
    let body = "    let x = 1\n    let mut i = 0\n    while i < 10 {\n        let x = i * 100\n        if i == 3 {\n            break\n        }\n        i = i + x - x + 1\n    }\n    println(x)";
    assert_engines_print("scope_break", &main_of(body), "1", SCOPED);
}

#[test]
fn a_variable_shadowed_in_a_loop_body_is_restored_after_continue() {
    let body = "    let x = 5\n    let mut i = 0\n    while i < 4 {\n        i = i + 1\n        let x = i * 1000\n        if x > 0 {\n            continue\n        }\n        i = i + 100\n    }\n    println(x)";
    assert_engines_print("scope_continue", &main_of(body), "5", SCOPED);
}

#[test]
fn a_variable_shadowed_in_a_loop_expression_is_restored_after_break() {
    let body = "    let x = 2\n    let mut i = 0\n    loop {\n        let x = 99\n        i = i + x\n        break\n    }\n    println(x + i)";
    assert_engines_print("scope_loop_break", &main_of(body), "101", SCOPED);
}

/// Each `continue` used to leave two scopes on the chain that every later
/// variable lookup walks: 20,000 iterations took 15 seconds and 80,000 did
/// not finish. The run is ended by the watchdog when that is still the case.
#[test]
fn a_loop_with_continue_does_not_slow_down_as_it_runs() {
    let body = "    let mut i = 0\n    let mut odd = 0\n    while i < 200000 {\n        i = i + 1\n        if i % 2 == 0 {\n            continue\n        }\n        odd = odd + 1\n    }\n    println(odd)";
    assert_engines_print("scope_continue_many", &main_of(body), "100000", ALL);
}

// ── closures that outlive their block (interp-vm-5) ───────────────────────
//
// The interpreter only. The bytecode VM refuses a closure that uses a
// variable of the function around it (V37 Phase 3.1, tests/vm_honesty.rs):
// it kept such variables in globals, which was right for these three
// programs and wrong as soon as two closures were alive at once.

#[test]
fn a_closure_returned_from_a_function_keeps_its_captured_local() {
    let source = "fn make() -> fn(i64) -> i64 {\n    let k = 7\n    let f = |n| n + k\n    f\n}\nfn main() {\n    let g = make()\n    println(g(1))\n}\n";
    assert_engines_print("closure_escapes_fn", source, "8", REFERENCE);
}

#[test]
fn a_closure_assigned_out_of_a_block_keeps_its_captured_local() {
    let body = "    let mut f = |n| n\n    if true {\n        let k = 10\n        f = |n| n + k\n    }\n    println(f(1))";
    assert_engines_print("closure_escapes_if", &main_of(body), "11", REFERENCE);
}

#[test]
fn a_closure_made_in_a_loop_body_keeps_the_local_of_its_iteration() {
    let body = "    let mut f = |n| n\n    let mut i = 0\n    while i < 3 {\n        let k = i * 10\n        if i == 1 {\n            f = |n| n + k\n        }\n        i = i + 1\n    }\n    println(f(1))";
    assert_engines_print("closure_escapes_loop", &main_of(body), "11", REFERENCE);
}

// ── assignment to a part of a variable (interp-vm-1) ──────────────────────

/// HONEST_AUDIT_V37, repro row 5, first half.
#[test]
fn assigning_to_an_element_of_a_nested_array_changes_the_array() {
    let body = "    let mut g = [[0, 0], [0, 0]]\n    g[1][1] = 5\n    println(g)";
    assert_engines_print(
        "place_nested_index",
        &main_of(body),
        "[[0, 0], [0, 5]]",
        REFERENCE,
    );
}

#[test]
fn assigning_to_a_field_of_a_nested_struct_changes_the_struct() {
    let source = "struct Inner { v: i64 }\nstruct Outer { inner: Inner, items: [i64] }\nfn main() {\n    let mut o = Outer { inner: Inner { v: 1 }, items: [1, 2, 3] }\n    o.inner.v = 42\n    o.items[0] = 99\n    println(o.inner.v)\n    println(o.items)\n}\n";
    assert_engines_print("place_nested_field", source, "42\n[99, 2, 3]", REFERENCE);
}

#[test]
fn assigning_to_a_field_of_an_array_element_changes_the_element() {
    let source = "struct P { v: i64 }\nfn main() {\n    let mut ps = [P { v: 1 }, P { v: 2 }]\n    ps[1].v = 7\n    println(ps[0].v)\n    println(ps[1].v)\n}\n";
    assert_engines_print("place_index_field", source, "1\n7", REFERENCE);
}

#[test]
fn compound_assignment_reaches_a_nested_part() {
    let source = "struct Inner { v: i64 }\nstruct Outer { inner: Inner }\nfn main() {\n    let mut g = [[1, 2], [3, 4]]\n    g[0][1] += 10\n    let mut o = Outer { inner: Inner { v: 6 } }\n    o.inner.v *= 7\n    println(g)\n    println(o.inner.v)\n}\n";
    assert_engines_print("place_compound", source, "[[1, 12], [3, 4]]\n42", REFERENCE);
}

#[test]
fn the_index_of_an_assignment_target_is_evaluated_once() {
    let source = format!(
        "{COUNTER}fn main() {{\n    let mut c = C {{ n: 0 }}\n    let mut xs = [0, 0, 0]\n    xs[c.bump()] = 7\n    println(xs)\n    println(c.n)\n}}\n"
    );
    assert_engines_print("place_index_once", &source, "[7, 0, 0]\n1", REFERENCE);
}

#[test]
fn assigning_past_the_end_of_a_nested_array_is_an_error() {
    let dir = Scratch::new("place_out_of_bounds");
    let body = "    let mut g = [[0, 0], [0, 0]]\n    g[1][2] = 5\n    println(g)";
    assert_rejects(
        Engine::Interpreter.name(),
        run(&dir, None, &main_of(body)),
        "RE010",
    );
}

/// The change would be lost: there is no variable to store it in.
#[test]
fn assigning_to_a_part_of_a_temporary_value_is_an_error() {
    let dir = Scratch::new("place_temporary");
    let source = "struct P { v: i64 }\nfn make() -> P {\n    P { v: 1 }\n}\nfn main() {\n    make().v = 5\n    println(1)\n}\n";
    assert_rejects(Engine::Interpreter.name(), run(&dir, None, source), "RE");
}

// ── methods that change their receiver (interp-vm-1) ──────────────────────

/// HONEST_AUDIT_V37, repro row 4.
#[test]
fn a_mut_self_method_changes_the_variable_it_is_called_on() {
    let source = format!(
        "{COUNTER}fn main() {{\n    let mut c = C {{ n: 0 }}\n    c.inc()\n    c.inc()\n    println(c.n)\n}}\n"
    );
    assert_engines_print("mut_self", &source, "2", REFERENCE);
}

#[test]
fn a_mut_self_method_returns_its_value_and_changes_the_receiver() {
    let source = format!(
        "{COUNTER}fn main() {{\n    let mut c = C {{ n: 5 }}\n    let before = c.bump()\n    println(before)\n    println(c.n)\n}}\n"
    );
    assert_engines_print("mut_self_value", &source, "5\n6", REFERENCE);
}

#[test]
fn a_mut_self_method_can_call_another_on_self() {
    let source = format!(
        "{COUNTER}fn main() {{\n    let mut c = C {{ n: 0 }}\n    c.twice()\n    println(c.n)\n}}\n"
    );
    assert_engines_print("mut_self_nested", &source, "2", REFERENCE);
}

#[test]
fn a_mut_self_method_changes_a_field_or_an_element_it_is_called_on() {
    let source = format!(
        "{COUNTER}struct W {{ counter: C }}\nfn main() {{\n    let mut w = W {{ counter: C {{ n: 0 }} }}\n    w.counter.inc()\n    let mut cs = [C {{ n: 0 }}, C {{ n: 10 }}]\n    cs[1].inc()\n    println(w.counter.n)\n    println(cs[0].n)\n    println(cs[1].n)\n}}\n"
    );
    assert_engines_print("mut_self_place", &source, "1\n0\n11", REFERENCE);
}

#[test]
fn a_mut_self_method_called_through_a_trait_object_changes_the_variable() {
    let source = "trait Counter {\n    fn inc(&mut self) -> void\n    fn get(&self) -> i64\n}\nstruct C { n: i64 }\nimpl Counter for C {\n    fn inc(&mut self) -> void {\n        self.n = self.n + 1\n    }\n    fn get(&self) -> i64 {\n        self.n\n    }\n}\nfn main() {\n    let mut c: dyn Counter = C { n: 0 }\n    c.inc()\n    c.inc()\n    println(c.get())\n}\n";
    assert_engines_print("mut_self_dyn", source, "2", REFERENCE);
}

/// There is no variable to store the change in: only the result is kept.
#[test]
fn a_mut_self_method_called_on_a_temporary_value_returns_its_result() {
    let source = format!(
        "{COUNTER}fn make() -> C {{\n    C {{ n: 5 }}\n}}\nfn main() {{\n    println(make().bump())\n}}\n"
    );
    assert_engines_print("mut_self_temporary", &source, "5", REFERENCE);
}

#[test]
fn a_method_that_takes_self_by_value_does_not_change_the_caller() {
    let source = format!(
        "{COUNTER}fn main() {{\n    let c = C {{ n: 0 }}\n    let d = c.clone().bumped()\n    println(c.n)\n    println(d)\n}}\n"
    );
    assert_engines_print("self_by_value", &source, "0\n1", REFERENCE);
}

// ── collection methods written as statements (interp-vm-3) ────────────────

/// HONEST_AUDIT_V37, repro row 5, second half.
#[test]
fn push_as_a_statement_appends_to_the_variable() {
    let body = "    let mut xs: [i64] = []\n    xs.push(1)\n    println(len(xs))";
    assert_engines_print("push_statement", &main_of(body), "1", REFERENCE);
}

#[test]
fn push_as_the_last_line_of_a_loop_body_appends_to_the_variable() {
    let body = "    let mut xs: [i64] = []\n    for i in 0..3 {\n        xs.push(i * 2)\n    }\n    println(xs)";
    assert_engines_print("push_loop_tail", &main_of(body), "[0, 2, 4]", REFERENCE);
}

#[test]
fn push_used_as_a_value_leaves_the_receiver_unchanged() {
    let body = "    let xs = [1, 2]\n    let ys = xs.push(3)\n    println(xs)\n    println(ys)";
    assert_engines_print("push_value", &main_of(body), "[1, 2]\n[1, 2, 3]", REFERENCE);
}

#[test]
fn assigning_the_result_of_push_back_still_appends_once() {
    let body =
        "    let mut xs = [1]\n    xs = xs.push(2)\n    xs = xs.push(3).push(4)\n    println(xs)";
    assert_engines_print("push_reassign", &main_of(body), "[1, 2, 3, 4]", REFERENCE);
}

#[test]
fn pop_removes_the_last_element_and_returns_it() {
    let body = "    let mut xs = [1, 2, 3]\n    let last = xs.pop()\n    println(last)\n    println(xs)\n    let mut sum = 0\n    while len(xs) > 0 {\n        sum = sum + xs.pop()\n    }\n    println(sum)\n    println(len(xs))";
    assert_engines_print("pop", &main_of(body), "3\n[1, 2]\n3\n0", REFERENCE);
}

#[test]
fn insert_remove_and_sort_as_statements_change_the_variable() {
    let body = "    let mut xs = [3, 1, 2]\n    xs.insert(1, 9)\n    println(xs)\n    xs.remove(0)\n    println(xs)\n    xs.sort()\n    println(xs)";
    assert_engines_print(
        "array_statements",
        &main_of(body),
        "[3, 9, 1, 2]\n[9, 1, 2]\n[1, 2, 9]",
        REFERENCE,
    );
}

#[test]
fn reverse_and_dedup_as_statements_change_the_variable() {
    let body = "    let mut xs = [1, 1, 2, 3, 3]\n    xs.dedup()\n    println(xs)\n    xs.reverse()\n    println(xs)";
    assert_engines_print(
        "array_statements_2",
        &main_of(body),
        "[1, 2, 3]\n[3, 2, 1]",
        REFERENCE,
    );
}

#[test]
fn push_on_an_element_of_an_array_of_arrays_changes_that_element() {
    let body = "    let mut g = [[1], [2]]\n    g[1].push(3)\n    println(g)";
    assert_engines_print("push_element", &main_of(body), "[[1], [2, 3]]", REFERENCE);
}

/// The documentation's example for the collection methods.
#[test]
fn the_documented_example_of_push_and_sort_holds() {
    let body = "    let mut xs: [i64] = []\n    xs.push(1)\n    println(xs)\n    let ys = xs.push(2)\n    println(ys)\n    println(xs)\n    xs = xs.push(3)\n    println(xs)\n    xs = xs.push(2)\n    println(xs.sort())\n    println(xs)";
    assert_engines_print(
        "push_documented",
        &main_of(body),
        "[1]\n[1, 2]\n[1]\n[1, 3]\n[1, 2, 3]\n[1, 3, 2]",
        REFERENCE,
    );
}

#[test]
fn sort_used_as_a_value_leaves_the_receiver_unchanged() {
    let body = "    let xs = [3, 1, 2]\n    println(xs.sort())\n    println(xs)";
    assert_engines_print(
        "sort_value",
        &main_of(body),
        "[1, 2, 3]\n[3, 1, 2]",
        REFERENCE,
    );
}

#[test]
fn map_insert_and_remove_as_statements_change_the_variable() {
    let body = "    let mut m = map_new()\n    m.insert(\"a\", 1)\n    m.insert(\"b\", 2)\n    println(len(m))\n    m.remove(\"a\")\n    println(len(m))";
    assert_engines_print("map_statements", &main_of(body), "2\n1", REFERENCE);
}

#[test]
fn push_on_a_field_inside_a_mut_self_method_reaches_the_caller() {
    let source = "struct Stack { items: [i64] }\nimpl Stack {\n    fn put(&mut self, v: i64) {\n        self.items.push(v)\n    }\n}\nfn main() {\n    let mut s = Stack { items: [] }\n    s.put(4)\n    s.put(5)\n    println(s.items)\n}\n";
    assert_engines_print("push_field_mut_self", source, "[4, 5]", REFERENCE);
}

#[test]
fn push_as_a_match_arm_of_a_match_statement_appends_to_the_variable() {
    let body = "    let mut xs: [i64] = []\n    let mut k = 0\n    while k < 3 {\n        match k {\n            1 => xs.push(k),\n            _ => {}\n        }\n        k = k + 1\n    }\n    println(xs)";
    assert_engines_print("push_match_arm", &main_of(body), "[1]", REFERENCE);
}

// ── appending in a loop is linear ─────────────────────────────────────────
//
// Appending one element used to copy the whole array: 20,000 appends took
// 7.6 seconds, and 200,000 would take about a hundred times that. The
// watchdog ends the run when that is still the case.

#[test]
fn appending_many_elements_with_push_statements_takes_linear_time() {
    let body = "    let mut xs: [i64] = []\n    let mut i = 0\n    while i < 200000 {\n        xs.push(i)\n        i = i + 1\n    }\n    println(len(xs))\n    println(xs[199999])";
    assert_engines_print(
        "push_statement_many",
        &main_of(body),
        "200000\n199999",
        REFERENCE,
    );
}

#[test]
fn appending_many_elements_by_assigning_the_result_back_takes_linear_time() {
    let body = "    let mut xs: [i64] = []\n    let mut i = 0\n    while i < 200000 {\n        xs = xs.push(i)\n        i = i + 1\n    }\n    println(len(xs))\n    println(xs[199999])";
    assert_engines_print(
        "push_reassign_many",
        &main_of(body),
        "200000\n199999",
        REFERENCE,
    );
}

#[test]
fn popping_every_element_of_a_long_array_takes_linear_time() {
    let body = "    let mut xs: [i64] = []\n    let mut i = 0\n    while i < 200000 {\n        xs.push(i)\n        i = i + 1\n    }\n    let mut sum = 0\n    while len(xs) > 0 {\n        sum = sum + xs.pop()\n    }\n    println(sum)";
    assert_engines_print("pop_many", &main_of(body), "19999900000", REFERENCE);
}

// ══ Analyzer: code that was never checked (HONEST_AUDIT_V37 Phase 0.6) ═════
//
// Four kinds of code passed `fj check` unseen and failed, or did the
// forbidden thing, at run time: the arguments of a macro call and the name
// of the macro (selfhost-stdlib-4), the operand of `?` (types-2), a file
// brought in with `use` (contexts-ownership-7), and functions under an
// annotated `impl`, `mod` or `trait` (frontend-5).

// ── macro calls (selfhost-stdlib-4) ───────────────────────────────────────

#[test]
fn an_unknown_macro_is_rejected() {
    assert_all_engines_reject(
        "macro_unknown",
        "fn main() {\n    let p = totally_bogus_macro!(1, 2)\n    println(p)\n}\n",
        "SE025",
    );
}

#[test]
fn an_undefined_name_in_a_macro_argument_is_rejected() {
    assert_all_engines_reject(
        "macro_arg_undefined_assert",
        "fn main() {\n    assert!(undefined_thing > 0)\n}\n",
        "SE001",
    );
    assert_all_engines_reject(
        "macro_arg_undefined_vec",
        "fn main() {\n    let v = vec![1, 2, no_such_var]\n    println(len(v))\n}\n",
        "SE001",
    );
}

#[test]
fn a_type_error_in_a_macro_argument_is_rejected() {
    assert_all_engines_reject(
        "macro_arg_type",
        "fn add(a: i64, b: i64) -> i64 {\n    a + b\n}\nfn main() {\n    assert_eq!(add(\"one\", 2), 3)\n}\n",
        "SE004",
    );
}

#[test]
fn the_context_rules_reach_into_macro_arguments() {
    assert_all_engines_reject(
        "macro_arg_kernel_tensor",
        "@kernel fn k() -> i64 {\n    let t = dbg!(zeros(2, 2))\n    0\n}\nfn main() {\n    println(k())\n}\n",
        "KE002",
    );
    assert_all_engines_reject(
        "macro_arg_kernel_heap",
        "@kernel fn k() -> i64 {\n    assert!(len(to_string(42)) > 0)\n    0\n}\nfn main() {\n    println(k())\n}\n",
        "KE001",
    );
}

#[test]
fn builtin_and_user_macros_still_work() {
    let source = "macro_rules! square { ($x:expr) => { $x * $x } }\nfn main() {\n    macro_rules! twice { ($x:expr) => { $x + $x } }\n    println(square!(5))\n    println(twice!(4))\n    let v = vec![1, 2]\n    println(len(v))\n    println(concat!(\"a\", \"b\"))\n    println(format!(\"{} {}\", 1, 2))\n    println(matches!(5, 5))\n    assert!(1 < 2)\n    assert_eq!(1, 1)\n    let d = dbg!(7)\n    println(d + line!())\n}\n";
    assert_engines_print(
        "macro_valid",
        source,
        "25\n8\n2\nab\n1 2\ntrue\n7",
        REFERENCE,
    );
}

// ── the operand of `?` (types-2) ──────────────────────────────────────────

#[test]
fn an_undefined_function_under_a_question_mark_is_rejected() {
    assert_all_engines_reject(
        "try_undefined",
        "fn main() {\n    let x = totally_undefined(1, 2)?\n    println(x)\n}\n",
        "SE00",
    );
}

#[test]
fn a_kernel_function_cannot_reach_device_code_through_a_question_mark() {
    assert_all_engines_reject(
        "try_context",
        "@device fn make() -> Result<i64, str> {\n    let t = zeros(2, 2)\n    Ok(4)\n}\n@kernel fn irq() -> Result<i64, str> {\n    let n = make()?\n    Ok(n)\n}\nfn main() {\n    println(irq())\n}\n",
        "KE003",
    );
}

#[test]
fn a_question_mark_on_a_result_still_works() {
    let source = "fn half(x: i64) -> Result<i64, str> {\n    if x % 2 == 0 {\n        Ok(x / 2)\n    } else {\n        Err(\"odd\")\n    }\n}\nfn quarter(x: i64) -> Result<i64, str> {\n    let h = half(x)?\n    half(h)\n}\nfn main() {\n    println(quarter(12))\n    println(quarter(6))\n}\n";
    assert_engines_print("try_valid", source, "Ok(3)\nErr(odd)", REFERENCE);
}

// ── annotations on impl, mod and trait (frontend-5) ───────────────────────

#[test]
fn a_context_annotation_on_an_impl_block_applies_to_its_methods() {
    assert_all_engines_reject(
        "annotation_impl",
        "struct K { n: i64 }\n@kernel impl K {\n    fn label(&self) -> str {\n        to_string(self.n)\n    }\n}\nfn main() {\n    let k = K { n: 1 }\n    println(k.label())\n}\n",
        "KE001",
    );
}

#[test]
fn a_context_annotation_on_a_module_applies_to_its_functions() {
    assert_all_engines_reject(
        "annotation_mod",
        "@kernel mod drv {\n    pub fn label(n: i64) -> str {\n        to_string(n)\n    }\n}\nfn main() {\n    println(drv::label(1))\n}\n",
        "KE001",
    );
}

#[test]
fn an_annotation_on_an_item_that_cannot_carry_it_is_rejected() {
    for (label, source) in [
        (
            "annotation_type",
            "@kernel type X = i64\nfn main() {\n    println(1)\n}\n",
        ),
        (
            "annotation_test_struct",
            "@test struct S { n: i64 }\nfn main() {\n    println(1)\n}\n",
        ),
        (
            "annotation_test_impl",
            "struct S { n: i64 }\n@test impl S {\n    fn f(&self) -> i64 { 1 }\n}\nfn main() {\n    println(1)\n}\n",
        ),
    ] {
        assert_all_engines_reject(label, source, "PE010");
    }
}

// ── files brought in with `use` (contexts-ownership-7) ────────────────────

/// Writes `files` into a scratch directory and runs `fj <command> <entry>`
/// from `cwd`, a path relative to that directory.
fn run_files(
    label: &str,
    files: &[(&str, &str)],
    command: &str,
    entry: &str,
    cwd: &str,
) -> common::Outcome {
    let dir = Scratch::new(label);
    for (name, source) in files {
        let path = dir.0.join(name);
        std::fs::create_dir_all(path.parent().expect("parent")).expect("mkdir");
        std::fs::write(&path, source).expect("write");
    }
    let entry = dir.0.join(entry);
    let from = Scratch(dir.0.join(cwd));
    std::fs::create_dir_all(&from.0).expect("mkdir cwd");
    let outcome = common::run_fj(&from, &[command, entry.to_str().expect("utf-8 path")]);
    std::mem::forget(from); // `dir` removes the tree
    outcome
}

/// HONEST_AUDIT_V37, repro row 13.
#[test]
fn an_error_in_an_imported_file_is_reported() {
    let files = [
        (
            "hlp.fj",
            "pub fn bad() -> i64 {\n    let x: i64 = \"oops\"\n    x\n}\n",
        ),
        ("m.fj", "use hlp\nfn main() {\n    println(1)\n}\n"),
    ];
    for command in ["check", "run"] {
        let outcome = run_files("import_error", &files, command, "m.fj", ".");
        common::assert_rejects(command, outcome, "SE004");
    }
    let outcome = run_files("import_error_named", &files, "check", "m.fj", ".");
    common::assert_rejects("check", outcome, "hlp.fj");
}

#[test]
fn a_context_violation_in_an_imported_file_is_reported() {
    let files = [
        (
            "drv.fj",
            "@kernel fn label(n: i64) -> str {\n    to_string(n)\n}\n",
        ),
        ("m.fj", "use drv\nfn main() {\n    println(label(5))\n}\n"),
    ];
    let outcome = run_files("import_context", &files, "check", "m.fj", ".");
    common::assert_rejects("check", outcome, "KE001");
}

#[test]
fn an_imported_file_that_does_not_parse_is_reported() {
    let files = [
        ("broken.fj", "pub fn f( -> i64 {\n    1\n}\n"),
        ("m.fj", "use broken\nfn main() {\n    println(1)\n}\n"),
    ];
    let outcome = run_files("import_parse", &files, "check", "m.fj", ".");
    common::assert_rejects("check", outcome, "broken.fj");
}

/// The file is looked up next to the file that imports it, as the
/// interpreter does, not in the directory `fj` was started from.
#[test]
fn an_imported_file_is_found_next_to_the_importing_file() {
    let files = [
        (
            "app/util.fj",
            "pub fn triple(x: i64) -> i64 {\n    x * 3\n}\n",
        ),
        (
            "app/m.fj",
            "use util\nfn main() {\n    println(triple(14))\n}\n",
        ),
        ("elsewhere/keep", ""),
    ];
    for cwd in ["app", "elsewhere"] {
        let outcome = run_files("import_valid", &files, "run", "app/m.fj", cwd);
        common::assert_prints(cwd, outcome, "42");
    }
    let bad = [
        (
            "app/util.fj",
            "pub fn triple(x: i64) -> i64 {\n    x * \"3\"\n}\n",
        ),
        (
            "app/m.fj",
            "use util\nfn main() {\n    println(triple(14))\n}\n",
        ),
        ("elsewhere/keep", ""),
    ];
    let outcome = run_files(
        "import_error_other_cwd",
        &bad,
        "check",
        "app/m.fj",
        "elsewhere",
    );
    common::assert_rejects("check from another directory", outcome, "SE004");
}

#[test]
fn two_files_that_import_each_other_do_not_hang() {
    let files = [
        ("a.fj", "use b\npub fn fa() -> i64 {\n    1\n}\n"),
        ("b.fj", "use a\npub fn fb() -> i64 {\n    2\n}\n"),
        ("m.fj", "use a\nfn main() {\n    println(fa())\n}\n"),
    ];
    let outcome = run_files("import_cycle", &files, "check", "m.fj", ".");
    assert!(
        matches!(outcome, common::Outcome::Exited { success: true, .. }),
        "{outcome:?}"
    );
}

// ══ References (HONEST_AUDIT_V37 Phase 0.7) ═══════════════════════════════
//
// `&x`, `&mut x` and `*r` passed the borrow checker and then ran in no
// engine: the interpreter stopped with a type error, the VM dropped the
// reference (a write through `&mut` was lost), and Cranelift and LLVM took
// `&x` for the value and `*r` for a load from that address, so checked code
// crashed (contexts-ownership-5, examples-docs-1). Until references exist,
// the analyzer says so.

/// The audit's example: this used to end in a segmentation fault under
/// `--native` and `--llvm`.
#[test]
fn taking_a_reference_is_rejected_until_references_exist() {
    assert_all_engines_reject(
        "reference_local",
        "fn main() {\n    let n = 5\n    let r = &n\n    println(*r)\n}\n",
        "SE027",
    );
}

#[test]
fn passing_a_mutable_reference_is_rejected_until_references_exist() {
    assert_all_engines_reject(
        "reference_mut_argument",
        "fn bump(x: &mut i64) {\n    *x = *x + 1\n}\nfn main() {\n    let mut n = 1\n    bump(&mut n)\n    println(n)\n}\n",
        "SE027",
    );
}

#[test]
fn dereferencing_a_reference_parameter_is_rejected_until_references_exist() {
    assert_all_engines_reject(
        "reference_deref_parameter",
        "fn first(xs: &[i64]) -> i64 {\n    let all = *xs\n    all[0]\n}\nfn main() {\n    println(1)\n}\n",
        "SE027",
    );
}

/// `&self` and `&mut self` are how methods are declared; they are not
/// reference expressions and keep working.
#[test]
fn methods_declared_with_self_references_still_work() {
    let source = "struct C { n: i64 }\nimpl C {\n    fn get(&self) -> i64 {\n        self.n\n    }\n    fn inc(&mut self) {\n        self.n = self.n + 1\n    }\n}\nfn main() {\n    let mut c = C { n: 1 }\n    c.inc()\n    println(c.get())\n    println(6 & 3)\n    println(6 * 3)\n}\n";
    assert_engines_print("reference_self_methods", source, "2\n2\n18", REFERENCE);
}
