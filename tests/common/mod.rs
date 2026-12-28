//! Shared harness for tests that run the real `fj` binary on a program.
//!
//! Each run is a separate process with a watchdog, because the failure modes
//! of a miscompile are a loop that never ends and a crash: in-process, the
//! first would hang the suite and the second would take the whole test binary
//! down. On Unix the child also gets an address-space limit, so that a
//! runaway program cannot exhaust the machine.
//!
//! Used by `llvm_differential.rs` and `engine_differential.rs`.

#![allow(dead_code)]

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};
use std::time::{Duration, Instant};

/// Hang detector for one run. The programs in these tests finish in
/// milliseconds; a run that is still going after this long is looping
/// forever. This is not a performance assertion (CLAUDE.md §6.7): it is
/// several thousand times the expected run time.
pub const WATCHDOG: Duration = Duration::from_secs(60);

/// Address-space limit for a child, in kB (Unix only). A debug `fj` needs
/// about 0.7 GB just to start.
pub const CHILD_MEM_KB: u64 = 4_000_000;

/// What one run of `fj` did.
#[derive(Debug)]
pub enum Outcome {
    /// The process ended by itself.
    Exited {
        success: bool,
        stdout: String,
        stderr: String,
    },
    /// The watchdog killed it.
    TimedOut,
}

/// A scratch directory that is removed when the test ends.
pub struct Scratch(pub PathBuf);

impl Scratch {
    pub fn new(label: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("fj_test_{}_{label}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("create scratch dir");
        Scratch(dir)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// One way of executing a program with `fj run`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Engine {
    /// The tree-walking interpreter: the reference.
    Interpreter,
    /// The bytecode VM (`--vm`).
    Vm,
    /// Cranelift, in-process (`--jit`).
    CraneliftJit,
    /// Cranelift, compiled ahead of time and run (`--native`).
    CraneliftNative,
    /// LLVM, in-process (`--llvm`).
    Llvm,
}

impl Engine {
    /// The `fj run` flag that selects this engine.
    pub fn flag(self) -> Option<&'static str> {
        match self {
            Engine::Interpreter => None,
            Engine::Vm => Some("--vm"),
            Engine::CraneliftJit => Some("--jit"),
            Engine::CraneliftNative => Some("--native"),
            Engine::Llvm => Some("--llvm"),
        }
    }

    /// Name used in failure messages.
    pub fn name(self) -> &'static str {
        match self {
            Engine::Interpreter => "interpreter (reference)",
            Engine::Vm => "bytecode VM (--vm)",
            Engine::CraneliftJit => "Cranelift JIT (--jit)",
            Engine::CraneliftNative => "Cranelift native (--native)",
            Engine::Llvm => "LLVM JIT (--llvm)",
        }
    }

    /// The engines this build of `fj` contains.
    pub fn available() -> Vec<Engine> {
        let mut engines = vec![Engine::Interpreter, Engine::Vm];
        if cfg!(feature = "native") {
            engines.push(Engine::CraneliftJit);
            engines.push(Engine::CraneliftNative);
        }
        if cfg!(feature = "llvm") {
            engines.push(Engine::Llvm);
        }
        engines
    }
}

/// Builds the command `fj <args...>`, memory-capped on Unix.
pub fn fj_command(args: &[&str]) -> Command {
    capped_command(Path::new(env!("CARGO_BIN_EXE_fj")), args)
}

/// Builds the command `<program> <args...>`, memory-capped on Unix.
pub fn capped_command(program: &Path, args: &[&str]) -> Command {
    let fj = program;
    if cfg!(unix) {
        let mut cmd = Command::new("sh");
        cmd.arg("-c")
            .arg(format!("ulimit -v {CHILD_MEM_KB}; exec \"$0\" \"$@\""))
            .arg(fj)
            .args(args);
        cmd
    } else {
        let mut cmd = Command::new(fj);
        cmd.args(args);
        cmd
    }
}

/// Runs `fj run [mode] <program>` in `dir` under the watchdog.
pub fn run(dir: &Scratch, mode: Option<&str>, source: &str) -> Outcome {
    let file = dir.0.join("program.fj");
    std::fs::write(&file, source).expect("write program");
    let file = file.to_str().expect("utf-8 path");
    let mut args = vec!["run"];
    args.extend(mode);
    args.push(file);
    run_fj(dir, &args)
}

/// Runs `fj <args...>` in `dir` under the watchdog.
pub fn run_fj(dir: &Scratch, args: &[&str]) -> Outcome {
    match finish(dir, fj_command(args)) {
        None => Outcome::TimedOut,
        Some((status, stdout, stderr)) => Outcome::Exited {
            success: status.success(),
            stdout,
            stderr,
        },
    }
}

/// How a program that `fj build` produced ended.
#[derive(Debug)]
pub struct Finished {
    /// The exit status; `None` when a signal ended the program.
    pub code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
}

/// Runs the executable `exe` in `dir` under the watchdog and the memory
/// limit. `None` when the watchdog had to end it.
pub fn run_built(dir: &Scratch, exe: &Path, args: &[&str]) -> Option<Finished> {
    run_capped(dir, capped_command(exe, args), WATCHDOG)
}

/// Runs `command` in `dir` and gives it `limit` to end. `None` when it had
/// to be ended. For a child that does more than run one small program.
pub fn run_capped(dir: &Scratch, command: Command, limit: Duration) -> Option<Finished> {
    run_capped_in(&dir.0, &dir.0, command, limit)
}

/// Runs `command` in the directory `cwd`, with `home` for its home
/// directory, and gives it `limit` to end. `None` when it had to be ended.
pub fn run_capped_in(
    cwd: &Path,
    home: &Path,
    command: Command,
    limit: Duration,
) -> Option<Finished> {
    finish_within(cwd, home, command, limit).map(|(status, stdout, stderr)| Finished {
        code: status.code(),
        stdout,
        stderr,
    })
}

/// Runs `command` in `dir` to its end, or to the watchdog (`None`).
fn finish(dir: &Scratch, command: Command) -> Option<(ExitStatus, String, String)> {
    finish_within(&dir.0, &dir.0, command, WATCHDOG)
}

/// Runs `command` in `cwd` to its end, or until `limit` has passed (`None`).
fn finish_within(
    cwd: &Path,
    home: &Path,
    mut command: Command,
    limit: Duration,
) -> Option<(ExitStatus, String, String)> {
    let mut child = command
        .current_dir(cwd)
        .env("HOME", home)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn the program");

    // The pipes are read while the child runs. A child that writes more
    // than a pipe holds (64 kB on Linux) would otherwise wait for a reader
    // for ever, and look like a program that never ends.
    let stdout = drain(child.stdout.take());
    let stderr = drain(child.stderr.take());

    let started = Instant::now();
    let status = loop {
        match child.try_wait().expect("poll the program") {
            Some(status) => break status,
            None if started.elapsed() > limit => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
            None => std::thread::sleep(Duration::from_millis(5)),
        }
    };

    Some((
        status,
        stdout.join().unwrap_or_default(),
        stderr.join().unwrap_or_default(),
    ))
}

/// Reads a pipe of the child to its end on a thread of its own.
fn drain<R: Read + Send + 'static>(pipe: Option<R>) -> std::thread::JoinHandle<String> {
    std::thread::spawn(move || {
        let mut bytes = Vec::new();
        if let Some(mut pipe) = pipe {
            let _ = pipe.read_to_end(&mut bytes);
        }
        String::from_utf8_lossy(&bytes).into_owned()
    })
}

/// `engine` must have exited successfully and printed `expected`.
pub fn assert_prints(engine: &str, outcome: Outcome, expected: &str) {
    match outcome {
        Outcome::TimedOut => panic!(
            "{engine}: still running after {WATCHDOG:?} (a loop that never ends?); expected {expected:?}"
        ),
        Outcome::Exited {
            success,
            stdout,
            stderr,
        } => {
            assert!(
                success,
                "{engine}: failed; expected {expected:?}.\nstdout: {stdout}\nstderr: {stderr}"
            );
            assert_eq!(
                stdout.trim(),
                expected,
                "{engine}: wrong output.\nstderr: {stderr}"
            );
        }
    }
}

/// `engine` must have refused the program: a failing exit status and
/// `needle` on stderr or stdout.
pub fn assert_rejects(engine: &str, outcome: Outcome, needle: &str) {
    match outcome {
        Outcome::TimedOut => panic!("{engine}: still running after {WATCHDOG:?}"),
        Outcome::Exited {
            success,
            stdout,
            stderr,
        } => {
            assert!(
                !success,
                "{engine}: accepted a program it must reject ({needle}).\nstdout: {stdout}\nstderr: {stderr}"
            );
            assert!(
                stderr.contains(needle) || stdout.contains(needle),
                "{engine}: expected {needle:?} in the diagnostics.\nstdout: {stdout}\nstderr: {stderr}"
            );
        }
    }
}

/// Every listed engine that this build contains must print `expected` for
/// `source`.
pub fn assert_engines_print(label: &str, source: &str, expected: &str, engines: &[Engine]) {
    let dir = Scratch::new(label);
    let available = Engine::available();
    for engine in engines.iter().filter(|e| available.contains(e)) {
        assert_prints(engine.name(), run(&dir, engine.flag(), source), expected);
    }
}

/// Every engine in this build must print `expected` for `source`.
pub fn assert_all_engines_print(label: &str, source: &str, expected: &str) {
    assert_engines_print(label, source, expected, &Engine::available());
}

/// Every engine in this build must refuse `source` with `needle` in its
/// diagnostics.
pub fn assert_all_engines_reject(label: &str, source: &str, needle: &str) {
    let dir = Scratch::new(label);
    for engine in Engine::available() {
        assert_rejects(engine.name(), run(&dir, engine.flag(), source), needle);
    }
}

/// The findings of HONEST_AUDIT_V37: the `### <id> — <title>` headings of
/// the reports in `docs/audit_v37/`. A baseline cites one of them for each
/// difference that it accepts.
pub fn audit_findings() -> std::collections::BTreeSet<String> {
    let reports = Path::new(env!("CARGO_MANIFEST_DIR")).join("docs/audit_v37");
    let mut ids = std::collections::BTreeSet::new();
    for entry in std::fs::read_dir(&reports).expect("the reports of the audit") {
        let file = entry.expect("a report").path();
        let text = std::fs::read_to_string(&file).expect("read a report of the audit");
        for line in text.lines() {
            if let Some((id, _)) = line
                .strip_prefix("### ")
                .and_then(|rest| rest.split_once(" — "))
            {
                ids.insert(id.to_string());
            }
        }
    }
    ids
}

/// Applies `work` to every item on a few threads and returns the results
/// in the order of the items.
pub fn in_parallel<T: Sync, R: Send>(items: &[T], work: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get().clamp(2, 8));
    let next = std::sync::atomic::AtomicUsize::new(0);
    let done = std::sync::Mutex::new(Vec::with_capacity(items.len()));
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                loop {
                    let index = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let Some(item) = items.get(index) else {
                        break;
                    };
                    let result = work(item);
                    done.lock().expect("the results").push((index, result));
                }
            });
        }
    });
    let mut done = done.into_inner().expect("the results");
    done.sort_by_key(|(index, _)| *index);
    done.into_iter().map(|(_, result)| result).collect()
}
