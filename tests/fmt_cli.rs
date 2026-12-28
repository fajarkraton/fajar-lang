//! `fj fmt` through the real binary.
//!
//! `fj fmt` used to overwrite a source file with a different program: `pub`,
//! doc comments, `@test`, loop labels and effect declarations were dropped,
//! f-strings were unescaped, blank lines inside functions were deleted, and
//! the exit status was 0 (HONEST_AUDIT_V37 frontend-1, tooling-1). These
//! tests format files on disk and then look at the files.
//!
//! Run: cargo test --test fmt_cli

mod common;

use common::{Outcome, Scratch, run_fj};

/// Writes `source` to a file in `dir`, runs `fj fmt [--check]` on it and
/// returns the exit status, standard error and the file's new content.
fn fmt(dir: &Scratch, source: &str, check: bool) -> (bool, String, String) {
    let file = dir.0.join("program.fj");
    std::fs::write(&file, source).expect("write program");
    let path = file.to_str().expect("utf-8 path");
    let mut args = vec!["fmt"];
    if check {
        args.push("--check");
    }
    args.push(path);
    match run_fj(dir, &args) {
        Outcome::TimedOut => panic!("fj fmt did not finish"),
        Outcome::Exited {
            success, stderr, ..
        } => {
            let after = std::fs::read_to_string(&file).expect("read program");
            (success, stderr, after)
        }
    }
}

/// Runs the program in `dir` with the interpreter and returns its output.
fn output_of(dir: &Scratch, source: &str) -> String {
    match common::run(dir, None, source) {
        Outcome::Exited {
            success: true,
            stdout,
            ..
        } => stdout,
        other => panic!("the program must run: {other:?}"),
    }
}

/// HONEST_AUDIT_V37, repro row 15.
#[test]
fn fmt_keeps_doc_comments_pub_and_test_annotations() {
    let dir = Scratch::new("fmt_row15");
    let source = "/// Adds.\npub fn add(a: i64, b: i64) -> i64 { a + b }\n@test fn t() { assert_eq(add(1, 2), 3) }\nfn main() { println(add(1, 2)) }\n";
    let (success, stderr, after) = fmt(&dir, source, false);
    assert!(success, "{stderr}");
    for needle in ["/// Adds.", "pub fn add", "@test fn t"] {
        assert!(after.contains(needle), "{needle} is gone:\n{after}");
    }
    assert_eq!(output_of(&dir, &after), output_of(&dir, source));
}

/// The program of the audit's first formatter finding: labels, escaped
/// braces in an f-string, a wildcard arm and a function that ends in `-1`.
#[test]
fn fmt_does_not_change_what_a_program_prints() {
    let dir = Scratch::new("fmt_same_output");
    let source = "fn find(xs: [i64], key: i64) -> i64 {\n    let mut i = 0\n    'outer: while i < len(xs) {\n        if xs[i] == key { break 'outer }\n        i = i + 1\n    }\n    if i < len(xs) { return i }\n    -1\n}\nfn name(n: i64) -> str {\n    match n {\n        0 => \"zero\",\n        _ => \"other\",\n    }\n}\nfn main() {\n    let n = 3\n    println(f\"{{n}} = {n}\")\n    println(name(0))\n    println(find([4, 5, 6], 6))\n    println(find([4, 5, 6], 9))\n}\n";
    let before = output_of(&dir, source);
    assert_eq!(before, "{n} = 3\nzero\n2\n-1\n");
    let (success, stderr, after) = fmt(&dir, source, false);
    assert!(success, "{stderr}");
    assert_eq!(output_of(&dir, &after), before, "formatted:\n{after}");
}

#[test]
fn fmt_normalises_spacing_and_indentation_and_keeps_blank_lines_and_comments() {
    let dir = Scratch::new("fmt_layout");
    let source = "fn  main( ){\n  let a=1 // first\n\n\n      // second part\n  let b = a+1\n  println( b )\n}\n";
    let (success, stderr, after) = fmt(&dir, source, false);
    assert!(success, "{stderr}");
    assert_eq!(
        after,
        "fn main() {\n    let a = 1 // first\n\n    // second part\n    let b = a + 1\n    println(b)\n}\n"
    );
}

#[test]
fn fmt_twice_gives_the_same_file() {
    let dir = Scratch::new("fmt_idempotent");
    let source = "struct P{x:i64,y:i64}\nimpl P{\nfn sum(&self)->i64{self.x+self.y}\n}\n";
    let (_, _, once) = fmt(&dir, source, false);
    let (success, stderr, twice) = fmt(&dir, &once, false);
    assert!(success, "{stderr}");
    assert_eq!(once, twice);
}

#[test]
fn fmt_check_tells_formatted_from_unformatted_and_writes_nothing() {
    let dir = Scratch::new("fmt_check");
    let formatted = "fn main() {\n    println(1)\n}\n";
    let (success, stderr, after) = fmt(&dir, formatted, true);
    assert!(success, "{stderr}");
    assert_eq!(after, formatted);

    let unformatted = "fn main(){\nprintln( 1 )\n}\n";
    let (success, stderr, after) = fmt(&dir, unformatted, true);
    assert!(!success, "an unformatted file must fail --check");
    assert!(stderr.contains("not formatted"), "{stderr}");
    assert_eq!(after, unformatted, "--check must not write");
}

#[test]
fn fmt_leaves_a_file_that_does_not_parse_alone() {
    let dir = Scratch::new("fmt_parse_error");
    let broken = "fn main( {\n  println(1)\n";
    let (success, stderr, after) = fmt(&dir, broken, false);
    assert!(!success, "a file that does not parse must fail");
    assert!(stderr.contains("PE"), "{stderr}");
    assert_eq!(after, broken);
}

/// `t . 0 . 1` reads the second part of the first part of `t`. Written
/// without the spaces it would be `t.0.1`, where `0.1` is a number: the
/// formatter must notice, keep the line as written and say so.
#[test]
fn fmt_keeps_an_item_it_cannot_lay_out_and_says_so() {
    let dir = Scratch::new("fmt_kept");
    let source = "let   t=((1,2),3)\nlet x = t . 0 . 1\nprintln( x )\n";
    let before = output_of(&dir, source);
    let (success, stderr, after) = fmt(&dir, source, false);
    assert!(success, "{stderr}");
    assert_eq!(
        after,
        "let t = ((1, 2), 3)\nlet x = t . 0 . 1\nprintln(x)\n"
    );
    assert!(stderr.contains("1 of 3"), "{stderr}");
    assert_eq!(output_of(&dir, &after), before);
}

/// The file is replaced by a new one that takes its name: its permissions
/// must come along.
#[cfg(unix)]
#[test]
fn fmt_keeps_the_permissions_of_the_file() {
    use std::os::unix::fs::PermissionsExt;
    let dir = Scratch::new("fmt_permissions");
    let file = dir.0.join("tool.fj");
    std::fs::write(&file, "fn main(){\nprintln( 1 )\n}\n").expect("write");
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o750)).expect("chmod");
    let outcome = run_fj(&dir, &["fmt", file.to_str().expect("utf-8 path")]);
    assert!(
        matches!(outcome, Outcome::Exited { success: true, .. }),
        "{outcome:?}"
    );
    assert_eq!(
        std::fs::read_to_string(&file).expect("read"),
        "fn main() {\n    println(1)\n}\n"
    );
    let mode = std::fs::metadata(&file).expect("stat").permissions().mode() & 0o777;
    assert_eq!(mode, 0o750);
    let leftovers: Vec<_> = std::fs::read_dir(&dir.0)
        .expect("list")
        .filter_map(|e| e.ok())
        .map(|e| e.file_name())
        .filter(|name| name != "tool.fj")
        .collect();
    assert!(leftovers.is_empty(), "left behind: {leftovers:?}");
}

/// A symbolic link stays a link, and the file it points to is formatted.
#[cfg(unix)]
#[test]
fn fmt_writes_through_a_symbolic_link() {
    let dir = Scratch::new("fmt_symlink");
    let target = dir.0.join("real.fj");
    let link = dir.0.join("link.fj");
    std::fs::write(&target, "let   x=1\n").expect("write");
    std::os::unix::fs::symlink(&target, &link).expect("symlink");
    let outcome = run_fj(&dir, &["fmt", link.to_str().expect("utf-8 path")]);
    assert!(
        matches!(outcome, Outcome::Exited { success: true, .. }),
        "{outcome:?}"
    );
    assert!(
        std::fs::symlink_metadata(&link)
            .expect("lstat")
            .file_type()
            .is_symlink(),
        "the link was replaced by a file"
    );
    assert_eq!(
        std::fs::read_to_string(&target).expect("read"),
        "let x = 1\n"
    );
}
