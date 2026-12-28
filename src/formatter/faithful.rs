//! The guard that keeps `fj fmt` from changing a program.
//!
//! The formatter used to print the syntax tree, and it did not print all of
//! it: `pub`, doc comments, `@test`, loop labels and effect declarations
//! were dropped, f-strings were unescaped, semicolons that mattered were
//! stripped, and the file was overwritten with the result
//! (HONEST_AUDIT_V37 frontend-1, tooling-1).
//!
//! Two things are compared here between a piece of source text and its
//! formatted form:
//!
//! - the syntax tree without source positions ([`shape`]), which holds
//!   everything the parser saw, and
//! - the tokens and comments in order ([`marks`]). Comments are not part of
//!   the tree; for each one the guard also keeps whether it stands at the
//!   end of a line of code or on a line of its own.
//!
//! Formatted text is used only when both are the same. The file is checked
//! in chunks, one per top-level item, so that an item the formatter cannot
//! lay out is kept as it was written and the rest is still formatted.

use std::fmt::Debug;

use crate::FjError;
use crate::lexer::token::Span;
use crate::lexer::tokenize_with_comments;
use crate::parser::ast::{Item, Program, Stmt};
use crate::parser::parse;

use super::layout::{self, Piece, PieceKind};

/// The source text of one or more top-level items that share their lines,
/// with the comments in front of them.
pub(super) struct Chunk<'a> {
    /// Tokens and comments of the chunk, in source order.
    pub pieces: &'a [Piece<'a>],
    /// The items the chunk holds; none for comments after the last item.
    pub items: &'a [Item],
}

/// Returns the debug text of the syntax tree `node` with every source
/// position removed. Two pieces of source text that differ only in layout
/// give the same shape.
pub(super) fn shape<T: Debug + ?Sized>(node: &T) -> String {
    strip_tuple_names(&strip_spans(&format!("{node:?}")))
}

/// Returns the shape of the whole program in `source`.
pub(super) fn program_shape(source: &str) -> Result<String, FjError> {
    let (tokens, _) = tokenize_with_comments(source)?;
    Ok(shape(&parse(tokens)?))
}

/// Returns what the formatter must not change in `pieces`: every token,
/// every comment, their order, and for each comment whether it follows code
/// on its line.
pub(super) fn marks(pieces: &[Piece<'_>]) -> Vec<String> {
    let mut out = Vec::with_capacity(pieces.len());
    for (at, piece) in pieces.iter().enumerate() {
        out.push(match piece.kind {
            PieceKind::Token(kind) => format!("{kind:?}"),
            PieceKind::LineComment | PieceKind::BlockComment => {
                let trailing = at > 0 && pieces[at - 1].end_line == piece.line;
                format!("comment trailing={trailing} {}", piece.text)
            }
        });
    }
    out
}

/// Returns the marks of the whole of `source`.
pub(super) fn marks_of(source: &str) -> Result<Vec<String>, FjError> {
    let (tokens, comments) = tokenize_with_comments(source)?;
    Ok(layout::pieces(source, &tokens, &comments)
        .map(|pieces| marks(&pieces))
        .unwrap_or_default())
}

/// Splits the file into chunks: each top-level item with the comments in
/// front of it and whatever follows it on its last line. Items that share a
/// line stay in one chunk, so that every chunk is whole lines.
pub(super) fn chunks<'a>(program: &'a Program, pieces: &'a [Piece<'a>]) -> Vec<Chunk<'a>> {
    let items = &program.items;
    let mut out = Vec::new();
    let (mut piece_at, mut item_at) = (0, 0);
    while item_at < items.len() {
        let (first_piece, first_item) = (piece_at, item_at);
        loop {
            let end = item_span(&items[item_at]).end;
            item_at += 1;
            while pieces.get(piece_at).is_some_and(|p| p.start < end) {
                piece_at += 1;
            }
            piece_at = end_of_line(pieces, first_piece, piece_at);
            // An item that starts on the line where this one ends belongs
            // to the same chunk.
            let reached = pieces.get(piece_at).map_or(usize::MAX, |p| p.start);
            let shares_line = items
                .get(item_at)
                .is_some_and(|next| item_span(next).start < reached);
            if !shares_line || piece_at >= pieces.len() {
                break;
            }
        }
        out.push(Chunk {
            pieces: &pieces[first_piece..piece_at],
            items: &items[first_item..item_at],
        });
    }
    if piece_at < pieces.len() {
        out.push(Chunk {
            pieces: &pieces[piece_at..],
            items: &[],
        });
    }
    out
}

/// Returns the index after the last piece on the source line that the
/// piece before `at` ends on. `first` is the first piece of the chunk.
fn end_of_line(pieces: &[Piece<'_>], first: usize, mut at: usize) -> usize {
    while at > first
        && pieces
            .get(at)
            .is_some_and(|next| next.line <= pieces[at - 1].end_line)
    {
        at += 1;
    }
    at
}

/// Returns `true` when `text` is the same code as `chunk`: the same tokens
/// and comments, and the same syntax tree.
pub(super) fn same_chunk(chunk: &Chunk<'_>, text: &str) -> bool {
    let Ok((tokens, comments)) = tokenize_with_comments(text) else {
        return false;
    };
    let same_marks = layout::pieces(text, &tokens, &comments)
        .is_some_and(|pieces| marks(&pieces) == marks(chunk.pieces));
    same_marks && parse(tokens).is_ok_and(|parsed| shape(&parsed.items[..]) == shape(chunk.items))
}

/// Returns `true` when `text` is the same program as `source`, whose syntax
/// tree is `program`.
pub(super) fn same_program(source: &str, program: &Program, text: &str) -> bool {
    let same_tree = program_shape(text).is_ok_and(|tree| tree == shape(program));
    same_tree && marks_of(text).ok() == marks_of(source).ok()
}

/// The source range of a top-level item.
fn item_span(item: &Item) -> Span {
    match item {
        Item::FnDef(f) => f.span,
        Item::StructDef(s) => s.span,
        Item::EnumDef(e) => e.span,
        Item::UnionDef(u) => u.span,
        Item::ImplBlock(i) => i.span,
        Item::TraitDef(t) => t.span,
        Item::ConstDef(c) => c.span,
        Item::StaticDef(s) => s.span,
        Item::ServiceDef(svc) => svc.span,
        Item::UseDecl(u) => u.span,
        Item::ModDecl(m) => m.span,
        Item::ExternFn(e) => e.span,
        Item::TypeAlias(ta) => ta.span,
        Item::GlobalAsm(ga) => ga.span,
        Item::EffectDecl(ed) => ed.span,
        Item::EffectComposition(ec) => ec.span,
        Item::MacroRulesDef(m) => m.span,
        Item::Stmt(s) => stmt_span(s),
    }
}

/// The source range of a statement.
fn stmt_span(stmt: &Stmt) -> Span {
    match stmt {
        Stmt::Let { span, .. }
        | Stmt::Const { span, .. }
        | Stmt::Expr { span, .. }
        | Stmt::Return { span, .. }
        | Stmt::Break { span, .. }
        | Stmt::Continue { span, .. } => *span,
        Stmt::Item(item) => item_span(item),
    }
}

/// Removes every `Span { start: N, end: M }` from the debug text of a
/// syntax tree and leaves the word `Span` in its place.
fn strip_spans(debug: &str) -> String {
    const OPEN: &str = "Span { start: ";
    let mut out = String::with_capacity(debug.len());
    let mut rest = debug;
    while let Some(at) = rest.find(OPEN) {
        out.push_str(&rest[..at]);
        let after = &rest[at + OPEN.len()..];
        match span_tail_len(after) {
            Some(len) => {
                out.push_str("Span");
                rest = &after[len..];
            }
            None => {
                out.push_str(OPEN);
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

/// Removes the number from every `"_tupN"` in the debug text of a syntax
/// tree.
///
/// The parser rewrites `let (a, b) = v` into `let _tupN = v` and one `let`
/// per name, where N is the byte offset of the statement: a position, not
/// part of the program. A variable that the program itself calls `_tup7`
/// is still told apart from `_tup8`, by the tokens ([`marks`]).
fn strip_tuple_names(debug: &str) -> String {
    const OPEN: &str = "\"_tup";
    let mut out = String::with_capacity(debug.len());
    let mut rest = debug;
    while let Some(at) = rest.find(OPEN) {
        let after = &rest[at + OPEN.len()..];
        let digits = after.bytes().take_while(u8::is_ascii_digit).count();
        out.push_str(&rest[..at + OPEN.len()]);
        rest = if digits > 0 && after[digits..].starts_with('"') {
            &after[digits..]
        } else {
            after
        };
    }
    out.push_str(rest);
    out
}

/// Returns the length of `N, end: M }` at the start of `text`, when `text`
/// starts that way.
fn span_tail_len(text: &str) -> Option<usize> {
    const MIDDLE: &str = ", end: ";
    const CLOSE: &str = " }";
    let digits = |s: &str| s.bytes().take_while(u8::is_ascii_digit).count();
    let start = digits(text);
    let rest = text.get(start..)?.strip_prefix(MIDDLE)?;
    let end = digits(rest);
    if start == 0 || end == 0 {
        return None;
    }
    rest.get(end..)?.strip_prefix(CLOSE)?;
    Some(start + MIDDLE.len() + end + CLOSE.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree(source: &str) -> String {
        program_shape(source).expect("the source must parse")
    }

    #[test]
    fn strip_spans_removes_positions_and_nothing_else() {
        assert_eq!(
            strip_spans("Ident { name: \"a\", span: Span { start: 12, end: 13 } }"),
            "Ident { name: \"a\", span: Span }"
        );
        assert_eq!(strip_spans("Int(7)"), "Int(7)");
        // Not a position: left as it is.
        assert_eq!(
            strip_spans("Span { start: x, end: 1 }"),
            "Span { start: x, end: 1 }"
        );
    }

    #[test]
    fn shape_is_the_same_for_two_layouts_of_one_program() {
        assert_eq!(
            tree("fn  add( a:i64,b:i64 )->i64{a+b}"),
            tree("fn add(a: i64, b: i64) -> i64 {\n    a + b\n}\n")
        );
    }

    #[test]
    fn shape_ignores_the_position_in_the_name_of_a_destructured_tuple() {
        assert_eq!(
            tree("let (a, b) = f()\nprintln(a + b)\n"),
            tree("\n\n\nlet   (a,b)   =   f( )\nprintln(a + b)\n")
        );
        assert_eq!(
            strip_tuple_names("name: \"_tup613\", x"),
            "name: \"_tup\", x"
        );
        // Only the generated form is touched.
        assert_eq!(strip_tuple_names("\"_tuple9\""), "\"_tuple9\"");
        assert_eq!(strip_tuple_names("\"_tup\""), "\"_tup\"");
    }

    #[test]
    fn shape_tells_programs_apart() {
        let base = tree("fn add(a: i64) -> i64 { a }");
        for other in [
            "pub fn add(a: i64) -> i64 { a }",
            "/// Doc.\nfn add(a: i64) -> i64 { a }",
            "@test fn add(a: i64) -> i64 { a }",
            "fn add(a: i64) -> i64 { a; }",
            "fn add(a: i64) -> i64 { (a) }",
            "fn add(b: i64) -> i64 { b }",
        ] {
            assert_ne!(base, tree(other), "{other}");
        }
    }

    #[test]
    fn marks_list_comments_with_their_position_on_the_line() {
        let all =
            marks_of("// first\nfn f() { // second\n    /* third */\n    g() // fourth  \n}\n")
                .unwrap();
        let comments: Vec<&str> = all
            .iter()
            .filter(|m| m.starts_with("comment "))
            .map(String::as_str)
            .collect();
        assert_eq!(
            comments,
            vec![
                "comment trailing=false // first",
                "comment trailing=true // second",
                "comment trailing=false /* third */",
                "comment trailing=true // fourth",
            ]
        );
    }

    #[test]
    fn marks_tell_a_moved_or_missing_comment_and_a_changed_token() {
        let base = marks_of("fn f() {\n    g() // note\n}\n").unwrap();
        for other in [
            "fn f() {\n    g()\n    // note\n}\n",
            "fn f() {\n    g()\n}\n",
            "fn f() {\n    // note\n    g()\n}\n",
            "fn f() {\n    h() // note\n}\n",
            "pub fn f() {\n    g() // note\n}\n",
        ] {
            assert_ne!(base, marks_of(other).unwrap(), "{other}");
        }
        // Layout alone does not change them.
        assert_eq!(base, marks_of("fn  f( ){\n g( )   // note\n}").unwrap());
    }

    #[test]
    fn chunks_are_whole_lines_and_cover_every_piece() {
        let source = "// a\nfn f() {} fn g() {} // tail\nlet x = 1\n// end\n";
        let (tokens, comments) = tokenize_with_comments(source).unwrap();
        let program = parse(tokens.clone()).unwrap();
        let pieces = layout::pieces(source, &tokens, &comments).unwrap();
        let chunks = chunks(&program, &pieces);
        let sizes: Vec<(usize, usize)> = chunks
            .iter()
            .map(|c| (c.items.len(), c.pieces.len()))
            .collect();
        // `f` and `g` share a line: one chunk with both, the comment before
        // them and the comment after them. Then `x`, then the last comment.
        assert_eq!(sizes, vec![(2, 14), (1, 4), (0, 1)]);
        let covered: usize = chunks.iter().map(|c| c.pieces.len()).sum();
        assert_eq!(covered, pieces.len());
    }
}
