//! The examples and the code of the documentation, checked and run.
//!
//! Every `examples/**/*.fj` must pass `fj check`, run on the interpreter
//! to status 0 and print what `tests/examples/expected/<path>.out` holds.
//! Every `fajar` code block of `README.md`, `docs/TUTORIAL.md`,
//! `docs/EXAMPLES.md` and the book must pass `fj check` and run to
//! status 0.
//!
//! What does not is listed with the reason: an example in
//! `tests/examples/exceptions.txt`, a block in
//! `tests/examples/doc_blocks.txt`. As in the conformance corpus, a test
//! fails on a failure that is not listed and on a line that is no longer
//! needed. `tests/examples/README.md` has the rules.
//!
//! Linux only: an example may print what the machine is, and the expected
//! outputs were recorded on Linux. On another system these tests do not
//! exist, so that they are not reported as passed.

#![cfg(target_os = "linux")]

mod common;

use common::{Scratch, audit_findings, fj_command, in_parallel, run_capped_in};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::Duration;

const ROOT: &str = env!("CARGO_MANIFEST_DIR");

/// Set to write the expected output of the examples, and the list of the
/// blocks that fail, from what `fj` does now.
const BLESS: &str = "FJ_EXAMPLES_BLESS";

/// How long an example may run. The ones that take longer in a debug
/// build are listed as `check-only`.
const EXAMPLE_LIMIT: Duration = Duration::from_secs(30);

/// How long a block of the documentation may run.
const BLOCK_LIMIT: Duration = Duration::from_secs(10);

/// The documents whose code blocks are checked, besides the book.
const DOCUMENTS: [&str; 3] = ["README.md", "docs/TUTORIAL.md", "docs/EXAMPLES.md"];

fn repo(path: &str) -> PathBuf {
    Path::new(ROOT).join(path)
}

/// Whether two outputs are the same but for the end of the last line.
fn same_text(a: &str, b: &str) -> bool {
    a.trim_end() == b.trim_end()
}

/// The files below `dir` with the extension `extension`, as paths from the
/// root of the repository, sorted.
fn files_below(dir: &str, extension: &str) -> Vec<String> {
    fn walk(dir: &Path, extension: &str, found: &mut Vec<PathBuf>) {
        for entry in std::fs::read_dir(dir).unwrap_or_else(|e| panic!("{}: {e}", dir.display())) {
            let path = entry.expect("a directory entry").path();
            if path.is_dir() {
                walk(&path, extension, found);
            } else if path.extension().is_some_and(|found| found == extension) {
                found.push(path);
            }
        }
    }
    let mut found = Vec::new();
    if repo(dir).is_dir() {
        walk(&repo(dir), extension, &mut found);
    }
    let mut names: Vec<String> = found
        .iter()
        .map(|path| {
            path.strip_prefix(ROOT)
                .expect("below the root")
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    names.sort();
    names
}

/// Copies the directory `from` to `to`.
fn copy_tree(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).expect("create a directory");
    for entry in std::fs::read_dir(from).expect("read a directory") {
        let entry = entry.expect("a directory entry");
        let target = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy_tree(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), &target).expect("copy a file");
        }
    }
}

// ── the examples ──────────────────────────────────────────────────────────

/// Why an example is not simply checked, run and compared.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Exception {
    /// `fj check` rejects it. Cites a finding.
    CheckError,
    /// It passes `fj check` and stops with an error. Cites a finding.
    RunError,
    /// It is checked and not run: it waits for a client, or takes too long
    /// in a debug build. Gives the reason.
    CheckOnly,
    /// It is run, and what it prints is not compared: that differs from
    /// run to run, or from machine to machine. Gives the reason.
    RunOnly,
}

impl Exception {
    fn word(self) -> &'static str {
        match self {
            Exception::CheckError => "check-error",
            Exception::RunError => "run-error",
            Exception::CheckOnly => "check-only",
            Exception::RunOnly => "run-only",
        }
    }

    /// Whether the line must cite a finding of the audit.
    fn is_a_failure(self) -> bool {
        matches!(self, Exception::CheckError | Exception::RunError)
    }
}

/// The lines `<example> <kind> <finding or reason>` of the list of
/// exceptions, by example.
fn parse_exceptions(text: &str) -> Result<BTreeMap<String, (Exception, String)>, String> {
    let mut listed = BTreeMap::new();
    for (number, line) in text.lines().enumerate() {
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        let mut fields = line.splitn(3, char::is_whitespace);
        let (Some(example), Some(kind), Some(why)) = (fields.next(), fields.next(), fields.next())
        else {
            return Err(format!(
                "line {}: expected `<example> <kind> <why>`: {line}",
                number + 1
            ));
        };
        let kind = [
            Exception::CheckError,
            Exception::RunError,
            Exception::CheckOnly,
            Exception::RunOnly,
        ]
        .into_iter()
        .find(|known| known.word() == kind)
        .ok_or_else(|| format!("line {}: `{kind}` is not a kind", number + 1))?;
        let why = why.trim().to_string();
        if why.is_empty() || (kind.is_a_failure() && why.contains(char::is_whitespace)) {
            return Err(format!(
                "line {}: a failure cites one finding, another line gives a reason: {line}",
                number + 1
            ));
        }
        if listed.insert(example.to_string(), (kind, why)).is_some() {
            return Err(format!("line {}: {example} is listed twice", number + 1));
        }
    }
    Ok(listed)
}

/// What `fj` did with an example.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Seen {
    /// Whether `fj check` accepted it.
    checks: bool,
    /// The standard output of a run that ended with status 0; `Err` for a
    /// run that failed or had to be ended; `None` when it was not run.
    run: Option<Result<String, String>>,
}

/// What is wrong with an example, given what it is listed as and the
/// output that was recorded for it. `None`: nothing.
fn example_problem(
    listed: Option<Exception>,
    seen: &Seen,
    expected: Option<&str>,
) -> Option<String> {
    let runs = matches!(seen.run, Some(Ok(_)));
    match listed {
        None | Some(Exception::CheckOnly) | Some(Exception::RunOnly) if !seen.checks => {
            Some("does not pass `fj check`".into())
        }
        Some(Exception::CheckError) if seen.checks => {
            Some("NO LONGER NEEDED: it passes `fj check`; remove its line".into())
        }
        Some(Exception::CheckError) | Some(Exception::CheckOnly) => None,
        Some(Exception::RunError) if !seen.checks => {
            Some("CHANGED: it is listed as run-error and now fails `fj check`".into())
        }
        Some(Exception::RunError) if runs => {
            Some("NO LONGER NEEDED: it runs; remove its line".into())
        }
        Some(Exception::RunError) => None,
        None | Some(Exception::RunOnly) => match (&seen.run, listed, expected) {
            (Some(Err(why)), _, _) => Some(format!("does not run: {why}")),
            (None, _, _) => Some("was not run".into()),
            (Some(Ok(_)), Some(_), _) => None,
            (Some(Ok(_)), None, None) => {
                Some(format!("has no recorded output ({BLESS}=1 records it)"))
            }
            (Some(Ok(printed)), None, Some(expected)) if same_text(printed, expected) => None,
            (Some(Ok(_)), None, Some(_)) => {
                Some("prints something else than its recorded output".into())
            }
        },
    }
}

/// Where the output of the example `example` is recorded.
fn expected_file(example: &str) -> PathBuf {
    let below = example.strip_prefix("examples/").expect("an example");
    repo("tests/examples/expected").join(format!("{below}.out"))
}

/// The first `limit` characters of the end of `text`, on one line.
fn tail(text: &str, limit: usize) -> String {
    let flat = text.trim().replace('\n', " | ");
    let skip = flat.chars().count().saturating_sub(limit);
    flat.chars().skip(skip).collect()
}

/// Checks `example` and runs it, unless it is listed as not to be run, in
/// the copy of the examples at `copy`.
fn see_example(copy: &Scratch, example: &str, listed: Option<Exception>) -> Seen {
    let file = copy.0.join(example);
    let dir = file.parent().expect("the directory of an example");
    let name = file
        .file_name()
        .expect("a file name")
        .to_str()
        .expect("a utf-8 name");
    let fj =
        |command: &str| run_capped_in(dir, &copy.0, fj_command(&[command, name]), EXAMPLE_LIMIT);
    let checks = fj("check").is_some_and(|check| check.code == Some(0));
    let wanted = checks && listed != Some(Exception::CheckOnly);
    let run = wanted.then(|| match fj("run") {
        None => Err(format!("did not end within {EXAMPLE_LIMIT:?}")),
        Some(run) if run.code == Some(0) => Ok(run.stdout),
        Some(run) => Err(format!("status {:?}: {}", run.code, tail(&run.stderr, 200))),
    });
    Seen { checks, run }
}

#[test]
fn every_example_is_checked_run_and_prints_what_was_recorded() {
    let text = std::fs::read_to_string(repo("tests/examples/exceptions.txt")).unwrap_or_default();
    let listed = parse_exceptions(&text).unwrap_or_else(|why| panic!("exceptions.txt: {why}"));
    let examples = files_below("examples", "fj");
    let copy = Scratch::new("examples_gate");
    copy_tree(&repo("examples"), &copy.0.join("examples"));
    let seen = in_parallel(&examples, |example| {
        see_example(&copy, example, listed.get(example).map(|(kind, _)| *kind))
    });
    let blessing = std::env::var_os(BLESS).is_some();

    let mut problems = Vec::new();
    for (example, seen) in examples.iter().zip(&seen) {
        let kind = listed.get(example).map(|(kind, _)| *kind);
        let file = expected_file(example);
        if blessing && kind.is_none() {
            if let Some(Ok(printed)) = &seen.run {
                std::fs::create_dir_all(file.parent().expect("a directory")).expect("a directory");
                std::fs::write(&file, printed).expect("record an output");
            }
        }
        let expected = std::fs::read_to_string(&file).ok();
        if let Some(problem) = example_problem(kind, seen, expected.as_deref()) {
            problems.push(format!("  {example}: {problem}"));
        }
    }
    for example in listed.keys().filter(|example| !examples.contains(*example)) {
        problems.push(format!("  {example}: is listed and does not exist"));
    }
    // A recorded output belongs to an example that is compared with it.
    for file in files_below("tests/examples/expected", "out") {
        let example = file
            .strip_prefix("tests/examples/expected/")
            .and_then(|below| below.strip_suffix(".out"))
            .map(|below| format!("examples/{below}"))
            .expect("a recorded output");
        if !examples.contains(&example) || listed.contains_key(&example) {
            problems.push(format!("  {file}: no example is compared with this file"));
        }
    }
    let count = |kind| {
        listed
            .values()
            .filter(|(listed, _)| *listed == kind)
            .count()
    };
    println!(
        "{} examples: {} do not pass fj check, {} do not run, {} are not run, {} are run without comparing the output",
        examples.len(),
        count(Exception::CheckError),
        count(Exception::RunError),
        count(Exception::CheckOnly),
        count(Exception::RunOnly),
    );
    assert!(
        problems.is_empty(),
        "{} examples are not as tests/examples/exceptions.txt and the recorded outputs say:\n{}\n\
         See tests/examples/README.md.",
        problems.len(),
        problems.join("\n")
    );
}

// ── the code blocks of the documentation ──────────────────────────────────

/// A fenced code block of a document.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Block {
    /// The document, as a path from the root of the repository.
    document: String,
    /// The line of the opening fence, from 1.
    line: usize,
    /// The lines between the fences.
    text: String,
}

impl Block {
    /// A name for the block that stays the same while its text does: 64
    /// bits of FNV-1a over the text, in hexadecimal.
    fn id(&self) -> String {
        let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
        for byte in self.text.bytes() {
            hash = (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3);
        }
        format!("{hash:016x}")
    }
}

/// The `fajar` and `fj` code blocks of `text`. A fence may be indented, as
/// in a list; the indentation of the opening fence is taken off each line.
fn blocks_of(document: &str, text: &str) -> Vec<Block> {
    let mut blocks = Vec::new();
    let mut open: Option<(usize, usize, bool, Vec<&str>)> = None;
    for (index, line) in text.lines().enumerate() {
        let indent = line.len() - line.trim_start().len();
        let fence = line.trim_start().strip_prefix("```");
        match (&mut open, fence) {
            (None, Some(info)) => {
                let language = info.split([',', ' ']).next().unwrap_or("");
                let fajar = matches!(language, "fajar" | "fj");
                open = Some((index + 1, indent, fajar, Vec::new()));
            }
            (Some((line, _, fajar, lines)), Some(rest)) if rest.trim().is_empty() => {
                if *fajar {
                    blocks.push(Block {
                        document: document.to_string(),
                        line: *line,
                        text: lines.join("\n") + "\n",
                    });
                }
                open = None;
            }
            (Some((_, fence_indent, _, lines)), _) => {
                let cut = (*fence_indent).min(indent);
                lines.push(line.get(cut..).unwrap_or(line));
            }
            (None, None) => {}
        }
    }
    blocks
}

/// Every block of the checked documents.
fn documentation_blocks() -> Vec<Block> {
    let mut documents: Vec<String> = DOCUMENTS.iter().map(|name| name.to_string()).collect();
    documents.extend(files_below("book/src", "md"));
    documents
        .iter()
        .flat_map(|document| {
            let text = std::fs::read_to_string(repo(document)).expect("read a document");
            blocks_of(document, &text)
        })
        .collect()
}

/// How a block fails.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Failure {
    /// `fj check` rejects it.
    Check,
    /// It passes `fj check` and stops with an error.
    Run,
    /// It passes `fj check` and does not end.
    Timeout,
}

impl Failure {
    const ALL: [Failure; 3] = [Failure::Check, Failure::Run, Failure::Timeout];

    fn word(self) -> &'static str {
        match self {
            Failure::Check => "check-error",
            Failure::Run => "run-error",
            Failure::Timeout => "timeout",
        }
    }
}

/// Calls of builtins that reach the network. A block with one of them is
/// checked and not run: the gate gives the same answer on a machine with
/// a network and on one without.
const NETWORK_CALLS: [&str; 9] = [
    "http_get(",
    "http_post(",
    "async_http_get(",
    "async_http_post(",
    "tcp_connect(",
    "net_connect(",
    "ws_connect(",
    "mqtt_connect(",
    "dns_resolve(",
];

fn talks_to_the_network(text: &str) -> bool {
    NETWORK_CALLS.iter().any(|call| text.contains(call))
}

/// Checks and runs one block. `None`: it passes both, or it passes
/// `fj check` and is not run because it talks to the network.
fn see_block(index: usize, block: &Block) -> Option<Failure> {
    let dir = Scratch::new(&format!("doc_block_{index}"));
    std::fs::write(dir.0.join("block.fj"), &block.text).expect("write a block");
    let fj = |command: &str| {
        run_capped_in(
            &dir.0,
            &dir.0,
            fj_command(&[command, "block.fj"]),
            BLOCK_LIMIT,
        )
    };
    if fj("check").is_none_or(|check| check.code != Some(0)) {
        return Some(Failure::Check);
    }
    if talks_to_the_network(&block.text) {
        return None;
    }
    match fj("run") {
        None => Some(Failure::Timeout),
        Some(run) if run.code == Some(0) => None,
        Some(_) => Some(Failure::Run),
    }
}

/// A block of a document: the document, and the id of the block.
type BlockKey = (String, String);

/// The blocks that are listed as failing: how, and the finding.
type ListedBlocks = BTreeMap<BlockKey, (Failure, String)>;

/// The blocks of the documents: the line of each, and how it fails if it
/// does.
type SeenBlocks = BTreeMap<BlockKey, (usize, Option<Failure>)>;

/// The lines `<document> <id> <kind> <finding>` of the list of blocks that
/// fail, by document and id.
fn parse_blocks(text: &str) -> Result<ListedBlocks, String> {
    let mut listed = BTreeMap::new();
    for (number, line) in text.lines().enumerate() {
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        let fields: Vec<&str> = line.split_whitespace().collect();
        let [document, id, kind, finding] = fields[..] else {
            return Err(format!(
                "line {}: expected `<document> <id> <kind> <finding>`: {line}",
                number + 1
            ));
        };
        let kind = Failure::ALL
            .into_iter()
            .find(|known| known.word() == kind)
            .ok_or_else(|| format!("line {}: `{kind}` is not a kind", number + 1))?;
        let key = (document.to_string(), id.to_string());
        if listed.insert(key, (kind, finding.to_string())).is_some() {
            return Err(format!("line {}: listed twice: {line}", number + 1));
        }
    }
    Ok(listed)
}

/// The problems of the blocks as seen against the list. `seen` has every
/// block of the documents by document and id, with the line where it is.
fn block_problems(seen: &SeenBlocks, listed: &ListedBlocks) -> Vec<String> {
    let mut problems = Vec::new();
    for ((document, id), (line, failure)) in seen {
        let key = (document.clone(), id.clone());
        let place = format!("{document}:{line} ({id})");
        match (listed.get(&key).map(|(kind, _)| *kind), failure) {
            (None, None) => {}
            (None, Some(failure)) => problems.push(format!("NEW: {place} {}", failure.word())),
            (Some(_), None) => {
                problems.push(format!("NO LONGER NEEDED: {place} passes; remove its line"));
            }
            (Some(listed), Some(failure)) if listed == *failure => {}
            (Some(listed), Some(failure)) => problems.push(format!(
                "CHANGED: {place} is listed as {} and is now {}",
                listed.word(),
                failure.word()
            )),
        }
    }
    for (document, id) in listed.keys() {
        if !seen.contains_key(&(document.clone(), id.clone())) {
            problems.push(format!(
                "NO SUCH BLOCK: {document} {id}: the block was changed or removed; remove its line"
            ));
        }
    }
    problems
}

#[test]
fn every_code_block_of_the_documentation_is_checked_and_run() {
    let blocks = documentation_blocks();
    let numbered: Vec<(usize, &Block)> = blocks.iter().enumerate().collect();
    let failures = in_parallel(&numbered, |(index, block)| see_block(*index, block));
    // The same text twice in one document is one block.
    let seen: SeenBlocks = blocks
        .iter()
        .zip(failures)
        .map(|(block, failure)| ((block.document.clone(), block.id()), (block.line, failure)))
        .collect();
    let file = repo("tests/examples/doc_blocks.txt");
    let text = std::fs::read_to_string(&file).unwrap_or_default();
    let listed = parse_blocks(&text).unwrap_or_else(|why| panic!("doc_blocks.txt: {why}"));

    if std::env::var_os(BLESS).is_some() {
        let mut text = String::from(
            "# The `fajar` code blocks of README.md, docs/TUTORIAL.md, docs/EXAMPLES.md and\n\
             # the book that do not pass `fj check` or do not run, and the finding of\n\
             # HONEST_AUDIT_V37 that explains it. <document> <id> <kind> <finding>.\n\
             # The id is a hash of the text of the block. See tests/examples/README.md.\n",
        );
        for ((document, id), (_, failure)) in &seen {
            if let Some(failure) = failure {
                let key = (document.clone(), id.clone());
                let finding = listed
                    .get(&key)
                    .map_or("UNASSIGNED", |(_, finding)| finding);
                text.push_str(&format!("{document} {id} {} {finding}\n", failure.word()));
            }
        }
        std::fs::write(&file, text).expect("write the list of blocks");
        return;
    }
    let failing = seen
        .values()
        .filter(|(_, failure)| failure.is_some())
        .count();
    let network = blocks
        .iter()
        .filter(|block| talks_to_the_network(&block.text))
        .count();
    println!(
        "{} code blocks in {} documents: {failing} do not pass fj check or do not run; \
         {network} call the network and are checked only",
        seen.len(),
        seen.keys()
            .map(|(document, _)| document)
            .collect::<BTreeSet<_>>()
            .len(),
    );
    let problems = block_problems(&seen, &listed);
    assert!(
        problems.is_empty(),
        "{} code blocks are not as tests/examples/doc_blocks.txt says:\n  {}\n\
         See tests/examples/README.md.",
        problems.len(),
        problems.join("\n  ")
    );
}

// ── the lists, without running anything ───────────────────────────────────

#[test]
fn every_failure_that_is_listed_cites_a_finding_of_the_audit() {
    let findings = audit_findings();
    let mut unknown = Vec::new();
    let text = std::fs::read_to_string(repo("tests/examples/exceptions.txt")).unwrap_or_default();
    for (example, (kind, why)) in parse_exceptions(&text).expect("exceptions.txt") {
        if kind.is_a_failure() && !findings.contains(&why) {
            unknown.push(format!("{example}: `{why}`"));
        }
    }
    let text = std::fs::read_to_string(repo("tests/examples/doc_blocks.txt")).unwrap_or_default();
    for ((document, id), (_, finding)) in parse_blocks(&text).expect("doc_blocks.txt") {
        if !findings.contains(&finding) {
            unknown.push(format!("{document} {id}: `{finding}`"));
        }
    }
    assert!(
        unknown.is_empty(),
        "not a finding of docs/audit_v37:\n{}",
        unknown.join("\n")
    );
}

// ── the mechanism itself ──────────────────────────────────────────────────

#[test]
fn the_code_blocks_of_a_document_are_found() {
    let text = "intro\n```fajar\nlet a = 1\n\nprintln(a)\n```\n\n```bash\ncargo build\n```\n\
                1. a list\n   ```fj,ignore\n   fn f() {\n       1\n   }\n   ```\n\
                ```\nplain\n```\n```fajar\nlet a = 1\n\nprintln(a)\n```\n";
    let blocks = blocks_of("doc.md", text);
    assert_eq!(blocks.len(), 3, "{blocks:#?}");
    assert_eq!(blocks[0].text, "let a = 1\n\nprintln(a)\n");
    assert_eq!(blocks[0].line, 2);
    assert_eq!(blocks[1].text, "fn f() {\n    1\n}\n");
    assert_eq!(blocks[1].line, 12);
    // The same text has the same id, another text another id.
    assert_eq!(blocks[0].id(), blocks[2].id());
    assert_ne!(blocks[0].id(), blocks[1].id());
    assert_eq!(blocks[0].id().len(), 16);

    assert!(talks_to_the_network(
        "let page = http_get(\"http://example.org\")\n"
    ));
    assert!(!talks_to_the_network("fn http_getter() -> i64 { 1 }\n"));
}

#[test]
fn the_lists_are_read() {
    let exceptions = parse_exceptions(
        "# a comment\n\nexamples/a.fj check-error examples-docs-2\n\
         examples/b.fj check-only starts a server and waits\n",
    )
    .expect("a list");
    assert_eq!(exceptions["examples/a.fj"].0, Exception::CheckError);
    assert_eq!(exceptions["examples/b.fj"].1, "starts a server and waits");
    for malformed in [
        "examples/a.fj check-error\n",
        "examples/a.fj broken examples-docs-2\n",
        "examples/a.fj check-error two words\n",
        "examples/a.fj run-only x\nexamples/a.fj run-only y\n",
    ] {
        assert!(parse_exceptions(malformed).is_err(), "{malformed}");
    }
    let blocks =
        parse_blocks("README.md 0123456789abcdef check-error examples-docs-3\n").expect("a list");
    assert_eq!(blocks.len(), 1);
    assert!(parse_blocks("README.md 0123456789abcdef check-error\n").is_err());
    assert!(parse_blocks("README.md 0123456789abcdef broken examples-docs-3\n").is_err());
}

/// The rules for an example, on what `fj` is made up to have done.
#[test]
fn an_example_that_is_not_as_listed_is_a_problem() {
    let seen = |checks: bool, run: Option<Result<&str, &str>>| Seen {
        checks,
        run: run.map(|run| run.map(str::to_string).map_err(str::to_string)),
    };
    let fine = seen(true, Some(Ok("1\n")));
    let rejected = seen(false, None);
    let stops = seen(true, Some(Err("status Some(1)")));
    let not_run = seen(true, None);
    let problem = |listed, seen: &Seen, expected| example_problem(listed, seen, expected);

    // Not listed: checked, run and compared.
    assert_eq!(problem(None, &fine, Some("1")), None);
    assert!(problem(None, &fine, Some("2")).is_some_and(|p| p.contains("something else")));
    assert!(problem(None, &fine, None).is_some_and(|p| p.contains("no recorded output")));
    assert!(problem(None, &rejected, Some("1")).is_some_and(|p| p.contains("fj check")));
    assert!(problem(None, &stops, Some("1")).is_some_and(|p| p.contains("does not run")));

    // Listed as failing: the line must still be needed.
    assert_eq!(problem(Some(Exception::CheckError), &rejected, None), None);
    assert!(
        problem(Some(Exception::CheckError), &fine, None)
            .is_some_and(|p| p.starts_with("NO LONGER NEEDED"))
    );
    assert_eq!(problem(Some(Exception::RunError), &stops, None), None);
    assert!(
        problem(Some(Exception::RunError), &fine, None)
            .is_some_and(|p| p.starts_with("NO LONGER NEEDED"))
    );
    assert!(
        problem(Some(Exception::RunError), &rejected, None)
            .is_some_and(|p| p.starts_with("CHANGED"))
    );

    // Listed as not run, or as run without comparing.
    assert_eq!(problem(Some(Exception::CheckOnly), &not_run, None), None);
    assert!(problem(Some(Exception::CheckOnly), &rejected, None).is_some());
    assert_eq!(problem(Some(Exception::RunOnly), &fine, None), None);
    assert!(problem(Some(Exception::RunOnly), &stops, None).is_some());
    assert!(problem(Some(Exception::RunOnly), &rejected, None).is_some());
}

/// The rules for the blocks, on results that are made up.
#[test]
fn a_block_that_is_not_as_listed_is_a_problem() {
    let key = |id: &str| ("doc.md".to_string(), id.to_string());
    let seen: SeenBlocks = [
        (key("aa"), (3, None)),
        (key("bb"), (9, Some(Failure::Check))),
    ]
    .into_iter()
    .collect();
    let list = |text: &str| parse_blocks(text).expect("a list");
    let listed = "doc.md bb check-error examples-docs-3\n";
    assert_eq!(block_problems(&seen, &list(listed)), Vec::<String>::new());

    let one = |text: &str| {
        let problems = block_problems(&seen, &list(text));
        assert_eq!(problems.len(), 1, "{problems:?}");
        problems[0].clone()
    };
    assert!(one("").starts_with("NEW: doc.md:9 (bb) check-error"));
    assert!(
        one(&format!("{listed}doc.md aa check-error examples-docs-3\n"))
            .starts_with("NO LONGER NEEDED: doc.md:3 (aa)")
    );
    assert!(one("doc.md bb run-error examples-docs-3\n").starts_with("CHANGED: doc.md:9 (bb)"));
    assert!(
        one(&format!("{listed}doc.md cc check-error examples-docs-3\n"))
            .starts_with("NO SUCH BLOCK: doc.md cc")
    );
}
