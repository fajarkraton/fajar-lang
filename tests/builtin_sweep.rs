//! Every builtin, called with arguments that make no sense.
//!
//! A builtin may answer nonsense with a value or with a run-time error. It
//! may not panic, write through a wild pointer, ask for all the memory of
//! the machine, or never come back: HONEST_AUDIT_V37 robustness-security-6
//! found seven builtins that did the first, and the first run of this sweep
//! found sixteen more, two of which wrote one byte to any address a program
//! named (`watchdog_kick`, `watchdog_stop`).
//!
//! The calls are made by name through a variable (`let f = abs` and then
//! `f(...)`), which is the form the analyzer does not check, so every
//! argument reaches the builtin as written.
//!
//! The sweep runs in a child process: this test binary again, with a
//! memory limit and a time limit. A crash or a hang there ends the child,
//! and the parent names the call that did it.

mod common;

use common::{Scratch, capped_command, run_capped};
use fajar_lang::interpreter::{Interpreter, Value};
use fajar_lang::parser::ast::Program;
use fajar_lang::{lexer, parser};
use std::panic::{self, AssertUnwindSafe};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Duration;

/// Set in the child process, which does the sweep.
const CHILD: &str = "FJ_BUILTIN_SWEEP_CHILD";

/// The call that the child is making, written before it is made.
const CURRENT_CALL: &str = "current_call.txt";

/// The child is ended when it has not finished after this long. The sweep
/// takes seconds; this is a hang detector, not a performance assertion.
const CHILD_LIMIT: Duration = Duration::from_secs(600);

/// The child ends itself when one call has not come back after this long.
const CALL_LIMIT: Duration = Duration::from_secs(30);

/// Builtins the sweep does not call, with the reason. Everything else that
/// `Interpreter::builtin_names` lists is called.
const NOT_CALLED: &[(&str, &str)] = &[
    ("run_command", "runs a command of the host"),
    ("qnn_version", "runs dpkg-query"),
    ("panic", "ends the program by design"),
    ("todo", "ends the program by design"),
    ("sleep_ms", "sleeps"),
    ("sleep_us", "sleeps"),
    ("delay_ms", "sleeps"),
    ("delay_us", "sleeps"),
    ("async_sleep", "sleeps"),
    ("dns_resolve", "network"),
];

/// Families of builtins the sweep does not call, by the start of the name.
const NOT_CALLED_FAMILIES: &[(&str, &str)] = &[
    ("http_", "network"),
    ("async_http_", "network"),
    ("tcp_", "network"),
    ("net_", "network"),
    ("ws_", "network"),
    ("mqtt_", "network"),
    ("ble_", "radio"),
    ("ffi_", "loads and calls foreign code"),
];

const MIN: &str = "-9223372036854775807 - 1";
const MAX: &str = "9223372036854775807";

/// One argument each, used for every position of a call.
const UNIFORM: &[&str] = &[
    "0",
    "1",
    "3",
    "-1",
    MIN,
    MAX,
    // Text that is not ASCII, as the character itself: the lexer of fj has
    // no `\u` escape.
    "\"a\u{e9}1\"",
    "\"\"",
    "[]",
    "-1.5",
    "1.0e300",
    "null",
    "true",
];

/// The first argument of a mixed call.
const FIRST: &[&str] = &[
    "zeros(2, 2)",
    "zeros([0])",
    "zeros(1, 1, 2, 2)",
    "[1, 2, 3]",
    "[[1.5, 2.5], [3.5, 4.5]]",
    "\"abc\"",
    "map_new()",
    "Dense(2, 2)",
    "(1, 2)",
    "Some(1)",
];

/// What follows the first argument of a mixed call when it is not an
/// integer: a tensor of another shape, the same shape, and other types.
const REST: &[&str] = &["zeros(3, 3)", "zeros(2, 2)", "[]", "\"abc\"", "1.5"];

/// Pairs that follow the first argument of a mixed call in turn: bounds
/// the wrong way round, an index before a size.
const PAIRS: &[[&str; 2]] = &[["7", "1"], ["2.5", "-2.5"], ["-1", "7"], ["0", "-1"]];

/// Integers that follow the first argument of a mixed call, and that stand
/// alone among ones (`f(1, 9223372036854775807, 1)`).
const ODD_INTEGERS: &[&str] = &["0", "-1", MIN, MAX, "7"];

/// The argument lists for a builtin of `arity` arguments.
fn argument_lists(arity: usize) -> Vec<String> {
    if arity == 0 {
        return vec![String::new()];
    }
    let list = |items: Vec<&str>| items.join(", ");
    let mut lists: Vec<String> = UNIFORM.iter().map(|v| list(vec![v; arity])).collect();
    for odd in ODD_INTEGERS {
        // One odd integer among ones, in every position.
        for position in 0..arity {
            let mut items = vec!["1"; arity];
            items[position] = odd;
            lists.push(list(items));
        }
        // A value of another type first, then the odd integer.
        for first in FIRST {
            let mut items = vec![*odd; arity];
            items[0] = first;
            lists.push(list(items));
        }
    }
    for rest in REST {
        for first in FIRST {
            let mut items = vec![*rest; arity];
            items[0] = first;
            lists.push(list(items));
        }
    }
    for pair in PAIRS {
        for first in FIRST {
            let mut items: Vec<&str> = (0..arity).map(|at| pair[(at + 1) % 2]).collect();
            items[0] = first;
            lists.push(list(items));
        }
        lists.push(list((0..arity).map(|at| pair[at % 2]).collect()));
    }
    lists.sort();
    lists.dedup();
    lists
}

/// Whether the sweep calls `name`.
fn is_called(name: &str) -> bool {
    !NOT_CALLED.iter().any(|(skipped, _)| *skipped == name)
        && !NOT_CALLED_FAMILIES
            .iter()
            .any(|(family, _)| name.starts_with(family))
}

/// What the last panic said, set by the hook of the child.
static LAST_PANIC: Mutex<Option<String>> = Mutex::new(None);

/// Calls made so far: the hang detector watches it.
static CALLS: AtomicUsize = AtomicUsize::new(0);

/// Whether a builtin is being called: only then is a panic kept for the
/// report and not printed.
static IN_A_CALL: AtomicBool = AtomicBool::new(false);

/// Whether this process is the child that sweeps.
static IN_THE_CHILD: AtomicBool = AtomicBool::new(false);

/// How a call ended that did not panic.
enum Answer {
    Value(Box<Value>),
    Error(String),
}

/// An interpreter in which `f` is the builtin `name`.
fn interpreter_with(name: &str) -> Interpreter {
    let mut interpreter = Interpreter::new_capturing();
    let binding = parse(&format!("let f = {name}\n"));
    interpreter
        .eval_program(&binding)
        .unwrap_or_else(|error| panic!("`let f = {name}`: {error}"));
    interpreter
}

/// The program `source`, which the sweep wrote itself.
fn parse(source: &str) -> Program {
    let tokens = lexer::tokenize(source).unwrap_or_else(|e| panic!("{source}: {e:?}"));
    parser::parse(tokens).unwrap_or_else(|e| panic!("{source}: {e:?}"))
}

/// Runs `f(arguments)` in `interpreter`, where `f` is the builtin `name`.
/// `Err` holds the panic message when the call panicked; the interpreter
/// is replaced then, because a panic may leave it half changed.
///
/// The program goes to the evaluator as parsed, without the analyzer: the
/// analyzer does not look at the arguments of a call through a variable,
/// and a sweep that it could one day stop would pass without calling
/// anything.
fn call(interpreter: &mut Interpreter, name: &str, arguments: &str) -> Result<Answer, String> {
    let program = parse(&format!("let r = f({arguments})\nr\n"));
    // In the child only: its directory is a scratch directory.
    if IN_THE_CHILD.load(Ordering::Relaxed) {
        let _ = std::fs::write(CURRENT_CALL, format!("{name}({arguments})"));
    }
    IN_A_CALL.store(true, Ordering::Relaxed);
    let outcome = panic::catch_unwind(AssertUnwindSafe(|| interpreter.eval_program(&program)));
    IN_A_CALL.store(false, Ordering::Relaxed);
    CALLS.fetch_add(1, Ordering::Relaxed);
    match outcome {
        Ok(Ok(value)) => Ok(Answer::Value(Box::new(value))),
        Ok(Err(error)) => Ok(Answer::Error(error.to_string())),
        Err(_) => {
            std::mem::forget(std::mem::replace(interpreter, interpreter_with(name)));
            Err(LAST_PANIC
                .lock()
                .ok()
                .and_then(|mut last| last.take())
                .unwrap_or_else(|| "a panic without a message".to_string()))
        }
    }
}

/// How many arguments a builtin takes, from what it said when it got none
/// (`said`); when it did not say, one to three are tried.
fn arities(said: &str) -> Vec<usize> {
    let stated = said
        .split("expected ")
        .nth(1)
        .and_then(|rest| rest.split(' ').next())
        .and_then(|count| count.parse::<usize>().ok())
        .filter(|count| (1..=8).contains(count));
    match stated {
        Some(count) => vec![count],
        None => vec![1, 2, 3],
    }
}

/// Ends the process when one call does not come back.
fn watch_for_a_hang() {
    std::thread::spawn(|| {
        let mut seen = CALLS.load(Ordering::Relaxed);
        loop {
            std::thread::sleep(CALL_LIMIT);
            let now = CALLS.load(Ordering::Relaxed);
            if now == seen {
                eprintln!("a call did not come back in {CALL_LIMIT:?}");
                std::process::abort();
            }
            seen = now;
        }
    });
}

/// What the sweep counted.
#[derive(Default)]
struct Tally {
    calls: usize,
    values: usize,
    panics: Vec<String>,
}

impl Tally {
    /// Makes one call and counts how it ended. Returns the error message
    /// of a call that ended in a run-time error.
    fn call(&mut self, interpreter: &mut Interpreter, name: &str, arguments: &str) -> String {
        self.calls += 1;
        match call(interpreter, name, arguments) {
            Ok(Answer::Value(_)) => {
                self.values += 1;
                String::new()
            }
            Ok(Answer::Error(error)) => error,
            Err(panic) => {
                self.panics.push(format!("{name}({arguments}): {panic}"));
                String::new()
            }
        }
    }
}

/// The sweep itself, in the child process.
fn sweep() {
    IN_THE_CHILD.store(true, Ordering::Relaxed);
    watch_for_a_hang();
    let print = panic::take_hook();
    panic::set_hook(Box::new(move |info| {
        if !IN_A_CALL.load(Ordering::Relaxed) {
            return print(info);
        }
        if let Ok(mut last) = LAST_PANIC.lock() {
            *last = Some(info.to_string().replace('\n', " "));
        }
    }));
    // Files for the builtins that read one. Without them each of those
    // builtins stops at "no such file", unless a builtin that writes
    // happened to be called before it.
    for (file, content) in [
        ("abc", &b"1 2 3\n"[..]),
        ("a\u{e9}1", &[0u8, 159, 146, 150, 255, 1, 2, 3][..]),
    ] {
        std::fs::write(file, content).expect("write a file for the sweep");
    }
    let mut tally = Tally::default();
    let names: Vec<&str> = Interpreter::builtin_names()
        .into_iter()
        .filter(|name| is_called(name))
        .collect();
    for name in &names {
        let mut interpreter = interpreter_with(name);
        let said = tally.call(&mut interpreter, name, "");
        for arity in arities(&said) {
            for arguments in argument_lists(arity) {
                tally.call(&mut interpreter, name, &arguments);
            }
        }
    }
    println!(
        "{} builtins, {} calls, {} of them answered with a value",
        names.len(),
        tally.calls,
        tally.values
    );
    assert!(
        tally.panics.is_empty(),
        "{} calls ended in a Rust panic:\n{}",
        tally.panics.len(),
        tally.panics.join("\n")
    );
    // The calls do reach the builtins: thousands of them have an answer.
    assert!(
        tally.values > 2_000,
        "only {} calls had an answer",
        tally.values
    );
}

#[test]
fn a_call_of_the_sweep_reaches_the_builtin() {
    let mut interpreter = interpreter_with("abs");
    match call(&mut interpreter, "abs", "-7") {
        Ok(Answer::Value(value)) => assert_eq!(*value, Value::Int(7)),
        Ok(Answer::Error(error)) => panic!("abs(-7): {error}"),
        Err(panic) => panic!("abs(-7) panicked: {panic}"),
    }
    match call(&mut interpreter, "abs", "\"x\"") {
        Ok(Answer::Error(error)) => assert!(error.contains("RE002"), "{error}"),
        _ => panic!("abs of a string must be a run-time error"),
    }
    assert_eq!(arities("RE006: expected 3 arguments, got 0"), [3]);
    assert_eq!(arities(""), [1, 2, 3]);
}

#[test]
fn no_builtin_panics_crashes_or_hangs_on_arguments_that_make_no_sense() {
    if std::env::var_os(CHILD).is_some() {
        return sweep();
    }
    let dir = Scratch::new("builtin_sweep");
    let this_binary = std::env::current_exe().expect("the path of this test binary");
    let mut child = capped_command(
        &this_binary,
        &[
            "--exact",
            "no_builtin_panics_crashes_or_hangs_on_arguments_that_make_no_sense",
            "--nocapture",
            "--test-threads=1",
        ],
    );
    child.env(CHILD, "1");
    let last_call = || {
        std::fs::read_to_string(dir.0.join(CURRENT_CALL))
            .unwrap_or_else(|_| "(no call was made)".to_string())
    };
    let Some(finished) = run_capped(&dir, child, CHILD_LIMIT) else {
        panic!("the sweep did not end; the last call was {}", last_call());
    };
    let report = format!("{}\n{}", finished.stdout, finished.stderr);
    let tail: String = report
        .lines()
        .filter(|line| !line.trim().is_empty())
        .rev()
        .take(60)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect::<Vec<_>>()
        .join("\n");
    match finished.code {
        Some(0) => assert!(
            report.contains(" builtins, "),
            "the child did not sweep:\n{tail}"
        ),
        Some(_) => panic!("{tail}"),
        None => panic!(
            "the sweep was ended by a signal; the last call was {}\n{tail}",
            last_call()
        ),
    }
}

#[test]
fn the_sweep_calls_almost_every_builtin() {
    let names = Interpreter::builtin_names();
    let called = names.iter().filter(|name| is_called(name)).count();
    assert!(names.len() >= 580, "{} builtins", names.len());
    // What is left out is listed above with a reason, and it is a small part.
    assert!(
        names.len() - called <= 60,
        "{} of {} builtins are not called",
        names.len() - called,
        names.len()
    );
    for (name, why) in NOT_CALLED {
        assert!(
            names.contains(name),
            "`{name}` ({why}) is not a builtin: take it off the list"
        );
    }
    for (family, why) in NOT_CALLED_FAMILIES {
        assert!(
            names.iter().any(|name| name.starts_with(family)),
            "no builtin starts with `{family}` ({why}): take it off the list"
        );
    }
}

#[test]
fn the_argument_lists_cover_each_position() {
    assert_eq!(argument_lists(0), vec![String::new()]);
    let two = argument_lists(2);
    for expected in [
        "-1, -1",
        "0, 0",
        "1, 9223372036854775807",
        "9223372036854775807, 1",
        "zeros(2, 2), -1",
        "\"abc\", 9223372036854775807",
    ] {
        assert!(two.iter().any(|list| list == expected), "{expected}");
    }
    assert!(
        argument_lists(5)
            .iter()
            .all(|list| list.split(", ").count() >= 5)
    );
}
