//! The bytecode VM prints what the interpreter prints, or says no.
//!
//! `fj run --vm` is experimental: it runs a subset of the language. Before
//! HONEST_AUDIT_V37 Phase 0.9 it compiled what it did not understand into
//! something else: a cast did nothing, a `match` on a tuple took the `_`
//! arm, `[v; n]` had one element, a call at the top level ended the program
//! without output, an overflowing sum wrapped, `i64::MIN / -1` was a Rust
//! panic. The exit status was 0 in most of these cases.
//!
//! The rule tested here, with the interpreter as the reference:
//!
//! - a program in [`RUNS`] prints the same under the VM;
//! - a program in [`RUNS_OR_REFUSES`] prints the same, or the VM ends with
//!   a failing status and says why ("not supported by the bytecode VM", or
//!   a run-time error code). It never prints something else;
//! - a program in [`FAILS`] ends in the same run-time error on both.
//!
//! No program may time out or end in a Rust panic.
//!
//! Run: cargo test --test vm_honesty

mod common;

use common::{Outcome, Scratch, run};

/// Programs that the VM runs: it must print what the interpreter prints.
const RUNS: &[(&str, &str)] = &[
    (
        "pipe",
        r#"fn double(x: i64) -> i64 { x * 2 }
fn main() {
    println(5 |> double)
}
"#,
    ),
    (
        "for_inclusive",
        r#"fn main() {
    let mut s = 0
    for i in 1..=4 {
        s = s + i
    }
    println(s)
}
"#,
    ),
    (
        "compound_local",
        r#"fn main() {
    let mut n = 1
    n += 5
    n *= 2
    n -= 1
    println(n)
}
"#,
    ),
    (
        "closure_arg",
        r#"fn apply(f: fn(i64) -> i64, v: i64) -> i64 {
    f(v)
}
fn main() {
    println(apply(|x: i64| x * 3, 4))
}
"#,
    ),
    (
        "closure_capture",
        r#"fn main() {
    let base = 10
    let add = |x: i64| x + base
    println(add(5))
}
"#,
    ),
    (
        "nested_loops",
        r#"fn main() {
    let mut total = 0
    for i in 0..4 {
        let mut j = 0
        while j < 3 {
            let step = i * j
            total = total + step
            j = j + 1
        }
    }
    println(total)
}
"#,
    ),
    (
        "shadow",
        r#"fn main() {
    let x = 1
    {
        let x = 2
        println(x)
    }
    println(x)
    let y = 3
    println(x + y)
}
"#,
    ),
    (
        "bits",
        r#"fn main() {
    println(6 & 3)
    println(6 | 3)
    println(6 ^ 3)
    println(1 << 4)
    println(-17 % 5)
    println(2 ** 10)
    println(7 / 2)
}
"#,
    ),
    (
        "static_item",
        r#"static mut COUNT: i64 = 0
fn main() {
    COUNT = COUNT + 2
    println(COUNT)
}
"#,
    ),
    (
        "array_ops",
        r#"fn main() {
    let a = [1, 2, 3]
    println(len(a))
    println(a[2])
    println(a)
}
"#,
    ),
    (
        "float",
        r#"fn main() {
    println(1.5 + 2.25)
    println(7.0 / 2.0)
    println(3 > 2)
}
"#,
    ),
    (
        "struct_print",
        r#"struct P { x: i64, y: i64 }
fn main() {
    let p = P { x: 1, y: 2 }
    println(p.x + p.y)
}
"#,
    ),
    (
        "loop_value",
        r#"fn main() {
    let mut n = 0
    let v = loop {
        n = n + 1
        if n == 4 {
            break n * 10
        }
    }
    println(v)
}
"#,
    ),
    (
        "match_bind",
        r#"fn main() {
    let n = 2
    let twice = match n {
        other => other * 2,
    }
    println(twice)
    println(n)
}
"#,
    ),
    (
        "const_item",
        r#"const LIMIT: i64 = 40
fn main() {
    println(LIMIT + 2)
}
"#,
    ),
    (
        "strings",
        r#"fn main() {
    let s = "ab" + "cd"
    println(len(s))
    println(s == "abcd")
    println(s)
}
"#,
    ),
    (
        "while_break",
        r#"fn main() {
    let mut n = 0
    while true {
        n = n + 1
        if n == 4 {
            break
        }
    }
    println(n)
}
"#,
    ),
    (
        "fib",
        r#"fn fib(n: i64) -> i64 {
    if n < 2 { n } else { fib(n - 1) + fib(n - 2) }
}
fn main() {
    println(fib(15))
}
"#,
    ),
    (
        "top_level_loop",
        r#"let mut s = 0
for i in 0..4 {
    s = s + i
}
println(s)
let mut k = 0
while k < 3 {
    k = k + 1
}
println(k)
"#,
    ),
    (
        "if_expr",
        r#"fn main() {
    let a = 3
    let m = if a > 2 { a * 2 } else { 0 }
    println(m)
}
"#,
    ),
    (
        "for_array",
        r#"fn main() {
    let mut s = 0
    for v in [3, 4, 5] {
        if v == 4 {
            continue
        }
        s = s + v
    }
    println(s)
}
"#,
    ),
    (
        "early_return",
        r#"fn find(limit: i64) -> i64 {
    let mut i = 0
    while i < 100 {
        let sq = i * i
        if sq > limit {
            return i
        }
        i = i + 1
    }
    -1
}
fn main() {
    println(find(50))
}
"#,
    ),
    (
        "logic",
        r#"fn t() -> bool { println("t")
    true }
fn main() {
    println(false && t())
    println(true || t())
    println(!true)
}
"#,
    ),
    (
        "match_literal",
        r#"fn main() {
    let n = 2
    let label = match n {
        1 => "one",
        2 => "two",
        _ => "many",
    }
    println(label)
}
"#,
    ),
    (
        "while_let_val",
        r#"fn main() {
    let mut i = 0
    let mut acc = ""
    while i < 3 {
        let piece = "x"
        acc = acc + piece
        i = i + 1
    }
    println(acc)
}
"#,
    ),
    (
        "top_level_call",
        r#"fn f(x: i64) -> i64 { x + 1 }
let y = f(1)
println(y)
println(f(y))
"#,
    ),
    (
        "let_in_expr",
        r#"fn id(a: i64, b: i64) -> i64 { a * 100 + b }
fn main() {
    let y = id(7, { let t = 2
        t + 1 })
    println(y)
}
"#,
    ),
    (
        "tuple_field",
        r#"fn main() {
    let t = (4, 9)
    println(t.1 - t.0)
}
"#,
    ),
    (
        "generic_fn",
        r#"fn first<T>(a: T, b: T) -> T { a }
fn main() {
    println(first(4, 5))
}
"#,
    ),
    (
        "let_in_operand",
        r#"fn main() {
    let y = 1 + {
        let t = 2
        t
    }
    println(y)
}
"#,
    ),
    (
        "break_in_call",
        r#"fn pick(a: i64, b: i64) -> i64 { a + b }
fn main() {
    let mut n = 0
    let mut total = 0
    while n < 5 {
        n = n + 1
        total = total + pick(n, if n == 3 { 100 } else { 1 })
    }
    println(total)
}
"#,
    ),
];

/// Programs with a construct that the VM may not support: it prints what
/// the interpreter prints, or it fails and says why.
const RUNS_OR_REFUSES: &[(&str, &str)] = &[
    (
        "cast",
        r#"fn main() {
    let n = 7
    println(n as f64 / 2.0)
}
"#,
    ),
    (
        "try_op",
        r#"fn half(n: i64) -> Result<i64, str> {
    if n % 2 == 0 { Ok(n / 2) } else { Err("odd") }
}
fn twice(n: i64) -> Result<i64, str> {
    let h = half(n)?
    Ok(h + 100)
}
fn main() {
    match twice(3) {
        Ok(v) => println(v),
        Err(e) => println(e),
    }
}
"#,
    ),
    (
        "range_value",
        r#"fn main() {
    let r = 0..3
    println(len(r))
}
"#,
    ),
    (
        "repeat_var",
        r#"fn main() {
    let n = 3
    let a = [7; n]
    println(len(a))
}
"#,
    ),
    (
        "method_array",
        r#"fn main() {
    let a = [1, 2, 3]
    println(a.len())
}
"#,
    ),
    (
        "method_str",
        r#"fn main() {
    let s = "abc"
    println(s.to_upper())
}
"#,
    ),
    (
        "method_self",
        r#"struct P { x: i64 }
impl P {
    fn get(self) -> i64 {
        self.x + 1
    }
}
fn main() {
    let p = P { x: 4 }
    println(p.get())
}
"#,
    ),
    (
        "match_enum",
        r#"enum Shape { Circle(i64), Rect(i64, i64) }
fn area(s: Shape) -> i64 {
    match s {
        Shape::Circle(r) => r * r * 3,
        Shape::Rect(w, h) => w * h,
    }
}
fn main() {
    println(area(Shape::Rect(3, 4)))
}
"#,
    ),
    (
        "match_option",
        r#"fn main() {
    let v = Some(5)
    match v {
        Some(x) => println(x + 1),
        None => println(0),
    }
}
"#,
    ),
    (
        "match_guard",
        r#"fn main() {
    let n = 7
    let label = match n {
        x if x > 5 => "big",
        _ => "small",
    }
    println(label)
}
"#,
    ),
    (
        "match_tuple",
        r#"fn main() {
    let t = (1, 2)
    match t {
        (1, b) => println(b + 10),
        _ => println(0),
    }
}
"#,
    ),
    (
        "field_assign",
        r#"struct P { x: i64 }
fn main() {
    let mut p = P { x: 1 }
    p.x = 5
    println(p.x)
}
"#,
    ),
    (
        "index_assign",
        r#"fn main() {
    let mut a = [1, 2, 3]
    a[1] = 5
    println(a[1])
}
"#,
    ),
    (
        "compound_field",
        r#"struct P { x: i64 }
fn main() {
    let mut p = P { x: 1 }
    p.x += 5
    println(p.x)
}
"#,
    ),
    (
        "compound_index",
        r#"fn main() {
    let mut a = [1, 2, 3]
    a[1] += 5
    println(a[1])
}
"#,
    ),
    (
        "mod_fn",
        r#"mod m {
    pub fn two() -> i64 { 2 }
}
fn main() {
    println(m::two())
}
"#,
    ),
    (
        "enum_unit",
        r#"enum Color { Red, Green }
fn main() {
    let c = Color::Green
    match c {
        Color::Red => println(1),
        Color::Green => println(2),
    }
}
"#,
    ),
    (
        "trait_impl",
        r#"trait Speak {
    fn speak(self) -> i64
}
struct D { n: i64 }
impl Speak for D {
    fn speak(self) -> i64 {
        self.n
    }
}
fn main() {
    let d = D { n: 9 }
    println(d.speak())
}
"#,
    ),
    (
        "nested_fn",
        r#"fn main() {
    fn inner(x: i64) -> i64 { x + 1 }
    println(inner(1))
}
"#,
    ),
    (
        "match_guard_miss",
        r#"fn main() {
    let n = 3
    let label = match n {
        x if x > 5 => "big",
        _ => "small",
    }
    println(label)
}
"#,
    ),
    (
        "cast_truncates",
        r#"fn main() {
    let f = 3.7
    println(f as i64)
}
"#,
    ),
];

/// Programs that end in a run-time error.
const FAILS: &[(&str, &str)] = &[
    (
        "div_zero",
        r#"fn main() {
    let z = 0
    println(10 / z)
}
"#,
    ),
    (
        "min_div",
        r#"fn main() {
    let m = -9223372036854775807 - 1
    let d = -1
    println(m / d)
}
"#,
    ),
    (
        "min_rem",
        r#"fn main() {
    let m = -9223372036854775807 - 1
    let d = -1
    println(m % d)
}
"#,
    ),
    (
        "overflow",
        r#"fn main() {
    let m = 9223372036854775807
    println(m + 1)
}
"#,
    ),
    (
        "index_oob",
        r#"fn main() {
    let a = [1, 2, 3]
    let i = 7
    println(a[i])
}
"#,
    ),
];

/// The first run-time error code (`RE` and three digits) in `text`.
fn run_time_code(text: &str) -> Option<&str> {
    let at = text.match_indices("RE").map(|(at, _)| at).find(|&at| {
        text[at + 2..].len() >= 3 && text[at + 2..at + 5].bytes().all(|b| b.is_ascii_digit())
    })?;
    Some(&text[at..at + 5])
}

/// What the interpreter prints for `source`; the program must run.
fn reference(label: &str, dir: &Scratch, source: &str) -> String {
    match run(dir, None, source) {
        Outcome::Exited {
            success: true,
            stdout,
            ..
        } => stdout,
        other => panic!("{label}: the interpreter must run this program: {other:?}"),
    }
}

/// How the VM ended, after the checks that hold for every program.
enum Vm {
    Printed(String),
    Failed(String),
}

fn vm(label: &str, dir: &Scratch, source: &str) -> Vm {
    match run(dir, Some("--vm"), source) {
        Outcome::TimedOut => panic!("{label}: the VM ran away"),
        Outcome::Exited {
            success,
            stdout,
            stderr,
        } => {
            assert!(
                !stderr.contains("panicked"),
                "{label}: the VM ended in a Rust panic:\n{stderr}"
            );
            if success {
                Vm::Printed(stdout)
            } else {
                Vm::Failed(format!("{stdout}{stderr}"))
            }
        }
    }
}

#[test]
fn the_vm_prints_what_the_interpreter_prints() {
    for (label, source) in RUNS {
        let dir = Scratch::new(&format!("vm_runs_{label}"));
        let expected = reference(label, &dir, source);
        match vm(label, &dir, source) {
            Vm::Printed(stdout) => assert_eq!(stdout, expected, "{label}: wrong output"),
            Vm::Failed(why) => panic!("{label}: the VM must run this program:\n{why}"),
        }
    }
}

#[test]
fn the_vm_never_prints_something_else() {
    for (label, source) in RUNS_OR_REFUSES {
        let dir = Scratch::new(&format!("vm_refuses_{label}"));
        let expected = reference(label, &dir, source);
        match vm(label, &dir, source) {
            Vm::Printed(stdout) => assert_eq!(stdout, expected, "{label}: wrong output"),
            Vm::Failed(why) => assert!(
                why.contains("not supported by the bytecode VM") || run_time_code(&why).is_some(),
                "{label}: the VM failed without saying why:\n{why}"
            ),
        }
    }
}

#[test]
fn a_run_time_error_is_the_same_error_under_the_vm() {
    for (label, source) in FAILS {
        let dir = Scratch::new(&format!("vm_fails_{label}"));
        let expected = match run(&dir, None, source) {
            Outcome::Exited {
                success: false,
                stdout,
                stderr,
            } => run_time_code(&format!("{stdout}{stderr}"))
                .unwrap_or_else(|| panic!("{label}: no run-time error code:\n{stderr}"))
                .to_string(),
            other => panic!("{label}: the interpreter must fail: {other:?}"),
        };
        match vm(label, &dir, source) {
            Vm::Printed(stdout) => {
                panic!("{label}: the VM printed {stdout:?}; expected {expected}")
            }
            Vm::Failed(why) => assert_eq!(
                run_time_code(&why),
                Some(expected.as_str()),
                "{label}: another error:\n{why}"
            ),
        }
    }
}
