// Nightly clippy allow-list — lints that differ between stable and nightly.
// TODO: remove each allow when the lint stabilizes and code is updated.
// - collapsible_if: Edition 2024 expanded scope (nightly 2025-03+)
#![allow(clippy::collapsible_if)]
// V26 A2.5: machine-enforce CLAUDE.md §6.3 "NEVER use .unwrap() in src/".
// Scoped via cfg_attr(not(test)) so the lint only applies to production
// builds — test code (#[cfg(test)] modules and #[test] functions) can
// still use .unwrap() freely. Verified zero production unwraps in V26
// A2.3 (commit 968beaa); this lint locks in that state for future code.
#![cfg_attr(not(test), deny(clippy::unwrap_used))]

//! # Fajar Lang
//!
//! A statically-typed systems programming language for OS development and AI/ML.
//!
//! ## Architecture
//!
//! ```text
//! Source (.fj) → Lexer → Parser → Analyzer → Interpreter
//!                                              ├── OS Runtime
//!                                              └── ML Runtime
//! ```
//!
//! ## Modules
//!
//! - [`lexer`] — Tokenization (`&str` → `Vec<Token>`)
//! - [`parser`] — Parsing (`Vec<Token>` → `Program` AST)
//! - [`analyzer`] — Semantic analysis (Phase 2+)
//! - [`interpreter`] — Tree-walking evaluation
//! - [`runtime`] — OS and ML execution backends

pub mod accelerator;
pub mod analyzer;
pub mod bsp;
pub mod codegen;
pub mod compiler;
pub mod concurrency_v2;
pub mod const_alloc;
pub mod const_generics;
pub mod const_traits;
pub mod debugger;
pub mod debugger_v2;
pub mod dependent;
pub mod deployment;
// distributed extracted to fajarkraton/fajar-distributed at Phase F.5 (Compass §5.1).
pub mod docgen;
pub mod ffi_v2;
pub mod formatter;
pub mod gpu_codegen;
pub mod gui;
pub mod hardening;
pub mod hw;
pub mod interpreter;
pub mod jit;
pub mod lexer;
pub mod lsp;
pub mod lsp_v3;
pub mod macros;
pub mod macros_v12;
pub mod ml_advanced;
pub mod package;
pub mod parser;
pub mod playground;
pub mod plugin;
pub mod profiler;
pub mod runtime;
pub mod selfhost;
pub mod stdlib_v3;
pub mod testing;
pub mod verify;
pub mod vm;
// wasi_p2 extracted to fajarkraton/fajar-wasi-p2 at Phase E.5 (Compass §5.1).
pub mod wasi_v12;

use analyzer::SemanticError;
use interpreter::RuntimeError;
use lexer::LexError;
use parser::ParseError;

/// Top-level error type for the Fajar Lang pipeline.
///
/// Each variant wraps the actual error types from each compilation stage.
/// Errors are collected (not fail-fast) to provide comprehensive diagnostics.
///
/// # Examples
///
/// ```
/// use fajar_lang::interpreter::Interpreter;
///
/// let mut interp = Interpreter::new();
/// let result = interp.eval_source("let x: i64 = 42");
/// assert!(result.is_ok());
/// ```
#[derive(Debug)]
pub enum FjError {
    /// Tokenization errors (e.g., unterminated string, invalid number).
    Lex(Vec<LexError>),
    /// Syntax errors (e.g., unexpected token, missing delimiter).
    Parse(Vec<ParseError>),
    /// Type/scope errors (e.g., undefined variable, type mismatch).
    Semantic(Vec<SemanticError>),
    /// Execution errors (e.g., division by zero, stack overflow).
    Runtime(RuntimeError),
}

impl std::fmt::Display for FjError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            FjError::Lex(errors) => {
                for e in errors {
                    writeln!(f, "lex error: {e}")?;
                }
                Ok(())
            }
            FjError::Parse(errors) => {
                for e in errors {
                    writeln!(f, "parse error: {e}")?;
                }
                Ok(())
            }
            FjError::Semantic(errors) => {
                for e in errors {
                    writeln!(f, "semantic error: {e}")?;
                }
                Ok(())
            }
            FjError::Runtime(e) => write!(f, "runtime error: {e}"),
        }
    }
}

impl std::error::Error for FjError {}

impl From<Vec<LexError>> for FjError {
    fn from(errors: Vec<LexError>) -> Self {
        FjError::Lex(errors)
    }
}

impl From<Vec<ParseError>> for FjError {
    fn from(errors: Vec<ParseError>) -> Self {
        FjError::Parse(errors)
    }
}

impl From<Vec<SemanticError>> for FjError {
    fn from(errors: Vec<SemanticError>) -> Self {
        FjError::Semantic(errors)
    }
}

impl From<RuntimeError> for FjError {
    fn from(error: RuntimeError) -> Self {
        FjError::Runtime(error)
    }
}

// ═══════════════════════════════════════════════════════════════════════
// miette diagnostic integration
// ═══════════════════════════════════════════════════════════════════════

use lexer::token::Span;

/// A diagnostic error that wraps any Fajar Lang error with source code
/// for beautiful miette-powered error display.
#[derive(Debug)]
pub struct FjDiagnostic {
    /// The error message.
    pub message: String,
    /// The error code (e.g., "LE001", "SE004").
    pub code: Option<String>,
    /// Severity label ("error" or "warning").
    pub severity: miette::Severity,
    /// The highlighted source span.
    pub span: Option<Span>,
    /// Help text.
    pub help: Option<String>,
    /// The source code.
    pub source_code: miette::NamedSource<String>,
}

impl std::fmt::Display for FjDiagnostic {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.message)
    }
}

impl std::error::Error for FjDiagnostic {}

impl miette::Diagnostic for FjDiagnostic {
    fn code<'a>(&'a self) -> Option<Box<dyn std::fmt::Display + 'a>> {
        self.code
            .as_ref()
            .map(|c| Box::new(c.clone()) as Box<dyn std::fmt::Display>)
    }

    fn severity(&self) -> Option<miette::Severity> {
        Some(self.severity)
    }

    fn help<'a>(&'a self) -> Option<Box<dyn std::fmt::Display + 'a>> {
        self.help
            .as_ref()
            .map(|h| Box::new(h.clone()) as Box<dyn std::fmt::Display>)
    }

    fn source_code(&self) -> Option<&dyn miette::SourceCode> {
        Some(&self.source_code)
    }

    fn labels(&self) -> Option<Box<dyn Iterator<Item = miette::LabeledSpan> + '_>> {
        self.span.map(|s| {
            let label = miette::LabeledSpan::at(s.start..s.end, &self.message);
            Box::new(std::iter::once(label)) as Box<dyn Iterator<Item = miette::LabeledSpan>>
        })
    }
}

impl FjDiagnostic {
    /// Creates a diagnostic from a LexError.
    pub fn from_lex_error(e: &LexError, filename: &str, source: &str) -> Self {
        let (code, span, help) = match e {
            LexError::UnexpectedChar { span, .. } => (
                "LE001",
                *span,
                Some("check for typos or unsupported characters".into()),
            ),
            LexError::UnterminatedString { span, .. } => (
                "LE002",
                *span,
                Some("add closing `\"` to terminate the string".into()),
            ),
            LexError::UnterminatedBlockComment { span, .. } => (
                "LE003",
                *span,
                Some("add `*/` to close the block comment".into()),
            ),
            LexError::InvalidNumber { span, .. } => {
                ("LE004", *span, Some("check the number format".into()))
            }
            LexError::InvalidEscape { span, .. } => (
                "LE005",
                *span,
                Some("valid escapes: \\n \\t \\r \\\\ \\' \\\" \\0".into()),
            ),
            LexError::NumberOverflow { span, .. } => (
                "LE006",
                *span,
                Some("number exceeds maximum value for integer type".into()),
            ),
            LexError::EmptyCharLiteral { span, .. } => (
                "LE007",
                *span,
                Some("put a character between the quotes: 'a'".into()),
            ),
            LexError::MultiCharLiteral { span, .. } => (
                "LE008",
                *span,
                Some("character literal must contain exactly one character".into()),
            ),
            LexError::InvalidCharLiteral { span, .. } => (
                "LE004",
                *span,
                Some("check character literal syntax".into()),
            ),
            LexError::UnknownAnnotation { span, .. } => (
                "LE001",
                *span,
                Some("valid annotations: @kernel @device @safe @unsafe @ffi @noinline @interrupt @test @app @host (and others — see src/lexer/token.rs ANNOTATIONS)".into()),
            ),
        };
        FjDiagnostic {
            message: e.to_string(),
            code: Some(code.into()),
            severity: miette::Severity::Error,
            span: Some(span),
            help,
            source_code: miette::NamedSource::new(filename, source.to_string()),
        }
    }

    /// Creates a diagnostic from a ParseError.
    pub fn from_parse_error(e: &ParseError, filename: &str, source: &str) -> Self {
        let (code, span) = match e {
            ParseError::UnexpectedToken { span, .. } => ("PE001", Some(*span)),
            ParseError::ExpectedExpression { span, .. } => ("PE002", Some(*span)),
            ParseError::ExpectedType { span, .. } => ("PE003", Some(*span)),
            ParseError::ExpectedPattern { span, .. } => ("PE004", Some(*span)),
            ParseError::ExpectedIdentifier { span, .. } => ("PE005", Some(*span)),
            ParseError::UnexpectedEof { span } => ("PE006", Some(*span)),
            ParseError::InvalidPattern { span, .. } => ("PE007", Some(*span)),
            ParseError::DuplicateField { span, .. } => ("PE008", Some(*span)),
            ParseError::TrailingSeparator { span, .. } => ("PE009", Some(*span)),
            ParseError::InvalidAnnotation { span, .. } => ("PE010", Some(*span)),
            ParseError::ModuleFileNotFound { span, .. } => ("PE011", Some(*span)),
            ParseError::TooDeeplyNested { span, .. } => ("PE012", Some(*span)),
        };
        FjDiagnostic {
            message: e.to_string(),
            code: Some(code.into()),
            severity: miette::Severity::Error,
            span,
            help: None,
            source_code: miette::NamedSource::new(filename, source.to_string()),
        }
    }

    /// Creates a diagnostic from a SemanticError.
    pub fn from_semantic_error(e: &SemanticError, filename: &str, source: &str) -> Self {
        let code = match e {
            SemanticError::UndefinedVariable { .. } => "SE001",
            SemanticError::UndefinedFunction { .. } => "SE002",
            SemanticError::UndefinedType { .. } => "SE003",
            SemanticError::TypeMismatch { .. } => "SE004",
            SemanticError::ArgumentCountMismatch { .. } => "SE005",
            SemanticError::DuplicateDefinition { .. } => "SE006",
            SemanticError::ImmutableAssignment { .. } => "SE007",
            SemanticError::MissingReturn { .. } => "SE008",
            SemanticError::UnusedVariable { .. } => "SE009",
            SemanticError::UnreachableCode { .. } => "SE010",
            SemanticError::NonExhaustiveMatch { .. } => "SE011",
            SemanticError::MissingField { .. } => "SE012",
            SemanticError::BreakOutsideLoop { .. } => "SE007",
            SemanticError::ReturnOutsideFunction { .. } => "SE007",
            SemanticError::HeapAllocInKernel { .. } => "KE001",
            SemanticError::TensorInKernel { .. } => "KE002",
            SemanticError::DeviceCallInKernel { .. } => "KE003",
            SemanticError::RawPointerInDevice { .. } => "DE001",
            SemanticError::KernelCallInDevice { .. } => "DE002",
            SemanticError::FfiUnsafeType { .. } => "SE013",
            SemanticError::UseAfterMove { .. } => "ME001",
            SemanticError::MoveWhileBorrowed { .. } => "ME003",
            SemanticError::MutBorrowConflict { .. } => "ME004",
            SemanticError::ImmBorrowConflict { .. } => "ME005",
            SemanticError::TraitBoundNotSatisfied { .. } => "SE014",
            SemanticError::UnknownTrait { .. } => "SE015",
            SemanticError::CannotInferType { .. } => "SE013",
            SemanticError::TraitMethodSignatureMismatch { .. } => "SE016",
            SemanticError::TensorShapeMismatch { .. } => "TE001",
            SemanticError::SymbolicDimMismatch { .. } => "TE011",
            SemanticError::HardwareAccessInSafe { .. } => "SE020",
            SemanticError::AsmInSafeContext { .. } => "KE005",
            SemanticError::AsmInDeviceContext { .. } => "KE006",
            SemanticError::AwaitOutsideAsync { .. } => "SE017",
            SemanticError::NotSendType { .. } => "SE018",
            SemanticError::UnusedImport { .. } => "SE019",
            SemanticError::UnreachablePattern { .. } => "SE020",
            SemanticError::LifetimeMismatch { .. } => "SE021",
            SemanticError::LifetimeConflict { .. } => "ME009",
            SemanticError::DanglingReference { .. } => "ME010",
            SemanticError::RawPointerInNpu { .. } => "NE001",
            SemanticError::HeapAllocInNpu { .. } => "NE002",
            SemanticError::OsPrimitiveInNpu { .. } => "NE003",
            SemanticError::KernelCallInNpu { .. } => "NE004",
            SemanticError::LinearNotConsumed { .. } => "ME010",
            SemanticError::UndeclaredEffect { .. } => "EE001",
            SemanticError::UnknownEffect { .. } => "EE002",
            SemanticError::EffectForbiddenInContext { .. } => "EE006",
            SemanticError::ResumeOutsideHandler { .. } => "EE005",
            SemanticError::DuplicateEffectDecl { .. } => "EE004",
            SemanticError::MessageTooLarge { .. } => "IPC001",
            SemanticError::IpcTypeMismatch { .. } => "IPC002",
            SemanticError::IndexOutOfBounds { .. } => "SE022",
            SemanticError::QuantizedNotDequantized { .. } => "SE023",
            SemanticError::UseAfterMoveArray { .. } => "SE024",
            SemanticError::UndefinedMacro { .. } => "SE025",
            SemanticError::ImportedFileError { .. } => "SE026",
            SemanticError::ReferencesNotImplemented { .. } => "SE027",
        };
        let severity = if e.is_warning() {
            miette::Severity::Warning
        } else {
            miette::Severity::Error
        };
        FjDiagnostic {
            message: e.to_string(),
            code: Some(code.into()),
            severity,
            span: Some(e.span()),
            help: e.hint(),
            source_code: miette::NamedSource::new(filename, source.to_string()),
        }
    }

    /// Creates a diagnostic from a RuntimeError with optional source span.
    pub fn from_runtime_error(e: &RuntimeError, filename: &str, source: &str) -> Self {
        Self::from_runtime_error_with_span(e, None, filename, source)
    }

    /// Creates a diagnostic from a RuntimeError with a source span for display.
    pub fn from_runtime_error_with_span(
        e: &RuntimeError,
        span: Option<Span>,
        filename: &str,
        source: &str,
    ) -> Self {
        // Extract error code from the error message prefix
        let code = e.to_string();
        let error_code = if code.starts_with("RE") {
            code.split(':').next().map(|s| s.to_string())
        } else {
            None
        };
        FjDiagnostic {
            message: e.to_string(),
            code: error_code,
            severity: miette::Severity::Error,
            span,
            help: None,
            source_code: miette::NamedSource::new(filename, source.to_string()),
        }
    }

    /// Renders this diagnostic to stderr using miette's graphical handler.
    pub fn eprint(&self) {
        use miette::GraphicalReportHandler;
        let handler = GraphicalReportHandler::new();
        let mut output = String::new();
        let _ = match self.clipped() {
            Some(clipped) => handler.render_report(&mut output, &clipped),
            None => handler.render_report(&mut output, self),
        };
        eprint!("{output}");
    }

    /// A copy of this diagnostic in which no source line is longer than
    /// [`MAX_DIAGNOSTIC_LINE`]: of the line with the error, the part around
    /// the error; of the others, the beginning. `None` when no line is that
    /// long.
    ///
    /// A generated line of tens of thousands of characters used to be
    /// echoed whole, twice (the line, and the line that underlines the
    /// error in it).
    pub fn clipped(&self) -> Option<Self> {
        let source: &str = self.source_code.inner();
        if source.lines().all(|line| line.len() <= MAX_DIAGNOSTIC_LINE) {
            return None;
        }
        let (text, span) = clip_long_lines(source, self.span);
        // The position printed with the excerpt is a position in the
        // excerpt. Say where the error is in the line as written.
        let column = self.span.and_then(|span| {
            let before = source.get(..span.start)?;
            let line_start = before.rfind('\n').map_or(0, |at| at + 1);
            Some(before[line_start..].chars().count() + 1)
        });
        let note = column.map(|column| {
            format!("long lines are shown in part; the error is at column {column} of its line")
        });
        let help = match (&self.help, note) {
            (Some(help), Some(note)) => Some(format!("{help}\n{note}")),
            (Some(help), None) => Some(help.clone()),
            (None, note) => note,
        };
        Some(Self {
            message: self.message.clone(),
            code: self.code.clone(),
            severity: self.severity,
            span,
            help,
            source_code: miette::NamedSource::new(self.source_code.name(), text),
        })
    }
}

/// The most bytes of one source line that a diagnostic shows.
pub const MAX_DIAGNOSTIC_LINE: usize = 160;

/// Shortens every line of `source` that is longer than
/// [`MAX_DIAGNOSTIC_LINE`] and moves `span` to where its text is in the
/// result. Cut ends are marked with `…`.
fn clip_long_lines(source: &str, span: Option<Span>) -> (String, Option<Span>) {
    const MARK: &str = "…";
    let mut out = String::new();
    let (mut new_start, mut new_end) = (None, None);
    let mut line_start = 0;
    for line in source.split_inclusive('\n') {
        let body = line.trim_end_matches(['\n', '\r']);
        let line_end = line_start + line.len();
        // An error at the end of a file that does not end with a newline
        // belongs to the last line.
        let at_open_end = line_end == source.len() && body.len() == line.len();
        // Where in this line the error starts, if it starts here.
        let error_at = span
            .map(|span| span.start)
            .filter(|&start| start >= line_start)
            .filter(|&start| start < line_end || (start == line_end && at_open_end))
            .map(|start| (start - line_start).min(body.len()));
        let (from, to) = shown_part(body, error_at);
        if from > 0 {
            out.push_str(MARK);
        }
        // Where a position of this line is in the result.
        let shown_at = out.len();
        let moved = |position: usize| shown_at + position.clamp(from, to) - from;
        if let Some(span) = span {
            if error_at.is_some() {
                new_start = Some(moved(span.start - line_start));
            }
            if new_end.is_none() && (line_start..=line_end).contains(&span.end) {
                new_end = Some(moved(span.end - line_start));
            }
        }
        out.push_str(&body[from..to]);
        if to < body.len() {
            out.push_str(MARK);
        }
        out.push_str(&line[body.len()..]);
        line_start = line_end;
    }
    let span = span.map(|span| place_span(&out, span, new_start, new_end));
    (out, span)
}

/// The part `from..to` of one line that a diagnostic shows: all of a short
/// line; of a long one the beginning, or, when the error starts at byte
/// `error_at` of it, the part around the error. Both ends are on character
/// boundaries.
fn shown_part(body: &str, error_at: Option<usize>) -> (usize, usize) {
    if body.len() <= MAX_DIAGNOSTIC_LINE {
        return (0, body.len());
    }
    let from = error_at.map_or(0, |at| at.saturating_sub(MAX_DIAGNOSTIC_LINE / 2));
    let to = (from + MAX_DIAGNOSTIC_LINE).min(body.len());
    let from = (0..=from)
        .rev()
        .find(|&i| body.is_char_boundary(i))
        .unwrap_or(0);
    let to = (to..=body.len())
        .find(|&i| body.is_char_boundary(i))
        .unwrap_or(body.len());
    (from, to)
}

/// The span of an error in the shortened text `out`, from where its two
/// ends were found there. An end that was not found (the end of the file, a
/// span that is not in the source) is the end of the text.
fn place_span(out: &str, span: Span, start: Option<usize>, end: Option<usize>) -> Span {
    // On a character boundary inside the text, whatever the span was.
    let snap = |at: usize| {
        let mut at = at.min(out.len());
        while !out.is_char_boundary(at) {
            at -= 1;
        }
        at
    };
    let start = snap(start.unwrap_or(out.len()));
    let mut end = snap(end.unwrap_or(out.len())).max(start);
    if end == start && span.end > span.start {
        // The cut left nothing of it: mark one character.
        end += out[start..].chars().next().map_or(0, char::len_utf8);
    }
    Span::new(start, end)
}

#[cfg(test)]
mod clip_tests {
    use super::*;

    /// The text that `span` covers.
    fn under(text: &str, span: Span) -> &str {
        &text[span.start..span.end]
    }

    #[test]
    fn short_lines_are_left_alone() {
        let source = "let a = 1\nlet b = oops\n";
        let span = Span::new(18, 22);
        let (text, moved) = clip_long_lines(source, Some(span));
        assert_eq!(text, source);
        assert_eq!(moved, Some(span));
    }

    #[test]
    fn the_window_of_a_long_line_holds_the_error() {
        let source = format!("let a = [{}oops, 2]\nlet b = 1\n", "1, ".repeat(5_000));
        let at = source.find("oops").expect("the word");
        let (text, moved) = clip_long_lines(&source, Some(Span::new(at, at + 4)));
        let moved = moved.expect("a span");
        assert_eq!(under(&text, moved), "oops");
        let first = text.lines().next().expect("a line");
        // Cut at the front; the error is near the end of the line, so the
        // window reaches it.
        assert!(
            first.starts_with('…') && first.ends_with("oops, 2]"),
            "{first}"
        );
        assert!(first.len() <= MAX_DIAGNOSTIC_LINE + 2 * '…'.len_utf8());
        assert!(text.ends_with("\nlet b = 1\n"));
    }

    #[test]
    fn an_error_after_a_long_line_keeps_its_place() {
        let source = format!("let a = [{}2]\nlet b = oops\n", "1, ".repeat(5_000));
        let at = source.find("oops").expect("the word");
        let (text, moved) = clip_long_lines(&source, Some(Span::new(at, at + 4)));
        assert_eq!(under(&text, moved.expect("a span")), "oops");
        // The long line is cut at its beginning and marked.
        let first = text.lines().next().expect("a line");
        assert!(
            first.starts_with("let a = [1, ") && first.ends_with('…'),
            "{first}"
        );
    }

    #[test]
    fn a_cut_never_splits_a_character() {
        let source = format!("let s = \"{}\" + oops\n", "é".repeat(4_000));
        let at = source.find("oops").expect("the word");
        let (text, moved) = clip_long_lines(&source, Some(Span::new(at, at + 4)));
        assert_eq!(under(&text, moved.expect("a span")), "oops");
    }

    #[test]
    fn a_span_longer_than_the_window_is_cut_to_it() {
        let source = format!("let a = [{}2]\n", "1, ".repeat(5_000));
        let (text, moved) = clip_long_lines(&source, Some(Span::new(8, source.len() - 1)));
        let moved = moved.expect("a span");
        assert!(moved.start < moved.end && moved.end <= text.len());
        assert!(under(&text, moved).starts_with("[1, 1, "));
    }

    #[test]
    fn a_clipped_diagnostic_says_where_the_error_is_in_the_full_line() {
        let source = format!("let a = [{}oops, 2]\n", "1, ".repeat(5_000));
        let at = source.find("oops").expect("the word");
        let diagnostic = FjDiagnostic {
            message: "m".into(),
            code: None,
            severity: miette::Severity::Error,
            span: Some(Span::new(at, at + 4)),
            help: Some("did you mean 'pop'?".into()),
            source_code: miette::NamedSource::new("f.fj", source),
        };
        let clipped = diagnostic.clipped().expect("a long line");
        let help = clipped.help.expect("help");
        assert!(help.starts_with("did you mean 'pop'?\n"), "{help}");
        assert!(
            help.ends_with(&format!("column {} of its line", at + 1)),
            "{help}"
        );
    }

    #[test]
    fn an_error_at_the_end_of_the_file_keeps_its_label() {
        let source = format!("let a = [{}2]\nlet b = (", "1, ".repeat(5_000));
        let end = source.len();
        let (text, moved) = clip_long_lines(&source, Some(Span::new(end, end)));
        assert_eq!(moved, Some(Span::new(text.len(), text.len())));
    }

    #[test]
    fn an_empty_span_stays_empty() {
        let source = format!("let a = [{}2]\nlet b = oops\n", "1, ".repeat(5_000));
        let at = source.find("oops").expect("the word");
        let (text, moved) = clip_long_lines(&source, Some(Span::new(at, at)));
        let moved = moved.expect("a span");
        assert_eq!(moved.start, moved.end);
        assert!(text[moved.start..].starts_with("oops"));
    }

    #[test]
    fn a_span_outside_the_source_is_not_a_panic() {
        let source = format!("let a = [{}2]\n", "1, ".repeat(5_000));
        let outside = source.len() + 40;
        let diagnostic = FjDiagnostic {
            message: "m".into(),
            code: None,
            severity: miette::Severity::Error,
            span: Some(Span::new(outside, outside + 3)),
            help: None,
            source_code: miette::NamedSource::new("f.fj", source),
        };
        let clipped = diagnostic.clipped().expect("a long line");
        let span = clipped.span.expect("a span");
        assert!(span.end <= clipped.source_code.inner().len());
        assert!(clipped.help.is_none(), "no column can be named");
    }

    #[test]
    fn a_diagnostic_without_long_lines_is_not_copied() {
        let diagnostic = FjDiagnostic {
            message: "m".into(),
            code: None,
            severity: miette::Severity::Error,
            span: Some(Span::new(0, 1)),
            help: None,
            source_code: miette::NamedSource::new("f.fj", "let a = 1\n".to_string()),
        };
        assert!(diagnostic.clipped().is_none());
    }
}
