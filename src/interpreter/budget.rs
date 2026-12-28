//! Limits on what a running program may take from the host: memory, and
//! the stack of the thread that runs it.
//!
//! # Memory
//!
//! A runaway program used to take every byte the machine had: a loop that
//! doubles a string, a leak in the bytecode VM. With a ceiling set
//! (`fj run --max-memory <MB>`, or the environment variable
//! `FJ_MAX_MEMORY_MB`), the engines end such a program with RE012 instead.
//!
//! The count of bytes in use comes from the allocator of the `fj` binary,
//! which reports every allocation and release here. A library user who does
//! not install such an allocator gets no count, and the ceiling then never
//! triggers.
//!
//! Counting starts when a ceiling is set, and what is counted is the memory
//! taken since then (the process holds a megabyte or two by that time).
//! Without a ceiling the allocator only reads one flag: counting every
//! allocation cost a fifth of the run time of a program that calls a lot
//! (fib(27): 1.13 s without, 1.39 s with).
//!
//! Two limits follow from the ceiling:
//!
//! - the **soft** limit is the ceiling itself. The engines compare the
//!   bytes in use against it between steps of the program ([`check`]) and
//!   before a large value is built ([`check_request`]), and return RE012.
//! - the **hard** limit lies a quarter above it. Beyond that the allocator
//!   refuses ([`reserve`] returns `false`), which ends the process. It is
//!   the backstop for code that allocates without asking first.
//!
//! # Stack
//!
//! The interpreter walks the syntax tree with Rust recursion, so a Fajar
//! Lang call that sits deep inside an expression costs host stack. The
//! limit on the number of calls alone did not prevent the host stack from
//! running out: recursion a few hundred calls deep ended `fj` with "has
//! overflowed its stack". A thread whose stack size is known says so with
//! [`declare_thread_stack`]; from then on [`stack_exhausted`] tells the
//! interpreter when to stop with RE003. On a thread that declared nothing
//! the check is off, and the limit on the number of calls is the only one.

use std::cell::Cell;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicUsize, Ordering};

use super::RuntimeError;

/// Whether the allocator's reports are counted: only while a ceiling is set.
static COUNTING: AtomicBool = AtomicBool::new(false);
/// Bytes allocated minus bytes released since counting began. It can be
/// negative: memory from before that time may be released after it.
static NET: AtomicIsize = AtomicIsize::new(0);
/// The ceiling in bytes; 0 means none.
static SOFT_LIMIT: AtomicUsize = AtomicUsize::new(0);
/// The limit beyond which the allocator refuses; 0 means none.
static HARD_LIMIT: AtomicUsize = AtomicUsize::new(0);

const MB: usize = 1024 * 1024;

/// Sets the ceiling to `megabytes`; 0 removes it.
pub fn set_limit_mb(megabytes: usize) {
    let soft = megabytes.saturating_mul(MB);
    let hard = if soft == 0 {
        0
    } else {
        soft.saturating_add(soft / 4).saturating_add(16 * MB)
    };
    SOFT_LIMIT.store(soft, Ordering::Relaxed);
    HARD_LIMIT.store(hard, Ordering::Relaxed);
    COUNTING.store(soft != 0, Ordering::Relaxed);
}

/// Returns the ceiling in megabytes, if one is set.
pub fn limit_mb() -> Option<usize> {
    match SOFT_LIMIT.load(Ordering::Relaxed) {
        0 => None,
        bytes => Some(bytes / MB),
    }
}

/// Returns the bytes taken since a ceiling was set, as far as the
/// allocator reports them; 0 without a ceiling.
pub fn used_bytes() -> usize {
    usize::try_from(NET.load(Ordering::Relaxed)).unwrap_or(0)
}

/// A size as a signed count. A single allocation is at most `isize::MAX`.
fn signed(bytes: usize) -> isize {
    isize::try_from(bytes).unwrap_or(isize::MAX)
}

/// Called by the allocator before it hands out `bytes`. Returns `false`
/// when that would pass the hard limit; the allocation must then fail.
#[inline]
pub fn reserve(bytes: usize) -> bool {
    if !COUNTING.load(Ordering::Relaxed) {
        return true;
    }
    let bytes = signed(bytes);
    let net = NET
        .fetch_add(bytes, Ordering::Relaxed)
        .saturating_add(bytes);
    let hard = HARD_LIMIT.load(Ordering::Relaxed);
    if hard != 0 && net > signed(hard) {
        NET.fetch_sub(bytes, Ordering::Relaxed);
        return false;
    }
    true
}

/// Called by the allocator after it took back `bytes`.
#[inline]
pub fn release(bytes: usize) {
    if COUNTING.load(Ordering::Relaxed) {
        NET.fetch_sub(signed(bytes), Ordering::Relaxed);
    }
}

/// Returns RE012 when the program holds more than the ceiling.
///
/// The interpreter calls this at every function call and loop turn, so the
/// common case (no ceiling) is one load and a branch, inlined.
#[inline(always)]
pub fn check() -> Result<(), RuntimeError> {
    if SOFT_LIMIT.load(Ordering::Relaxed) == 0 {
        return Ok(());
    }
    check_request(0)
}

/// Returns RE012 when holding `bytes` more would pass the ceiling. Called
/// before a large value is built, so that the program ends with an error
/// and not with a refused allocation.
pub fn check_request(bytes: usize) -> Result<(), RuntimeError> {
    let soft = SOFT_LIMIT.load(Ordering::Relaxed);
    if soft == 0 {
        return Ok(());
    }
    let wanted = used_bytes().saturating_add(bytes);
    if wanted <= soft {
        return Ok(());
    }
    Err(RuntimeError::MemoryLimitExceeded {
        used_mb: wanted.div_ceil(MB),
        limit_mb: soft / MB,
    })
}

thread_local! {
    /// The lowest stack address evaluation may reach on this thread; 0
    /// when the size of the thread's stack was not declared.
    static STACK_FLOOR: Cell<usize> = const { Cell::new(0) };
}

/// Stack kept free below the floor: what one step of evaluation, a builtin
/// or the formatting of an error may still need after the check.
const STACK_HEADROOM: usize = 1024 * 1024;

/// The address of a local variable: where the stack of this thread is now.
#[inline(always)]
fn stack_address() -> usize {
    let marker = 0u8;
    std::ptr::from_ref(&marker) as usize
}

/// Declares that the calling thread has a stack of `bytes` bytes and that
/// the caller sits near its top. Call it first thing on a thread that will
/// run the interpreter.
pub fn declare_thread_stack(bytes: usize) {
    let usable = if bytes > 2 * STACK_HEADROOM {
        bytes - STACK_HEADROOM
    } else {
        bytes / 2
    };
    // The stack grows towards lower addresses on every supported target.
    STACK_FLOOR.with(|floor| floor.set(stack_address().saturating_sub(usable)));
}

/// Whether the calling thread declared the size of its stack.
pub fn thread_stack_declared() -> bool {
    STACK_FLOOR.with(Cell::get) != 0
}

/// Returns `true` when the calling thread has used the stack it declared.
/// Always `false` on a thread that declared nothing.
///
/// The interpreter calls this for every expression it evaluates: it is a
/// thread-local load and a comparison, inlined.
#[inline(always)]
pub fn stack_exhausted() -> bool {
    let floor = STACK_FLOOR.with(Cell::get);
    floor != 0 && stack_address() < floor
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Recurses until the stack counts as exhausted or `bound` levels are
    /// reached, using at least 1 kB of stack per level. Returns the level.
    fn levels_until_exhausted(level: usize, bound: usize, pad: [u8; 1024]) -> usize {
        if stack_exhausted() || level >= bound {
            return level;
        }
        let mut next = pad;
        next[level % 1024] = next[level % 1024].wrapping_add(1);
        let reached = levels_until_exhausted(level + 1, bound, std::hint::black_box(next));
        // Keep the frame alive across the call.
        std::hint::black_box(&next);
        reached
    }

    #[test]
    fn a_thread_that_declared_nothing_is_never_exhausted() {
        let reached = std::thread::Builder::new()
            .stack_size(64 * 1024 * 1024)
            .spawn(|| levels_until_exhausted(0, 2_000, [0; 1024]))
            .expect("spawn")
            .join()
            .expect("join");
        // The recursion stopped at its own bound, not at a floor.
        assert_eq!(reached, 2_000);
    }

    #[test]
    fn a_declared_stack_is_exhausted_before_it_overflows() {
        let size = 8 * 1024 * 1024;
        let reached = std::thread::Builder::new()
            .stack_size(size)
            .spawn(move || {
                declare_thread_stack(size);
                assert!(!stack_exhausted());
                levels_until_exhausted(0, 1_000_000, [0; 1024])
            })
            .expect("spawn")
            .join()
            .expect("join");
        // Each level takes at least the 1 kB pad, so the 7 MB that may be
        // used hold fewer than 7,168 levels; and the thread did not die.
        assert!(reached > 100, "stopped too early: {reached}");
        assert!(reached < 7 * 1024, "went past the floor: {reached}");
    }

    #[test]
    fn a_small_declared_stack_keeps_half_of_it() {
        let size = 1024 * 1024;
        let reached = std::thread::Builder::new()
            .stack_size(size)
            .spawn(move || {
                declare_thread_stack(size);
                levels_until_exhausted(0, 1_000_000, [0; 1024])
            })
            .expect("spawn")
            .join()
            .expect("join");
        assert!(reached > 10 && reached < 512, "{reached}");
    }

    // The counters are global to the process, and the tests of this crate
    // run on many threads: only the arithmetic that does not depend on
    // other threads is checked here. The behaviour of a real program under
    // a ceiling is tested through the binary (tests/resource_limits.rs).

    #[test]
    fn megabytes_round_up_in_the_error() {
        let error = RuntimeError::MemoryLimitExceeded {
            used_mb: (65 * MB + 1).div_ceil(MB),
            limit_mb: 64,
        };
        assert_eq!(
            error.to_string(),
            "RE012: memory limit exceeded: 66 MB in use, the limit is 64 MB"
        );
    }

    #[test]
    fn without_a_ceiling_every_request_passes() {
        // No test of this crate sets a ceiling.
        assert_eq!(limit_mb(), None);
        assert!(check().is_ok());
        assert!(check_request(usize::MAX).is_ok());
    }
}
