//! Resource limits: input that is too deep or too large ends in an error.
//!
//! Deeply nested source, a huge range, a huge repeat count and endless
//! recursion used to end `fj` with a host stack overflow or a failed
//! allocation (exit status 134), or with all memory of the machine used up
//! (HONEST_AUDIT_V37 robustness-security-7, -9, interp-vm-7, -8, -9,
//! frontend-12). Each of them now ends in an error with a code.
//!
//! Every program runs in its own process under an address-space limit and a
//! watchdog (tests/common/mod.rs), so that a regression cannot take the
//! machine down.
//!
//! Run: cargo test --test resource_limits

mod common;

use common::{Engine, Outcome, Scratch, assert_prints, assert_rejects, run, run_fj};

/// Runs `fj <command> <file with source>` and returns the outcome.
fn fj_on(label: &str, command: &[&str], source: &str) -> Outcome {
    let dir = Scratch::new(label);
    let file = dir.0.join("program.fj");
    std::fs::write(&file, source).expect("write program");
    let mut args: Vec<&str> = command.to_vec();
    let path = file.to_str().expect("utf-8 path").to_string();
    args.push(&path);
    run_fj(&dir, &args)
}

/// `count` copies of `open`, then `middle`, then `count` copies of `close`.
fn nested(open: &str, middle: &str, close: &str, count: usize) -> String {
    format!("{}{middle}{}", open.repeat(count), close.repeat(count))
}

// ── nesting depth (robustness-security-7, frontend-12) ────────────────────

#[test]
fn deeply_nested_blocks_are_a_parse_error_not_a_crash() {
    let source = format!("fn main() {}\n", nested("{ ", "println(1)", " }", 5000));
    for command in [
        &["check"][..],
        &["run"],
        &["run", "--vm"],
        &["fmt"],
        &["dump-ast"],
    ] {
        let outcome = fj_on("deep_blocks", command, &source);
        assert_rejects(&format!("fj {command:?}"), outcome, "PE012");
    }
}

#[test]
fn deeply_nested_parentheses_are_a_parse_error_not_a_crash() {
    let source = format!(
        "fn main() {{\n    let x = {}\n}}\n",
        nested("(", "1", ")", 9000)
    );
    assert_rejects(
        "fj check",
        fj_on("deep_parens", &["check"], &source),
        "PE012",
    );
}

#[test]
fn a_very_long_operator_chain_is_a_parse_error_not_a_crash() {
    let source = format!("fn main() {{\n    let x = 1{}\n}}\n", " + 1".repeat(20000));
    assert_rejects(
        "fj check",
        fj_on("long_chain", &["check"], &source),
        "PE012",
    );
    let concat = format!(
        "fn main() {{\n    let s = \"a\"{}\n}}\n",
        " + \"a\"".repeat(20000)
    );
    assert_rejects(
        "fj check",
        fj_on("long_concat", &["check"], &concat),
        "PE012",
    );
}

#[test]
fn deeply_nested_functions_are_a_parse_error_not_a_crash() {
    let source = nested("fn f() { ", "let x = 1", " }", 3000);
    assert_rejects("fj check", fj_on("deep_fns", &["check"], &source), "PE012");
}

#[test]
fn deeply_nested_types_and_calls_are_a_parse_error_not_a_crash() {
    let ty = nested("[", "i64", "]", 5000);
    let source = format!("fn f(x: {ty}) -> i64 {{ 1 }}\nfn main() {{ println(1) }}\n");
    assert_rejects(
        "fj check",
        fj_on("deep_types", &["check"], &source),
        "PE012",
    );
    let calls = format!(
        "fn id(x: i64) -> i64 {{ x }}\nfn main() {{\n    println({})\n}}\n",
        nested("id(", "1", ")", 5000)
    );
    assert_rejects("fj check", fj_on("deep_calls", &["check"], &calls), "PE012");
}

/// Nesting that real programs have is far below the limit and keeps working.
#[test]
fn ordinary_nesting_still_works() {
    let chain = "1".to_string() + &" + 1".repeat(199);
    let blocks = nested("{ ", "println(7)", " }", 60);
    let source = format!(
        "fn main() {{\n    println({chain})\n    {blocks}\n    println({})\n}}\n",
        nested("(", "3", ")", 100)
    );
    let dir = Scratch::new("ordinary_nesting");
    for engine in [Engine::Interpreter, Engine::Vm] {
        assert_prints(
            engine.name(),
            run(&dir, engine.flag(), &source),
            "200\n7\n3",
        );
    }
}

// ── counted loops and huge requests (robustness-security-9, interp-vm-9) ──

/// `0..300000000` used to be built as an array before the loop started: 74 GB.
#[test]
fn a_loop_over_a_huge_range_does_not_build_the_range() {
    let source = "fn main() {\n    let mut seen = 0\n    for i in 0..300000000 {\n        seen = seen + i\n        if i == 3 {\n            break\n        }\n    }\n    println(seen)\n    let mut steps = 0\n    for i in 5..=7 {\n        steps = steps + i\n    }\n    println(steps)\n}\n";
    let dir = Scratch::new("lazy_range");
    assert_prints("interpreter", run(&dir, None, source), "6\n18");
}

#[test]
fn a_request_for_an_enormous_value_is_a_run_time_error_not_a_crash() {
    for (label, body) in [
        (
            "huge_range_value",
            "let r = 0..300000000000\n    println(len(r))",
        ),
        (
            "huge_array_repeat",
            "let a = [0; 100000000000]\n    println(len(a))",
        ),
        (
            "huge_string_repeat",
            "let s = \"abc\".repeat(100000000000)\n    println(len(s))",
        ),
    ] {
        let source = format!("fn main() {{\n    {body}\n}}\n");
        let dir = Scratch::new(label);
        assert_rejects(label, run(&dir, None, &source), "RE011");
    }
}

#[test]
fn a_negative_count_is_a_run_time_error_not_a_panic() {
    for (label, body) in [
        (
            "negative_array_repeat",
            "let n = 0 - 1\n    let a = [0; n]\n    println(len(a))",
        ),
        (
            "negative_string_repeat",
            "let n = 0 - 1\n    let s = \"ab\".repeat(n)\n    println(len(s))",
        ),
    ] {
        let source = format!("fn main() {{\n    {body}\n}}\n");
        let dir = Scratch::new(label);
        let outcome = run(&dir, None, &source);
        match &outcome {
            Outcome::Exited { stderr, .. } => {
                assert!(
                    !stderr.contains("panicked"),
                    "{label}: a Rust panic:\n{stderr}"
                );
            }
            Outcome::TimedOut => panic!("{label}: did not finish"),
        }
        assert_rejects(label, outcome, "RE0");
    }
}

#[test]
fn the_remainder_of_the_smallest_i64_by_minus_one_is_an_error_not_a_panic() {
    let source = "fn main() {\n    let m = -9223372036854775807 - 1\n    let d = 0 - 1\n    println(m % d)\n}\n";
    let dir = Scratch::new("min_rem");
    let outcome = run(&dir, None, source);
    if let Outcome::Exited { stderr, .. } = &outcome {
        assert!(!stderr.contains("panicked"), "a Rust panic:\n{stderr}");
    }
    assert_rejects("interpreter", outcome, "RE009");
}

// ── the bytecode VM (interp-vm-7) ─────────────────────────────────────────

#[test]
fn endless_recursion_ends_in_a_stack_overflow_error_on_both_engines() {
    let source =
        "fn down(n: i64) -> i64 {\n    down(n + 1)\n}\nfn main() {\n    println(down(0))\n}\n";
    let dir = Scratch::new("endless_recursion");
    for engine in [Engine::Interpreter, Engine::Vm] {
        assert_rejects(engine.name(), run(&dir, engine.flag(), source), "RE003");
    }
}

/// A debug build of `fj` stopped recursion at 64 calls and a release
/// build at 1,024, so the tests, which run a debug build, did not see
/// what a user runs. The limit is the same now on a thread that knows the
/// size of its stack, which is what the command line runs on.
#[test]
fn a_recursion_of_five_hundred_calls_runs() {
    let source = "fn depth(n: i64) -> i64 { if n == 0 { 0 } else { 1 + depth(n - 1) } }\nfn main() { println(depth(500)) }\n";
    let dir = Scratch::new("recursion_500");
    assert_prints("interpreter", run(&dir, None, source), "500");
}

#[test]
fn the_vm_says_that_it_is_experimental() {
    let dir = Scratch::new("vm_experimental");
    match run(&dir, Some("--vm"), "fn main() {\n    println(1)\n}\n") {
        Outcome::Exited {
            success: true,
            stdout,
            stderr,
        } => {
            assert_eq!(stdout.trim(), "1");
            assert!(stderr.contains("experimental"), "{stderr}");
        }
        other => panic!("{other:?}"),
    }
}

/// These constructs used to run away under `--vm`: a call of an `impl`
/// function without `self` used memory until the process died, `continue`
/// in a `for` loop never ended, and a loop label was ignored. The VM must
/// either run them correctly or refuse them.
#[test]
fn the_vm_runs_or_refuses_what_it_used_to_run_away_on() {
    for (label, source, expected) in [
        (
            "vm_impl_static",
            "struct A { n: i64 }\nimpl A {\n    fn one() -> i64 {\n        1\n    }\n}\nfn main() {\n    println(A::one())\n}\n",
            "1",
        ),
        (
            "vm_for_continue",
            "fn main() {\n    let mut s = 0\n    for i in 0..5 {\n        if i == 2 {\n            continue\n        }\n        s = s + i\n    }\n    println(s)\n}\n",
            "8",
        ),
        (
            "vm_label",
            "fn main() {\n    let mut n = 0\n    'outer: while n < 100 {\n        let mut k = 0\n        while k < 100 {\n            k = k + 1\n            n = n + 1\n            if k == 3 {\n                break 'outer\n            }\n        }\n    }\n    println(n)\n}\n",
            "3",
        ),
    ] {
        let dir = Scratch::new(label);
        match run(&dir, Some("--vm"), source) {
            Outcome::TimedOut => panic!("{label}: the VM ran away"),
            Outcome::Exited {
                success: true,
                stdout,
                ..
            } => assert_eq!(stdout.trim(), expected, "{label}: wrong output"),
            Outcome::Exited { stderr, .. } => {
                assert!(
                    stderr.contains("not supported by the bytecode VM"),
                    "{label}: failed without saying why:\n{stderr}"
                );
            }
        }
    }
}

/// A long loop under the VM does not grow: it used to keep a stack slot per
/// executed assignment, `let` and `for` turn (248 bytes each), so this
/// program needed over 200 MB.
#[test]
fn a_long_loop_under_the_vm_does_not_grow() {
    let source = "fn main() {\n    let mut total = 0\n    let mut i = 0\n    while i < 300000 {\n        let step = i % 7\n        total = total + step\n        i = i + 1\n    }\n    for k in 0..300000 {\n        total = total + 1\n    }\n    println(total)\n}\n";
    for command in [
        &["run", "--max-memory", "64"][..],
        &["run", "--vm", "--max-memory", "64"],
    ] {
        let outcome = fj_on("vm_long_loop", command, source);
        assert_prints(&format!("fj {command:?}"), outcome, "1199997");
    }
}

// ── the stack of the host (interp-vm-9) ───────────────────────────────────

/// Recursion from deep inside an expression uses up the stack of the host
/// long before the limit on the number of calls. That ended `fj` with "has
/// overflowed its stack" and exit status 134.
#[test]
fn recursion_from_deep_inside_an_expression_ends_in_re003_not_a_crash() {
    // The call is the innermost operand of a sum of 100 terms.
    let body = format!("down(n - 1){}", " + 1".repeat(100));
    let source = format!(
        "fn down(n: i64) -> i64 {{\n    if n == 0 {{\n        return 0\n    }}\n    {body}\n}}\nfn main() {{\n    println(down(900))\n}}\n"
    );
    assert_rejects(
        "fj run",
        fj_on("deep_recursion", &["run"], &source),
        "RE003",
    );
}

#[test]
fn recursion_that_fits_still_runs() {
    let source = "fn down(n: i64) -> i64 {\n    if n == 0 {\n        return 0\n    }\n    down(n - 1) + 1 + 1 + 1\n}\nfn main() {\n    println(down(20))\n}\n";
    assert_prints("fj run", fj_on("shallow_recursion", &["run"], source), "60");
}

// ── values nested thousands of levels deep (robustness-security-8) ────────

/// A list built from an enum is as deep as it is long. Copying and dropping
/// it recursed once per node on the stack of the host: 4,000 nodes ended
/// `fj` with "has overflowed its stack", and building the list took time
/// that grew with the square of its length.
const DEEP_LIST: &str = "enum L { Nil, Cons(i64, L) }
fn build(n: i64) -> L {
    let mut l = L::Nil
    let mut i = 0
    while i < n {
        l = L::Cons(i, l)
        i = i + 1
    }
    l
}
fn sum(l: L) -> i64 {
    let mut cur = l
    let mut total = 0
    let mut going = true
    while going {
        match cur {
            L::Cons(h, t) => {
                total = total + h
                cur = t
            },
            L::Nil => { going = false },
        }
    }
    total
}
";

#[test]
fn a_list_of_a_hundred_thousand_nodes_is_built_walked_and_dropped() {
    let source = format!(
        "{DEEP_LIST}fn main() {{\n    let l = build(100000)\n    println(\"built\")\n    println(sum(l))\n}}\n"
    );
    assert_prints(
        "fj run",
        fj_on("deep_list", &["run"], &source),
        "built\n4999950000",
    );
}

#[test]
fn deep_lists_are_compared_and_printed_without_a_crash() {
    let source = format!(
        "{DEEP_LIST}fn main() {{\n    let a = build(20000)\n    let b = build(20000)\n    println(a == b)\n    println(a == build(19999))\n    println(len(to_string(build(5000))))\n    println(build(3))\n}}\n"
    );
    // 5,000 nodes print as `Cons((4999, ` ... `Nil` and 10,000 closing
    // parentheses: 8 characters and the digits of the number per node
    // (18,890 digits in all), 3 for `Nil`: 40,000 + 18,890 + 3 + 10,000.
    assert_prints(
        "fj run",
        fj_on("deep_list_eq", &["run"], &source),
        "true\nfalse\n68893\nCons((2, Cons((1, Cons((0, Nil))))))",
    );
}

/// The same for a chain of structs linked through `Option`. (Arrays and
/// tuples cannot nest without end in a typed program; maps inside maps are
/// tested on the values themselves, in src/interpreter/value_deep.rs.)
#[test]
fn a_chain_of_a_hundred_thousand_structs_is_built_and_dropped() {
    let source = "struct Node { v: i64, next: Option<Node> }
fn main() {
    let mut head = Node { v: 0, next: None }
    let mut i = 1
    while i < 100000 {
        head = Node { v: i, next: Some(head) }
        i = i + 1
    }
    println(head.v)
}
";
    assert_prints("fj run", fj_on("deep_structs", &["run"], source), "99999");
}

// ── other requests for a huge value (robustness-security-9) ───────────────

#[test]
fn a_huge_tensor_or_key_is_a_run_time_error_not_a_crash() {
    for (label, source) in [
        ("huge_tensor", "let t = zeros(100000, 100000)\nprintln(1)\n"),
        (
            "huge_tensor_overflow",
            "let t = zeros(3037000500, 3037000500)\nprintln(1)\n",
        ),
        (
            "huge_key",
            "let k = hkdf_sha256(\"00\", \"00\", \"x\", 100000000000)\nprintln(len(k))\n",
        ),
    ] {
        assert_rejects(label, fj_on(label, &["run"], source), "RE011");
    }
}

// ── builtins given nonsense (robustness-security-6) ───────────────────────

/// Arguments that a builtin cannot work with are a run-time error. Each of
/// these ended the interpreter with a Rust panic ("thread ... panicked at
/// src/..."): a slice in the middle of a character, an address check that
/// wrapped around, a division by zero, a length cast from a negative
/// number.
#[test]
fn a_builtin_given_nonsense_reports_an_error_not_a_rust_panic() {
    for (label, source) in [
        ("hex_non_ascii", "println(hex_decode_str(\"a\u{e9}1\"))\n"),
        (
            "ed25519_non_ascii",
            "println(ed25519_verify(\"a\u{e9}1a\u{e9}1\", \"msg\", \"00\"))\n",
        ),
        (
            "mem_read_negative",
            "@kernel fn k() -> i64 { mem_read_u32(-1) }\nprintln(k())\n",
        ),
        ("attention_zero", "let f = attention\nlet r = f(0, 0)\n"),
        (
            "attention_smallest",
            "let f = attention\nlet r = f(-9223372036854775807 - 1, -1)\n",
        ),
        (
            "rl_agent_smallest",
            "let f = rl_agent_create\nlet r = f(-9223372036854775807 - 1, -1)\n",
        ),
        (
            "diffusion_negative",
            "let f = diffusion_create\nlet r = f(-1)\n",
        ),
    ] {
        match fj_on(label, &["run"], source) {
            Outcome::TimedOut => panic!("{label}: did not end"),
            Outcome::Exited {
                success,
                stdout,
                stderr,
            } => {
                assert!(
                    !stderr.contains("panicked at"),
                    "{label}: a Rust panic:\n{stderr}"
                );
                // Some of these builtins answer bad input with an empty
                // result; the others must say what was wrong.
                assert!(
                    success || stderr.contains("RE0") || stdout.contains("RE0"),
                    "{label}: failed without a run-time error code.\nstdout: {stdout}\nstderr: {stderr}"
                );
            }
        }
    }
}

// ── long source lines in diagnostics ──────────────────────────────────────

/// A diagnostic shows the part of the line around the error, not all of
/// it. A generated line of 60,000 characters used to be echoed whole, with
/// a second line of that length to underline one word in it.
#[test]
fn a_diagnostic_on_a_very_long_line_shows_a_window_of_it() {
    let source = format!(
        "fn main() {{\n    let a = [{}oops, 2]\n    println(len(a))\n}}\n",
        "1, ".repeat(20_000)
    );
    match fj_on("long_line", &["check"], &source) {
        Outcome::Exited {
            success: false,
            stderr,
            ..
        } => {
            assert!(
                stderr.contains("SE001"),
                "{}",
                &stderr[..stderr.len().min(400)]
            );
            assert!(stderr.contains("oops"), "the window must contain the word");
            assert!(
                stderr.len() < 4_000,
                "the diagnostic is {} bytes long",
                stderr.len()
            );
        }
        other => panic!("{other:?}"),
    }
}

// ── the memory ceiling ────────────────────────────────────────────────────

/// A program that keeps allocating ends in an error when it reaches the
/// ceiling given with `--max-memory`, on both engines.
#[test]
fn a_program_that_exceeds_the_memory_ceiling_ends_in_an_error() {
    let source = "fn main() {\n    let mut s = \"x\"\n    let mut i = 0\n    while i < 40 {\n        s = s + s\n        i = i + 1\n    }\n    println(len(s))\n}\n";
    for mode in [None, Some("--vm")] {
        let dir = Scratch::new("memory_ceiling");
        let file = dir.0.join("program.fj");
        std::fs::write(&file, source).expect("write program");
        let mut args = vec!["run", "--max-memory", "64"];
        args.extend(mode);
        args.push(file.to_str().expect("utf-8 path"));
        assert_rejects(&format!("fj {args:?}"), run_fj(&dir, &args), "RE012");
    }
}

#[test]
fn a_program_within_the_memory_ceiling_runs() {
    let dir = Scratch::new("memory_ceiling_ok");
    let file = dir.0.join("program.fj");
    std::fs::write(
        &file,
        "fn main() {\n    let xs = [0; 1000]\n    println(len(xs))\n}\n",
    )
    .expect("write program");
    let outcome = run_fj(
        &dir,
        &[
            "run",
            "--max-memory",
            "256",
            file.to_str().expect("utf-8 path"),
        ],
    );
    assert_prints("fj run --max-memory 256", outcome, "1000");
}
