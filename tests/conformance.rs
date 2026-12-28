//! The conformance corpus: one set of programs, run by every engine.
//!
//! A program in `tests/conformance/programs/<group>/<name>.fj` says in the
//! comments at its top what it prints, or that it must not run:
//!
//! ```text
//! // EXPECT: a line of standard output      any number of these, in order
//! // EXPECT-ERROR: RE010                    must stop with this error
//! // EXPECT-FAIL                            must stop with an error
//! ```
//!
//! Every engine of this build runs every program. An engine that does
//! something else must have that difference listed in
//! `tests/conformance/baseline/<engine>.txt`, one line each, with the
//! finding of HONEST_AUDIT_V37 that explains it:
//!
//! ```text
//! 08match/guard wrong-output cranelift-5
//! ```
//!
//! A test of this file fails when an engine differs and the difference is
//! not listed, when it is listed and the engine no longer differs (the
//! line must go), and when the engine differs in another way than the
//! line says. `tests/conformance/README.md` has the details.
//!
//! The engines that need a feature (`native`, `llvm`) have a test only in
//! a build with that feature: a build without it does not report them as
//! passed.

mod common;

use common::{Finished, Scratch, capped_command, fj_command, run_capped};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Condvar, Mutex};
use std::time::Duration;

/// The directory of the corpus.
const CORPUS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/conformance");

/// Set to write the baselines from what the engines do now, in place of
/// comparing with them.
const BLESS: &str = "FJ_CONFORMANCE_BLESS";

/// How long one command of a run may take. A program of the corpus runs
/// in milliseconds and builds in a few seconds; this is a detector of
/// hangs, of which the engines have some, and each costs this much time.
const TIME_LIMIT: Duration = Duration::from_secs(30);

/// What bless writes for a difference that had no line: not a finding, so
/// that the baseline does not pass until someone names one.
const UNASSIGNED: &str = "UNASSIGNED";

// ── engines ────────────────────────────────────────────────────────────────

/// One way of getting from a program to its output.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Engine {
    /// `fj check`: the front end alone.
    Check,
    /// `fj run`: the tree-walking interpreter, the reference.
    Interpreter,
    /// `fj run --vm`: the bytecode VM.
    Vm,
    /// `fj run --jit`: Cranelift, in the process.
    Jit,
    /// `fj run --native`: Cranelift, compiled and run.
    Native,
    /// `fj run --llvm`: LLVM, in the process.
    Llvm,
    /// `fj build`, then the executable: Cranelift.
    Build,
    /// `fj build --backend llvm`, then the executable.
    BuildLlvm,
}

impl Engine {
    const ALL: [Engine; 8] = [
        Engine::Check,
        Engine::Interpreter,
        Engine::Vm,
        Engine::Jit,
        Engine::Native,
        Engine::Llvm,
        Engine::Build,
        Engine::BuildLlvm,
    ];

    /// The name of the engine: the name of its baseline file.
    fn name(self) -> &'static str {
        match self {
            Engine::Check => "check",
            Engine::Interpreter => "interpreter",
            Engine::Vm => "vm",
            Engine::Jit => "jit",
            Engine::Native => "native",
            Engine::Llvm => "llvm",
            Engine::Build => "build",
            Engine::BuildLlvm => "build-llvm",
        }
    }

    /// Runs `source` in `dir`. `None` when it had to be ended.
    fn run(self, dir: &Scratch, source: &str) -> Option<Finished> {
        let file = dir.0.join("program.fj");
        std::fs::write(&file, source).expect("write the program");
        let file = file.to_str().expect("a utf-8 path");
        let fj = |args: &[&str]| run_capped(dir, fj_command(args), TIME_LIMIT);
        match self {
            Engine::Check => fj(&["check", file]),
            Engine::Interpreter => fj(&["run", file]),
            Engine::Vm => fj(&["run", "--vm", file]),
            Engine::Jit => fj(&["run", "--jit", file]),
            Engine::Native => fj(&["run", "--native", file]),
            Engine::Llvm => fj(&["run", "--llvm", file]),
            Engine::Build | Engine::BuildLlvm => {
                let exe = dir.0.join("program");
                let exe_text = exe.to_str().expect("a utf-8 path");
                let mut args = vec!["build"];
                if self == Engine::BuildLlvm {
                    args.extend(["--backend", "llvm"]);
                }
                args.extend([file, "-o", exe_text]);
                let built = fj(&args)?;
                if built.code != Some(0) {
                    return Some(built);
                }
                if !exe.exists() {
                    return Some(Finished {
                        code: Some(1),
                        stdout: built.stdout,
                        stderr: format!(
                            "{}\n`fj build` ended with status 0 and wrote no executable",
                            built.stderr
                        ),
                    });
                }
                run_capped(dir, capped_command(&exe, &[]), TIME_LIMIT)
            }
        }
    }
}

// ── what a program expects ────────────────────────────────────────────────

/// How a program must fail.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Failure {
    /// With any error.
    Any,
    /// With this error code.
    Code(String),
}

impl Failure {
    /// Whether the front end alone must find it. Only the `RE` codes are
    /// errors of a running program.
    fn at_compile_time(&self) -> bool {
        match self {
            Failure::Any => false,
            Failure::Code(code) => !code.starts_with("RE"),
        }
    }
}

/// What the head of a program says.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Expectation {
    /// The standard output: of the whole run, or up to the error.
    stdout: String,
    /// `None`: the program must end with status 0.
    failure: Option<Failure>,
}

impl Expectation {
    /// Reads the comments at the top of `source`.
    fn parse(source: &str) -> Result<Expectation, String> {
        let mut lines = Vec::new();
        let mut failure = None;
        let mut fail = |new: Failure| match failure.replace(new) {
            None => Ok(()),
            Some(_) => Err("more than one EXPECT-FAIL or EXPECT-ERROR line".to_string()),
        };
        for line in source.lines().take_while(|line| line.starts_with("//")) {
            if let Some(text) = line.strip_prefix("// EXPECT: ") {
                lines.push(text);
            } else if line == "// EXPECT:" {
                lines.push("");
            } else if let Some(code) = line.strip_prefix("// EXPECT-ERROR: ") {
                let code = code.trim();
                let (letters, digits) = code.split_at(code.len().saturating_sub(3));
                let well_formed = (2..=3).contains(&letters.len())
                    && letters.chars().all(|c| c.is_ascii_uppercase())
                    && digits.chars().all(|c| c.is_ascii_digit());
                if !well_formed {
                    return Err(format!("`{code}` is not an error code"));
                }
                fail(Failure::Code(code.to_string()))?;
            } else if line == "// EXPECT-FAIL" {
                fail(Failure::Any)?;
            } else if line.starts_with("// EXPECT") {
                return Err(format!("not understood: {line}"));
            }
        }
        // Only an error of a running program has output before it, and
        // only a named error says that it is one.
        let prints = !lines.is_empty();
        match &failure {
            Some(Failure::Any) if prints => {
                return Err(
                    "EXPECT lines with EXPECT-FAIL: name the error with EXPECT-ERROR".into(),
                );
            }
            Some(failure) if prints && failure.at_compile_time() => {
                return Err("EXPECT lines with an error that the front end finds".into());
            }
            _ => {}
        }
        Ok(Expectation {
            stdout: lines.join("\n"),
            failure,
        })
    }
}

/// A program of the corpus.
struct Program {
    /// `<group>/<name>`, without `.fj`.
    name: String,
    source: String,
    expectation: Expectation,
}

/// The entries of `dir`, sorted.
fn entries(dir: &Path) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = std::fs::read_dir(dir)
        .unwrap_or_else(|e| panic!("{}: {e}", dir.display()))
        .map(|entry| entry.expect("a directory entry").path())
        .collect();
    found.sort();
    found
}

/// Every program of the corpus, by name. A head that cannot be read is an
/// `Err` with the name of the program.
fn corpus() -> Vec<Result<Program, String>> {
    let mut found = Vec::new();
    for group in entries(&Path::new(CORPUS).join("programs")) {
        if !group.is_dir() {
            continue;
        }
        for file in entries(&group) {
            if file.extension().is_none_or(|extension| extension != "fj") {
                continue;
            }
            let part = |path: &Path| {
                path.file_stem()
                    .expect("a name")
                    .to_string_lossy()
                    .into_owned()
            };
            let name = format!("{}/{}", part(&group), part(&file));
            let source = std::fs::read_to_string(&file).expect("read a program");
            found.push(match Expectation::parse(&source) {
                Ok(expectation) => Ok(Program {
                    name,
                    source,
                    expectation,
                }),
                Err(why) => Err(format!("{name}: {why}")),
            });
        }
    }
    found
}

/// The programs that `engine` is judged on. `fj check` cannot be judged on
/// a program that must fail with an error nobody named: the head does not
/// say whether the front end must find it.
fn programs_for(engine: Engine) -> Vec<Program> {
    corpus()
        .into_iter()
        .map(|program| program.unwrap_or_else(|why| panic!("{why}")))
        .filter(|program| {
            engine != Engine::Check || program.expectation.failure != Some(Failure::Any)
        })
        .collect()
}

// ── what an engine did ────────────────────────────────────────────────────

/// How a run compares with what the program expects.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Kind {
    /// As expected.
    Pass,
    /// Status 0, another output. For a program that must fail at run time:
    /// the right error, another output before it.
    WrongOutput,
    /// Failed, as it must, with another error.
    WrongError,
    /// Ran a program that must fail.
    Accepted,
    /// Stopped with an error on a program that must run.
    Error,
    /// Said that it does not support the program (status 4).
    Refused,
    /// The right output, no message, and a status that is not 0.
    ExitStatus,
    /// Ended by a signal, a Rust panic or an overflow of the stack.
    Crash,
    /// Had to be ended.
    Timeout,
}

impl Kind {
    const ALL: [Kind; 9] = [
        Kind::Pass,
        Kind::WrongOutput,
        Kind::WrongError,
        Kind::Accepted,
        Kind::Error,
        Kind::Refused,
        Kind::ExitStatus,
        Kind::Crash,
        Kind::Timeout,
    ];

    fn word(self) -> &'static str {
        match self {
            Kind::Pass => "pass",
            Kind::WrongOutput => "wrong-output",
            Kind::WrongError => "wrong-error",
            Kind::Accepted => "accepted",
            Kind::Error => "error",
            Kind::Refused => "refused",
            Kind::ExitStatus => "exit-status",
            Kind::Crash => "crash",
            Kind::Timeout => "timeout",
        }
    }
}

/// Statuses that a shell or `fj run --native` gives for a child that a
/// signal ended: 128 plus SIGILL, SIGABRT, SIGFPE, SIGSEGV.
const SIGNAL_STATUSES: [i32; 4] = [132, 134, 136, 139];

/// Whether two outputs are the same but for the end of the last line and
/// the way lines end.
fn same_text(a: &str, b: &str) -> bool {
    let plain = |text: &str| text.replace("\r\n", "\n").trim_end().to_string();
    plain(a) == plain(b)
}

/// Compares a run (`None`: it had to be ended) with what the program
/// expects.
fn classify(engine: Engine, expectation: &Expectation, run: Option<&Finished>) -> Kind {
    let Some(run) = run else {
        return Kind::Timeout;
    };
    let by_signal = run.code.is_none_or(|code| SIGNAL_STATUSES.contains(&code));
    if by_signal
        || run.stderr.contains("panicked at")
        || run.stderr.contains("has overflowed its stack")
    {
        return Kind::Crash;
    }
    let succeeded = run.code == Some(0);
    let refused = run.code == Some(4);
    let prints_right = same_text(&run.stdout, &expectation.stdout);
    // The front end alone accepts a program that fails only when it runs.
    let must_fail = expectation
        .failure
        .as_ref()
        .filter(|failure| engine != Engine::Check || failure.at_compile_time());
    match must_fail {
        None if succeeded && (prints_right || engine == Engine::Check) => Kind::Pass,
        None if succeeded => Kind::WrongOutput,
        None if refused => Kind::Refused,
        None if prints_right && engine != Engine::Check && run.stderr.trim().is_empty() => {
            Kind::ExitStatus
        }
        None => Kind::Error,
        Some(_) if succeeded => Kind::Accepted,
        Some(_) if refused => Kind::Refused,
        Some(Failure::Any) => Kind::Pass,
        Some(Failure::Code(code)) => {
            if !run.stderr.contains(code.as_str()) && !run.stdout.contains(code.as_str()) {
                Kind::WrongError
            } else if !prints_right && !expectation.stdout.is_empty() {
                Kind::WrongOutput
            } else {
                Kind::Pass
            }
        }
    }
}

/// What an engine did with one program.
struct Observed {
    /// One kind for each time the program was run.
    kinds: Vec<Kind>,
    /// For the report: what was expected and what came.
    detail: String,
}

/// The first `limit` bytes of `text`, on one line.
fn excerpt(text: &str, limit: usize) -> String {
    let flat = text.trim().replace('\n', " | ");
    match flat.char_indices().nth(limit) {
        Some((at, _)) => format!("{}…", &flat[..at]),
        None => flat,
    }
}

fn describe(expectation: &Expectation, run: Option<&Finished>) -> String {
    let wanted = match &expectation.failure {
        None => format!("output {:?}", excerpt(&expectation.stdout, 120)),
        Some(Failure::Any) => "an error".to_string(),
        Some(Failure::Code(code)) => code.clone(),
    };
    match run {
        None => format!("expected {wanted}; did not end within {TIME_LIMIT:?}"),
        Some(run) => format!(
            "expected {wanted}; status {:?}, stdout {:?}, stderr {:?}",
            run.code,
            excerpt(&run.stdout, 120),
            excerpt(&run.stderr, 200)
        ),
    }
}

// ── running the corpus ────────────────────────────────────────────────────

/// Children that are running, over all the tests of this file.
static RUNNING: Mutex<usize> = Mutex::new(0);
static CHILD_ENDED: Condvar = Condvar::new();

/// The right to run one child. The tests of this file run at the same
/// time, and each would otherwise start as many children as it likes.
struct Slot;

impl Slot {
    fn take() -> Slot {
        let limit = std::thread::available_parallelism().map_or(4, |n| n.get().clamp(2, 8));
        let mut running = RUNNING.lock().expect("the count of children");
        while *running >= limit {
            running = CHILD_ENDED.wait(running).expect("the count of children");
        }
        *running += 1;
        Slot
    }
}

impl Drop for Slot {
    fn drop(&mut self) {
        if let Ok(mut running) = RUNNING.lock() {
            *running -= 1;
        }
        CHILD_ENDED.notify_one();
    }
}

/// Runs every program on `engine`, each `times` times.
fn run_all(engine: Engine, programs: &[Program], times: usize) -> BTreeMap<String, Observed> {
    let next = AtomicUsize::new(0);
    let results = Mutex::new(BTreeMap::new());
    std::thread::scope(|scope| {
        for _ in 0..8 {
            scope.spawn(|| {
                loop {
                    let index = next.fetch_add(1, Ordering::Relaxed);
                    let Some(program) = programs.get(index) else {
                        break;
                    };
                    let mut observed = Observed {
                        kinds: Vec::new(),
                        detail: String::new(),
                    };
                    for time in 0..times {
                        let _slot = Slot::take();
                        let dir = Scratch::new(&format!("conf_{}_{index}_{time}", engine.name()));
                        let run = engine.run(&dir, &program.source);
                        let kind = classify(engine, &program.expectation, run.as_ref());
                        if kind != Kind::Pass && observed.detail.is_empty() {
                            observed.detail = describe(&program.expectation, run.as_ref());
                        }
                        observed.kinds.push(kind);
                    }
                    results
                        .lock()
                        .expect("the results")
                        .insert(program.name.clone(), observed);
                }
            });
        }
    });
    results.into_inner().expect("the results")
}

// ── the baseline ──────────────────────────────────────────────────────────

/// What a line of a baseline accepts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Accepted {
    /// This difference, every time.
    Always(Kind),
    /// A pass or a wrong output, from one run to the next: the program
    /// prints something whose order the engine does not fix.
    Unstable,
    /// Anything but a pass, from one run to the next: the program writes
    /// outside an array on an engine that does not check. What happens
    /// depends on what the write hits: a crash, or nothing that shows.
    /// `16array/oob_write` under `fj run --llvm` crashed in 20 of 25 runs
    /// and ended with status 0 in the other five.
    Undefined,
}

/// One line of a baseline.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Entry {
    program: String,
    accepted: Accepted,
    finding: String,
}

fn baseline_file(engine: Engine) -> PathBuf {
    Path::new(CORPUS)
        .join("baseline")
        .join(format!("{}.txt", engine.name()))
}

/// Reads the lines `<program> <kind> <finding>` of a baseline. Empty lines
/// and lines that start with `#` are skipped.
fn parse_baseline(text: &str) -> Result<Vec<Entry>, String> {
    let mut entries = Vec::new();
    for (number, line) in text.lines().enumerate() {
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        let fields: Vec<&str> = line.split_whitespace().collect();
        let [program, kind, finding] = fields[..] else {
            return Err(format!(
                "line {}: expected `<program> <kind> <finding>`: {line}",
                number + 1
            ));
        };
        let accepted = if kind == "unstable" {
            Accepted::Unstable
        } else if kind == "undefined" {
            Accepted::Undefined
        } else {
            match Kind::ALL.iter().find(|known| known.word() == kind) {
                Some(Kind::Pass) | None => {
                    return Err(format!("line {}: `{kind}` is not a difference", number + 1));
                }
                Some(kind) => Accepted::Always(*kind),
            }
        };
        entries.push(Entry {
            program: program.to_string(),
            accepted,
            finding: finding.to_string(),
        });
    }
    Ok(entries)
}

fn read_baseline(engine: Engine) -> Vec<Entry> {
    let file = baseline_file(engine);
    let text = std::fs::read_to_string(&file).unwrap_or_default();
    parse_baseline(&text).unwrap_or_else(|why| panic!("{}: {why}", file.display()))
}

/// The problems of a run against a baseline: what a test prints when it
/// fails. `results` has the kind of every program that was run.
fn compare(results: &BTreeMap<String, Kind>, baseline: &[Entry]) -> Vec<String> {
    let mut problems = Vec::new();
    let mut listed = BTreeMap::new();
    for entry in baseline {
        if listed.insert(entry.program.as_str(), entry).is_some() {
            problems.push(format!("LISTED TWICE: {}", entry.program));
        }
        if !results.contains_key(&entry.program) {
            problems.push(format!(
                "NOT A PROGRAM of this engine's corpus: {}",
                entry.program
            ));
        }
    }
    for (program, kind) in results {
        match (
            listed.get(program.as_str()).map(|entry| entry.accepted),
            kind,
        ) {
            (None, Kind::Pass) => {}
            (None, kind) => problems.push(format!("NEW: {program} {}", kind.word())),
            (Some(Accepted::Unstable), Kind::Pass | Kind::WrongOutput) => {}
            (Some(Accepted::Unstable), kind) => problems.push(format!(
                "CHANGED: {program} is listed as unstable and is now {}",
                kind.word()
            )),
            (Some(Accepted::Always(_) | Accepted::Undefined), Kind::Pass) => {
                problems.push(format!(
                    "NO LONGER NEEDED: {program} passes; remove its line"
                ));
            }
            (Some(Accepted::Undefined), _) => {}
            (Some(Accepted::Always(listed)), kind) if listed == *kind => {}
            (Some(Accepted::Always(listed)), kind) => problems.push(format!(
                "CHANGED: {program} is listed as {} and is now {}",
                listed.word(),
                kind.word()
            )),
        }
    }
    problems
}

/// Writes the baseline of `engine` from what it did now. A difference
/// keeps the finding it had; a new one gets `UNASSIGNED`, which no test
/// accepts.
fn bless(engine: Engine, results: &BTreeMap<String, Observed>) {
    let old: BTreeMap<String, (Accepted, String)> = read_baseline(engine)
        .into_iter()
        .map(|entry| (entry.program, (entry.accepted, entry.finding)))
        .collect();
    let mut text = format!(
        "# What `{}` does differently from what the programs of the corpus expect,\n\
         # and the finding of HONEST_AUDIT_V37 that explains each difference.\n\
         # <program> <kind> <finding>. See tests/conformance/README.md.\n",
        engine.name()
    );
    for (program, observed) in results {
        let kinds: BTreeSet<Kind> = observed.kinds.iter().copied().collect();
        let kinds: Vec<Kind> = kinds.into_iter().collect();
        let was = old.get(program).map(|(accepted, _)| *accepted);
        let harmless = |kind: &Kind| matches!(kind, Kind::Pass | Kind::WrongOutput);
        let word = match kinds[..] {
            [Kind::Pass] => continue,
            // A few runs can all end alike: what the line said before
            // still holds when none of them contradicts it.
            _ if was == Some(Accepted::Undefined) && !kinds.contains(&Kind::Pass) => "undefined",
            _ if was == Some(Accepted::Unstable) && kinds.iter().all(harmless) => "unstable",
            [kind] => kind.word(),
            _ if kinds.iter().all(harmless) => "unstable",
            _ => "undefined",
        };
        let finding = old
            .get(program)
            .map_or(UNASSIGNED, |(_, finding)| finding.as_str());
        text.push_str(&format!("{program} {word} {finding}\n"));
    }
    let file = baseline_file(engine);
    std::fs::create_dir_all(file.parent().expect("a directory")).expect("the baseline directory");
    std::fs::write(&file, text).expect("write the baseline");
    println!("wrote {}", file.display());
}

/// The test of one engine.
fn conform(engine: Engine) {
    let programs = programs_for(engine);
    if std::env::var_os(BLESS).is_some() {
        return bless(engine, &run_all(engine, &programs, 5));
    }
    let observed = run_all(engine, &programs, 1);
    let results = observed
        .iter()
        .map(|(program, observed)| (program.clone(), observed.kinds[0]))
        .collect();
    let problems: Vec<String> = compare(&results, &read_baseline(engine))
        .into_iter()
        .map(|problem| {
            // What came, for the programs that the problem is about.
            let detail = observed
                .iter()
                .find(|(program, observed)| {
                    !observed.detail.is_empty() && problem.contains(&format!(" {program} "))
                })
                .map_or(String::new(), |(_, observed)| {
                    format!("\n      {}", observed.detail)
                });
            format!("  {problem}{detail}")
        })
        .collect();
    assert!(
        problems.is_empty(),
        "{} of {} programs on `{}` are not as {} says:\n{}\n\
         A difference that is right to accept for now gets a line there, with its finding. \
         See tests/conformance/README.md.",
        problems.len(),
        programs.len(),
        engine.name(),
        baseline_file(engine).display(),
        problems.join("\n")
    );
}

// ── the engines ───────────────────────────────────────────────────────────

#[test]
fn check() {
    conform(Engine::Check);
}

#[test]
fn interpreter() {
    conform(Engine::Interpreter);
}

#[test]
fn vm() {
    conform(Engine::Vm);
}

#[cfg(feature = "native")]
#[test]
fn jit() {
    conform(Engine::Jit);
}

#[cfg(feature = "native")]
#[test]
fn native() {
    conform(Engine::Native);
}

#[cfg(feature = "native")]
#[test]
fn build() {
    conform(Engine::Build);
}

#[cfg(feature = "llvm")]
#[test]
fn llvm() {
    conform(Engine::Llvm);
}

#[cfg(feature = "llvm")]
#[test]
fn build_llvm() {
    conform(Engine::BuildLlvm);
}

// ── the corpus and the baselines, without running anything ────────────────

#[test]
fn every_program_says_what_it_expects() {
    let programs = corpus();
    let unreadable: Vec<&String> = programs.iter().filter_map(|p| p.as_ref().err()).collect();
    assert!(unreadable.is_empty(), "{unreadable:#?}");
    assert!(programs.len() >= 240, "{} programs", programs.len());
}

#[test]
fn every_line_of_a_baseline_names_a_program_and_a_finding() {
    let findings = common::audit_findings();
    assert!(findings.len() > 200, "{} findings", findings.len());
    let programs: BTreeSet<String> = programs_for(Engine::Interpreter)
        .into_iter()
        .map(|program| program.name)
        .collect();
    let mut problems = Vec::new();
    for engine in Engine::ALL {
        for entry in read_baseline(engine) {
            if !programs.contains(&entry.program) {
                problems.push(format!("{}: no program {}", engine.name(), entry.program));
            }
            if !findings.contains(&entry.finding) {
                problems.push(format!(
                    "{}: {} cites `{}`, which is not a finding of docs/audit_v37",
                    engine.name(),
                    entry.program,
                    entry.finding
                ));
            }
        }
    }
    for file in entries(&Path::new(CORPUS).join("baseline")) {
        let known = Engine::ALL
            .iter()
            .any(|engine| baseline_file(*engine) == file);
        if !known {
            problems.push(format!("{}: not the baseline of an engine", file.display()));
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

/// The tier of each engine, from `tests/conformance/tiers.txt`.
fn tiers() -> BTreeMap<String, String> {
    let text = std::fs::read_to_string(Path::new(CORPUS).join("tiers.txt")).expect("tiers.txt");
    text.lines()
        .filter(|line| !line.trim().is_empty() && !line.starts_with('#'))
        .map(|line| {
            let (engine, tier) = line.split_once(' ').expect("`<engine> <tier>`");
            (engine.to_string(), tier.trim().to_string())
        })
        .collect()
}

#[test]
fn every_engine_has_a_tier() {
    let tiers = tiers();
    for engine in Engine::ALL {
        let tier = tiers.get(engine.name()).map(String::as_str);
        assert!(
            matches!(tier, Some("tier-1" | "experimental")),
            "{}: tiers.txt says {tier:?}",
            engine.name()
        );
    }
    assert_eq!(tiers.len(), Engine::ALL.len(), "{tiers:?}");
    // The reference is tier 1; an engine that needs a feature is not.
    assert_eq!(tiers["interpreter"], "tier-1");
    assert_eq!(tiers["check"], "tier-1");
}

// ── the tiers, when an engine runs ────────────────────────────────────────

/// The engines that this build of `fj` contains.
fn engines_of_this_build() -> Vec<Engine> {
    Engine::ALL
        .into_iter()
        .filter(|engine| match engine {
            Engine::Check | Engine::Interpreter | Engine::Vm => true,
            Engine::Jit | Engine::Native | Engine::Build => cfg!(feature = "native"),
            Engine::Llvm | Engine::BuildLlvm => cfg!(feature = "llvm"),
        })
        .collect()
}

/// What `fj` prints on standard error when `engine` is given a small
/// program; for the two engines that build, what `fj build` prints.
fn standard_error_of(engine: Engine) -> String {
    let dir = Scratch::new(&format!("tier_note_{}", engine.name()));
    let source = "fn main() {\n    println(1)\n}\n";
    if !matches!(engine, Engine::Build | Engine::BuildLlvm) {
        return engine.run(&dir, source).expect("the program ends").stderr;
    }
    let file = dir.0.join("program.fj");
    std::fs::write(&file, source).expect("write the program");
    let exe = dir.0.join("program");
    let mut arguments = vec!["build"];
    if engine == Engine::BuildLlvm {
        arguments.extend(["--backend", "llvm"]);
    }
    arguments.extend([
        file.to_str().expect("a utf-8 path"),
        "-o",
        exe.to_str().expect("a utf-8 path"),
    ]);
    run_capped(&dir, fj_command(&arguments), TIME_LIMIT)
        .expect("fj build ends")
        .stderr
}

/// `tests/conformance/tiers.txt` and the command line agree: an engine
/// says that it is experimental when it is, and only then.
#[test]
fn an_engine_says_that_it_is_experimental_exactly_when_it_is() {
    let tiers = tiers();
    for engine in engines_of_this_build() {
        let printed = standard_error_of(engine);
        let tier = &tiers[engine.name()];
        assert_eq!(
            printed.contains("experimental"),
            tier == "experimental",
            "`{}` is {tier} in tiers.txt, and printed on standard error: {printed:?}",
            engine.name()
        );
    }
}

/// LLVM is tier 1 for a kernel build: `--no-std` prints no such note. The
/// linker is replaced by `true`, so that only the compiler runs.
#[cfg(all(unix, feature = "llvm"))]
#[test]
fn a_kernel_build_with_llvm_does_not_say_experimental() {
    let dir = Scratch::new("tier_note_kernel_build");
    let file = dir.0.join("program.fj");
    let source = "fn add(a: i64, b: i64) -> i64 { a + b }\nfn main() -> i64 { add(1, 2) }\n";
    std::fs::write(&file, source).expect("write the program");
    let out = dir.0.join("program.elf");
    let arguments = [
        "build",
        "--backend",
        "llvm",
        "--no-std",
        "--linker",
        "true",
        file.to_str().expect("a utf-8 path"),
        "-o",
        out.to_str().expect("a utf-8 path"),
    ];
    let built = run_capped(&dir, fj_command(&arguments), TIME_LIMIT).expect("fj build ends");
    assert_eq!(built.code, Some(0), "{}", built.stderr);
    assert!(!built.stderr.contains("experimental"), "{}", built.stderr);
}

// ── the mechanism itself ──────────────────────────────────────────────────

fn expect(head: &str) -> Expectation {
    Expectation::parse(head).unwrap_or_else(|why| panic!("{head}: {why}"))
}

fn ended(code: i32, stdout: &str, stderr: &str) -> Finished {
    Finished {
        code: Some(code),
        stdout: stdout.to_string(),
        stderr: stderr.to_string(),
    }
}

#[test]
fn the_head_of_a_program_is_read() {
    let prints = expect("// EXPECT: 1\n// EXPECT:\n// EXPECT:   two\n// a note\nfn main() {}\n");
    assert_eq!(prints.stdout, "1\n\n  two");
    assert_eq!(prints.failure, None);
    assert_eq!(expect("fn main() {}\n// EXPECT: 1\n").stdout, "");

    let stops = expect("// EXPECT: before\n// EXPECT-ERROR: RE010\nfn main() {}\n");
    assert_eq!(stops.failure, Some(Failure::Code("RE010".into())));
    assert_eq!(stops.stdout, "before");
    assert_eq!(expect("// EXPECT-FAIL\n").failure, Some(Failure::Any));
    assert_eq!(
        expect("// EXPECT-ERROR: IPC001\n").failure,
        Some(Failure::Code("IPC001".into()))
    );

    for malformed in [
        "// EXPECT-ERROR: boom\n",
        "// EXPECT-ERROR: SE4\n",
        "// EXPECT-FAIL\n// EXPECT-ERROR: SE004\n",
        "// EXPECT: 1\n// EXPECT-FAIL\n",
        "// EXPECT: 1\n// EXPECT-ERROR: SE004\n",
        "// EXPECT-FAIL (rejected)\n",
        "// EXPECTED: 1\n",
    ] {
        assert!(Expectation::parse(malformed).is_err(), "{malformed}");
    }
}

#[test]
fn a_run_is_compared_with_what_the_program_expects() {
    use Engine::{Build, Check, Interpreter, Vm};
    let prints = expect("// EXPECT: 1\n// EXPECT: 2\n");
    let stops = expect("// EXPECT: before\n// EXPECT-ERROR: RE010\n");
    let rejected = expect("// EXPECT-ERROR: SE004\n");
    let fails = expect("// EXPECT-FAIL\n");
    let cases = [
        (
            Interpreter,
            &prints,
            Some(ended(0, "1\n2\n", "")),
            Kind::Pass,
        ),
        (
            Interpreter,
            &prints,
            Some(ended(0, "1\r\n2", "warning")),
            Kind::Pass,
        ),
        (
            Interpreter,
            &prints,
            Some(ended(0, "1\n3\n", "")),
            Kind::WrongOutput,
        ),
        (
            Interpreter,
            &prints,
            Some(ended(1, "1\n", "RE001: x")),
            Kind::Error,
        ),
        (
            Vm,
            &prints,
            Some(ended(4, "", "not supported")),
            Kind::Refused,
        ),
        (
            Build,
            &prints,
            Some(ended(3, "1\n2\n", "")),
            Kind::ExitStatus,
        ),
        (Build, &prints, Some(ended(139, "1\n", "")), Kind::Crash),
        (Interpreter, &prints, None, Kind::Timeout),
        (
            Interpreter,
            &prints,
            Some(ended(1, "", "thread 'main' panicked at src/x.rs:1:1")),
            Kind::Crash,
        ),
        (
            Interpreter,
            &prints,
            Some(Finished {
                code: None,
                stdout: "1\n2\n".into(),
                stderr: String::new(),
            }),
            Kind::Crash,
        ),
        (
            Interpreter,
            &stops,
            Some(ended(1, "before\n", "RE010: x")),
            Kind::Pass,
        ),
        (
            Interpreter,
            &stops,
            Some(ended(1, "", "RE010: x")),
            Kind::WrongOutput,
        ),
        (
            Interpreter,
            &stops,
            Some(ended(1, "before\n", "RE002: x")),
            Kind::WrongError,
        ),
        (
            Build,
            &stops,
            Some(ended(0, "before\n0\n", "")),
            Kind::Accepted,
        ),
        (
            Vm,
            &stops,
            Some(ended(4, "", "not supported")),
            Kind::Refused,
        ),
        // The front end accepts what fails only when it runs.
        (Check, &stops, Some(ended(0, "", "")), Kind::Pass),
        (Check, &stops, Some(ended(2, "", "SE001: x")), Kind::Error),
        (Check, &rejected, Some(ended(2, "", "SE004: x")), Kind::Pass),
        (Check, &rejected, Some(ended(0, "", "")), Kind::Accepted),
        (
            Interpreter,
            &rejected,
            Some(ended(2, "", "SE001: x")),
            Kind::WrongError,
        ),
        (
            Interpreter,
            &fails,
            Some(ended(1, "anything", "")),
            Kind::Pass,
        ),
    ];
    for (engine, expectation, run, kind) in cases {
        assert_eq!(
            classify(engine, expectation, run.as_ref()),
            kind,
            "{engine:?} {expectation:?} {:?}",
            run.as_ref().map(|run| (run.code, &run.stdout, &run.stderr))
        );
    }
}

#[test]
fn a_baseline_is_read() {
    let entries = parse_baseline(
        "# a comment\n\n01int/a wrong-output types-6\n18map/keys unstable interp-vm-12\n",
    )
    .expect("a baseline");
    assert_eq!(entries.len(), 2);
    assert_eq!(entries[0].accepted, Accepted::Always(Kind::WrongOutput));
    assert_eq!(entries[1].accepted, Accepted::Unstable);
    assert_eq!(entries[1].finding, "interp-vm-12");
    let undefined = parse_baseline("16array/oob_write undefined llvm-5\n").expect("a baseline");
    assert_eq!(undefined[0].accepted, Accepted::Undefined);
    for malformed in [
        "01int/a wrong-output\n",
        "01int/a wrong-output types-6 and more\n",
        "01int/a pass types-6\n",
        "01int/a broken types-6\n",
    ] {
        assert!(parse_baseline(malformed).is_err(), "{malformed}");
    }
}

/// The rules of the baseline, on results that are made up: a difference
/// that is not listed, a line that is no longer needed and a difference of
/// another kind each fail the run.
#[test]
fn a_run_that_is_not_as_the_baseline_says_is_a_failure() {
    let results = |kinds: &[(&str, Kind)]| -> BTreeMap<String, Kind> {
        kinds
            .iter()
            .map(|(program, kind)| (program.to_string(), *kind))
            .collect()
    };
    let baseline = |text: &str| parse_baseline(text).expect("a baseline");
    let run = results(&[
        ("g/passes", Kind::Pass),
        ("g/differs", Kind::WrongOutput),
        ("g/flickers", Kind::WrongOutput),
    ]);
    let listed = "g/differs wrong-output types-6\ng/flickers unstable interp-vm-12\n";
    assert_eq!(compare(&run, &baseline(listed)), Vec::<String>::new());

    // The same baseline when the unstable program happens to pass.
    let mut lucky = run.clone();
    lucky.insert("g/flickers".into(), Kind::Pass);
    assert_eq!(compare(&lucky, &baseline(listed)), Vec::<String>::new());

    let one = |run: &BTreeMap<String, Kind>, text: &str| {
        let problems = compare(run, &baseline(text));
        assert_eq!(problems.len(), 1, "{problems:?}");
        problems[0].clone()
    };
    // A difference that is not listed.
    assert!(
        one(&run, "g/flickers unstable interp-vm-12\n").starts_with("NEW: g/differs wrong-output")
    );
    // A line for a program that passes.
    let fixed = results(&[("g/passes", Kind::Pass), ("g/differs", Kind::Pass)]);
    assert!(
        one(&fixed, "g/differs wrong-output types-6\n").starts_with("NO LONGER NEEDED: g/differs")
    );
    // A difference of another kind.
    let worse = results(&[("g/differs", Kind::Crash)]);
    assert!(one(&worse, "g/differs wrong-output types-6\n").starts_with("CHANGED: g/differs"));
    assert!(one(&worse, "g/differs unstable interp-vm-12\n").starts_with("CHANGED: g/differs"));
    // A write outside an array on an engine that does not check: a crash in
    // one run and nothing visible in the next are both what the line says.
    // The day the engine reports the error, the line must go.
    let wild = "g/differs undefined llvm-5\n";
    for kind in [
        Kind::Crash,
        Kind::Accepted,
        Kind::WrongOutput,
        Kind::Timeout,
    ] {
        let run = results(&[("g/differs", kind)]);
        assert_eq!(
            compare(&run, &baseline(wild)),
            Vec::<String>::new(),
            "{kind:?}"
        );
    }
    assert!(one(&fixed, wild).starts_with("NO LONGER NEEDED: g/differs"));
    // A line for a program that is not there, and a program listed twice.
    assert!(one(&fixed, "g/gone error types-6\n").starts_with("NOT A PROGRAM"));
    let twice = "g/differs wrong-output types-6\ng/differs wrong-output types-6\ng/flickers unstable interp-vm-12\n";
    assert!(one(&run, twice).starts_with("LISTED TWICE: g/differs"));
}
