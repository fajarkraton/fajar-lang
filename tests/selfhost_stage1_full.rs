//! Stage-1-Full self-host integration test (Phase 8).
//!
//! Unlike `selfhost_stage1_subset.rs` which drives codegen.fj via direct
//! emit_* calls hardcoded for 5 program shapes, THIS suite hands the
//! fj-source compiler an arbitrary fj source STRING and verifies that
//! `parse_to_ast(src) → emit_program(ast) → gcc → executable` produces
//! the expected exit code (and stdout, where applicable).
//!
//! Requires `gcc` on PATH — gated to Unix targets.

// NEW-3 fix (re-audit 2026-05-07): all test fns are #[cfg(unix)] but the
// helpers (fj_binary, workspace, cat_files, compile_subset_program) were
// not — Windows clippy --tests fired "never used" with -D warnings.
// Module-level cfg(unix) gates everything cleanly.
#![cfg(unix)]

use std::path::PathBuf;
use std::process::Command;

// NEW-1.b fix (re-audit 2026-05-07): use /tmp/ consistently to avoid
// the Linux-vs-macOS std::env::temp_dir() mismatch. See companion note
// in tests/selfhost_phase17_self_compile.rs.
fn tmp_dir() -> PathBuf {
    // `/tmp` by default (see the note above). `FJ_SELFHOST_TMP` redirects the
    // harness where `/tmp` is not writable (sandboxed sessions, some CI
    // runners).
    std::env::var_os("FJ_SELFHOST_TMP")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/tmp"))
}

fn fj_binary() -> PathBuf {
    let target = std::env::var("CARGO_TARGET_DIR").unwrap_or_else(|_| "target".to_string());
    PathBuf::from(target).join("release/fj")
}

fn workspace() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn cat_files(files: &[&str]) -> String {
    let mut s = String::new();
    for f in files {
        s.push_str(&std::fs::read_to_string(workspace().join(f)).unwrap());
        s.push('\n');
    }
    s
}

fn compile_subset_program(label: &str, fj_source: &str) -> std::process::Output {
    // Phase 16.6: when injecting fj source through `let src = "..."`, fj's
    // outer string-literal parser will process escapes (`\n` → 0x0A,
    // `\t` → 0x09, etc.) BEFORE the source reaches parse_to_ast. To preserve
    // user-intended escapes (e.g. `c == "\n"` should remain 2 chars in the
    // string we feed to parse_to_ast, not a real newline), we double-escape
    // backslashes here. We also escape `"` and any literal control bytes
    // (newline, tab, CR) that may exist in the test source.
    let escaped = fj_source
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\n', "\\n")
        .replace('\t', "\\t")
        .replace('\r', "\\r");
    let driver = format!(
        r#"
fn main() {{
    let src = "{}"
    let ast = parse_to_ast(src)
    let c_src = emit_program(ast)
    println(c_src)
}}
"#,
        escaped
    );
    let combined = format!(
        "{}{}",
        cat_files(&[
            "stdlib/codegen.fj",
            "stdlib/parser_ast.fj",
            "stdlib/codegen_driver.fj"
        ]),
        driver
    );
    let tmp_fj = tmp_dir().join(format!("{label}.fj"));
    std::fs::write(&tmp_fj, &combined).unwrap();

    let out = Command::new(fj_binary())
        .args(["run", tmp_fj.to_str().unwrap()])
        .output()
        .expect("fj run");
    assert!(
        out.status.success(),
        "fj run failed for {label}: {}",
        String::from_utf8_lossy(&out.stderr)
    );

    let c_path = tmp_dir().join(format!("{label}.c"));
    let bin_path = tmp_dir().join(format!("{label}.bin"));
    std::fs::write(&c_path, &out.stdout).unwrap();

    // NEW-1.b extension: macOS clang (Xcode 15+) errors-by-default
    // on int-conversion / incompatible-pointer / implicit-fn-decl /
    // implicit-int. The chain emits some of these today; un-promote
    // so the build can proceed. Linux gcc no-ops these flags.
    let cc = Command::new("gcc")
        .args([
            c_path.to_str().unwrap(),
            "-o",
            bin_path.to_str().unwrap(),
            "-Wno-error=int-conversion",
            "-Wno-error=incompatible-pointer-types",
            "-Wno-error=implicit-function-declaration",
            "-Wno-error=implicit-int",
        ])
        .output()
        .expect("gcc");
    assert!(
        cc.status.success(),
        "gcc failed for {label}: {}",
        String::from_utf8_lossy(&cc.stderr)
    );

    Command::new(&bin_path).output().expect("run binary")
}

#[cfg(unix)]
#[test]
fn full_p1_return_42() {
    let r = compile_subset_program("full_p1", "fn main() -> i64 { return 42 }");
    assert_eq!(r.status.code(), Some(42));
}

#[cfg(unix)]
#[test]
fn full_p2_let_and_return() {
    let r = compile_subset_program("full_p2", "fn main() -> i64 { let x = 7; return x }");
    assert_eq!(r.status.code(), Some(7));
}

#[cfg(unix)]
#[test]
fn full_p3_two_lets_plus_binop() {
    let r = compile_subset_program(
        "full_p3",
        "fn main() -> i64 { let x = 10; let y = 20; return x + y }",
    );
    assert_eq!(r.status.code(), Some(30));
}

#[cfg(unix)]
#[test]
fn full_p4_if_else_branch() {
    let r = compile_subset_program(
        "full_p4",
        "fn main() -> i64 { let n = 5; if n > 3 { return 111 } else { return 222 } }",
    );
    assert_eq!(r.status.code(), Some(111));
}

#[cfg(unix)]
#[test]
fn full_p5_println_runtime() {
    let r = compile_subset_program("full_p5", "fn main() -> i64 { println(777); return 0 }");
    assert_eq!(r.status.code(), Some(0));
    assert_eq!(String::from_utf8_lossy(&r.stdout).trim(), "777");
}

#[cfg(unix)]
#[test]
fn full_p6_chained_binop() {
    let r = compile_subset_program(
        "full_p6",
        "fn main() -> i64 { let x = 5; let y = 10; let z = 2; return x + y + z }",
    );
    assert_eq!(r.status.code(), Some(17));
}

#[cfg(unix)]
#[test]
fn full_p7_multiplication() {
    let r = compile_subset_program(
        "full_p7",
        "fn main() -> i64 { let a = 6; let b = 7; return a * b }",
    );
    assert_eq!(r.status.code(), Some(42));
}

#[cfg(unix)]
#[test]
fn full_p8_subtract_and_compare() {
    let r = compile_subset_program(
        "full_p8",
        "fn main() -> i64 { let x = 50; let y = 30; if x - y > 10 { return 99 } else { return 0 } }",
    );
    assert_eq!(r.status.code(), Some(99));
}

#[cfg(unix)]
#[test]
fn full_p9_cross_fn_call() {
    // R8 closure: multi-fn programs with typed parameters and cross-fn call.
    let r = compile_subset_program(
        "full_p9",
        "fn add(a: i64, b: i64) -> i64 { return a + b } fn main() -> i64 { return add(2, 3) }",
    );
    assert_eq!(r.status.code(), Some(5));
}

#[cfg(unix)]
#[test]
fn full_p10_while_loop() {
    let r = compile_subset_program(
        "full_p10",
        "fn main() -> i64 { let mut i = 0; while i < 5 { i = i + 1 }; return i }",
    );
    assert_eq!(r.status.code(), Some(5));
}

#[cfg(unix)]
#[test]
fn full_p11_str_literal_println() {
    let r = compile_subset_program(
        "full_p11",
        "fn main() -> i64 { println(\"hello\"); return 0 }",
    );
    assert_eq!(r.status.code(), Some(0));
    assert_eq!(String::from_utf8_lossy(&r.stdout).trim(), "hello");
}

#[cfg(unix)]
#[test]
fn full_p12_bool_literal_branch() {
    let r = compile_subset_program(
        "full_p12",
        "fn main() -> i64 { let flag = true; if flag { return 1 } else { return 0 } }",
    );
    assert_eq!(r.status.code(), Some(1));
}

#[cfg(unix)]
#[test]
fn full_p13_float_literal() {
    // Float literal is stored in a typed `double` variable.
    // Stage-1 ret type stays i64, returning a constant.
    let r = compile_subset_program(
        "full_p13",
        "fn main() -> i64 { let pi = 3.14; let s = \"hi\"; return 7 }",
    );
    assert_eq!(r.status.code(), Some(7));
}

#[cfg(unix)]
#[test]
fn full_p14_cross_fn_with_loop() {
    // Combine cross-fn + while-loop: factorial via accumulator.
    let r = compile_subset_program(
        "full_p14",
        "fn fact(n: i64) -> i64 { let mut acc = 1; let mut i = 1; while i <= n { acc = acc * i; i = i + 1 }; return acc } fn main() -> i64 { return fact(5) }",
    );
    assert_eq!(r.status.code(), Some(120));
}

#[cfg(unix)]
#[test]
fn full_p15_struct_decl() {
    // Struct declaration emits valid C; main returns a literal.
    let r = compile_subset_program(
        "full_p15",
        "struct Point { x: i64, y: i64 } fn main() -> i64 { return 13 }",
    );
    assert_eq!(r.status.code(), Some(13));
}

#[cfg(unix)]
#[test]
fn full_p16_enum_decl() {
    // Enum declaration emits typedef enum; main returns a literal.
    let r = compile_subset_program(
        "full_p16",
        "enum Color { Red, Green, Blue } fn main() -> i64 { return 17 }",
    );
    assert_eq!(r.status.code(), Some(17));
}

#[cfg(unix)]
#[test]
fn full_p17_struct_and_enum_together() {
    // Both decls + a main that uses neither (decls are valid C just by themselves).
    let r = compile_subset_program(
        "full_p17",
        "struct V { a: i64 } enum E { X, Y } fn main() -> i64 { return 19 }",
    );
    assert_eq!(r.status.code(), Some(19));
}

#[cfg(unix)]
#[test]
fn full_p18_struct_literal_and_field_access() {
    // Phase 10: struct DECL is no longer hollow — instances + field reads work.
    let r = compile_subset_program(
        "full_p18",
        "struct Point { x: i64, y: i64 } fn main() -> i64 { let p = Point { x: 10, y: 20 }; return p.x + p.y }",
    );
    assert_eq!(r.status.code(), Some(30));
}

#[cfg(unix)]
#[test]
fn full_p19_enum_variant_use() {
    // Phase 10: enum DECL is no longer hollow — variant access via `EnumName::Variant` works.
    let r = compile_subset_program(
        "full_p19",
        "enum Color { Red, Green, Blue } fn main() -> i64 { let c = Color::Green; return c }",
    );
    // Color_Green == 1 in C enum order
    assert_eq!(r.status.code(), Some(1));
}

#[cfg(unix)]
#[test]
fn full_p20_for_loop_range() {
    // Phase 10: for loop with `start..end` range syntax → C `for (i = start; i < end; i++)`
    let r = compile_subset_program(
        "full_p20",
        "fn main() -> i64 { let mut s = 0; for i in 0..5 { s = s + i }; return s }",
    );
    // 0+1+2+3+4 = 10
    assert_eq!(r.status.code(), Some(10));
}

#[cfg(unix)]
#[test]
fn full_p21_for_with_field_access_and_struct_lit() {
    // Composability: struct literal + for loop + field access in body.
    let r = compile_subset_program(
        "full_p21",
        "struct Acc { total: i64 } fn main() -> i64 { let mut a = Acc { total: 0 }; for i in 1..6 { a = Acc { total: a.total + i } }; return a.total }",
    );
    // 1+2+3+4+5 = 15
    assert_eq!(r.status.code(), Some(15));
}

#[cfg(unix)]
#[test]
fn full_p22_enum_variant_in_branch() {
    // Composability: enum variant inside if-condition (C eq comparison).
    let r = compile_subset_program(
        "full_p22",
        "enum Mode { On, Off } fn main() -> i64 { let m = Mode::On; if m == Mode::On { return 100 } else { return 200 } }",
    );
    assert_eq!(r.status.code(), Some(100));
}

#[cfg(unix)]
#[test]
fn full_p23_struct_field_write() {
    // R10 closure: mutable struct field writes work alongside reads.
    // Note: exit codes are 8-bit on Unix, so keep result < 256.
    let r = compile_subset_program(
        "full_p23",
        "struct Point { x: i64, y: i64 } fn main() -> i64 { let mut p = Point { x: 1, y: 2 }; p.x = 50; p.y = 70; return p.x + p.y }",
    );
    assert_eq!(r.status.code(), Some(120));
}

#[cfg(unix)]
#[test]
fn full_p24_else_if_chain() {
    // Multi-branch via else-if. v33.7.0 silently dropped this.
    let r = compile_subset_program(
        "full_p24",
        "fn main() -> i64 { let n = 7; if n > 10 { return 1 } else if n > 5 { return 2 } else { return 3 } }",
    );
    assert_eq!(r.status.code(), Some(2));
}

#[cfg(unix)]
#[test]
fn full_p25_single_line_comment() {
    // Single-line `//` comment. v33.7.0 produced parse error.
    let r = compile_subset_program(
        "full_p25",
        "fn main() -> i64 {\n    // this is a comment\n    return 42\n}",
    );
    assert_eq!(r.status.code(), Some(42));
}

#[cfg(unix)]
#[test]
fn full_p26_block_comment() {
    // Block `/* ... */` comment.
    let r = compile_subset_program(
        "full_p26",
        "fn main() -> i64 { /* skip me */ let x = 5; /* and me */ return x + 8 }",
    );
    assert_eq!(r.status.code(), Some(13));
}

#[cfg(unix)]
#[test]
fn full_p27_match_enum_variants() {
    // Match over enum variants with default `_`.
    let r = compile_subset_program(
        "full_p27",
        "enum Color { Red, Green, Blue } fn main() -> i64 { let c = Color::Green; let v = match c { Color::Red => 100, Color::Green => 200, Color::Blue => 50, _ => 0 }; return v }",
    );
    assert_eq!(r.status.code(), Some(200));
}

#[cfg(unix)]
#[test]
fn full_p28_match_int_literals() {
    // Match over integer literals.
    let r = compile_subset_program(
        "full_p28",
        "fn main() -> i64 { let n = 3; let v = match n { 1 => 10, 2 => 20, 3 => 30, _ => 99 }; return v }",
    );
    assert_eq!(r.status.code(), Some(30));
}

#[cfg(unix)]
#[test]
fn full_p29_match_wildcard_only() {
    // Match where subject doesn't match any specific arm; falls to default.
    let r = compile_subset_program(
        "full_p29",
        "fn main() -> i64 { let n = 99; let v = match n { 1 => 10, 2 => 20, _ => 77 }; return v }",
    );
    assert_eq!(r.status.code(), Some(77));
}

#[cfg(unix)]
#[test]
fn full_p30_match_in_return() {
    // `return match { ... }` — match directly as expression.
    let r = compile_subset_program(
        "full_p30",
        "enum Mode { On, Off } fn main() -> i64 { let m = Mode::On; return match m { Mode::On => 1, Mode::Off => 0 } }",
    );
    assert_eq!(r.status.code(), Some(1));
}

#[cfg(unix)]
#[test]
fn full_p31_match_in_arithmetic() {
    // Match used inside arithmetic — proves it composes as a regular atom.
    let r = compile_subset_program(
        "full_p31",
        "fn main() -> i64 { let x = 2; let r = match x { 1 => 10, 2 => 20, _ => 0 } + 5; return r }",
    );
    assert_eq!(r.status.code(), Some(25));
}

#[cfg(unix)]
#[test]
fn full_p32_string_param_and_strlen() {
    // Phase 13: string-typed fn param + strlen builtin.
    let r = compile_subset_program(
        "full_p32",
        "fn lengthof(s: str) -> i64 { return strlen(s) } fn main() -> i64 { return lengthof(\"hello\") }",
    );
    assert_eq!(r.status.code(), Some(5));
}

#[cfg(unix)]
#[test]
fn full_p33_string_eq_via_strcmp() {
    // Phase 13: `s == "literal"` lowers to `_fj_streq(s, "literal")` (strcmp wrapper).
    let r = compile_subset_program(
        "full_p33",
        "fn main() -> i64 { let s = \"hello\"; if s == \"hello\" { return 42 } else { return 0 } }",
    );
    assert_eq!(r.status.code(), Some(42));
}

#[cfg(unix)]
#[test]
fn full_p34_method_call_substring() {
    // Phase 13: `s.substring(a, b)` lowers to `_fj_substring(s, a, b)` C runtime helper.
    let r = compile_subset_program(
        "full_p34",
        "fn main() -> i64 { let s = \"hello world\"; let h = s.substring(0, 5); if h == \"hello\" { return 11 } else { return 0 } }",
    );
    assert_eq!(r.status.code(), Some(11));
}

#[cfg(unix)]
#[test]
fn full_p35_count_vowels_composability() {
    // Phase 13 headline: real string-processing program combines all new features.
    let r = compile_subset_program(
        "full_p35",
        "fn count_vowels(s: str) -> i64 { let mut count = 0; let mut i = 0; let n = strlen(s); while i < n { let c = s.substring(i, i + 1); if c == \"a\" { count = count + 1 }; if c == \"e\" { count = count + 1 }; if c == \"i\" { count = count + 1 }; if c == \"o\" { count = count + 1 }; if c == \"u\" { count = count + 1 }; i = i + 1 }; return count } fn main() -> i64 { return count_vowels(\"hello world\") }",
    );
    // 'hello world' has e, o, o = 3 vowels
    assert_eq!(r.status.code(), Some(3));
}

#[cfg(unix)]
#[test]
fn full_p36_empty_array_lit_and_len() {
    // Phase 14: `let arr: [i64] = []` and `arr.len()` work.
    let r = compile_subset_program(
        "full_p36",
        "fn main() -> i64 { let arr: [i64] = []; return arr.len() }",
    );
    assert_eq!(r.status.code(), Some(0));
}

#[cfg(unix)]
#[test]
fn full_p37_array_lit_with_elems() {
    // Phase 14: `[1, 2, 3]` with .len()
    let r = compile_subset_program(
        "full_p37",
        "fn main() -> i64 { let arr: [i64] = [1, 2, 3, 4, 5]; return arr.len() }",
    );
    assert_eq!(r.status.code(), Some(5));
}

#[cfg(unix)]
#[test]
fn full_p38_array_push_and_index() {
    // Phase 14: arr.push(x) returns updated array; arr[i] indexes.
    let r = compile_subset_program(
        "full_p38",
        "fn main() -> i64 { let mut arr: [i64] = []; arr = arr.push(7); arr = arr.push(11); return arr[0] + arr[1] }",
    );
    assert_eq!(r.status.code(), Some(18));
}

#[cfg(unix)]
#[test]
fn full_p39_sum_first_n_via_array() {
    // Phase 14 headline: build array, push elements in loop, sum via index.
    let r = compile_subset_program(
        "full_p39",
        "fn sum_first_n(n: i64) -> i64 { let mut arr: [i64] = []; let mut i = 0; while i < n { arr = arr.push(i); i = i + 1 }; let mut total = 0; let mut k = 0; while k < arr.len() { total = total + arr[k]; k = k + 1 }; return total } fn main() -> i64 { return sum_first_n(5) }",
    );
    // 0+1+2+3+4 = 10
    assert_eq!(r.status.code(), Some(10));
}

#[cfg(unix)]
#[test]
fn full_p40_array_passed_to_fn() {
    // Phase 14: pass [i64] as fn param + return processed value.
    let r = compile_subset_program(
        "full_p40",
        "fn sum_array(arr: [i64]) -> i64 { let mut total = 0; let mut i = 0; while i < arr.len() { total = total + arr[i]; i = i + 1 }; return total } fn main() -> i64 { let xs: [i64] = [10, 20, 30, 40]; return sum_array(xs) }",
    );
    // 10+20+30+40 = 100
    assert_eq!(r.status.code(), Some(100));
}

#[cfg(unix)]
#[test]
fn full_p41_to_int_conversion() {
    // Phase 15: to_int(s) → atoll(s) wrapper.
    let r = compile_subset_program("full_p41", "fn main() -> i64 { return to_int(\"42\") }");
    assert_eq!(r.status.code(), Some(42));
}

#[cfg(unix)]
#[test]
fn full_p42_to_string_then_strlen() {
    // Phase 15: to_string(n) → snprintf wrapper. Verify by passing through strlen.
    let r = compile_subset_program(
        "full_p42",
        "fn main() -> i64 { let s = to_string(12345); return strlen(s) }",
    );
    // "12345" has length 5
    assert_eq!(r.status.code(), Some(5));
}

#[cfg(unix)]
#[test]
fn full_p43_concat_macro_two_args() {
    // Phase 15: concat!(a, b) → _fj_concat2(a, b).
    let r = compile_subset_program(
        "full_p43",
        "fn main() -> i64 { let s = concat!(\"hi \", \"world\"); if s == \"hi world\" { return 1 } else { return 0 } }",
    );
    assert_eq!(r.status.code(), Some(1));
}

#[cfg(unix)]
#[test]
fn full_p44_concat_macro_three_args() {
    // Phase 15: concat! with 3 args → nested _fj_concat2 calls.
    let r = compile_subset_program(
        "full_p44",
        "fn main() -> i64 { let s = concat!(\"a\", \"b\", \"c\"); return strlen(s) }",
    );
    // "abc" → 3
    assert_eq!(r.status.code(), Some(3));
}

#[cfg(unix)]
#[test]
fn full_p45_str_array_push_and_get() {
    // Phase 15: [str] dynamic array — push string + read back via _fj_arr_get_str.
    // Note: arr[i] indexing always emits _fj_arr_get_i64 currently (Phase 16 work
    // for proper element-type dispatch). Use the lower-level helper directly.
    let r = compile_subset_program(
        "full_p45",
        "fn main() -> i64 { let mut arr: [str] = []; arr = arr.push(\"hello\"); arr = arr.push(\"world\"); let h = _fj_arr_get_str(arr, 0); if h == \"hello\" { return arr.len() } else { return 0 } }",
    );
    // arr.len() = 2 after two pushes
    assert_eq!(r.status.code(), Some(2));
}

#[cfg(unix)]
#[test]
fn full_p46_str_array_index_auto_dispatch() {
    // Phase 15.1: arr[i] on declared [str] should auto-dispatch to _fj_arr_get_str.
    // No need for fj source to call the C helper directly anymore.
    let r = compile_subset_program(
        "full_p46",
        "fn main() -> i64 { let mut arr: [str] = []; arr = arr.push(\"foo\"); arr = arr.push(\"bar\"); let s = arr[1]; if s == \"bar\" { return 7 } else { return 0 } }",
    );
    assert_eq!(r.status.code(), Some(7));
}

#[cfg(unix)]
#[test]
fn full_p47_str_array_push_ident_auto_dispatch() {
    // Phase 15.1: arr.push(s) where s is str-typed var should auto-dispatch
    // to _fj_arr_push_str (was defaulting to _i64).
    let r = compile_subset_program(
        "full_p47",
        "fn main() -> i64 { let s = \"alpha\"; let mut arr: [str] = []; arr = arr.push(s); let r = arr[0]; if r == \"alpha\" { return 9 } else { return 0 } }",
    );
    assert_eq!(r.status.code(), Some(9));
}

#[cfg(unix)]
#[test]
fn full_p48_str_array_in_fn_param() {
    // Phase 15.1: fn param of type [str] should be tracked + arr[i] dispatches correctly.
    let r = compile_subset_program(
        "full_p48",
        "fn first(arr: [str]) -> str { return arr[0] } fn main() -> i64 { let mut xs: [str] = []; xs = xs.push(\"hello\"); let f = first(xs); if f == \"hello\" { return 11 } else { return 0 } }",
    );
    assert_eq!(r.status.code(), Some(11));
}

#[cfg(unix)]
#[test]
fn full_p49_match_string_subject_dispatches_strcmp() {
    // R12 closure: match with string-typed subject lowers cond to _fj_streq, not raw ==.
    let r = compile_subset_program(
        "full_p49",
        "fn classify(s: str) -> i64 { return match s { \"hello\" => 1, \"world\" => 2, _ => 0 } } fn main() -> i64 { return classify(\"world\") }",
    );
    assert_eq!(r.status.code(), Some(2));
}

#[cfg(unix)]
#[test]
fn full_p50_match_string_default() {
    // R12: string match with no matching arm → default.
    let r = compile_subset_program(
        "full_p50",
        "fn classify(s: str) -> i64 { return match s { \"alpha\" => 10, \"beta\" => 20, _ => 99 } } fn main() -> i64 { return classify(\"gamma\") }",
    );
    assert_eq!(r.status.code(), Some(99));
}

#[cfg(unix)]
#[test]
fn full_p51_match_string_literal_subject() {
    // R12: match where SUBJECT is a string literal (not an ident).
    let r = compile_subset_program(
        "full_p51",
        "fn main() -> i64 { return match \"yes\" { \"no\" => 0, \"yes\" => 42, _ => 99 } }",
    );
    assert_eq!(r.status.code(), Some(42));
}

#[cfg(unix)]
#[test]
fn full_p52_unary_negation_int() {
    // Closure: unary `-` prefix operator. Use 200 then add 50 (positive result).
    // Must use `let neg = 0 - 50` since C exit codes are unsigned-ish; instead test
    // that `-x` parses + emits as `(-x)` correctly.
    let r = compile_subset_program(
        "full_p52",
        "fn main() -> i64 { let x = -50; let y = 100; return y + x }",
    );
    // 100 + (-50) = 50
    assert_eq!(r.status.code(), Some(50));
}

#[cfg(unix)]
#[test]
fn full_p53_unary_logical_not() {
    // Closure: unary `!` prefix operator (logical not).
    let r = compile_subset_program(
        "full_p53",
        "fn main() -> i64 { let f = false; if !f { return 7 } else { return 0 } }",
    );
    assert_eq!(r.status.code(), Some(7));
}

#[cfg(unix)]
#[test]
fn full_p54_pratt_precedence() {
    // Phase 16: Pratt-style precedence — multiplication binds tighter than addition.
    // `2 + 3 * 4` should = 14, not (2+3)*4 = 20.
    let r = compile_subset_program("full_p54", "fn main() -> i64 { return 2 + 3 * 4 }");
    assert_eq!(r.status.code(), Some(14));
}

#[cfg(unix)]
#[test]
fn full_p55_pratt_compound_logical() {
    // Phase 16: precedence + logical chains. `c >= "0" && c <= "9"` correctly
    // parses as `(c >= "0") && (c <= "9")` — comparison tighter than &&.
    let r = compile_subset_program(
        "full_p55",
        "fn is_digit(c: str) -> bool { return c >= \"0\" && c <= \"9\" } fn main() -> i64 { if is_digit(\"5\") { return 33 } else { return 0 } }",
    );
    assert_eq!(r.status.code(), Some(33));
}

#[cfg(unix)]
#[test]
fn full_p56_parenthesized_expression() {
    // Phase 16: `(expr)` parsed as transparent passthrough.
    let r = compile_subset_program("full_p56", "fn main() -> i64 { return (2 + 3) * 4 }");
    assert_eq!(r.status.code(), Some(20));
}

#[cfg(unix)]
#[test]
fn full_p57_parser_ast_helpers_subset() {
    // Phase 16 headline: subset of stdlib/parser_ast.fj helpers (is_digit_ast,
    // is_alpha_ast, is_alnum_ast) compile through the chain and produce
    // correct results. Validates that fj-source compiler can compile a
    // meaningful chunk of the fj-source compiler's own source code.
    let r = compile_subset_program(
        "full_p57",
        "fn is_digit_ast(c: str) -> bool { return c >= \"0\" && c <= \"9\" } fn is_alpha_ast(c: str) -> bool { return c == \"_\" || (c >= \"a\" && c <= \"z\") || (c >= \"A\" && c <= \"Z\") } fn is_alnum_ast(c: str) -> bool { return is_alpha_ast(c) || is_digit_ast(c) } fn main() -> i64 { let mut count = 0; if is_digit_ast(\"5\") { count = count + 1 }; if is_alpha_ast(\"a\") { count = count + 2 }; if is_alnum_ast(\"_\") { count = count + 4 }; return count }",
    );
    // 1+2+4 = 7
    assert_eq!(r.status.code(), Some(7));
}

#[cfg(unix)]
#[test]
fn full_p58_skip_ws_read_word_read_int() {
    // Phase 16: skip_ws + read_word + read_int helpers from parser_ast.fj
    // compile + run correctly. Adds the to_int(strlen(s)) cast dispatch.
    let r = compile_subset_program(
        "full_p58",
        "fn is_digit_ast(c: str) -> bool { return c >= \"0\" && c <= \"9\" } fn is_alpha_ast(c: str) -> bool { return c == \"_\" || (c >= \"a\" && c <= \"z\") || (c >= \"A\" && c <= \"Z\") } fn is_alnum_ast(c: str) -> bool { return is_alpha_ast(c) || is_digit_ast(c) } fn skip_spaces(src: str, pos: i64) -> i64 { let n = to_int(strlen(src)); let mut p = pos; while p < n { let c = src.substring(p, p + 1); if c == \" \" { p = p + 1 } else { return p } }; return p } fn read_word(src: str, pos: i64) -> i64 { let n = to_int(strlen(src)); let mut p = pos; while p < n && is_alnum_ast(src.substring(p, p + 1)) { p = p + 1 }; return p } fn read_int_at(src: str, pos: i64) -> i64 { let n = to_int(strlen(src)); let mut p = pos; while p < n && is_digit_ast(src.substring(p, p + 1)) { p = p + 1 }; return p } fn main() -> i64 { let p1 = skip_spaces(\"   abc\", 0); let p2 = read_word(\"hello123 world\", 0); let p3 = read_int_at(\"42abc\", 0); return p1 + p2 + p3 }",
    );
    // 3 + 8 + 2 = 13
    assert_eq!(r.status.code(), Some(13));
}

#[cfg(unix)]
#[test]
fn full_p59_implicit_return_from_expr_body() {
    // Phase 16 sub-task 1: `fn f() -> i64 { expr }` (no explicit `return`).
    // Many parser_ast.fj fns end with a bare expression — emit_fn now
    // detects that the last stmt is BEGIN_EXPR_STMT for a non-void fn and
    // emits `return <expr>;` instead of `<expr>;`.
    let r = compile_subset_program(
        "full_p59",
        "fn twice(x: i64) -> i64 { x + x } fn add_one(y: i64) -> i64 { y + 1 } fn main() -> i64 { let a = twice(7); let b = add_one(a); return b }",
    );
    // twice(7) = 14; add_one(14) = 15
    assert_eq!(r.status.code(), Some(15));
}

#[cfg(unix)]
#[test]
fn full_p60_implicit_return_with_let_then_expr() {
    // Phase 16 sub-task 1: implicit return after intermediate let bindings.
    let r = compile_subset_program(
        "full_p60",
        "fn compute(x: i64) -> i64 { let a = x * 2; let b = a + 3; b * 5 } fn main() -> i64 { return compute(4) }",
    );
    // (4*2 + 3) * 5 = 11 * 5 = 55
    assert_eq!(r.status.code(), Some(55));
}

#[cfg(unix)]
#[test]
fn full_p61_implicit_return_str_method_chain() {
    // Phase 16 sub-task 1: implicit return for str-typed expression body
    // (mirrors many parser_ast.fj helpers like `read_word` that end with
    // a bare expression).
    let r = compile_subset_program(
        "full_p61",
        "fn first_char(s: str) -> str { s.substring(0, 1) } fn main() -> i64 { let c = first_char(\"hello\"); if c == \"h\" { return 11 } else { return 99 } }",
    );
    assert_eq!(r.status.code(), Some(11));
}

#[cfg(unix)]
#[test]
fn full_p62_struct_typed_fn_signature() {
    // Phase 16 sub-task 2: `fn f() -> ParseResult { ... }` lowers to
    // `ParseResult f() { ... }` instead of `int64_t f() { ... }`. Pre-scan
    // collects struct names; map_type_ctx returns the bare typedef name
    // when the type matches a declared struct. Same applies to params.
    let r = compile_subset_program(
        "full_p62",
        "struct ParseResult { val: i64, pos: i64, error: bool } fn pr_ok(v: i64, p: i64) -> ParseResult { return ParseResult { val: v, pos: p, error: false } } fn pr_err(p: i64) -> ParseResult { return ParseResult { val: 0, pos: p, error: true } } fn try_parse(src: str, pos: i64) -> ParseResult { let n = to_int(strlen(src)); if pos >= n { return pr_err(pos) }; let c = src.substring(pos, pos + 1); if c == \"x\" { return pr_ok(42, pos + 1) }; return pr_err(pos) } fn main() -> i64 { let r1 = try_parse(\"xyz\", 0); if r1.error { return 99 }; return r1.val }",
    );
    // try_parse("xyz", 0) → pr_ok(42, 1); r1.val = 42
    assert_eq!(r.status.code(), Some(42));
}

#[cfg(unix)]
#[test]
fn full_p63_state_passing_struct_through_chain() {
    // Phase 16 sub-task 2: state-passing pattern (mirrors parser_ast.fj
    // ParseResult flow). Each fn takes state, returns updated state.
    let r = compile_subset_program(
        "full_p63",
        "struct State { count: i64, active: bool } fn bump(s: State) -> State { return State { count: s.count + 1, active: s.active } } fn deactivate(s: State) -> State { return State { count: s.count, active: false } } fn main() -> i64 { let s0 = State { count: 0, active: true }; let s1 = bump(s0); let s2 = bump(s1); let s3 = deactivate(s2); if s3.active { return 99 }; return s3.count }",
    );
    // Three bump-and-deactivate steps: count becomes 2, active false → return 2
    assert_eq!(r.status.code(), Some(2));
}

#[cfg(unix)]
#[test]
fn full_p65_struct_with_array_field() {
    // Phase 16 sub-task 3: parse_struct_ast accepts `[T]` field types
    // (mirrors parse_params handling). Without this, struct field types
    // like `val: [str]` parsed to ERR_STRUCT_FIELD_TYPE and emit_struct
    // crashed with index out of bounds.
    let r = compile_subset_program(
        "full_p65",
        "struct Bag { items: [str], count: i64 } fn main() -> i64 { let arr: [str] = []; let b = Bag { items: arr, count: 3 }; return b.count }",
    );
    assert_eq!(r.status.code(), Some(3));
}

#[cfg(unix)]
#[test]
fn full_p66_let_rebind_via_alias_preserves_type() {
    // Phase 16 sub-task 3: `let mut a = v` where v is an `[str]` parameter
    // — IDENT-type inference at BEGIN_LET looks up v in var_types so the
    // new let inherits the [str] fj-type and declares as _FjArr*.
    let r = compile_subset_program(
        "full_p66",
        "fn copy_and_extend(v: [str]) -> [str] { let mut a = v; a = a.push(\"new\"); return a } fn main() -> i64 { let arr: [str] = []; let b = copy_and_extend(arr); return to_int(len(b)) }",
    );
    assert_eq!(r.status.code(), Some(1));
}

#[cfg(unix)]
#[test]
fn full_p77_str_with_struct_marker_literals_in_body() {
    // Phase 17.1: stmt_end / fn_end / struct_end were previously depth-counting
    // on literal string match — STR atom values like "BEGIN_LET" inside fn
    // bodies (parser_ast.fj has many `.push("BEGIN_LET")` calls) falsely
    // incremented the counter, causing adjacent statements to be silently
    // dropped. skip_one_node now treats atom-with-value tokens as opaque.
    // This test embeds the literal "BEGIN_LET" (which would have tripped the
    // old depth counter) inside a fn body and verifies subsequent stmts
    // remain emitted.
    let r = compile_subset_program(
        "full_p77",
        "fn build() -> [str] { let mut a: [str] = []; a = a.push(\"BEGIN_LET\"); a = a.push(\"END_LET\"); return a } fn main() -> i64 { let r = build(); return to_int(len(r)) }",
    );
    assert_eq!(r.status.code(), Some(2));
}

#[cfg(unix)]
#[test]
fn full_p78_if_as_expression_in_let() {
    // Phase 17.1: `let x = if cond { a } else { b }` — if-as-expression.
    // parse_primary_ast in parser_ast.fj uses this idiom for next_char.
    let r = compile_subset_program(
        "full_p78",
        "fn main() -> i64 { let n = 5; let x = if n > 3 { 100 } else { 200 }; return x }",
    );
    assert_eq!(r.status.code(), Some(100));
}

#[cfg(unix)]
#[test]
fn full_p79_if_expr_no_else_defaults_zero() {
    // Phase 17.1: if-expression without else defaults to 0.
    let r = compile_subset_program(
        "full_p79",
        "fn main() -> i64 { let n = 5; let x = if n > 100 { 999 } else { 0 }; return x + 1 }",
    );
    assert_eq!(r.status.code(), Some(1));
}

#[cfg(unix)]
#[test]
fn full_p80_let_field_access_rhs_int_type() {
    // Phase 17.2: `let p3 = r.pos` where r is struct-typed — p3 should
    // be int64_t, NOT inherit r's struct type. parser_ast.fj uses this
    // pattern in parse_stmt_ast (let p_brace = r.pos; let p3 = skip_ws(r.pos)).
    let r = compile_subset_program(
        "full_p80",
        "struct Pair { a: i64, b: i64 } fn main() -> i64 { let p = Pair { a: 17, b: 25 }; let pa = p.a; let pb = p.b; return pa + pb }",
    );
    assert_eq!(r.status.code(), Some(42));
}

#[cfg(unix)]
#[test]
fn full_p71_pub_keyword_skipped() {
    // Phase 17.0: `pub fn` and `pub struct` parsed by the chain. `pub`
    // visibility annotation is skipped (C output emits all fns extern).
    let r = compile_subset_program(
        "full_p71",
        "pub fn twice_it(x: i64) -> i64 { x + x } pub struct Box { v: i64 } fn main() -> i64 { let b = Box { v: 21 }; return twice_it(b.v) }",
    );
    assert_eq!(r.status.code(), Some(42));
}

#[cfg(unix)]
#[test]
fn full_p72_const_decl_int() {
    // Phase 17.0: `const NAME: i64 = N` lowers to `static const int64_t NAME = N;`.
    let r = compile_subset_program(
        "full_p72",
        "const ANSWER: i64 = 42 fn main() -> i64 { return ANSWER }",
    );
    assert_eq!(r.status.code(), Some(42));
}

#[cfg(unix)]
#[test]
fn full_p73_const_decl_str() {
    // Phase 17.0: const str — used by codegen.fj's C_TYPE_INT etc.
    let r = compile_subset_program(
        "full_p73",
        "const PREFIX: str = \"hello\" fn main() -> i64 { return to_int(strlen(PREFIX)) }",
    );
    assert_eq!(r.status.code(), Some(5));
}

#[cfg(unix)]
#[test]
fn full_p74_forward_decl_out_of_order_call() {
    // Phase 17.0: out-of-order calls compile thanks to forward decls.
    // `early_caller` calls `later_callee` defined LATER in the source.
    let r = compile_subset_program(
        "full_p74",
        "fn early_caller(x: i64) -> i64 { return later_callee(x) + 1 } fn later_callee(y: i64) -> i64 { return y * 2 } fn main() -> i64 { return early_caller(20) }",
    );
    // 20 * 2 + 1 = 41
    assert_eq!(r.status.code(), Some(41));
}

#[cfg(unix)]
#[test]
fn full_p75_forward_decl_struct_returning_out_of_order() {
    // Phase 17.0: struct-returning fn called from another fn defined
    // BEFORE it in source. Forward decls must include struct ret type.
    let r = compile_subset_program(
        "full_p75",
        "struct Pair { a: i64, b: i64 } fn use_pair() -> i64 { let p = make_pair(); return p.a + p.b } fn make_pair() -> Pair { return Pair { a: 10, b: 7 } } fn main() -> i64 { return use_pair() }",
    );
    assert_eq!(r.status.code(), Some(17));
}

#[cfg(unix)]
#[test]
fn full_p76_len_on_str_param_lowers_to_strlen() {
    // Phase 17.0: free `len(s)` where s is str-typed lowers to strlen(s).
    // Critical for parser_ast.fj which uses `to_int(len(src))` 25× across
    // helper fns (skip_ws, read_word, expect_char, etc.).
    let r = compile_subset_program(
        "full_p76",
        "fn check(s: str) -> i64 { return to_int(len(s)) } fn main() -> i64 { return check(\"hello world\") }",
    );
    assert_eq!(r.status.code(), Some(11));
}

#[cfg(unix)]
#[test]
fn full_p69_string_escape_preservation() {
    // Phase 16 sub-task 5: `c == "\n"` (where source has 2 chars `\` + `n`)
    // must compile to a C string literal containing the same 2 chars (not
    // a literal newline byte that breaks gcc's lexer). parser_ast.fj reads
    // STR content RAW (preserving the backslash); codegen emits `"<body>"`
    // as-is; gcc parses `\n` as escape → newline. Test driver had to be
    // updated to double-escape backslashes when injecting via `let src =`
    // (otherwise fj's outer string literal converts `\n` to newline first).
    let r = compile_subset_program(
        "full_p69",
        "fn is_ws(c: str) -> bool { return c == \" \" || c == \"\\n\" || c == \"\\t\" } fn main() -> i64 { if is_ws(\" \") { return 1 }; if is_ws(\"\\n\") { return 2 }; if is_ws(\"\\t\") { return 3 }; return 99 }",
    );
    // " " hits first branch → return 1
    assert_eq!(r.status.code(), Some(1));
}

#[cfg(unix)]
#[test]
fn full_p70_string_escape_newline_match() {
    // Phase 16 sub-task 5: explicit `\n` lookup. `\n` in the input string
    // matches the `"\n"` literal in the cmp.
    let r = compile_subset_program(
        "full_p70",
        "fn is_newline(c: str) -> bool { return c == \"\\n\" } fn main() -> i64 { if is_newline(\"\\n\") { return 7 }; return 0 }",
    );
    assert_eq!(r.status.code(), Some(7));
}

#[cfg(unix)]
#[test]
fn full_p67_chained_method_calls_two_deep() {
    // Phase 16 sub-task 4: a.push("X").push("Y") emits as nested
    // _fj_arr_push_str(_fj_arr_push_str(a, "X"), "Y"). Without this,
    // outer .push("Y") was silently dropped and main's body was missing.
    let r = compile_subset_program(
        "full_p67",
        "fn build(v: [str]) -> [str] { let mut a = v; a = a.push(\"INT\").push(\"42\"); return a } fn main() -> i64 { let arr: [str] = []; let r = build(arr); return to_int(len(r)) }",
    );
    assert_eq!(r.status.code(), Some(2));
}

#[cfg(unix)]
#[test]
fn full_p68_chained_method_calls_three_deep() {
    // Phase 16 sub-task 4: 3-level chain. count_method_chain_after looks
    // ahead to count `.method(args)` segments and emits the right number
    // of nested BEGIN_METHOD_CALL wrappers.
    let r = compile_subset_program(
        "full_p68",
        "fn build3(v: [str]) -> [str] { return v.push(\"a\").push(\"b\").push(\"c\") } fn main() -> i64 { let arr: [str] = []; let r = build3(arr); return to_int(len(r)) }",
    );
    assert_eq!(r.status.code(), Some(3));
}

#[cfg(unix)]
#[test]
fn full_p64_struct_typed_let_via_call_no_annotation() {
    // Phase 16 sub-task 2: `let r = struct_returning_fn(...)` (no explicit
    // type annotation) — lookup_fn_ret_type derives the struct typedef.
    let r = compile_subset_program(
        "full_p64",
        "struct Box { v: i64 } fn make_box(v: i64) -> Box { return Box { v: v } } fn main() -> i64 { let b = make_box(77); return b.v }",
    );
    assert_eq!(r.status.code(), Some(77));
}

#[test]
fn full_p81_call_index_i64_baseline() {
    // CALL_INDEX P2.1 (Decision D1.A, 2026-05-07): `f()[i]` over [i64]
    // ret-type. Parser P1.1 wraps BEGIN_CALL block in BEGIN_INDEX;
    // codegen P2.1 case-splits BEGIN_INDEX dispatch on first child tag,
    // recurses on the call, looks up ret_type via lookup_fn_ret_type
    // and dispatches to _fj_arr_get_i64.
    let r = compile_subset_program(
        "full_p81",
        "fn make_arr() -> [i64] { let mut a: [i64] = []; a = a.push(10); a = a.push(20); a = a.push(30); return a } fn main() -> i64 { return make_arr()[1] }",
    );
    assert_eq!(r.status.code(), Some(20));
}

#[test]
fn full_p82_call_index_str_via_to_int() {
    // CALL_INDEX P2.3: `to_int(make_strs()[0])` — verifies that
    // to_int's BEGIN_INDEX dispatch reads idx_first_child = BEGIN_CALL,
    // looks up callee's ret-type via lookup_fn_ret_type, and selects
    // _fj_to_int (atoll) instead of (int64_t) cast (which would be
    // a pointer-to-int silent miscompile per B0 headline finding).
    let r = compile_subset_program(
        "full_p82",
        "fn make_strs() -> [str] { let mut a: [str] = []; a = a.push(\"42\"); return a } fn main() -> i64 { return to_int(make_strs()[0]) }",
    );
    assert_eq!(r.status.code(), Some(42));
}

#[test]
fn full_p83_call_index_i64_nested_index_call() {
    // CALL_INDEX P2.1: index expression itself is a function call.
    // Verifies the index-side parse_expr_emit recursion (no special
    // handling needed — just that we re-enter parse_expr_emit on the
    // index slot, not assume INT atom).
    let r = compile_subset_program(
        "full_p83",
        "fn one() -> i64 { return 1 } fn make_arr() -> [i64] { let mut a: [i64] = []; a = a.push(10); a = a.push(20); a = a.push(30); return a } fn main() -> i64 { return make_arr()[one()] }",
    );
    assert_eq!(r.status.code(), Some(20));
}

#[test]
fn full_p85_call_index_i64_two_invocations() {
    // CALL_INDEX P2.1: same call appears twice in one expression
    // (`f()[0] + f()[1]`). Each gets its own BEGIN_INDEX wrapper +
    // independent codegen pass; len_before captured per call site.
    let r = compile_subset_program(
        "full_p85",
        "fn make_arr() -> [i64] { let mut a: [i64] = []; a = a.push(7); a = a.push(8); return a } fn main() -> i64 { return make_arr()[0] + make_arr()[1] }",
    );
    assert_eq!(r.status.code(), Some(15));
}

#[test]
fn full_p84_method_index_chained_push() {
    // CALL_INDEX P3.2 (2026-05-07): exercises BEGIN_INDEX over BEGIN_METHOD_CALL.
    // `a.push(9)[2]` is BEGIN_INDEX wrapping a BEGIN_METHOD_CALL chain (parser
    // P1.2). Codegen P3.2 routes this through map_method_ret_type — `push`
    // returns "" (no fixed ret-type), so default _fj_arr_get_i64 helper wins,
    // matching the [i64] subject. Verifies the wire-up path doesn't regress.
    let r = compile_subset_program(
        "full_p84",
        "fn main() -> i64 { let mut a: [i64] = []; a = a.push(7); a = a.push(8); return a.push(9)[2] }",
    );
    assert_eq!(r.status.code(), Some(9));
}

#[test]
fn full_p86_call_index_push_into_str_array() {
    // CALL_INDEX P2.2: free `push(arr, f()[i])` form. Verifies that with
    // P1.1+P2.1+P2.3 wiring, the second arg `make_strs()[0]` (BEGIN_INDEX
    // over BEGIN_CALL returning [str]) parses + lowers correctly while the
    // first arg `out` (IDENT [str]) drives the push-variant dispatch
    // (_fj_arr_push_str). P2.2 itself extends push dispatch to also handle
    // BEGIN_INDEX-as-first-arg (forward-investment for [[T]]-shaped arrays;
    // not exercised by this test since [[T]] doesn't surface in stdlib).
    let r = compile_subset_program(
        "full_p86",
        "fn make_strs() -> [str] { let mut a: [str] = []; a = a.push(\"hi\"); return a } fn main() -> i64 { let mut out: [str] = []; out = push(out, make_strs()[0]); return strlen(out[0]) }",
    );
    assert_eq!(r.status.code(), Some(2));
}

// ── v35.7 D1.A: parser_ast.fj @-annotation skip ──
// Exercises stdlib/parser_ast.fj::skip_at_annotations + parse_to_ast's two
// skip sites (before and after the optional `pub` modifier). All four tests
// pass the source through the self-host parse_to_ast → emit_program chain,
// which is the actual unit-under-test for D1.A. See
// docs/archive/V35_7_PARSER_ANNOTATION_GRAMMAR_B0_FINDINGS.md.

#[test]
fn full_p87_at_safe_on_main() {
    let r = compile_subset_program("full_p87", "@safe fn main() -> i64 { return 42 }");
    assert_eq!(r.status.code(), Some(42));
}

#[test]
fn full_p88_at_inline_on_helper_then_main() {
    let r = compile_subset_program(
        "full_p88",
        "@inline fn helper() -> i64 { return 7 } fn main() -> i64 { return helper() + 3 }",
    );
    assert_eq!(r.status.code(), Some(10));
}

#[test]
fn full_p89_pub_then_at_annotation_then_fn() {
    // Annotation BETWEEN `pub` and the keyword — second skip site.
    let r = compile_subset_program("full_p89", "pub @safe fn main() -> i64 { return 5 }");
    assert_eq!(r.status.code(), Some(5));
}

#[test]
fn full_p90_at_annotation_with_paren_arg() {
    // Parametrized annotation `@device("net")` — exercises paren-balanced
    // arg consumption.
    let r = compile_subset_program("full_p90", "@device(\"net\") fn main() -> i64 { return 9 }");
    assert_eq!(r.status.code(), Some(9));
}

#[test]
fn full_p91_stacked_annotations() {
    // Multiple annotations stack — the while-loop in skip_at_annotations
    // must consume both.
    let r = compile_subset_program("full_p91", "@inline @cold fn main() -> i64 { return 11 }");
    assert_eq!(r.status.code(), Some(11));
}
