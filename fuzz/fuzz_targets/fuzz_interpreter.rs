#![no_main]
use libfuzzer_sys::fuzz_target;

// Note: Run with ASAN_OPTIONS="detect_leaks=0" because the interpreter
// uses Rc<RefCell<>> for environments which creates expected reference cycles.
// This is a known design choice (CLAUDE.md decision #6), not a real leak.

/// Inputs up to this size are run. The limit was 4,096 bytes, which kept
/// the fuzzer away from deeply nested and very long input: the crashes of
/// HONEST_AUDIT_V37 robustness-security-7 needed more.
const MAX_INPUT_BYTES: usize = 64 * 1024;

/// Every input runs on a thread with a stack of this size, declared to the
/// interpreter, so that it stops with RE003 instead of overflowing.
const STACK_BYTES: usize = 64 * 1024 * 1024;

fuzz_target!(|data: &[u8]| {
    // Fuzz the full pipeline: source → lex → parse → analyze → eval
    // The interpreter must never panic/UB — it should return Ok or Err
    let Ok(source) = std::str::from_utf8(data) else {
        return;
    };
    if source.len() > MAX_INPUT_BYTES {
        return;
    }
    let source = source.to_string();
    let run = std::thread::Builder::new()
        .stack_size(STACK_BYTES)
        .spawn(move || {
            fajar_lang::interpreter::budget::declare_thread_stack(STACK_BYTES);
            let mut interp = fajar_lang::interpreter::Interpreter::new();
            // eval_source runs: lex → parse → analyze → eval
            // Any result (Ok or Err) is acceptable — no panics allowed
            let _ = interp.eval_source(&source);
        });
    if let Ok(handle) = run {
        // A panic on the thread is a finding.
        handle.join().expect("the interpreter panicked");
    }
});
