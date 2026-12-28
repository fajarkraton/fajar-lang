# HONEST_AUDIT_V37 — behavioural audit of every backend and subsystem at v36.0.0

> **Date:** 2026-12-28
> **Scope:** what Fajar Lang programs actually do on every execution path
> (interpreter, bytecode VM, Cranelift JIT and AOT, LLVM JIT and AOT, the
> freestanding/kernel path), whether the advertised safety guarantees hold,
> and the state of the runtimes, tools, tests, CI and public claims, at repo
> HEAD `0891d79c` (v36.0.0, branch `main`, working tree clean).
> **Reference project:** nvdriver (`github.com/nvdriver/nvdriver` @ `00fe214`),
> an open-source Linux kernel driver for NVIDIA GPUs in `no_std` Rust, about one
> million lines. It was studied for two things: what a kernel driver demands
> from its language and toolchain, and how a large project keeps its claims
> honest.
> **Predecessor:** `docs/HONEST_AUDIT_V36.md` (2026-06-12). V36 re-ran the gates
> and confirmed that the documented numbers reproduce. It did not test what
> programs do. This audit does, and the two reach different verdicts for that
> reason.
> **Toolchain and binaries:** rustc 1.93.0; `fj` built from this HEAD with
> default features, and with `--features native,llvm` (LLVM 18).
> **Per-finding detail:** `docs/audit_v37/` (every finding with evidence,
> repro, fix, and the verifier's verdict, in three files by area).

## Verdict

**The gates are green and the documented numbers reproduce, but the gates
measure the wrong thing.** Tested by behaviour, Fajar Lang today is a
tree-walking interpreter with a useful core, surrounded by execution paths,
safety checks and tools that cover far less than the documentation says, and
several of them return wrong results without any diagnostic.

1. **The backends do not implement the same language.** Out of 216 valid
   single-feature programs the interpreter gets 183 fully right, `--vm` 84,
   Cranelift JIT 89, LLVM JIT 40, the default `fj build` (Cranelift AOT) 72,
   and LLVM AOT none (32 print the right output, but every binary exits with
   a garbage status). Almost nothing compares backends:
   20 scalar programs for interpreter against VM, 6 tests for Cranelift against
   the interpreter, none for LLVM.
2. **`fj build` and `fj run --vm` never run the analyzer.** On those two paths
   context isolation, type checking, immutability and ownership do not exist:
   an `@kernel` function that calls an `@device` function builds and runs.
3. **The reference interpreter silently drops mutation.** `&mut self` methods,
   nested assignments (`grid[i][j] = x`, `o.a.b = x`) and `xs.push(v)` as a
   statement change nothing and report nothing.
4. **Integer types are decorative.** Every integer is an `i64` in the
   interpreter and VM (`let x: u8 = 300` is accepted and prints 300; `u64`
   maximum prints -1); native code uses signed operations for unsigned types
   and LLVM stores 64 bits into narrower slots.
5. **The context guarantee is a name deny-list on direct calls.** A helper
   declared after its `@kernel` caller, a call through a function value or
   `|>`, a method, an imported file, a macro argument or a `?` operand all get
   past `fj check`.
6. **Native code has no bounds checks.** An out-of-range read returns memory
   and an out-of-range write corrupts the stack, where the interpreter reports
   RE010. Overflow wraps natively and traps in the interpreter, and division by
   zero is a bare CPU trap. The `--security` switch that should add the checks
   fails to link (Cranelift) or does nothing (LLVM).
7. **The kernel path is sound only for the dialect FajarOS is written in**
   (`i64` scalars, local `i64` arrays, integer control flow, port/MMIO
   builtins, `asm!`). Outside it the LLVM backend compiles `+=` as `=`, returns
   0 for unknown methods, and emits SSE instructions and an unresolved `memset`
   call into `@kernel` objects even with the flags FajarOS uses. Against the 30
   requirements drawn from nvdriver: 1 met, 7 partial, 16 failed, 6 not tested.
8. **ML: forward math is right, training is not.** Autograd tracks 9
   operations and returns an arbitrary tensor for anything else; optimizer
   state is discarded on every step; batch softmax normalises the whole tensor.
   The shipped training examples end at chance accuracy.
9. **Several commands print results they did not compute:** `fj verify`,
   `fj bootstrap`, `fj audit`, package signing, `fj install`, the wasm target,
   the `--jit` tier labels, `fj bench` on code that failed to compile.
10. **`fj fmt` rewrites source files into different programs** (drops `pub`,
    `@test`, doc comments, labels), in place.
11. **The process does not catch any of this.** CI is red at HEAD although no
    source file changed since the last green run (clippy on a floating
    toolchain, new advisories, a retired runner label); Nightly failed 36 runs
    in a row and has been disabled since 2026-09-29; 11 of the last 15 release
    tags produced no release; 74 of 309 examples fail `fj check`; and 15.6% of
    the lib tests run Fajar Lang source.

**What holds** (details under "What is solid"): the lexer/parser/analyzer
core for the common subset, checked `i64` arithmetic and bounds errors in the
interpreter, forward tensor math, autograd for the 9 tracked operations, the
Cranelift integer/float/loop/recursion subset, volatile MMIO and the boot
recipe on the freestanding path, and the self-hosting fixed point (`fjc`
reproduces its own C output byte for byte, about 57 times faster than
interpreted). The local gates (fmt, clippy, 6,616 lib tests, unsafe audit)
pass on rustc 1.93.

**Findings:** 228 across 19 dimensions. After independent verification: 183
confirmed, 42 confirmed in part (scope, detail or severity corrected), none
refuted, 3 low-severity items not sent to verification. By final severity: 64
critical, 91 high, 69 medium, 4 low. The verifiers recorded 54 further defects
while checking. Several findings describe the same defect from different sides;
"Root causes" groups them.

## How this audit was done

- **19 dimensions**, each with its own brief: frontend, types,
  contexts-ownership, interp-vm, cranelift, llvm, backend-matrix, baremetal,
  os-runtime, ml-runtime, gpu-accel, robustness-security, tooling,
  selfhost-stdlib, perf, module-honesty, tests-quality, examples-docs,
  build-ci-release. Three further studies covered nvdriver.
- **Finder, then adversarial verifier.** One auditor per dimension produced at
  most 12 findings with evidence it generated itself (a command and its output,
  or a file:line it opened). A second, independent auditor then tried to refute
  each finding and assigned its own severity. Verdicts: confirmed, partly
  (corrected claim recorded), refuted, unverifiable.
- **Orchestrator cross-check.** The programs in the next section were written
  and run by hand, independently of the auditors' files (CLAUDE.md §6.8 rule 4).
- **The matrix harness was rechecked.** The verifier reran 30 random corpus
  programs on all eight paths (240 cells) and 25 random examples on three (75
  cells) with its own runner: no cell differed from the record. It also found a
  scoring artefact, corrected in the numbers below: programs that must be
  rejected had been counted as correct on any non-zero exit, so the totals here
  are given for the 216 valid programs only.
- **Read-only.** Nothing in the repository was changed. No cargo build, test or
  clippy was run during this audit; test counts come from the gate logs of
  2026-12-27 (fmt, clippy on 1.93 and 1.98.1, 6,616 lib tests, all green).
- **Severity scale.** critical = silently wrong results, memory unsafety, or an
  advertised safety guarantee that does not hold. high = crash or hang on
  plausible input, a headline feature that does not work end to end, or a
  materially false public claim. medium = real defect with a workaround, or
  significant dead, duplicate or misleading code. low = the rest.
- **Limits** are listed at the end. The main ones: nothing ran on a GPU or on a
  physical board, feature-gated Rust tests were not executed, and the per-module
  reachability figures are upper bounds.

## Reproduce the core of it in five minutes

Each program is complete. `fj` is the default build unless a flag needs the
`native`/`llvm` features. Run them under a memory limit (see "Machine safety").

| # | Program | Command | Expected | Actual at HEAD |
|---|---|---|---|---|
| 1 | `@device fn infer() -> i64 { 7 }`<br>`@kernel fn k() -> i64 { infer() }`<br>`fn main() { println(k()) }` | `fj check` | KE003 | KE003 (correct) |
| 2 | same | `fj run --vm` | KE003 | prints `7`, exit 0 |
| 3 | same | `fj build` then run | KE003 | `Built`, binary prints `7` |
| 4 | `struct C { n: i64 }`<br>`impl C { fn inc(&mut self) { self.n = self.n + 1 } }`<br>`fn main() { let mut c = C { n: 0 }`<br>`c.inc()`<br>`c.inc()`<br>`println(c.n) }` | `fj run` | `2` | `0` |
| 5 | `fn main() { let mut g = [[0, 0], [0, 0]]`<br>`g[1][1] = 5`<br>`println(g)`<br>`let mut xs: [i64] = []`<br>`xs.push(1)`<br>`println(len(xs)) }` | `fj run` | `[[0, 0], [0, 5]]`, `1` | `[[0, 0], [0, 0]]`, `0` |
| 6 | `fn main() { let x: u8 = 300`<br>`println(x)`<br>`let y: u8 = 250`<br>`let z: u8 = y + 10`<br>`println(z)`<br>`let b: u64 = 18446744073709551615`<br>`println(b) }` | `fj check`, `fj run` | rejected, or 44 / 4 / 18446744073709551615 | check OK; prints `300`, `260`, `-1` |
| 7 | `fn main() { let mut s: i64 = 10`<br>`s += 5`<br>`println(s) }` | `fj run --llvm` | `15` | `5` (interpreter and `--native`: 15) |
| 8 | `fn f(x: i64) -> i64 { match x { 0 => return 100, _ => {} }`<br>`7 }`<br>`fn main() { println(f(0)) }` | `fj run`, `--native` | `100` | `7` on both |
| 9 | `fn g() -> i64 {`<br>`let a = 5`<br>`-1`<br>`}`<br>`fn main() { println(g()) }` | `fj run` | `-1` | `null` (parsed as `let a = 5 - 1`) |
| 10 | `@kernel fn k() -> i64 { helper() }`<br>`fn helper() -> i64 { let s = to_string(42); len(s) }`<br>`fn main() { println(k()) }` | `fj check` | KE001 | OK, runs and prints `2` (KE001 only when `helper` is declared first) |
| 11 | `fn main() { let a = [1, 2, 3]`<br>`let i = 7`<br>`println(a[i]) }` | `fj run --native` | RE010 | prints `0`, exit 0 (interpreter: RE010) |
| 12 | `fn main() { let t = from_data([1.0, 2.0, 3.0, 1.0, 2.0, 3.0], [2, 3])`<br>`println(softmax(t)) }` | `fj run` | each row `0.0900 0.2447 0.6652` | each row `0.0450 0.1224 0.3326` |
| 13 | file `hlp.fj`: `pub fn bad() -> i64 { let x: i64 = "oops"; undefined_name }`<br>file `m.fj`: `use hlp`<br>`fn main() { println(1) }` | `fj check m.fj` | SE004 from `hlp.fj` | OK (`fj check hlp.fj` alone: SE004) |
| 14 | `fn add(a: i64, b: i64) -> i64 { a + b }`<br>`fn main() { println(add(9223372036854775807, 1)) }` | `fj verify` | an overflow finding | "All 2 conditions verified ... Memory safety: PASS" |
| 15 | `/// Adds.`<br>`pub fn add(a: i64, b: i64) -> i64 { a + b }`<br>`@test fn t() { assert_eq(add(1, 2), 3) }`<br>`fn main() { println(add(1, 2)) }` | `fj fmt` on a copy | same program | `///`, `pub` and `@test` are gone |

## Headline numbers

| Measure | Documented | Measured in this audit |
|---|---|---|
| Valid programs fully correct (output and exit status), out of 216 | not published | interpreter 183, `--jit` 146 (Cranelift with interpreter fallback), `--native` 89, `--vm` 84, `fj build` 72, `--llvm` 40, LLVM AOT 0 (32 with correct output and a garbage exit status) |
| Programs that must be rejected but run to exit 0, out of 24 | not published | interpreter 1, `--llvm` 5, `--native` 6, `--vm` 9, `fj build` 10 |
| LLVM JIT with `+=` rewritten as `x = x + y` | not published | 11 of the 20 programs that use compound assignment incidentally then pass |
| Examples that pass `fj check` | "309 examples" | 235 of 309 (74 fail: about 52 are real regressions, 22 are fragments not meant to stand alone) |
| Examples that run on the interpreter | not published | 200 of 274 run (35 need GPU/NPU builtins or `/tmp` and were not run) |
| Of those 200: same output natively | not published | Cranelift JIT 42, LLVM JIT 17 |
| Modules | "40 [x] production, 0 framework, 0 stubs" | 14 production, 20 partial, 6 test-only |
| Lines in files nothing references from the binary | not published | 153,179 of 404,427 lines, in 163 files (37.9%); 2,757 of the 6,616 lib tests (41.7%) exercise those files |
| Test total | "16,121" / "~17K" | 6,616 lib + 2,944 integration + 14 doc = 9,574 distinct (the documented sum counts the lib tests twice) |
| Lib tests that run Fajar Lang source | not published | 1,033 of 6,616 (15.6%) |
| CI at HEAD | "CI green" badge | 23 jobs failed, 2 cancelled, 5 succeeded; causes: clippy on a floating toolchain (22 jobs plus Embedded CI), the advisory audit, a retired `macos-14` runner label |
| Nightly workflow | 6 workflows | 36 consecutive failures, then disabled by GitHub for inactivity on 2026-09-29; still disabled |
| Release workflow | "5 platform binaries" for v36.0.0 | 11 of the last 15 tags failed and have no assets |
| MSRV | 1.87 | default build needs 1.88, `--features native` needs 1.91 |
| Interpreter fib(30) | "~500 ms" | 4.4 s (CPython on the same machine: 0.05 s) |
| nvdriver language requirements (30) | "kernel-ready" | 1 met, 7 partial, 16 failed, 6 not tested or not established |

## Root causes

The 228 findings reduce to nine causes. IDs refer to the findings files.

### RC1. Four backends, no shared semantics, and nothing that compares them

Each backend lowers the AST on its own. There is no typed intermediate form:
types, string lengths, enum payloads and ownership travel through name-keyed
maps and side-channel flags in Cranelift, and the LLVM backend covers a subset
a third of the size.

- `fj build` (default) and `fj run --vm` skip the analyzer (cranelift-2,
  contexts-ownership-6, interp-vm-6, types-1, backend-matrix-3).
- Cranelift silently miscompiles enum and Option/Result payloads across calls,
  block scoping, match guards, string patterns, `loop { break v }`, capturing
  closures and struct reassignment (cranelift-4 to cranelift-7).
- LLVM compiles `+=` as `=`, treats `!` on a call-returned bool as always true,
  ignores guards, has no block scope, and lets `let` in a loop grow the stack
  (llvm-1, llvm-2, llvm-8, backend-matrix-1).
- The VM computes different results for f-strings, casts, match and closures,
  cannot call methods, and leaks a stack slot per executed assignment
  (interp-vm-6 to interp-vm-8, backend-matrix-7).
- `--jit` is the same whole-program Cranelift compile with a hard-coded tier
  label; 1,654 lines of tiering code are unused (cranelift-12, backend-matrix-8).
- Differential coverage is 20 scalar programs for interpreter versus VM and 6
  tests for Cranelift versus the interpreter; nothing for LLVM (cranelift-10,
  tests-quality-2, backend-matrix-12).

### RC2. The reference interpreter is itself wrong on mutation, scoping and typing

- In-place mutation is dropped: `&mut self`, nested targets, collection methods
  used as statements (interp-vm-1, interp-vm-3, perf-1).
- After `break`/`continue` the interpreter keeps running in the inner scope, so
  a shadowed variable keeps its inner value (interp-vm-4).
- A closure that outlives the block that created it reads its captured locals
  as null (interp-vm-5).
- Declared widths never affect arithmetic; `u64` and 128-bit values are wrong
  (interp-vm-2, types-6, frontend-4, robustness-security-3). Struct and map
  values print their fields in a different order on each run.
- `?` on `Err` in `main` ends the program silently with exit status 0
  (interp-vm-11). Enum values have no type identity (interp-vm-10).
- The parser discards `return` in a match arm, glues a line starting with `-`,
  `*`, `&` or `|` onto the previous statement, and wraps integer literals above
  `i64::MAX` (frontend-2, frontend-3, frontend-4).

### RC3. The safety guarantees are narrower than advertised and have bypasses

- **Contexts.** The checker is a deny-list of names applied to direct calls: 11
  heap names, 81 tensor names, about 195 OS names. Bypasses: declaration order,
  function values and `|>`, methods and `mod` functions, imported files,
  `async fn` and top-level code, `?` operands, macro arguments, annotations
  before `impl`/`mod`/`trait`, the `atomic_*` builtins, 114 unlisted ML
  builtins and every tensor operator (contexts-ownership-1 to -4, -7, -8,
  types-2, frontend-5, os-runtime-1, ml-runtime-4, robustness-security-1,
  gpu-accel-12). The `@safe` → `@kernel` bridge is intended and documented
  (decision D-α); the items above are not.
- **Types.** Field, index and compound assignments are unchecked; a function may
  return null where a value is required and `None` is accepted as any type;
  only the first match arm is typed; generic bodies and bounds are never
  checked; user method calls are typed Unknown (types-3 to types-8).
- **Ownership.** `&x`, `&mut x` and `*r` pass the borrow checker and work in no
  backend: a runtime error in the interpreter, a segfault under Cranelift and
  LLVM (contexts-ownership-5, examples-docs-1). Move checking misses loops,
  `b = a`, literals and captures (contexts-ownership-10). The 3,519-line
  polonius checker is not wired in (contexts-ownership-12).
- **Native code.** No array bounds checks on stack arrays (an out-of-range write
  reaches the return address); refinement predicates are not evaluated;
  use-after-free through substring views. Overflow wraps, which the spec
  (§12.5) allows in release mode while CLAUDE.md §12 advertises overflow
  checking and the interpreter traps: the backends disagree and no checked or
  wrapping forms exist. Cranelift contains bounds and overflow checks behind
  `fj build --security`, but that flag fails to link and LLVM ignores it
  (cranelift-1, cranelift-3, cranelift-9, llvm-3 to llvm-5, baremetal-4,
  backend-matrix-4).

### RC4. The kernel path works for one dialect

FajarOS boots because its sources stay inside the subset the LLVM backend gets
right. A driver author who writes ordinary Fajar Lang does not get a
diagnostic; they get a different program.

- Miscompiled or dropped in `--no-std` builds: compound assignment, method
  calls (return 0), string `println`, stores to static structs (baremetal-1).
- Signedness is not implemented in native code; narrow locals and struct fields
  are written with 64-bit stores (baremetal-2, baremetal-3, llvm-3).
- With default flags `@kernel` objects contain SSE instructions, a `memset`
  call, red-zone use, GOT relocations and unwind tables. With the flags the
  FajarOS Makefile passes, the last three go away; the SSE instructions (160
  xmm uses in integer code) and the unresolved `memset` stay. Floats are
  accepted in `@kernel`, and nothing inspects the emitted object (baremetal-5).
- Layout control (`@repr_c`, `@repr_packed`, unions, size/offset, static
  assertions) is absent or accepted and ignored; enums, function pointers,
  const tables, C imports and usable interrupt handlers are missing
  (baremetal-6 to baremetal-8).
- Kernel primitives have no interpreter meaning, and where the interpreter does
  run them it fakes them: writes vanish, reads return constants, handlers never
  run (baremetal-9, os-runtime-2, os-runtime-6).
- x86_64 kernels built from HEAD hang at boot on CPUs without XSAVE (QEMU's
  default CPU); the CI boot test cannot load the committed kernel and cannot
  fail (os-runtime-3, os-runtime-4).
- No MCU firmware can be produced; `--target` is ignored by LLVM and reports
  success with a host x86-64 object (os-runtime-5, llvm-7).

### RC5. ML training and the GPU story

- Autograd tracks add, sub, mul, div, 2-D matmul, sum, relu, sigmoid, tanh.
  Any other operation breaks the graph silently and `grad()` returns "any grad
  available" (ml-runtime-1). Optimizer state is cloned and dropped each step:
  momentum is inert and Adam degenerates (ml-runtime-2).
- Batch `softmax` normalises over the whole tensor (and gives a third answer
  under `--native`); `dot` and 1-D `matmul` truncate on length mismatch;
  `cross_entropy` takes probabilities although the spec says logits
  (ml-runtime-3). The tape is never freed
  (ml-runtime-6). All tensors are `f64`; the RNG cannot be seeded
  (ml-runtime-9).
- About 40 of 58 documented `nn::` signatures are not callable from fj
  (ml-runtime-8). The fj training examples end at chance accuracy and
  `examples/mnist_full.fj` prints a hard-coded loss curve; the only test that
  asserts MNIST accuracy above 90% is a Rust test behind the `native` feature
  (ml-runtime-5).
- CUDA dispatch is in no shipped binary and the `gpu_*` builtins run on the CPU;
  `fj build --target ptx` miscompiles `@gpu` kernels and its output fails
  `ptxas`; `--target spirv` emits the same shader for different kernels; the NPU
  builtins are stubs (gpu-accel-1 to gpu-accel-6).

### RC6. Commands and modules that report success without doing the work

`fj verify` prints constant verdicts; `fj bootstrap` prints PASS in 3 ms without
compiling anything; `fj audit` always reports 0 vulnerabilities; signing is
simulated; `fj install` reports success for a package that does not exist,
accepts `../` in names (creating directories outside the project) and never
checks a checksum; `--target wasm32-wasi-p2`
writes the same 39 bytes for every program; `fj bench` times code that failed to
compile; `profile`, `demo`, `deploy` and `playground` print canned output; the
RL, diffusion and NPU builtins are stateless facades (module-honesty-1, -3 to
-11, tooling-2, -5 to -9, robustness-security-5, -10, selfhost-stdlib-1).

Behind this: 14 of 40 modules are production, 20 partial and 6 test-only, and
37.9% of the crate's lines sit in files nothing references from the binary
(module-honesty-2, ml-runtime-11, os-runtime-7, tooling-12).

### RC7. Tools that damage code or hang

`fj fmt` writes back a different or unparsable program and panics on non-ASCII
input (frontend-1, tooling-1); with an unterminated raw string it deletes the
rest of the file (robustness-security-4). The first LSP completion request
deadlocks the server (tooling-3). `fj debug` never runs the program (tooling-4).
Installed packages cannot be imported (tooling-5). Multi-file projects with
`mod x` and `use x::item` are rejected (examples-docs-7).

### RC8. Panics, aborts and unbounded resources on plausible input

Rust panics reachable from checked programs (`i64::MIN % -1`, negative repeat
counts, tensor and crypto builtins); a host stack overflow on deeply nested
input (about 600 nested blocks in the interpreter, a few thousand levels in the
parser, analyzer, REPL and language server); `for i in 0..N`
allocates the whole range first; arrays, maps and strings are copied on every
read or write, so 40,000 pushes take over 30 seconds; the VM leaves one
240-byte stack slot behind per executed assignment, `let` and `for` iteration
and keeps every intermediate string
(robustness-security-6 to -9, interp-vm-7 to -9, frontend-12, perf-2 to perf-6).
That last defect is what ended the first run of this audit: one 200,000-iteration
string loop under `--vm` reached about 21 GB.

### RC9. Gates that do not gate, and numbers typed by hand

- CI red at HEAD with no source change since the last green run: clippy on a
  floating toolchain fails 22 jobs and skips the test and audit steps behind it,
  the advisory audit fails, one runner label is retired. No toolchain pin; no
  branch protection or required check; Nightly disabled; the release workflow
  cannot publish; tags v35.1.0 to v35.6.0 carry version 35.0.0; MSRV false; 21
  RustSec advisories beyond the ignore list, 6 in the default build; no single
  gate command; hooks cover formatting and two self-host tests; no action is
  pinned to a commit (build-ci-release-1 to -11).
- Tests that cannot fail or assert only inside `if let Ok`; error-code coverage
  computed from test function names; 43 tests whose `fn main` is never run;
  examples ungated; fuzzing for 30 to 60 seconds per target with no kept corpus;
  the kernel boot check ends in `|| true` (tests-quality-1 to -10).
- Public numbers and status lines are edited by hand and have drifted: the test
  total, "40 production modules", "[sim] = NONE", "MNIST 90%+", "3x CUDA
  speedup", interpreter timings, the website (v21, MIT, SMT verification,
  certification), packaging versions from 3.0.0 to 6.1.0 (examples-docs-3 to
  -12, perf-7, gpu-accel-6, os-runtime-9, os-runtime-10).

## What is solid

Checked and found sound, so that nobody rewrites it:

- **Front end.** Lexing, parsing and analysis of the common subset; 40,000 lines
  are checked in 0.05 s; unknown annotations are compile errors; direct calls to
  listed builtins are rejected in the right contexts (KE001 to KE003, DE001,
  DE002, SE020); use-after-move is reported by default for the simple cases.
- **Interpreter.** Checked `i64` arithmetic (RE009), bounds errors (RE010),
  division by zero (RE001), structs, enums with payloads, guards, same-scope
  closures, Option/Result, iterators, macros; memory stays flat in
  allocate-and-drop loops; start-up 4 ms.
- **Cranelift.** Integer and float arithmetic, bitwise operators, `while`/`for`
  with break and continue, recursion, `i64` heap arrays, simple structs and
  methods, monomorphised generics, string concatenation and f-strings in the
  JIT. Most unsupported constructs fail with a clean CE code. `fj run --native`
  does run the analyzer.
- **LLVM and freestanding.** The `i64` dialect: scalars, local arrays, integer
  control flow, volatile MMIO of exact width that the optimiser does not merge,
  port I/O, `asm!`, `@naked`, `@section`, atomics on `u64`, no red zone with
  `--code-model kernel`, export of `i64` functions to C, and a boot recipe that
  works on both backends under GRUB and QEMU.
- **ML.** Forward results (matmul, broadcasting, reshape, transpose, losses,
  metrics, quantisation round trips) match hand values; shape errors are
  reported; gradients of the 9 tracked operations match finite differences to
  1e-9 and a hand-written XOR network trains.
- **Self-hosting.** `fjc` (3,518 lines of Fajar Lang in `stdlib/`) reproduces
  its own 176,096-byte C output byte for byte, in 0.7 s native against about
  55 s interpreted. The claim is true as stated; its limit is that `fjc` has no
  semantic analysis and only its own source is known to compile correctly.
- **Standard-library backing.** `src/stdlib_v3` correctly backs the crypto,
  regex and database builtins. `fj doc` and `fj hw-info` work.
- **Local gates.** fmt, clippy (`--lib` on 1.93, `--all-targets` on 1.98.1 and
  nightly-2026-08-15), 6,616 lib tests and the unsafe audit pass.

## What nvdriver teaches, mapped onto Fajar Lang

### A. What a kernel driver demands from its language

nvdriver's lesson is that most kernel requirements are not in the type system;
they are properties of the emitted object, enforced by a post-build check. The
table lists the 30 requirements with the measured state (baremetal auditor,
`nv_checklist`).

| # | Requirement | State | Note |
|---|---|---|---|
| 1 | Freestanding build with no hidden runtime | partial | works for the `i64` subset; `stdlib/os.fj`, `hal.fj`, `drivers.fj` do not build |
| 2 | Code model, relocation model, red zone, frame pointers | partial | `--code-model kernel` disables the red zone; GOT relocations appear unless the kernel's full flag set is used; no frame-pointer switch; no-red-zone is off by default |
| 3 | No FP/SIMD, proven on the object | fails | `f64` accepted in `@kernel`; 100 to 160 xmm instructions in integer code at `-O2`; no verifier |
| 4 | No hidden memcpy/memset | fails | `memset` call emitted for a zeroed array and left unresolved |
| 5 | No hidden allocation; fallible allocation | partial | KE001 for a few names only; no allocator interface |
| 6 | Panic = trap, no unwind tables | fails | `panic`/`assert` do not compile in no-std; `.eh_frame` present with default flags |
| 7 | Overflow checked in every build, explicit wrapping/checked forms | fails | interpreter traps, VM/Cranelift/LLVM wrap (the spec allows release wrap); no `checked_*`/`wrapping_*`/`saturating_*` |
| 8 | Stack discipline | fails | no frame-size report or limit; Cranelift copies const tables into every frame |
| 9 | Layout and ABI control | fails | `@repr_c`/`@repr_packed` ignored; no size/offset/static assert |
| 10 | Wire-format codecs | fails | no construct |
| 11 | Endianness and bounds-safe decoding | fails | no helpers; no bounds checks in native code |
| 12 | Bit manipulation | partial | shifts and masks on `i64`; `u64 >>` is arithmetic; no popcount/clz/ctz/bswap |
| 13 | Volatile MMIO | **meets** | exact width, not merged or elided; no typed region or barriers |
| 14 | Traits and generics for a HAL | not established | structs cannot cross function boundaries in LLVM |
| 15 | Exhaustive enums and static tables | fails | enums and const arrays are CE005 in LLVM |
| 16 | Conditional compilation | fails | `@cfg` is an unknown annotation |
| 17 | Per-kernel-version probing | not tested | |
| 18 | Compile-time tables and assertions | partial | scalar constants fold; no const arrays in LLVM |
| 19 | Symbol export and visibility | partial | every fn is an unmangled global; one `.text` section |
| 20 | Linking into a foreign object | fails | no object or archive output mode |
| 21 | Being called from C | partial | correct for `i64` arguments only |
| 22 | Calling C | fails | LLVM: CE006 for extern fns |
| 23 | Ownership across the boundary | not tested | |
| 24 | Unsafe confined to a thin layer | not tested | the context system is the natural home for it |
| 25 | CFI and speculation mitigations | fails | no options; 0 `endbr64` |
| 26 | Execution contexts (process / atomic / IRQ) | fails | one `@kernel` context; `@interrupt` cannot touch hardware |
| 27 | Move-only proof tokens | not tested | affine types exist in the analyzer |
| 28 | Host testability of kernel code | fails | kernel primitives have no host meaning |
| 29 | Toolchain pinning | not tested | `fj` has no per-project toolchain file; Fajar Lang's own Rust build is unpinned |
| 30 | Verification of the emitted object | fails | nothing inspects an object |

Two of these are where Fajar Lang could be better than Rust rather than merely
catch up, because the language already has the concept: item 26 (contexts fine
enough to forbid sleeping or allocating in interrupt context, which nvdriver can
only approximate with types and a runtime check) and item 10 (a declarative wire
layout from which the compiler derives a length-checked codec, which nvdriver
builds with an external generator).

### B. How a project keeps its claims honest

| nvdriver practice | Fajar Lang today |
|---|---|
| One gate command, one PASS/FAIL/SKIP line per step | none: the gate is a list of commands in CLAUDE.md |
| SKIP never counts as PASS | none: 18 tests print a skip note and report ok; `all_passed()` accepts Skipped; CI steps end in `exit 0` and `|| true` |
| Every checker has must-fail fixtures | none for the five audit scripts; partial for the compiler (context_safety tests) |
| The built object is audited, not the source rules | none |
| Evidence classes kept apart (type-checks / interpreter / VM / native / emulator / hardware) | none: one `[x]` covers all |
| Support matrix with an evidence threshold per level | none; this audit's matrix is the first |
| Generated ledger of features per backend, checked in CI | none |
| Register of deliberate divergences, IDs at both ends | none |
| Exception lists that fail when an entry is no longer needed | none: the unsafe allowlist holds whole directories |
| Recorded oracle vectors with provenance | none: expected values are typed into tests |
| Cross-backend differential runner with a reviewed baseline | partial: interpreter versus VM on 20 programs |
| Seeded fuzz inside the normal test run | partial: 46 tests, most assert nothing beyond not panicking |
| Emulator tests that assert exact assertion counts | none: one success string, or greps of the source file |
| Generated files and public numbers re-derived with `--check` | partial: error-code catalogue, unsafe allowlist, major version |
| Named gate tiers that print what they skipped | none |
| One aggregate required CI check; toolchain pin asserted | none: main is unprotected, no pin |
| Release refuses to publish when versions disagree; checksums, SBOM, post-release check | none |

Not to copy from nvdriver: a hand-maintained running log with typed counts
(CLAUDE.md §3 has the same failure), presence of text in source used as proof,
several hundred one-off scripts, and a merge gate that depends on hosted review
bots.

### C. GPU

- Driving an NVIDIA GPU from a from-scratch kernel is about 2.7 times the size
  of Fajar Lang itself, needs vendor-signed firmware on every generation, and is
  a partial rewrite per GPU family. NVIDIA acceleration should stay a
  Linux-hosted capability reached through libcuda, and the "kernel and neural
  network in one language" statement should not imply GPU acceleration inside
  FajarOS.
- Realistic first graphics targets for FajarOS are the firmware framebuffer and
  virtio-gpu under QEMU.
- For the CUDA path that exists: a preflight that names what is missing (device
  nodes, driver release, UVM node), a check for sticky context errors after
  synchronisation points, capacity queried at run time, emitted PTX keyed to the
  detected device and refused for unknown ones. None of the four is present
  (gpu-accel-4, -8, -9).
- nvdriver's tables and constants derive from a proprietary driver. Read it for
  architecture and method; copy no code, tables or binary files from it.

## Recommended repair order

This is input for a plan, not the plan. Effort classes come from the findings
(S under a day, M a few days, L one to two weeks, XL more). The order follows
CLAUDE.md §6.1: correctness, then safety, then the rest.

### Phase 0. Stop silent damage (S and M items; do first, in this order)

| # | Change | Findings | Effort | Done when |
|---|---|---|---|---|
| 0.1 | One front-end function (lex, parse, analyze) used by every run/build/bench path, including `fj build` and `--vm` | cranelift-2, interp-vm-6, types-1 | S | row 2 and 3 of the table above print KE003 |
| 0.2 | LLVM: compound assignment, `!` on bool, match guards, block scope, narrow stores | llvm-1, -2, -3 | M | row 7 prints 15; `r3_not`, `r2_guard`, `i32min` probes match the interpreter |
| 0.3 | Parser: `return`/`break`/`continue` as match-arm expressions; no continuation onto a line that starts with a unary operator; reject out-of-range and malformed literals | frontend-2, -3, -4 | M | rows 8 and 9 print 100 and -1 |
| 0.4 | Interpreter: evaluate assignment targets and method receivers as places and write back; fix scope restore on `break`/`continue`; keep captured environments alive | interp-vm-1, -3, -4, -5 | L | rows 4 and 5 print 2, `[[0, 0], [0, 5]]`, 1 |
| 0.5 | `fj fmt`: refuse to write unless the formatted text re-parses to the same AST; then fix the dropped constructs | frontend-1, tooling-1 | S guard, L fix | row 15 leaves the file unchanged or equivalent |
| 0.6 | Analyzer: unknown macros are errors; analyse macro arguments, `?` operands and imported files; keep annotations on `impl`/`mod`/`trait` | selfhost-stdlib-4, types-2, contexts-ownership-7, frontend-5 | M | row 13 reports SE004 |
| 0.7 | Reject `&`, `&mut` and unary `*` on non-pointer values with one clear error until references are implemented | contexts-ownership-5, examples-docs-1 | S | `let r = &n; println(*r)` is a compile error, not a segfault |
| 0.8 | Commands that fabricate results print "not implemented" and exit non-zero: `verify`, `bootstrap`, `audit`, signing, wasm target, `--security`, `bench` on failed code, `install` of a missing package | module-honesty-1, -3, -4, -6, -7, tooling-2, -6, -7 | S each | row 14 no longer prints "verified" |
| 0.9 | Resource limits: recursion and nesting depth guards, lazy ranges, a memory ceiling option, VM marked experimental and failing loudly on unsupported constructs | robustness-security-7, -9, interp-vm-7, -8, frontend-12 | M | deep-nesting and big-range probes end in an RE code |
| 0.10 | CI green and pinned: `rust-toolchain.toml`, fix the lints once, required aggregate check, branch protection, re-enable Nightly | build-ci-release-1, -6, -7 | S | CI is green on main and stays green without source changes |
| 0.11 | Correct the public claims listed below | examples-docs-4, -6, -9, -11, -12, perf-7 | S | each claim is generated or removed |

### Phase 1. The gate that would have caught this (about two weeks)

1. **Conformance corpus.** Promote the 240 matrix programs and this audit's
   probes into `tests/conformance/` with expected output, run on every backend,
   with a per-backend baseline of accepted differences where each entry cites a
   divergence ID and the run fails when an entry is no longer needed.
2. **One gate command** with a PASS/FAIL/SKIP line per step and a rule that SKIP
   is not PASS.
3. **Examples and documentation gate.** Every example is checked and run with
   expected output; fenced code blocks in README, tutorial and book are
   extracted and run.
4. **Must-fail fixtures** for each audit script and each error code, by real
   programs rather than by test name.
5. **Generated numbers.** Test, module, example and error-code counts come from
   a script with a `--check` mode; anything that cannot be generated is removed.

### Phase 2. One semantic spine (months)

1. A single builtin registry with effect tags (heap, tensor, OS) read by the
   analyzer and every backend; context checking by effect over the call graph
   to a fixed point, keyed by resolved symbol, not by name.
2. Finish the type checker: assignments, match, null, generics, method calls;
   integer widths as real types with one defined overflow rule on all backends.
3. A typed intermediate form produced by the analyzer and consumed by the
   backends, replacing per-backend re-interpretation of the AST.
4. Always-on native checks (bounds, overflow, division) that lower to a trap
   hook; references implemented, or removed from the language and the tutorial.

### Phase 3. Shrink to what is true

1. Tier the backends: interpreter (reference) and LLVM (kernel) as tier 1;
   Cranelift and the VM experimental until they pass the corpus, or removed.
2. Extract or delete the files nothing references (about 153K lines in 163
   files) the way `wasi_p2` and `distributed` were extracted, by file list and
   not by module, since several mostly-unused modules keep one real caller;
   report their tests separately.
3. Publish the support matrix generated from the corpus (valid and must-fail
   programs scored separately, and a rejection counted only when the expected
   error code is reported) and a short known-limitations page; archive the dated
   plan and findings documents.

### Phase 4. Kernel path to the nvdriver standard

1. An object verifier shipped with the compiler (no SSE/x87, no libc calls, no
   red zone, no GOT, no unwind tables, frame bound, export list), with its own
   bad fixtures, run in CI on the FajarOS build.
2. Kernel mode implies soft-float and no-SSE; a panic hook; checked, wrapping
   and saturating integer operations; signedness; layout attributes with
   compile-time size and offset assertions; const tables in `.rodata`; enums and
   function pointers in LLVM; C calls in both directions; an interrupt ABI.
3. Host-testable kernel code: primitives behind a HAL interface with a recording
   mock, the same source built once freestanding and once hosted.
4. Finer execution contexts (process, atomic, interrupt).
5. Fix the XSAVE regression in `sse_enable` and make the Nova boot test load a
   freshly built kernel and fail when it does not boot.

### Phase 5. ML that trains

1. `backward()`/`grad()` error on untracked operations; wire the existing tracked
   forms; persistent optimizer state; axis arguments; tape freed per step;
   `tensor_seed`.
2. fj-level numeric tests: finite differences per differentiable builtin, SGD
   and Adam against textbook values, examples with an accuracy threshold.
3. GPU: either build and release a CUDA-enabled binary with a preflight and
   replay tests, or remove the claims.

## Public claims to correct now

| Where | Claim | Finding |
|---|---|---|
| CLAUDE.md §2, §3 | "40 modules: 40 [x] / 0 [sim] / 0 [f] / 0 [s]" | module-honesty-2, os-runtime-7 |
| CLAUDE.md §9, README, `fj --help` | 16,121 / "~17K" tests | examples-docs-6, build-ci-release-11 |
| README badge | "CI green" | build-ci-release-1 |
| CLAUDE.md §5.3 | context table: 5 of 8 rows do not reproduce | contexts-ownership-9 |
| CLAUDE.md §1, §12 | "if it compiles, it is safe to deploy"; null safety; overflow checking; no implicit conversions | types-3 to -6, cranelift-1 |
| CLAUDE.md §3, README | "RTX 4090 CUDA, 9 PTX kernels, 3x speedup" | gpu-accel-2, -6 |
| README | "MNIST 90%+" (no fj program reaches it), LSTM/GRU and other layers, LTO/PGO, tiered JIT, WebAssembly, formal verification | ml-runtime-5, -8, llvm-10, cranelift-12, module-honesty-6, tooling-2 |
| README, CLAUDE.md §13 | fib(30) "~500 ms"; binary under 10 MB | perf-7 |
| Cargo.toml, CLAUDE.md, website | MSRV 1.87 | build-ci-release-4 |
| README | "verified on real hardware", GPIO blink, FreeRTOS/Zephyr/RTIC, WiFi/LoRaWAN/OTA, nRF52 (the RTOS and IoT modules were removed in April; the GPIO write is a simulated toggle) | os-runtime-9 |
| CLAUDE.md §3 Platforms | FajarOS Surya "verified on Radxa Dragon Q6A": the tracked log shows Linux on the board and a QEMU boot of the kernel; no hardware log of FajarOS itself is in the repo | os-runtime-9 |
| website/ | v21.0.0, MIT, SMT verification, certification support, install script from a planned domain | examples-docs-4 |
| certification/, CONTRIBUTING.md | certification programme, weekly office hours, Discord | examples-docs-11 |
| packaging/, snap/, editors/ | versions 3.0.0 to 11.0.0, licence MIT | examples-docs-12 |
| docs/archive/V35_6_LAYER_RECONCILIATION_B0_FINDINGS.md:91 | `cmd_run_vm` calls `analyze()` | contexts-ownership verifier |

## Limits of this audit

- Nothing ran on a GPU (the sandbox hides the device) or on a physical board;
  CUDA error-path findings are from reading code.
- No cargo build, test or clippy was run. Feature-gated Rust tests
  (`--features native`, `llvm`) were not executed.
- Reachability figures for modules are upper bounds: a file counts as referenced
  even when one item of it is used.
- JIT-generated code was not run under valgrind; AOT binaries were.
- LTO and PGO could not be tested with clang and lld (not installed).
- The interpreted self-compile of `fjc` exceeds the 1 GB probe limit; the fixed
  point was checked from stage files.
- Each dimension was capped at 12 findings; "Not examined" lists are in the
  findings file.

## Machine safety when rerunning

The first run of this audit ended three times in an out-of-memory kill: twice
when cargo jobs coincided with other workloads on the machine, and once when a
probe ran `fj run --vm` on a 200,000-iteration string loop without a limit and
reached about 21 GB. Run every probe as
`(ulimit -v 1000000; timeout 30 fj run x.fj)` and run cargo jobs one at a time.

## Evidence

- `docs/audit_v37/1_language.md`: frontend, types, contexts-ownership, interp-vm.
- `docs/audit_v37/2_backends_kernel.md`: cranelift, llvm, backend-matrix,
  baremetal, os-runtime.
- `docs/audit_v37/3_runtime_tools_process.md`: ml-runtime, gpu-accel,
  robustness-security, tooling, selfhost-stdlib, perf, module-honesty,
  tests-quality, examples-docs, build-ci-release.

Repro commands in those files use paths under `target/audit-v37/`: the probe
programs, the two `fj` binaries and the capped runner scripts
(`target/audit-v37/bin/fjd` for default features, `fjf` for `native,llvm`,
`capped` for anything else) were archived there on the audit machine. That
folder is git-ignored scratch material; the first task of Phase 1 is to promote
the probes into a committed conformance corpus so the evidence does not depend
on it.
