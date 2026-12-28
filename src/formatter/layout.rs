//! Line-preserving layout: the part of the formatter that writes text.
//!
//! The formatter keeps every token and every comment of the source, in
//! order, with the text they have there, and it keeps the line breaks the
//! author chose. It decides three things only:
//!
//! - the indentation of each line, from the brackets that are open,
//! - the white space between two neighbours on a line,
//! - which blank lines stay (at most one in a row, none directly inside a
//!   bracket).
//!
//! Because nothing is added, removed or moved to another line, the result
//! is the same program by construction. `mod.rs` still checks every piece
//! of output against the source before it is used.
//!
//! Some operators are spelled like others and cannot be told apart from
//! their neighbours alone: `<` and `>` (comparison or type arguments), `|`
//! (bit-or or closure parameters), and `-`, `*`, `&` at the start of a line
//! (see the line rules in `docs/GRAMMAR_REFERENCE.md` §4.2). Around those
//! the white space is kept as it was written.

use crate::lexer::Comment;
use crate::lexer::token::{Token, TokenKind};

/// Spaces per indentation level.
const INDENT: usize = 4;

/// What a piece of source text is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum PieceKind<'s> {
    /// A token.
    Token(&'s TokenKind),
    /// A `//` comment.
    LineComment,
    /// A `/* */` comment.
    BlockComment,
}

/// A token or a comment, with the text it has in the source.
#[derive(Debug, Clone, Copy)]
pub(super) struct Piece<'s> {
    /// Token or comment.
    pub kind: PieceKind<'s>,
    /// Its text, without trailing white space for a comment.
    pub text: &'s str,
    /// Byte offset of its first character.
    pub start: usize,
    /// Byte offset after its last character.
    pub end: usize,
    /// Source line of its first character, counted from 0.
    pub line: usize,
    /// Source line of its last character.
    pub end_line: usize,
    /// White space, or the start of the file, stands directly before it.
    pub spaced: bool,
    /// Number of spaces directly before it, when only spaces stand there.
    pub gap: usize,
}

impl Piece<'_> {
    /// The token kind, when the piece is a token.
    fn token(&self) -> Option<&TokenKind> {
        match self.kind {
            PieceKind::Token(kind) => Some(kind),
            _ => None,
        }
    }

    /// Returns `true` for a comment.
    pub(super) fn is_comment(&self) -> bool {
        !matches!(self.kind, PieceKind::Token(_))
    }

    /// Returns `true` for `(`, `[` and `{`.
    fn opens(&self) -> bool {
        matches!(
            self.token(),
            Some(TokenKind::LParen | TokenKind::LBracket | TokenKind::LBrace)
        )
    }

    /// Returns `true` for `)`, `]` and `}`.
    fn closes(&self) -> bool {
        matches!(
            self.token(),
            Some(TokenKind::RParen | TokenKind::RBracket | TokenKind::RBrace)
        )
    }

    /// Returns `true` for a name, a keyword, a literal or an annotation:
    /// text that reads as a word.
    fn is_word(&self) -> bool {
        if self.is_comment() {
            return false;
        }
        let mut chars = self.text.chars();
        match chars.next() {
            Some(c) if c.is_alphanumeric() || c == '_' || c == '"' || c == '\'' => true,
            Some('@') => chars.next().is_some(),
            _ => false,
        }
    }
}

/// Splits `source` into its tokens and comments, in source order.
///
/// Returns `None` when a token or comment does not lie where it says it
/// does; the caller then leaves the source as it is.
pub(super) fn pieces<'s>(
    source: &'s str,
    tokens: &'s [Token],
    comments: &'s [Comment],
) -> Option<Vec<Piece<'s>>> {
    let line_starts: Vec<usize> = std::iter::once(0)
        .chain(source.match_indices('\n').map(|(at, _)| at + 1))
        .collect();
    let mut all = Vec::with_capacity(tokens.len() + comments.len());
    for token in tokens {
        if matches!(token.kind, TokenKind::Eof) {
            continue;
        }
        let kind = PieceKind::Token(&token.kind);
        let (start, end) = (token.span.start, token.span.end);
        all.push(piece_at(source, &line_starts, kind, start, end)?);
    }
    for comment in comments {
        let kind = if comment.is_block {
            PieceKind::BlockComment
        } else {
            PieceKind::LineComment
        };
        let end = comment.pos + comment.text.len();
        if source.get(comment.pos..end)? != comment.text {
            return None;
        }
        all.push(piece_at(source, &line_starts, kind, comment.pos, end)?);
    }
    all.sort_by_key(|p| p.start);
    Some(all)
}

/// Builds the piece that lies at `start..end` of `source`. `line_starts`
/// holds the byte offset of the first character of every line.
fn piece_at<'s>(
    source: &'s str,
    line_starts: &[usize],
    kind: PieceKind<'s>,
    start: usize,
    end: usize,
) -> Option<Piece<'s>> {
    let text = source.get(start..end)?;
    let text = if matches!(kind, PieceKind::BlockComment) {
        text
    } else {
        text.trim_end()
    };
    let before = source.get(..start)?;
    let line = line_starts.partition_point(|&first| first <= start) - 1;
    Some(Piece {
        kind,
        text,
        start,
        end,
        line,
        end_line: line + text.matches('\n').count(),
        spaced: before.chars().next_back().is_none_or(char::is_whitespace),
        gap: before.len() - before.trim_end_matches(' ').len(),
    })
}

/// Writes `pieces` with canonical indentation and spacing. Pieces that
/// share a source line share an output line.
pub(super) fn lay_out(pieces: &[Piece<'_>]) -> String {
    let mut out = String::new();
    // For every open bracket, the level of the line it stands on.
    let mut open: Vec<usize> = Vec::new();
    let mut last: Option<&Piece<'_>> = None;
    let mut last_code: Option<&Piece<'_>> = None;
    let mut rest = pieces;
    while let Some(first) = rest.first() {
        let len = 1 + rest
            .windows(2)
            .take_while(|pair| pair[1].line <= pair[0].end_line)
            .count();
        let (line, after) = rest.split_at(len);
        if let Some(prev) = last {
            let blank_in_source = first.line > prev.end_line + 1;
            if blank_in_source && !prev.opens() && !first.closes() {
                out.push('\n');
            }
        }
        let level = line_level(&open, last_code, line);
        write_line(&mut out, level, line);
        for piece in line {
            if piece.opens() {
                open.push(level);
            } else if piece.closes() {
                open.pop();
            }
        }
        last = line.last();
        last_code = line.iter().rev().find(|p| !p.is_comment()).or(last_code);
        rest = after;
    }
    out
}

/// Returns the indentation level of `line`, given the open brackets and the
/// last token of the line before.
fn line_level(open: &[usize], last_code: Option<&Piece<'_>>, line: &[Piece<'_>]) -> usize {
    let closers = line.iter().take_while(|p| p.closes()).count();
    if closers > 0 {
        // The line closes brackets first: it stands where the line that
        // opened the outermost of them stands.
        return open
            .len()
            .checked_sub(closers)
            .and_then(|i| open.get(i))
            .copied()
            .unwrap_or(0);
    }
    let base = open.last().map_or(0, |level| level + 1);
    base + usize::from(continues(last_code, line))
}

/// Returns `true` when `line` continues the expression of the line before:
/// that line ends in an operator that needs a right-hand side, or this one
/// starts with an operator that needs a left-hand side.
fn continues(last_code: Option<&Piece<'_>>, line: &[Piece<'_>]) -> bool {
    use TokenKind as T;
    let ends_open = last_code.and_then(Piece::token).is_some_and(|kind| {
        is_binary(kind)
            || matches!(
                kind,
                T::Minus | T::Star | T::Amp | T::Pipe | T::Dot | T::ColonColon | T::As
            )
    });
    let Some(first) = line.first().and_then(Piece::token) else {
        return ends_open;
    };
    let starts_infix = is_binary(first)
        || matches!(
            first,
            T::Lt
                | T::Gt
                | T::GtGt
                | T::Dot
                | T::DotDot
                | T::DotDotEq
                | T::Question
                | T::As
                | T::ColonColon
                | T::Where
        )
        // `- b`, `* b`, `& b` and `| b` continue; `-b`, `*b`, `&b` and `|b|`
        // start a statement.
        || (matches!(first, T::Minus | T::Star | T::Amp | T::Pipe)
            && line.get(1).is_none_or(|next| next.spaced));
    ends_open || starts_infix
}

/// Writes one line at `level`.
fn write_line(out: &mut String, level: usize, line: &[Piece<'_>]) {
    out.extend(std::iter::repeat_n(' ', level * INDENT));
    for (at, piece) in line.iter().enumerate() {
        if at > 0 && matches!(piece.kind, PieceKind::LineComment) {
            // A comment after code keeps its distance: authors line such
            // comments up in columns.
            out.extend(std::iter::repeat_n(' ', piece.gap.max(1)));
        } else if at > 0 {
            let before = at.checked_sub(2).map(|i| &line[i]);
            if space_between(before, &line[at - 1], piece) {
                out.push(' ');
            }
        }
        out.push_str(piece.text);
    }
    out.push('\n');
}

/// Operators that are always infix and take a space on both sides.
fn is_binary(kind: &TokenKind) -> bool {
    use TokenKind as T;
    matches!(
        kind,
        T::Plus
            | T::Slash
            | T::Percent
            | T::StarStar
            | T::EqEq
            | T::BangEq
            | T::LtEq
            | T::GtEq
            | T::AmpAmp
            | T::PipePipe
            | T::Caret
            | T::LtLt
            | T::Eq
            | T::PlusEq
            | T::MinusEq
            | T::StarEq
            | T::SlashEq
            | T::PercentEq
            | T::AmpEq
            | T::PipeEq
            | T::CaretEq
            | T::LtLtEq
            | T::GtGtEq
            | T::PipeGt
            | T::Arrow
            | T::FatArrow
    )
}

/// Returns `true` when an expression can end with `piece`, so that a `-`,
/// `*` or `&` after it is infix and not a prefix operator.
fn ends_operand(piece: &Piece<'_>) -> bool {
    use TokenKind as T;
    match piece.token() {
        Some(T::RParen | T::RBracket | T::RBrace | T::Question) => true,
        // Keywords after which an expression starts.
        Some(
            T::Return
            | T::In
            | T::If
            | T::While
            | T::Match
            | T::Else
            | T::Let
            | T::Mut
            | T::As
            | T::Break
            | T::Const
            | T::Static,
        ) => false,
        Some(_) => piece.is_word(),
        None => false,
    }
}

/// Decides whether a space stands between `prev` and `cur`, two neighbours
/// on one line. `before` is the piece in front of `prev`, if there is one.
fn space_between(before: Option<&Piece<'_>>, prev: &Piece<'_>, cur: &Piece<'_>) -> bool {
    use TokenKind as T;
    let keep = cur.spaced;
    let (Some(p), Some(c)) = (prev.token(), cur.token()) else {
        return true; // a comment on one side
    };
    // Punctuation that hugs its neighbour.
    if matches!(c, T::Comma | T::Semi | T::RParen | T::RBracket) {
        return false;
    }
    if matches!(p, T::LParen | T::LBracket) {
        return false;
    }
    if matches!(p, T::Comma | T::Semi) {
        return true;
    }
    if matches!(c, T::Question | T::Colon | T::Dot | T::ColonColon)
        || matches!(p, T::Dot | T::ColonColon)
    {
        return false;
    }
    if matches!(c, T::DotDot | T::DotDotEq) || matches!(p, T::DotDot | T::DotDotEq) {
        return keep;
    }
    if matches!(p, T::Colon) {
        return true;
    }
    // Braces stand apart, except the empty pair.
    if matches!(c, T::RBrace) {
        return !matches!(p, T::LBrace);
    }
    if matches!(p, T::LBrace | T::RBrace) {
        return true;
    }
    if matches!(p, T::Dollar | T::At) || matches!(c, T::At) {
        return keep;
    }
    if matches!(c, T::LBrace) {
        return true;
    }
    if is_binary(p) || is_binary(c) {
        return true;
    }
    space_around_prefix_or_call(before, prev, cur, keep)
}

/// The second half of [`space_between`]: `!`, `~`, calls, indexing, and the
/// operators that are prefix in one place and infix in another.
fn space_around_prefix_or_call(
    before: Option<&Piece<'_>>,
    prev: &Piece<'_>,
    cur: &Piece<'_>,
    keep: bool,
) -> bool {
    use TokenKind as T;
    let (Some(p), Some(c)) = (prev.token(), cur.token()) else {
        return true;
    };
    let prefix_position = |piece: Option<&Piece<'_>>| piece.is_none_or(|b| !ends_operand(b));
    match (p, c) {
        // `name!(..)` is a macro call; `!x` is a negation.
        (T::Bang, _) => {
            let macro_bang =
                before.is_some_and(|b| matches!(b.token(), Some(T::Ident(_)))) && !prev.spaced;
            macro_bang && keep
        }
        (T::Tilde, _) => false,
        (T::Ident(_), T::Bang) => keep,
        // `<`, `>` and `|` are kept as written (see the module comment).
        (T::Lt | T::Gt | T::GtGt | T::Pipe, _) | (_, T::Lt | T::Gt | T::GtGt | T::Pipe) => keep,
        // A prefix `-`, `*` or `&` hugs its operand; an infix one does not.
        (T::Minus | T::Star | T::Amp, _) => match before {
            None => keep, // first on its line: see the line rules
            Some(_) if prefix_position(before) => {
                // `- -x` and `& &x` must not become `--x` and `&&x`.
                matches!(c, T::Minus | T::Star | T::Amp) && keep
            }
            Some(_) => true,
        },
        (_, T::Minus | T::Star | T::Amp) => {
            let after_prefix = matches!(p, T::Minus | T::Star | T::Amp | T::Bang | T::Tilde);
            if after_prefix { keep } else { true }
        }
        // A call or an index hugs what it applies to.
        (T::Ident(_) | T::RParen | T::RBracket, T::LParen | T::LBracket) => false,
        (T::If | T::While | T::For | T::Match | T::Return | T::Else, T::LParen) => true,
        (_, T::LParen) if prev.is_word() => keep,
        _ if prev.is_word() && cur.is_word() => true,
        _ if prev.is_word() || cur.is_word() => match c {
            T::LParen | T::LBracket | T::Bang | T::Tilde => true,
            _ => keep || prev.is_word() && cur.is_word(),
        },
        _ => keep,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lexer::tokenize_with_comments;

    /// Lays out `source` as one piece of text.
    fn laid_out(source: &str) -> String {
        let (tokens, comments) = tokenize_with_comments(source).expect("the source must lex");
        lay_out(&pieces(source, &tokens, &comments).expect("pieces"))
    }

    #[test]
    fn spaces_inside_a_line_become_canonical() {
        assert_eq!(
            laid_out("fn   add(  a:i32,b:i32 )->i32{a+b}"),
            "fn add(a: i32, b: i32) -> i32 { a + b }\n"
        );
        assert_eq!(laid_out("let   x:i32   =   42"), "let x: i32 = 42\n");
        assert_eq!(laid_out("let v=[1,2 , 3]"), "let v = [1, 2, 3]\n");
        assert_eq!(laid_out("x=f (a) [ 0 ] . g( )"), "x = f(a)[0].g()\n");
        assert_eq!(
            laid_out("match x{1=>2,_=>3}"),
            "match x { 1 => 2, _ => 3 }\n"
        );
        assert_eq!(laid_out("'outer:while true{}"), "'outer: while true {}\n");
        assert_eq!(laid_out("if(a){b}else{c}"), "if (a) { b } else { c }\n");
    }

    #[test]
    fn prefix_operators_hug_their_operand_and_infix_ones_do_not() {
        assert_eq!(laid_out("let a=-1"), "let a = -1\n");
        assert_eq!(laid_out("let a=b-1"), "let a = b - 1\n");
        assert_eq!(laid_out("let a = b - -1"), "let a = b - -1\n");
        assert_eq!(laid_out("let p=&mut x"), "let p = &mut x\n");
        assert_eq!(laid_out("let v = *p*2"), "let v = *p * 2\n");
        assert_eq!(laid_out("return - 1"), "return -1\n");
        assert_eq!(laid_out("if ! done{}"), "if !done {}\n");
        assert_eq!(laid_out("f(-1,&x, * p)"), "f(-1, &x, *p)\n");
        assert_eq!(laid_out("let y = x as *mut u8"), "let y = x as *mut u8\n");
    }

    #[test]
    fn ambiguous_operators_keep_the_spacing_they_were_written_with() {
        assert_eq!(
            laid_out("let v: Vec<i64> = id<T>(x)"),
            "let v: Vec<i64> = id<T>(x)\n"
        );
        assert_eq!(laid_out("if a < b { c }"), "if a < b { c }\n");
        assert_eq!(laid_out("let f = |a, b| a + b"), "let f = |a, b| a + b\n");
        assert_eq!(laid_out("let m = a | b"), "let m = a | b\n");
        assert_eq!(laid_out("for i in 0..n {}"), "for i in 0..n {}\n");
        assert_eq!(laid_out("println!(x)"), "println!(x)\n");
    }

    #[test]
    fn a_line_leading_operator_stays_as_it_was_written() {
        // `-1` starts a statement; `- 1` continues the line before.
        assert_eq!(laid_out("let a = f()\n-1"), "let a = f()\n-1\n");
        assert_eq!(laid_out("let a = f()\n- 1"), "let a = f()\n    - 1\n");
        assert_eq!(laid_out("let a = b\n*p = 5"), "let a = b\n*p = 5\n");
        assert_eq!(laid_out("let a = b\n| c"), "let a = b\n    | c\n");
    }

    #[test]
    fn lines_are_indented_by_the_brackets_that_are_open() {
        assert_eq!(
            laid_out("fn f() {\nlet a = [\n1,\n2,\n]\n        g(a,\nb)\n}"),
            "fn f() {\n    let a = [\n        1,\n        2,\n    ]\n    g(a,\n        b)\n}\n"
        );
        assert_eq!(
            laid_out("let v = xs\n.map(|x| {\nx + 1\n})\n.sum()"),
            "let v = xs\n    .map(|x| {\n        x + 1\n    })\n    .sum()\n"
        );
        assert_eq!(
            laid_out("let t = a +\nb +\nc"),
            "let t = a +\n    b +\n    c\n"
        );
    }

    #[test]
    fn at_most_one_blank_line_stays_and_none_inside_a_bracket_edge() {
        assert_eq!(
            laid_out("fn f() {\n\n    a()\n\n\n\n    b()\n\n}\n\n\nfn g() {}\n"),
            "fn f() {\n    a()\n\n    b()\n}\n\nfn g() {}\n"
        );
    }

    #[test]
    fn comments_stay_where_they_are() {
        assert_eq!(
            laid_out(
                "// top\nfn f() { // open\n// own line\n  g()// after\n  /* block */ h()\n}\n"
            ),
            "// top\nfn f() { // open\n    // own line\n    g() // after\n    /* block */ h()\n}\n"
        );
    }

    #[test]
    fn comments_lined_up_after_code_stay_lined_up() {
        assert_eq!(
            laid_out("const A: i64 = 1      // one\nconst BB: i64 = 22    // two\n"),
            "const A: i64 = 1      // one\nconst BB: i64 = 22    // two\n"
        );
    }

    #[test]
    fn an_operand_of_inline_assembly_keeps_its_spelling() {
        assert_eq!(laid_out("in(\"r\") value"), "in(\"r\") value\n");
        assert_eq!(laid_out("for i in (0..3) {}"), "for i in (0..3) {}\n");
    }

    #[test]
    fn text_inside_a_string_or_a_block_comment_is_not_touched() {
        assert_eq!(
            laid_out("let s = \"a  ,b\"\n/* x\n      y */\nlet t = 1"),
            "let s = \"a  ,b\"\n/* x\n      y */\nlet t = 1\n"
        );
    }
}
