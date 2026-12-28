//! Code formatter for Fajar Lang.
//!
//! `fj fmt` lays out `.fj` source text and never changes what it says:
//!
//! - 4-space indentation, from the brackets that are open (no tabs)
//! - one space around binary operators, after commas and after colons
//! - no white space at the end of a line
//! - at most one blank line in a row, none directly inside a bracket
//! - a newline at the end of the file
//!
//! Every token and every comment stays, in order, on the line the author
//! put it on: the formatter does not join or split lines. Before any text
//! is returned it is compared with the source, tokens, comments and syntax
//! tree (`faithful.rs`); an item whose layout does not pass is kept as it
//! was written.

pub mod config;
mod faithful;
mod layout;

use crate::FjError;
use crate::lexer::tokenize_with_comments;
use crate::parser::parse;

/// The result of formatting one source file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Formatted {
    /// The formatted source text.
    pub text: String,
    /// Number of top-level items in the file.
    pub items: usize,
    /// Number of those items that are kept exactly as they were written,
    /// because the printer cannot print them without changing them.
    pub kept_as_written: usize,
}

/// Formats Fajar Lang source code to canonical style.
///
/// Parses the source, then re-emits it with consistent formatting.
/// Comments are preserved in their relative positions.
///
/// # Returns
///
/// * `Ok(String)` - The formatted source code.
/// * `Err(FjError)` - If the source has lex or parse errors.
pub fn format(source: &str) -> Result<String, FjError> {
    format_report(source).map(|formatted| formatted.text)
}

/// Formats Fajar Lang source code and reports how much of it was formatted.
///
/// The text that comes back holds the same tokens and comments as `source`
/// and parses to the same syntax tree. An item whose formatted form does
/// not pass that comparison is kept as it was written and counted in
/// [`Formatted::kept_as_written`].
///
/// # Returns
///
/// * `Ok(Formatted)` - The formatted text and the item counts.
/// * `Err(FjError)` - If the source has lex or parse errors.
pub fn format_report(source: &str) -> Result<Formatted, FjError> {
    let (tokens, comments) = tokenize_with_comments(source)?;
    let program = parse(tokens.clone())?;
    let items = program.items.len();
    let as_written = || Formatted {
        text: source.to_string(),
        items,
        kept_as_written: items,
    };
    let Some(pieces) = layout::pieces(source, &tokens, &comments) else {
        return Ok(as_written());
    };

    let mut text = String::new();
    let mut kept_as_written = 0;
    let mut last: Option<&layout::Piece<'_>> = None;
    for chunk in faithful::chunks(&program, &pieces) {
        let (Some(first), Some(end)) = (chunk.pieces.first(), chunk.pieces.last()) else {
            continue;
        };
        if last.is_some_and(|prev| first.line > prev.end_line + 1) {
            text.push('\n');
        }
        let laid_out = layout::lay_out(chunk.pieces);
        if faithful::same_chunk(&chunk, &laid_out) {
            text.push_str(&laid_out);
        } else {
            kept_as_written += chunk.items.len().max(1);
            text.push_str(source.get(first.start..end.end).unwrap_or(""));
            text.push('\n');
        }
        last = Some(end);
    }

    // The chunks were checked one by one; the file is checked as a whole.
    if !faithful::same_program(source, &program, &text) {
        return Ok(as_written());
    }
    Ok(Formatted {
        text,
        items,
        kept_as_written,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Programs that `fj fmt` used to change, lose parts of, or crash on.
    const PROGRAMS: &[(&str, &str)] = &[
        (
            "pub, doc comment and @test (audit row 15)",
            "/// Adds.\npub fn add(a: i64, b: i64) -> i64 { a + b }\n@test fn t() { assert_eq(add(1, 2), 3) }\nfn main() { println(add(1, 2)) }\n",
        ),
        (
            "loop labels",
            "fn f() {\n    'outer: while true {\n        while true {\n            break 'outer\n        }\n        continue 'outer\n    }\n}\n",
        ),
        (
            "async and const functions",
            "async fn a() -> i64 { 1 }\nconst fn c() -> i64 { 2 }\n",
        ),
        (
            "escaped braces in an f-string",
            "fn main() {\n    let n = 3\n    println(f\"{{n}} = {n}\")\n}\n",
        ),
        (
            "an expression statement that ends a block",
            "fn f() {\n    g();\n}\nfn h() -> i64 {\n    g()\n}\n",
        ),
        (
            "trait methods without a body",
            "trait Shape {\n    fn area(self) -> f64\n    fn name(&self) -> str\n}\n",
        ),
        (
            "effect declaration, effect row and handler",
            "effect Database {\n    fn query(sql: str) -> str\n}\nfn work() with Database {\n    let r = Database::query(\"q\")\n}\nfn main() {\n    handle { work() } with {\n        Database::query(sql) => {\n            resume(\"x\")\n        }\n    }\n}\n",
        ),
        (
            "macro_rules",
            "macro_rules! square { ($x:expr) => { $x * $x } }\nprintln(square!(5))\n",
        ),
        (
            "self parameters",
            "struct C { n: i64 }\nimpl C {\n    fn inc(&mut self) { self.n = self.n + 1 }\n    fn get(&self) -> i64 { self.n }\n    fn take(self) -> i64 { self.n }\n}\n",
        ),
        (
            "comments in every position",
            "// before\nfn f() { // after the brace\n    // on its own line\n    g() // after a statement\n    /* block */\n    h()\n    // last in the block\n}\n// between items\nfn k() {}\n// at the end\n",
        ),
        (
            "text outside ASCII",
            "// ñ note\nfn main() {\n    let x = 1\n    println(f\"{x + 1} ñ\")\n}\n",
        ),
        (
            "return, break and continue as match arms",
            "fn f(x: i64) -> i64 {\n    while true {\n        match x {\n            0 => return 100,\n            1 => break,\n            2 => continue,\n            _ => {}\n        }\n    }\n    7\n}\n",
        ),
        (
            "a negative literal on its own line",
            "fn g() -> i64 {\n    let a = count()\n    -1\n}\n",
        ),
        (
            "static and const items",
            "static mut COUNT: i64 = 0\nconst MAX: usize = 1024\n",
        ),
        (
            "annotated public struct",
            "pub @repr_c struct P { x: i64, y: i64 }\n",
        ),
        (
            "statements at the top level",
            "let x = 1\nlet y = x + 1\n\n// result\nprintln(y)\n",
        ),
        (
            "generics, closures and guards",
            "fn id<T>(x: T) -> T { x }\nfn main() {\n    let f = |a: i64, b: i64| -> i64 { a + b }\n    let r = match f(1, 2) {\n        n if n > 2 => 1,\n        _ => 0,\n    }\n    println(r)\n}\n",
        ),
        (
            "parentheses that group",
            "fn p(a: i64, b: i64, c: i64) -> i64 {\n    (a + b) * c - (a - (b - c))\n}\n",
        ),
        (
            "hex, binary and octal literals",
            "const A: i64 = 0xFF_00\nconst B: i64 = 0b1010\nconst C: i64 = 0o17\nconst D: f64 = 1.5e-3\n",
        ),
        (
            "kernel and device contexts",
            "@kernel fn k() -> i64 { 0 }\n@device fn d() -> i64 { 0 }\n@safe fn s() -> i64 { k() + d() }\n",
        ),
    ];

    /// The syntax tree of `source` without source positions.
    fn tree(source: &str) -> String {
        faithful::program_shape(source).expect("the text must parse")
    }

    /// Formats `source` and returns what went wrong, if anything.
    fn unfaithful(source: &str) -> Option<String> {
        let text = match format(source) {
            Ok(text) => text,
            Err(e) => return Some(format!("format failed: {e}")),
        };
        if faithful::program_shape(&text).ok() != Some(tree(source)) {
            return Some(format!("the program changed:\n{text}"));
        }
        if faithful::marks_of(&text).ok() != faithful::marks_of(source).ok() {
            return Some(format!("tokens or comments changed:\n{text}"));
        }
        match format(&text) {
            Ok(again) if again == text => None,
            Ok(again) => Some(format!(
                "formatting twice gives another text:\n{text}\n--- then ---\n{again}"
            )),
            Err(e) => Some(format!("formatting the result failed: {e}")),
        }
    }

    #[test]
    fn every_fixture_parses() {
        for (name, source) in PROGRAMS {
            assert!(
                faithful::program_shape(source).is_ok(),
                "fixture '{name}' does not parse"
            );
        }
    }

    #[test]
    fn formatting_never_changes_a_program_or_its_comments() {
        let failures: Vec<String> = PROGRAMS
            .iter()
            .filter_map(|(name, source)| unfaithful(source).map(|why| format!("[{name}] {why}")))
            .collect();
        assert!(
            failures.is_empty(),
            "{} of {} programs:\n{}",
            failures.len(),
            PROGRAMS.len(),
            failures.join("\n\n")
        );
    }

    #[test]
    fn formatting_lays_out_a_function() {
        // Spacing and indentation become canonical; the line breaks stay.
        let text = format("fn  add( a:i64,b:i64 )->i64{\n  a+b\n   }").expect("format");
        assert_eq!(text, "fn add(a: i64, b: i64) -> i64 {\n    a + b\n}\n");
        let text = format("fn  add( a:i64,b:i64 )->i64{a+b}").expect("format");
        assert_eq!(text, "fn add(a: i64, b: i64) -> i64 { a + b }\n");
    }

    #[test]
    fn formatting_formats_every_fixture() {
        // The guard keeps an item as written when its layout would change
        // it. None of these programs needs that.
        for (name, source) in PROGRAMS {
            let report = format_report(source).expect("format");
            assert_eq!(report.kept_as_written, 0, "[{name}]\n{}", report.text);
        }
    }

    #[test]
    fn formatting_keeps_what_the_audit_saw_disappear() {
        let text = format(PROGRAMS[0].1).expect("format");
        for needle in ["/// Adds.", "pub fn add", "@test"] {
            assert!(text.contains(needle), "{needle} is gone:\n{text}");
        }
    }

    #[test]
    fn formatting_counts_the_items() {
        let report = format_report("fn  f( )->i64{1}\nlet   x=f( )\n").expect("format");
        assert_eq!(report.items, 2);
        assert_eq!(report.kept_as_written, 0);
        assert_eq!(report.text, "fn f() -> i64 { 1 }\nlet x = f()\n");
    }

    #[test]
    fn formatting_keeps_blank_lines_between_statements() {
        let source = "fn main() {\n    let a = 1\n\n    // second part\n    let b = 2\n\n\n    println(a + b)\n}\n";
        assert_eq!(
            format(source).expect("format"),
            "fn main() {\n    let a = 1\n\n    // second part\n    let b = 2\n\n    println(a + b)\n}\n"
        );
    }

    #[test]
    fn formatting_rejects_text_that_does_not_parse() {
        assert!(format("fn (").is_err());
    }
}
