# CLAUDE.md — Fajar Lang Master Reference

> Auto-loaded by Claude Code on every session. This is the **single source of truth** for all development decisions. Read this FIRST before any action.

---

## 1. Project Identity

- **Project:** Fajar Lang (`fj`) — A statically-typed systems programming language for embedded ML + OS integration
- **File extension:** `.fj`
- **Author:** Fajar (TaxPrime / PrimeCore.id)
- **Model:** Claude Opus 4.6 exclusively
- **Stack:** Rust (interpreter/compiler), ndarray (tensor backend), miette (error display), Cranelift (native codegen — v1.0)
- **Binary name:** `fj`

**Vision:** *"Bahasa terbaik untuk embedded ML + OS integration — the only language where an OS kernel and a neural network can share the same codebase, type system, and compiler, with safety guarantees that no existing language provides."*

**Design Principles:**
1. **Explicitness over magic** — no hidden allocation or hidden cost
2. **Dual-context safety** — @kernel disables heap+tensor; @device disables raw pointers. Compiler enforces isolation
3. **Rust-inspired but simpler** — ownership lite without lifetime annotations
4. **Native tensor types** — Tensor is a first-class citizen in the type system; shapes are checked at compile time whenever statically known (gradual: literal-arg constructors propagate concrete dims through matmul/reshape/elementwise; `Tensor<f64>[B, I]` symbolic dims unify per call site → TE011; dynamic dims never falsely rejected). Closed Compass §6.3 P1-P4, 2026-06-12 — `docs/archive/TENSOR_SHAPE_CT_PLAN.md`

**Target Audience:** Embedded AI engineers (drone, robot, IoT), OS research teams (AI-integrated kernels), Safety-critical ML systems (automotive, aerospace, medical)

---

## 2. Mandatory Session Protocol

Every session: **READ** `CLAUDE.md` + `docs/HONEST_AUDIT_V37.md` → **ORIENT**
on what user wants vs what's real → **ACT** per TDD workflow (§8) → **VERIFY**
`cargo test --lib && cargo clippy -- -D warnings && cargo fmt -- --check` →
**UPDATE** task to `[x]` only if E2E works (use `[f]` for framework-only).

### Completion Status (v35.6.0 baseline, 2026-05-10; engineering-only changes through EOS-40 2026-05-13)

**By what a user of `fj` can reach, of the `pub mod` entries at the lib.rs root, `docs/HONEST_AUDIT_V37.md` (2026-12-28) counts 14 production, 19 partial, 6 test-only and 1 dead** (finding module-honesty-2); 165 files, about 154K lines, were named by no production code, and Phase 3.2 removed the 160 of them that were still there on 2026-12-28, and 12 more that Phase 0 had left without a caller. The earlier "40 [x] / 0 [sim] / 0 [f] / 0 [s], zero framework, zero stubs" counted modules that compile, not end-to-end use. 38 CLI subcommands. Module count dropped 54 → 42 (EOS-37 §5.1 freezes, ~15.6K LOC) → 40 (EOS-40 §5 Path E + F extraction, ~29.6K LOC) → 38 (V37 Phase 3.2, ~165K LOC in 172 files; `wasi_v12` and `selfhost`).

- **COMPASS §4.4 FULLY CLOSED.** v35.5.0 closed type-system (affine D-FULL); v35.6.0 closes context (`fn` = `@safe` by default). D-α: `@safe` is ergonomic bridge — CAN call `@kernel`/`@device` (SE021/SE022 removed).
- **FJARR_LEAK Phase 1+2 closed** (v35.1.0..v35.5.0): arena migration → 0 bytes lost; affine semantics default-on; COW `_FjArr`.
- **Self-host Phases 16+17+18 closed** (v35.0.0..v34.x): fjc compiles own source byte-identical; ~57× speedup; CALL_INDEX miscompile resolved.
- **FAJAROS_100PCT_FJ_PLAN TERMINAL COMPLETE** (2026-05-05): ZERO non-fj LOC in fajaros kernel; 9/9 LLVM compiler gaps closed.
- **FAJARQUANT_RUST_TO_FJ_PLAN closed** (2026-05-05): 7 algorithms ported (~2,649 LOC Rust → 986 LOC fj); 70+ I/O pairs bit-exact.
- **Perfection Plan P0-P9 closed engineering-side; 22/25 work-items PASS**.

> **The closure claims above predate HONEST_AUDIT_V37**, which reproduced some and refuted others; where they disagree the audit holds, and its Phase 0 repairs are on branch `fix/v37-phase0` (see `CHANGELOG.md`, Unreleased).
>
> **Source of truth:** `docs/HONEST_AUDIT_V37.md` + `docs/audit_v37/`; then `docs/archive/KERNEL_MODE_PHASE_A_B0_FINDINGS.md` + `docs/archive/FJARR_LEAK_PHASE_{1,2}_FINDINGS.md` + `docs/archive/SELFHOST_FJ_PHASE_{16,17,18}_FINDINGS.md` + `docs/archive/FAJAROS_100PCT_FJ_PHASE_*_FINDINGS.md` + `docs/HONEST_AUDIT_V36.md`. Predecessors: `HONEST_AUDIT_V{33,32,26,17}.md`, `HONEST_STATUS_V26.md`.

**Core compiler (v1.0 → v0.5):** ALL COMPLETE — 506 + 739 + 40 + 80 + 130 tasks across
lexer, parser, analyzer, Cranelift, ML runtime, concurrency, OS runtime, generic enums,
RAII, async, test framework, iterators, f-strings.

**V06-V26 history:** see §3 Version History table or `CHANGELOG.md` (root) for
detailed entries.

**V17 critical bugs (9):** ALL FIXED. See `docs/HONEST_AUDIT_V17.md` §4 for the list.

### Key Documents

- **`docs/archive/FAJAROS_100PCT_FJ_PLAN.md`** — 9-phase plan, **TERMINAL COMPLETE 2026-05-05**. ZERO non-fj LOC in fajaros kernel; 9/9 compiler gaps closed.
- **`docs/archive/FAJAROS_100PCT_FJ_PHASE_{0..7,4D,6_6}_FINDINGS.md` series** — per-phase findings docs (closure proofs)
- **`docs/HONEST_AUDIT_V37.md`** — deep audit with nvdriver as reference (2026-12-28): 225 verified findings, root causes RC1-RC9, repair order Phase 0-5; appendix in `docs/audit_v37/`
- **`docs/KNOWN_LIMITATIONS.md`** — the short list of what does not work yet, each line with its finding; **`docs/SUPPORT_MATRIX.md`** — what each engine does with the conformance corpus (generated)
- **`docs/HONEST_AUDIT_V36.md`** — re-audit at v36.0.0+3 (2026-06-12, predecessor): it reproduced the headline numbers as written, without checking what they counted
- **`docs/HONEST_AUDIT_V33.md`** — perfection-plan exit scorecard (2026-05-03, predecessor)
- **`docs/archive/FAJAR_LANG_PERFECTION_PLAN.md`** — 25-item / 10-phase plan (CLOSED engineering-side)
- **`docs/HONEST_AUDIT_V32.md`** — V32 deep re-audit (2026-05-02)
- **`docs/TUTORIAL.md`** — 10-chapter language tutorial (P6.E3)
- `docs/archive/HONEST_STATUS_V26.md` — V26 per-module status snapshot (superseded: the V37 audit classifies the modules by what `fj` reaches, finding `module-honesty-2`)
- `docs/archive/` — the dated plan and findings documents of earlier phases, as they were written (moved there on 2026-12-28)
- `docs/HONEST_AUDIT_V26.md` / `V17.md` — historical audit trail
- `docs/archive/V1_RULES.md` — coding conventions (mostly subsumed by §6 below)
- See §18 for full document index.

---

## 3. Current Status

### Core Compiler (v1.0-v0.5): ALL COMPLETE
- v1.0: 506 tasks (lexer, parser, analyzer, Cranelift, ML runtime) ✅
- v0.2: Codegen type system ✅ | v0.3: 739 tasks (concurrency, GPU, ML, self-hosting) ✅
- v0.4: 40 tasks (generic enums, RAII, async) ✅ | v0.5: 80 tasks (test framework, iterators, f-strings) ✅

### Current Totals (post-EOS-40, 2026-05-13 — Compass §5 Path E + F extraction closure)

The counts (tests, modules, source lines, features, examples, error codes,
subcommands, workflows) are in this table, which `python3 scripts/numbers.py
--write` generates and `--check` verifies. Nothing else in this file states
them.

<!-- numbers:begin -->
<!-- Generated by `python3 scripts/numbers.py --write`; `--check` fails when it is out of date. -->

| What | Count | How it is counted |
|---|---|---|
| Library tests | 3,662 | `cargo test --lib -- --list` |
| Integration tests | 2,940 in 87 files | `cargo test --tests -- --list`, the files of `tests/` |
| Doc tests | 11 | `cargo test --doc -- --list` |
| Tests in all | 6,613 | default features, on Linux |
| Subcommands of `fj` | 38 | `fj --help`, without `help` |
| Modules at the root of the library | 38 | `pub mod` in `src/lib.rs` |
| Rust source | about 244,000 lines in 204 files | `src/**/*.rs`, to the nearest thousand |
| Cargo features | 12 | `[features]` in `Cargo.toml`, without `default` |
| Examples | 309 | `examples/**/*.fj` |
| Programs of the conformance corpus | 249 | `tests/conformance/programs/**/*.fj` |
| Error codes | 136, of which a program prints 68 | `docs/ERROR_CODES.md`, `tests/error_codes/*.fj` |
| CI workflows | 6 | `.github/workflows/*.yml` |
| Documents at the top level of `docs/` | 98 | `docs/*.md` |

<!-- numbers:end -->

```
Tests:     0 failed with default features (`cargo test`, pinned toolchain).
           (The "16,121" of earlier versions counted the lib tests twice:
           `cargo test --tests` includes the lib unittest binary.)
           Stress: 5/5 at --test-threads=64
Binary:    18.8 MB (default features, release, measured 2026-12-28)
           Rust: pinned to 1.98.1 in rust-toolchain.toml, the only version CI tests.
           Dependencies need 1.88 (default) and 1.91 (--features native).
Modules:   HONEST_AUDIT_V37 classed the 40 modules of its day by what `fj`
           reaches: 14 production, 19 partial, 6 test-only, 1 dead. Phase 3.2
           (2026-12-28) removed the 172 files that no production code named
           (164,800 lines, with their tests); `wasi_v12` and `selfhost` went
           entirely. `python3 scripts/unreferenced_files.py --check` is a step
           of the gate and accepts no file today.
           (the root had 42 modules pre-EOS-40 and 54 pre-EOS-37; Path E + F extraction reclaimed ~29.6K LOC across 28 source files; EOS-37 freezes reclaimed ~15.6K across 14 modules)
CLI:       run-cluster removed at F.4 per Compass §5.1 Option α; the smt feature removed in Path C.
           Commands that have no implementation say so and exit with status 4
           (verify, bootstrap, audit, update, sbom, --security, the wasm target).
Quality:   clippy --all-targets and fmt clean on the pinned toolchain
           Engines: `fj check` and the interpreter are tier 1 (the reference);
           LLVM is tier 1 for the kernel build (--no-std) that produces FajarOS;
           the bytecode VM, Cranelift and LLVM for hosted programs are
           experimental. docs/SUPPORT_MATRIX.md, generated from the conformance
           corpus, says what each engine does with it.
GPU:       CUDA code exists behind the `cuda` feature, which no released binary
           enables; the gpu_* builtins run on the CPU. The "3× speedup" has no
           reproducible measurement (gpu-accel-2, gpu-accel-6).
Tags:      v32.1.0 → v33.x → v34.x → v35.0.0..v35.6.0 → v36.0.0 (2026-05-13, Compass §5 closure; 5 platform binaries + SHA256SUMS live on GitHub Releases)

Labels: [x]=production · [sim]=simulation (src/runtime/os where fj reaches it, os-runtime-7) · [f]=framework · [s]=stub
```

### Version History

> **Detailed entries:** `CHANGELOG.md` (root). V18-V20 in `git log --oneline --grep="V1[89]\|V20"`.

| Version | Date | Highlight |
|---|---|---|
| **EOS-29..37 session** (untagged) | 2026-05-12 | 🪓 Compass §5.1 freeze: dep-types (-3), GPU non-PTX (-2), verify/ SMT (-10). Plus Option A (B-δ), Option B (Phase 1). **22 commits, ~-15.6K LOC, ~-422 lib tests.** Gates @ `967cdbcd`: 7,211 lib + 91/91 stage1_full + 4/4 phase17 + clippy/fmt clean. |
| **v35.6.0** "@safe default" | 2026-05-10 | 🛡️ Compass §4.4 context dimension closed. `fn` = `@safe` default (microkernel-isolated). D-α: `@safe` bridges `@kernel`/`@device` (SE021/SE022 removed). |
| **v35.5.0** "FJARR_LEAK D-FULL" | 2026-05-10 | 🔐 Compass §4.4 type-system dimension closed. Affine default-on; non-primitives Move; reuse → `.clone()`. COW `_FjArr`. |
| **v35.4.x** "lexer/parser_ast cascade" | 2026-05-09 | ⚡ char_at + byte_at builtins; 94+43 substring sites migrated; 10-20× chain-bootstrap parse perf. |
| **v35.2.3..v35.3.2** | 2026-05-09 | 🔐 Full crypto (31 fns + RSA + Ed25519) + X25519-dalek fix + char_at analyzer + TQ12.2 SQLite. |
| **v35.0.0..v35.2.0** | 2026-05-06..08 | Stage 2 self-host triple-test byte-identical; FJARR_LEAK Phase 1+2; CALL_INDEX miscompile. |
| **v34.x..v26.x** (older) | 2026-04..05 | See `CHANGELOG.md` for full history: R14 dyn arrays; FAJAROS_100PCT TERMINAL; Perfection P0-P9; @naked; FajarOS Nova; NX triple; AI scheduler. |

### Platforms
- **FajarOS v3.0 "Surya"** (ARM64): cross-compiled for the Radxa Dragon Q6A and booted under QEMU. The tracked verification log shows Linux on the board, not FajarOS (os-runtime-9). 65+ commands.
- **FajarOS Nova** (x86_64): **100% Fajar Lang** since 2026-05-05 (FAJAROS_100PCT TERMINAL; ZERO non-fj LOC). V26/V31/V30.GEMMA3 in-kernel LLM paths, 14 shell commands. 5/5 gemma3-e2e PASS. fajaros-x86 commit `541db09`.
- **FajarQuant** (`fajarkraton/fajarquant`, since 2026-04-11): standalone repo with algorithm/paper/data; fajar-lang wires via Cargo path dep + re-export shim, 16 integ tests verify wire-up.

---

## 4. Architecture Overview

> **Full architecture:** `docs/ARCHITECTURE.md` — module contracts, data flow, dependency graph.

### 4.1 Compilation Pipeline (one-line summary)

`source.fj → lexer → parser → analyzer → {interpreter | vm | cranelift | llvm} → {os runtime | ml runtime}`

- **Lexer** (`src/lexer/`): `&str → Vec<Token>` (LE001-LE008)
- **Parser** (`src/parser/`): `Vec<Token> → Program` (recursive descent + Pratt, 19 levels)
- **Analyzer** (`src/analyzer/`): `&Program → Result<(), Vec<SemanticError>>` (types, scope, @kernel/@device contexts)
- **Backends:** tree-walking interpreter (the reference, tier 1), LLVM (tier 1 for the kernel build of FajarOS; experimental for hosted programs), Cranelift and a bytecode VM of 44 opcodes (both experimental; the VM runs a subset and refuses the rest). `docs/SUPPORT_MATRIX.md` has the counts per engine

### 4.2 Top-Level Types

```rust
enum FjError { Lex, Parse, Semantic, Runtime }
enum Value { Null, Int, Float, Bool, Char, Str, Array, Tuple, Tensor,
             Map, Struct, Enum, Function, BuiltinFn, Pointer, Optimizer, Layer }
```

### 4.3 Dependency Direction (STRICT)

`main → interpreter → analyzer → parser → lexer` ; `interpreter → runtime/{os,ml}` ; `main → codegen`. **Forbidden:** any upward dep, parser → interpreter, runtime/os ↔ runtime/ml, any cycle.

### 4.4 Key Architectural Details

- `eval_source()` runs full pipeline; REPL uses `analyze_with_known()` for prior names
- Warnings (SE009 UnusedVariable, SE010 UnreachableCode) do NOT block execution
- `EvalError::Control` is boxed (avoids large_enum_variant clippy warning)
- `loss` is a keyword — cannot use as variable name
- `parse_int`/`parse_float` return `Value::Enum { Ok/Err }`, not RuntimeError

---

## 5. Language Essentials (Quick Reference)

### 5.1 Keywords

```
Control:      if else match while for in return break continue loop
Declarations: let mut fn struct enum impl trait type const
Types:        bool i8-i128 u8-u128 isize usize f32 f64 str char void never
ML:           tensor grad loss layer model
OS:           ptr addr page region irq syscall
Module:       use mod pub extern as
Literals:     true false null
Annotations:  @kernel @device @safe @unsafe @ffi
```

### 5.2 Operator Precedence
19 levels (lowest→highest): Assignment → Pipeline(`|>`) → Logic(`||`,`&&`) → Bitwise → Equality → Comparison → Range → Shift → Add → Mul → Power(`**`) → Cast(`as`) → Unary → Try(`?`) → Postfix(`.`,`()`,`[]`) → Primary. Full table: `docs/GRAMMAR_REFERENCE.md`.

### 5.3 Context Annotations (Unique Feature)

```
@unsafe --> Full access to all features
@kernel --> OS primitives; heap builtins (KE001) and tensors (KE002) are errors
@device --> Tensor ops; OS primitives are errors (DE001), as is calling @kernel (DE002)
@safe   --> Default; OS primitives are errors (SE020); may call @kernel and @device
```

What `fj check` reports, probed on 2026-12-28 (HONEST_AUDIT_V37 Phase 0.11;
the table that stood here did not reproduce in 5 of 8 rows):

| Operation | @safe | @kernel | @device | @unsafe |
|-----------|-------|---------|---------|---------|
| `let x = 42` | OK | OK | OK | OK |
| `to_string(42)`, `a.push(1)` | OK | ERROR KE001 | OK | OK |
| `zeros(3,4)` / `relu()` / `matmul()` | OK | ERROR KE002 | OK | OK |
| `mem_alloc(4096, 8)`, `mem_read_u64(a)`, `port_inb(p)` | ERROR SE020 | OK | ERROR DE001 | OK |
| `irq_enable()` | ERROR SE020 | OK | ERROR DE001 | OK |
| Call `@device` function | OK | ERROR KE003 | OK | OK |
| Call `@kernel` function | OK | OK | ERROR DE002 | OK |

Limits: the checks go by the name of the builtin that is called, so
`"a" + "b"` and `map_new()` allocate in `@kernel` without an error.
`String::new()`, `alloc!()` and `irq_register!()` do not exist (SE001,
SE025), and a `*mut T` parameter is a parse error (PE003): the old table
listed them.

### 5.4 Fajar Lang Syntax Samples

```fajar
// Variables
let x: i32 = 42
let mut counter = 0
const MAX: usize = 1024

// Functions
fn add(a: i32, b: i32) -> i32 { a + b }

// Structs & Enums
struct Point { x: f64, y: f64 }
enum Shape { Circle(f64), Rect(f64, f64) }

// Control flow (expressions!)
let max = if a > b { a } else { b }
let label = match x { 0 => "zero", _ => "other" }

// Pipeline operator
5 |> double |> add_one  // = add_one(double(5))

// Error handling
let val = risky_fn()?   // propagate with ?

// Cross-domain bridge pattern
@kernel fn read_sensor() -> [f32; 4] { ... }
@device fn infer(x: Tensor) -> Tensor { ... }
@safe fn bridge() -> Action {
    let raw = read_sensor()
    let result = infer(Tensor::from_slice(raw))
    Action::from_prediction(result)
}
```

---

## 6. Coding Rules (Non-Negotiable)

> **Full production rules:** `docs/archive/V1_RULES.md`

### 6.1 Core Principles

```
CORRECTNESS > SAFETY > USABILITY > PERFORMANCE
"If it compiles in Fajar Lang, it's safe to deploy on hardware."
   (the goal; HONEST_AUDIT_V37 shows it is not true yet, see §12)
```

1. **CORRECTNESS** first — no undefined behavior, no incorrect results
2. **EXPLICIT** over implicit — no hidden behavior
3. **ERRORS are values** — never panic in library code
4. **TESTS before implementation** — TDD always
5. **SMALL functions** — max 50 lines per function
6. **ONE concern per module** — strict single responsibility

### 6.2 Rust Code Style

```
Types/Traits/Enums:  PascalCase     -> TokenKind, FjError
Functions/vars/mods: snake_case     -> tokenize(), token_count
Constants/statics:   SCREAMING_CASE -> MAX_RECURSION_DEPTH
Lifetimes:           short lowercase -> 'src, 'a, 'ctx
Type params:         PascalCase      -> T, U
Error codes:         PREFIX + NUMBER -> SE004, KE001, CE003
```

### 6.3 Error Handling Rules

- **NEVER** use `.unwrap()` in `src/` — only allowed in `tests/` and `benches/`
- **NEVER** `panic!()` in library code — return `Result` or `Option`
- **ALLOWED:** `.expect("reason")` with meaningful message in `main.rs` only
- **USE** `thiserror` for all error types
- **COLLECT** all errors, don't stop at first — show all at once
- **ALL** errors must have error codes and source spans

### 6.4 Safety Rules

> Rewritten 2026-06-12 per HONEST_AUDIT_V36 F7: the old "ZERO unsafe
> outside src/codegen/ + src/runtime/os/" text predated the GPU/NPU/FFI/
> BSP modules and was structurally stale (719 legitimate production sites).

- `unsafe` is permitted ONLY on the FFI/hardware surface enumerated in the
  `ALLOWED` list of `scripts/audit_unsafe.py` (codegen, runtime/{os,gpu},
  runtime/ml/{npu,ops SIMD}, ffi_v2, bsp, hw, jit, plugin loader,
  interpreter FFI, stdlib_v3 crypto, main.rs). Adding `unsafe` to
  any new file requires extending that allowlist in the same commit with a
  one-line justification — the gate fails otherwise.
- Every `unsafe` block/fn/impl MUST have a `// SAFETY:` comment (one
  comment may cover an adjacent cluster) or, for `unsafe fn`, a
  `/// # Safety` doc section.
- **Gate:** `python3 scripts/audit_unsafe.py --strict` must exit 0
  (enforced in CI alongside `audit_error_codes.py`).
- No raw pointer dereference outside `@kernel`/`@unsafe` context

### 6.5 Code Review Checklist (Before Marking Task Done)

- [ ] No `.unwrap()` in `src/` (only in tests)
- [ ] No `unsafe` without `// SAFETY:` comment (`python3 scripts/audit_unsafe.py --strict` exit 0)
- [ ] No wall-clock `assert!(elapsed < threshold)` in unit tests (see §6.7)
- [ ] All `pub` items have doc comments
- [ ] `cargo test` — all pass
- [ ] `cargo test --lib -- --test-threads=64` — passes 5x in a row (stress test)
- [ ] `cargo clippy -- -D warnings` — zero warnings
- [ ] `cargo fmt` — formatted
- [ ] New functions have at least 1 test
- [ ] Task file updated

### 6.6 Documentation Integrity Rules (Non-Negotiable)

These rules exist because of GAP_ANALYSIS_V2 + HONEST_AUDIT_V32 findings. They prevent inflated claims.

1. **[x] means END-TO-END working.** A task is only [x] if a user can actually USE the feature. Type definitions with passing unit tests are `[f]` (framework), not `[x]`.

2. **Every task needs a verification method.** "Verify: send HTTP request and receive response" not "Verify: unit test passes".

3. **No inflated statistics.** Documentation must match actual code capability. Reference HONEST_AUDIT_V32.md (latest) or HONEST_AUDIT_V26.md / GAP_ANALYSIS_V2.md (historical) for accurate LOC/status.

4. **No stub plans.** Every option in a plan must have full task tables. No `*(placeholder)*` lines.

5. **Audit before building.** Before creating new plans, verify previous plan claims are backed by real code.

6. **Distinguish real vs framework.** When a module has type definitions but no external integration (no networking, no FFI, no solver calls), document it honestly as "framework — needs X integration".

7. **No source file that only its own tests use.** A file of `src/` must be named by code that `fj` reaches. A `pub use`, a test and a binding that is never read (`let _x = module::Thing::new();`) do not count. `python3 scripts/unreferenced_files.py --check` is a step of the gate; a file that fails it is removed, used, or given a line with its reason in `scripts/unreferenced_allow.txt`. (HONEST_AUDIT_V37 found 160 such files, 37% of the source, behind the claim "40 modules, all production".)

### 6.7 Test Hygiene Rules (No Wall-Clock Assertions in Unit Tests)

> **Reason:** V26 A1.3: 14 tests asserting `elapsed < threshold` on
> microsecond work flaked ~20% under `--test-threads=64` (commit `13aa9e3`).

1. **NEVER** `assert!(elapsed < N_ms)` in unit tests for microsecond-scale
   work. Wall-clock timing is unreliable under parallel load.
2. **DO** put perf regression detection in **criterion benchmarks**, not unit tests.
3. **IF** a unit test must check timing, set threshold **≥10x** expected value,
   or use a noise-floor pattern treating sub-ms differences as passing.
4. **CI safeguard:** `flake-stress` job runs `--test-threads=64` 5x per push.
5. Antipattern: `assert!(start.elapsed() < Duration::from_millis(50))` on µs work.
   Acceptable: same with `500` (10x) for jitter immunity.

### 6.8 Plan Hygiene Rules (No Inflated Estimates, No Skipped Decisions)

> **Reason:** V26 surfaced 8 systemic distortion patterns. Examples:
> "174 unwraps" was actually 3 (58× inflation). "1 flaky test" was 14.
> fajaros-x86 had 40 unpushed commits for 5 days. Full evidence:
> `docs/archive/V26_PRODUCTION_PLAN.md` §10.5.

When writing or reviewing any plan, audit, or status doc:

1. **Pre-flight audit mandatory.** Every Phase starts with B0/C0/D0
   subphase that hands-on verifies baseline via runnable commands and
   produces `docs/V26_<phase>_FINDINGS.md`. Downstream blocked until committed.
2. **Verification columns must be runnable commands.** Literal command
   whose output can be checked — not "test passes"/"feature works".
3. **Prevention layer per phase.** Every class-of-bugs fix ships a
   pre-commit hook, CI job, or CLAUDE.md rule. The patch alone is not the deliverable.
4. **Multi-agent audit cross-check.** Numbers from parallel sub-agents
   must be manually re-verified with `Bash` before commit.
5. **Surprise budget +25% min, tracked per commit.** Default +25%,
   high-uncertainty +30%. Tag variance: `feat(v26-b1): X [actual 3h, est 2h, +50%]`.
6. **Decision gates must be mechanical.** Decisions produce a committed
   file that pre-commit/commit-msg hooks check, mechanically blocking downstream.
7. **Public-facing artifact sync.** When fixing CLAUDE.md/status/plan,
   audit README badges, git tags, GitHub Releases, project description same session.
8. **Multi-repo state check.** Before cross-repo sessions, run `git status -sb`
   AND `git rev-list --count origin/main..main` for all local repos.

**Self-check before any plan/audit commit:**
```
[ ] Pre-flight audit (B0/C0/D0) exists for the Phase?           (Rule 1)
[ ] Every task has a runnable verification command?             (Rule 2)
[ ] At least one prevention mechanism added (hook/CI/rule)?     (Rule 3)
[ ] Agent-produced numbers cross-checked with Bash?             (Rule 4)
[ ] Effort variance tagged in commit message?                   (Rule 5)
[ ] Decisions are committed files, not prose paragraphs?        (Rule 6)
[ ] Internal doc fixes audited for public-artifact drift?       (Rule 7)
[ ] Multi-repo state check run before starting work?            (Rule 8)
```
Eight NO answers = revert. Eight YES answers = ship.

### 6.9 Research Integrity Rules (Algorithm Validation)

> **Reason:** V26 Phase C1.6 surfaced a chain of failures that nearly shipped
> incorrect FajarQuant paper claims. The original PPL claims (FQ 80.1 vs TQ
> 117.1 vs KIVI 231.9 at 2-bit) were generated by a custom prefix+target
> post-hoc cache mutation protocol. When switched to canonical R-α.1 model
> surgery (matching KIVI/KVQuant/SKVQ literally), FajarQuant LOSES to
> TurboQuant by 5.6× on the same model. The original "win" was a protocol
> artifact, not an algorithmic advantage. Worse: my benchmark TurboQuant was
> a "naive TQ" missing the published method's outlier handling, so even the
> head-to-head was unfair in TurboQuant's disfavor. Full evidence:
> `docs/archive/V26_C1_6_PATH_B_PLAN.md` "Why this plan exists", commits `c9b2ff5`
> → `3015545` → R-α.1 smoke test. Companion memory:
> `memory/feedback_research_integrity.md`.

When designing/evaluating any algorithm whose results appear in a paper,
README, or publishable artifact:

1. **No paper claim without canonical-protocol benchmark.** Quantitative
   claims require the canonical protocol from ≥2 reference papers. Custom
   "convenience" protocols introduce invisible bias. If FP16 baseline is
   implausible vs literature, the protocol is broken — fix before measuring.
2. **Literature review precedes algorithm design.** Sweep ≥8-10 papers
   (24mo) before code edits. Synthesize landscape table first.
3. **Baseline parity — port full features, not naive versions.** Port ALL
   published features (outlier handling, calibration, grids). Document
   unported features explicitly. Better to skip a baseline than strawman it.
4. **Calibrated > per-chunk for data-driven decompositions.** Calibrate
   PCA/SVD/rotations/scales ONCE on representative data, reuse. Per-chunk
   recomputation accumulates noise.
5. **Outlier handling non-negotiable for LLM quantization.** Require top-K
   preservation, per-coord adaptive bits, OR rotation (Hadamard/learned).
   Ablate with/without to quantify.
6. **Algorithmic validation precedes paper validation.** Results-section
   text is LAST. Methodology/related-work can be earlier; claims cannot.
7. **Pre-publication audit gate (mechanical).** `verify_paper_tables.py
   --strict` as pre-commit hook + required CI check. Audit README/blog/
   release notes for claims not in the verify script.

**Self-check before publishing any algorithm-claim artifact:**
```
[ ] Canonical protocol identified from ≥2 reference papers?       (R1)
[ ] Literature review covers ≥8 recent papers in the area?         (R2)
[ ] All baselines ported with their full feature set?              (R3)
[ ] Data-driven decompositions calibrated, not per-chunk?          (R4)
[ ] Explicit outlier handling included in the method?              (R5)
[ ] All quantitative paper claims backed by canonical benchmarks?  (R6)
[ ] verify_paper_tables.py --strict exit 0 before publishing?      (R7)
```
Seven YES = publish. Any NO = block.

### 6.10 Filesystem Roundtrip Coverage Rule

> **Reason:** V30 Track 4 surfaced `ext2_create` returning -1 on freshly-mkfs'd
> disk — latent ≥2 releases because no regression harness exercised the write
> path E2E. Code-path audits alone miss invariants that only fail under disk I/O.

When adding/modifying any on-disk FS write path in the kernel:

1. **Must have a Makefile regression target** following the
   `test-fs-roundtrip` pattern (shell QEMU + grep invariants on serial log).
   Refs: `test-security-triple-regression`, `test-gemma3-e2e`, `test-fs-roundtrip`.
2. **Attach test disk with `-boot order=d`** to force CDROM boot. Otherwise
   QEMU boots a disk whose `0x55 0xAA` signature triple-faults before any serial.
3. **Prefer in-kernel `mkfs`+`mount`+write** over host-built images when layout
   is custom. The honest roundtrip is what the kernel does, not the host.
4. **Surface pre-existing bugs via NOTE lines**, not hidden. A silently-passing
   gate despite known-broken path is worse than no gate.

**Self-check before marking an FS write task `[x]`:**
```
[ ] Makefile regression target exists and is green?              (R1)
[ ] Test disk attached with -boot order=d?                        (R2)
[ ] Either kernel-owned mkfs or bytes-identical host layout?      (R3)
[ ] Known-broken paths surfaced as NOTE, not hidden?              (R4)
```
Four YES = ship. Any NO = block.

### 6.11 Training Script Interruption-Safety Rule

> **Reason:** V31 Phase D Base c.1 hang on 2026-04-22: training ran 1h42m,
> then laptop hit battery-low → OS suspend → dead HF CDN TCP sockets → urllib3
> blocked forever on socket-read → process stayed in State=R with 0 step
> progress for **8.5 hours** before user noticed. No intermediate checkpoint
> had been saved, no watchdog, no read timeout — whole run lost, restart
> from step 0. Full forensics: `memory/feedback_hf_streaming_hang.md`.

When adding/modifying any production training script (anywhere that
loops `for batch in stream: loss = model(...); loss.backward(); opt.step()`):

1. **Must save intermediate checkpoints.** `ckpt_every` wired into the
   step loop, not just a one-shot save at the end. Atomic write (.tmp +
   `os.replace`) so SIGKILL mid-save cannot leave partial files. Rotate
   `keep_last_n_ckpts` to cap disk usage.
2. **Must support `--resume <path>` and `--resume-auto`.** Resume loads
   model + optimizer + LR-scheduler state bit-exactly (unit test:
   pre-save vs post-resume loss within 1e-4). LambdaLR / OneCycleLR /
   etc. all have `state_dict()` — use it. Step counter continues from
   true total, not relative.
3. **Must arm a step-idle watchdog.** A daemon thread that SIGTERMs
   the main process if the step counter doesn't advance for N seconds
   (default 1800 = 30 min). Skip during warmup (before first touch).
   Single-shot: fire once, then exit. External orchestrator owns restart
   via `--resume-auto`.
4. **Must set per-chunk read timeouts on streaming data sources.**
   `HF_DATASETS_DOWNLOAD_TIMEOUT=60` + `HF_HUB_DOWNLOAD_TIMEOUT=60` at
   module import (via `os.environ.setdefault` so external overrides
   still win). Wrap the iterator in a retry loop that rebuilds on
   transient network exceptions (socket.timeout, ConnectionError,
   requests/urllib3 read-timeout variants). Seed offset by attempt
   number so retries see a different shuffle order.
5. **Must have a `test-*-watchdog` Makefile regression.** The gate
   exercises at minimum: watchdog real-thread fire, default on_fire
   SIGTERM delivery, ckpt rotation, --resume bit-exact load, retry_iter
   on transient exception. Pre-push hook runs it when training code
   changes.

Reference implementation: `fajarquant/python/phase_d/{intllm/train.py,
intllm/data.py, scripts/train_*.py}` V31.C.P6.1–P6.5. Make target:
`make test-train-watchdog`.

**Self-check before marking a production training task `[x]`:**
```
[ ] ckpt_every wired into step loop, atomic write, rotation?       (R1)
[ ] --resume / --resume-auto with bit-exact state restoration?     (R2)
[ ] StepWatchdog armed with sensible default (e.g. 30 min)?        (R3)
[ ] HF read timeouts + retry_iter on transient network errors?     (R4)
[ ] test-*-watchdog Makefile gate green + pre-push hooked?         (R5)
```
Five YES = ship. Any NO = block. A training script that loses hours
of GPU time to a single interruption is NOT production-ready.

---

## 7. Error Code System

```
Format: [PREFIX][NUMBER]

LE001-LE008 · PE001-PE012 (PE012=TooDeeplyNested) · SE001-SE027 (SE024=UseAfterMoveArray,
SE025=UndefinedMacro, SE026=ImportedFileError, SE027=ReferencesNotImplemented)
KE001-KE004 · DE001-DE003 · NE001-NE004 · TE001-TE011 (TE011=SymbolicDimMismatch, Compass §6.3 P3)
RE001-RE012 (RE011=ValueTooLarge, RE012=MemoryLimitExceeded)
ME001-ME010 (ME006-ME008 reserved for runtime/OS)
CE001-CE010 · IPC001-2 · EE001-4

Canonical: docs/ERROR_CODES.md. For some codes a real program makes `fj` report
the code (tests/error_codes/<CODE>.fj); the others are listed with the reason in
tests/error_codes/no_program.txt. The counts are in the table of §3.
```

Key: **SE024** UseAfterMoveArray (always-on for `[T]`) | **ME001** UseAfterMove (non-Copy types; on by default, `--strict-ownership` changes nothing) | **SE004** TypeMismatch | **KE001** HeapAllocInKernel | **DE001** RawPointerInDevice | **RE003** StackOverflow (call depth, or the stack of the host)

> **Full catalog:** `docs/ERROR_CODES.md`

---

## 8. TDD Workflow (Per Task)

> **Full workflow:** `docs/archive/V1_WORKFLOW.md`

```
+-- 1. THINK   -> Read task from V1_TASKS.md
|               -> Check V1_SKILLS.md for implementation patterns
|
+-- 2. DESIGN  -> Write PUBLIC INTERFACE first (fn signatures, structs, enums)
|
+-- 3. TEST    -> Write tests BEFORE implementation (RED phase)
|
+-- 4. IMPL    -> Write MINIMAL code to make tests pass (GREEN phase)
|
+-- 5. VERIFY  -> cargo test && cargo clippy -- -D warnings && cargo fmt
|
+-- 6. UPDATE  -> Mark task [x] in V1_TASKS.md, move to next task
```

### Quality Gates

**Per-Task:** All tests pass, no unwrap in src, pub items documented, clippy clean
**Per-Sprint:** No regressions, benchmarks compared, at least 1 new example
**Per-Milestone:** Full suite passes, all examples run, cargo doc compiles, release notes

---

## 9. Testing Strategy

### 9.1 Test Suite

> The counts are in the generated table of §3 (`python3 scripts/numbers.py`):
> library, integration and doc tests with default features on the pinned
> toolchain. With `--features native,llvm` the library has more. The stress
> run (V26 A1.4) is `cargo test --lib -- --test-threads=64` five times.
> Earlier versions of this file said 16,121: `cargo test --tests` includes
> the library's unittest binary, so that sum counted the library tests
> twice (HONEST_AUDIT_V37 build-ci-release-11). wasi_p2 and distributed
> tests live in their extracted crates.

### 9.2 Test Naming Convention

```rust
// Pattern: <what>_<when>_<expected>
fn lexer_produces_int_token_for_decimal_literal() { ... }
fn s1_1_eval_source_runs_analyzer() { ... }
```

### 9.3 Coverage Targets (v1.0)

| Component | Minimum | Target |
|-----------|---------|--------|
| Lexer | 95% | 100% |
| Parser | 90% | 100% |
| Analyzer | 90% | 95% |
| Codegen | 85% | 95% |
| Interpreter | 85% | 95% |
| Runtime | 80% | 90% |
| Overall | 85% | 90% |

---

## 10. Git & Contributing

> **Full guide:** `docs/CONTRIBUTING.md`. CHANGELOG: root `CHANGELOG.md`.

- **Branches:** `main` (stable, tagged) | `feat/XXX` | `fix/XXX` | `release/vX.Y`
- **Commits:** `<type>(<scope>): <desc>` — types: feat/fix/test/refactor/docs/perf/ci/chore; scopes: lexer/parser/analyzer/interp/runtime/vm/codegen/cli/stdlib + V26 phase scopes (`v26-a1`..`v26-c4`)
- **Milestones:** v0.2-v1.0 (6 monthly Cranelift+ML+ownership) ✅ DONE; v0.3 "Dominion", v0.4 "Sovereignty", v0.5 "Apex" ✅ DONE

---

## 11. Standard Library Overview

> **Full API:** `docs/STDLIB_SPEC.md`. Discover via REPL `:help` or grep `src/interpreter/builtins.rs`.

Modules: `std::{io,collections,string,math,convert}` + `os::{memory,irq,syscall,io}` + `nn::{tensor,ops,activation,loss,layer,autograd,optim,metrics}`. Built-in globals: `Some/None/Ok/Err` constructors; `print/println/len/type_of/assert/assert_eq/panic/todo/dbg`; `PI/E` constants.

---

## 12. Security Model Summary

**Philosophy:** "Security by Construction" -- if it compiles, it's safe.

| Pillar | Mechanism | Enforcement |
|--------|-----------|-------------|
| Memory Safety | No use-after-free, no null deref, no buffer overflow | Compiler (ownership + borrow) |
| Context Isolation | @kernel != @device, no heap in kernel, no tensor in kernel | Compiler (context analyzer) |
| Type Safety | PhysAddr != VirtAddr, tensor shape check, no implicit cast | Compiler (type checker) |

Key features: ownership lite (no lifetime annotations), borrow rules (many &T OR one &mut T), null safety (Option<T>), no implicit type conversions, exhaustive match, integer overflow checking.

**Status (HONEST_AUDIT_V37, 2026-12-28): the table and the list above are the design, not yet the implementation.** What the audit found, by finding:
- types-3: field, index and compound assignments are not checked (an immutable struct can be changed; an `i32` field takes a string).
- types-4: a function with a return type may return `null`; `None` is accepted as any type.
- types-5: only the first arm of a `match` is typed; exhaustiveness goes by variant name.
- types-6: integer widths are not enforced (`u8` holds 300).
- cranelift-1: native code has no array bounds checks; overflow is checked by the interpreter and the VM only.
- References (`&`, `&mut`, `*`) are not implemented and are rejected with SE027.
- Context checks go by the name of the builtin that is called (§5.3).

---

## 13. Performance Targets

Priority: **CORRECTNESS > SAFETY > PERFORMANCE**. Per-component v0.1→v1.0 targets in `docs/STDLIB_SPEC.md` + `benches/`. Targets: binary size <10MB, native fibonacci(30) <50ms. Measured 2026-12-28 (release build, i9-14900HX under load): the default binary is 18.8 MB, so that target is not met; fibonacci(30) takes 12 ms on the Cranelift and LLVM JITs and 4.7 s in the interpreter; a 1M-iteration loop takes 0.43 s in the interpreter.

---

## 14. Cargo.toml Dependencies

> **Source of truth:** `Cargo.toml` itself. Keys: `thiserror` (errors), `miette` (display),
> `clap` (CLI), `ndarray` (tensors), `tokio` + `tower-lsp` (LSP), `cranelift-*` + `inkwell` (codegen,
> feature-gated), `criterion` (benches), `proptest` (property tests).

---

## 15. Key Design Decisions

Interpreter: tree-walking + bytecode VM. Codegen: Cranelift (embedded) + LLVM (production). Tensors: ndarray. Errors: collect-all + miette display. Env: `Rc<RefCell<>>` for closures. Parser: Pratt (19 levels). Generics: monomorphization. Borrow: NLL-like without lifetimes. Full table: see git history.

---

## 16. Quick Commands

```bash
# The gate: one PASS/FAIL/SKIP line per step; SKIP is not PASS
python3 scripts/gate.py --tier quick             # before a commit
python3 scripts/gate.py                          # everything (tier full); --list shows the steps

# Build & test (the commands behind the gate)
cargo build [--release]
cargo test --lib                                 # the library tests
cargo test --tests                               # the library tests and the integration tests
                                                 # NOTE: do NOT use --test '*' (shell glob runs only 1 target)
cargo test --lib -- --test-threads=64            # stress (V26 §6.7 rule)
cargo clippy --all-targets -- -D warnings        # MUST pass (toolchain pinned in rust-toolchain.toml)
cargo fmt -- --check                             # MUST pass

# Run Fajar Lang programs
cargo run -- run examples/hello.fj               # default (interpreter)
cargo run -- run --vm file.fj                    # bytecode VM
cargo run -- check file.fj                       # type-check only
cargo run -- repl                                # interactive REPL
cargo run -- dump-tokens|dump-ast file.fj        # debug

# Project lifecycle
cargo run -- new <name> | build | fmt | lsp | doc | demo | watch

# Feature flags (cargo run --features X -- run file.fj)
#   websocket | mqtt | ble | https | gui | native (Cranelift) | llvm | cuda
```

---

## 17. Repository Structure

`src/`: lexer, parser, analyzer, interpreter, vm, codegen/{cranelift,llvm}, runtime/{os,ml}, gpu_codegen, dependent, verify, lsp, package, ffi_v2, formatter, const_*, gui (gated). (distributed + wasi_p2 extracted to standalone crates at v36.0.0.) **Glob discovery preferred** — use `Glob "src/**/mod.rs"` rather than reading this map. Companion dirs: `tests/`, `examples/` (.fj files incl. project folders), `docs/` (counts: the generated table in §3), `benches/`, `fuzz/`, `audit/`, `scripts/`, `.github/workflows/`.

---

## 18. Document Quick-Reference Index

| When You Need... | Read This |
|---|---|
| **Compass §4.4 context-dimension closure (2026-05-10, v35.6.0)** | **`docs/archive/KERNEL_MODE_PHASE_A_B0_FINDINGS.md`** + decision `docs/decisions/2026-05-10-default-safe-bridge.md` (D-α: `@safe` is ergonomic bridge, CAN call `@kernel`/`@device`) + `docs/SAFE_BLOCKED_BUILTINS_AUDIT.md` (3-criteria carve-out test). 28 sites annotated; SE021/SE022 emission removed; `str_byte_at`+`str_len` carved out as pure-functional. |
| **FJARR_LEAK Phase 2 D-FULL closure (2026-05-10, v35.5.0)** | **`docs/archive/FJARR_LEAK_PHASE_2_D_FULL_FINDINGS.md`** + plan `docs/archive/D_FULL_OPTION_B_PHASE_PLAN.md` + B0 `docs/archive/D_FULL_CASCADE_B0_FINDINGS.md`. Affine semantics default-on; COW `_FjArr` (rc+grow); Compass §4.4 closed at type-system dimension. |
| **FJARR_LEAK Phase 1 CLOSED (2026-05-08, v35.1.0)** | **`docs/archive/FJARR_LEAK_PHASE_1_FINDINGS.md`** + plan `docs/archive/FJARR_LEAK_PLAN.md` + B0 `docs/archive/FJARR_LEAK_B0_FINDINGS.md` + decision `docs/decisions/2026-05-07-fjarr-leak-strategy.md` (Choice F: A-now arena + D-Phase-19 linear types). `_FjArr` realloc-leak class CLOSED 88 bytes/array → 0; 102 self-host tests; Stage 2 byte-equality preserved. Phase 2 (D linear-types) deferred to v36.x roadmap. |
| **Phase 18 CALL_INDEX CLOSED (2026-05-07, commit 9c9ff2a8)** | **`docs/archive/SELFHOST_FJ_PHASE_18_FINDINGS.md`** + plan `docs/archive/CALL_INDEX_PLAN.md` + B0 `docs/archive/CALL_INDEX_B0_FINDINGS.md` + decision `docs/decisions/2026-05-07-call-index-shape.md` (D1.A + D2.A + D3.B). Silent-miscompile class for `f()[i]` / `obj.m()[i]` resolved; 6 new P-tests (P81..P86) + pre-push regression hook. |
| **T4 dup-fn detection CLOSED (commit 38e23f56)** | **`docs/archive/T4_DUP_FN_PLAN.md`** — closed independently from FJARR_LEAK / CALL_INDEX. |
| **FAJAROS_100PCT_FJ_PLAN (TERMINAL COMPLETE 2026-05-05)** | **`docs/archive/FAJAROS_100PCT_FJ_PLAN.md`** + per-phase findings `docs/archive/FAJAROS_100PCT_FJ_PHASE_{0..7,4D,6_6}_FINDINGS.md`. 9/9 fj-lang LLVM compiler gaps closed (G-A through G-N); ZERO non-fj LOC in fajaros kernel build path. v33.2.0 caps the plan. |
| **Compass §6.3 tensor shape compile-time (CLOSED 2026-06-12)** | **`docs/archive/TENSOR_SHAPE_CT_FINDINGS.md`** — P1-P4 closure: shape-aware builtins, return-stmt soundness fix, symbolic dims `Tensor<f64>[B, I]` + TE011, 18-probe CI corpus. Plan + B0 + decision D1a/D2a/D3a alongside |
| **Latest audit (V37) — deep audit, nvdriver as reference** | **`docs/HONEST_AUDIT_V37.md`** + `docs/audit_v37/{1_language,2_backends_kernel,3_runtime_tools_process}.md` — 225 verified findings (183 confirmed, 42 partly), root causes RC1-RC9, repair order Phase 0-5; Phase 0 repairs on branch `fix/v37-phase0`, listed in `CHANGELOG.md` under Unreleased |
| **Audit predecessor (V36) — re-audit at v36.0.0** | **`docs/HONEST_AUDIT_V36.md`** — every CLAUDE.md/README claim re-verified 2026-06-12; all headline numbers reproduced exactly; findings F1-F9 + G1-G3 with remediation log |
| **Audit predecessor (V33) — perfection plan** | `docs/HONEST_AUDIT_V33.md` — exit scorecard for all 25 perfection-plan work-items (2026-05-03) |
| **Current per-module status** | **`docs/HONEST_AUDIT_V37.md`**, finding `module-honesty-2` (14 production, 19 partial, 6 test-only, 1 dead by what `fj` reaches). The V26 classification, which counted modules that compile, is in `docs/archive/HONEST_STATUS_V26.md` |
| **What works on which engine; what does not work yet** | **`docs/SUPPORT_MATRIX.md`** (generated from the conformance corpus) and **`docs/KNOWN_LIMITATIONS.md`** |
| **Plans and findings of earlier phases** | `docs/archive/` — kept as they were written; they describe the state at their date |
| **Perfection plan (CLOSED engineering-side)** | **`docs/archive/FAJAR_LANG_PERFECTION_PLAN.md`** — 25-item / 10-phase plan; per-phase findings in `docs/archive/FAJAR_LANG_PERFECTION_PHASE_{1..8}_FINDINGS.md` |
| **Tutorial / book** | **`docs/TUTORIAL.md`** — 10 chapters basics → robot control loop (P6.E3) |
| **crates.io publish unblock** | `docs/CRATES_IO_PUBLISH_PLAN.md` — F3 closure sequence |
| **LLVM O2 miscompile filing draft** | `docs/LLVM_O2_VECMAT_MISCOMPILE_REPRO.md` — A1 paste-ready upstream filing |
| **Audit predecessor (V32)** | `docs/HONEST_AUDIT_V32.md` — deep re-audit 2026-05-02 |
| **V26 audit trail** | `docs/HONEST_AUDIT_V26.md` / `docs/archive/V26_PRODUCTION_PLAN.md` — V26 baseline + plan |
| **Version history (V18-V33)** | **`CHANGELOG.md`** (root) — full Added/Changed/Fixed/Stats per version |
| **FajarQuant standalone** | **`~/Documents/fajarquant/`** — extracted 2026-04-11. Algorithms, paper, data, scripts. fajar-lang depends via path/git Cargo dep + re-export shim |
| **FajarQuant Phase E** (bilingual ID+EN ternary kernel-context LLM, Tier 1+2; Tier 3 → Phase F) | Plan: `~/Documents/fajarquant/docs/FJQ_PHASE_E_BILINGUAL_KERNEL_PRODUCTION_PLAN.md` v1.9. State: E0+E1+E2.0+E2.4+E2.1 CLOSED. Two honest NEGATIVE results (E2.4 balanced_calib, E2.1 Hadamard) demoted to F.5/F.6. Bilingual corpus v1.0 = 25.67 B tokens 60:40 ID:EN. Findings + decision docs in `~/Documents/fajarquant/docs/FJQ_PHASE_E_*`. Full per-sub-phase detail in `MEMORY.md`. |
| **Honest codebase audit (older)** | `docs/HONEST_AUDIT_V17.md` (V17 baseline) |
| **Coding rules** | CLAUDE.md §6 (V1_RULES.md is archived in docs/archive/) |
| **Completed core tasks** | `docs/archive/V05_PLAN.md` + `docs/archive/V04_PLAN.md` + `docs/archive/V03_TASKS.md` + `docs/archive/V1_TASKS.md` |
| **Implementation plans** | `docs/archive/NEXT_IMPLEMENTATION_PLAN_V{2-8}.md` — all with detailed task tables |
| Language syntax, keywords, types | `docs/FAJAR_LANG_SPEC.md` |
| Formal EBNF grammar | `docs/GRAMMAR_REFERENCE.md` |
| Component contracts, data flow | `docs/ARCHITECTURE.md` |
| Error code catalog | `docs/ERROR_CODES.md` |
| Standard library API | `docs/STDLIB_SPEC.md` |
| Security model | `docs/SECURITY.md` |
| Example programs | `docs/EXAMPLES.md` |
| Git workflow | `docs/CONTRIBUTING.md` |
| OS plans | `docs/archive/V30_PLAN_SURYA_FAJAROS.md` + `docs/archive/COMPILER_ENHANCEMENT_PLAN.md` |
| **FajarOS 100% Fajar Lang plan** | **`docs/archive/FAJAROS_100PCT_FJ_PLAN.md`** — 9-phase migration: remove all .S/.c/.cpp from kernel build path + close 3 fj-lang gaps (LLVM atomics, @naked, @no_mangle); ~21-32d realistic |

---

## 19. Troubleshooting Quick Reference

| Problem | Solution |
|---------|----------|
| Linker not found | `sudo apt-get install build-essential` |
| Test timeout / infinite loop | Recursion stops with RE003 at 1,024 nested calls, or when the stack of the host runs out (about 950 calls on the command line, debug or release); 64 in a debug build on a thread that did not declare its stack, as in unit tests |
| Random test failures | Each test must create fresh `Interpreter::new()` |
| Gradient mismatch | Use epsilon `1e-4`, not exact equality |
| Slow compilation | `cargo check` (no codegen) |
| Claude forgot context | "Read FAJAROS_100PCT_FJ_PHASE_*_FINDINGS.md + MEMORY.md resume protocol" |

---

*CLAUDE.md Version: 36.0 (Compass §5 closure release) — base release v35.6.0 (Compass §4.4 context-dimension closure). EOS-29..40 session arc (2026-05-12..13, engineering-only) executed Compass §5.1 freeze closures (dep-types + GPU non-PTX + SMT-verification, -15.6K LOC across 14 modules at EOS-37) and Compass §5 Path E + F extraction (wasi_p2 + distributed re-homed to standalone crates, -29.6K LOC across 28 modules at EOS-29..40). Quality gates @ HEAD post-Path-E+F: **6,591 lib** + 91/91 stage1_full + 4/4 phase17 byte-equality + 9,516 integ (80 files; 12 new smoke tests) + 149/149 context_safety + clippy/fmt clean. Source of truth: `docs/archive/COMPASS_5_PATH_E_F_EXTRACTION_FINDINGS.md` + `docs/decisions/2026-05-12-*.md` + B0 audits `docs/archive/{TENSOR_SHAPES,ARRAYS_PATTERNS,DEVICE_PROOFS,VERIFY_PATH_C,PATH_E_WASI_P2,PATH_F_DISTRIBUTED}_*_B0_FINDINGS.md` + v35.6.0 base docs. Detail → `CHANGELOG.md` + `MEMORY.md`. Active rules: §6.1–§6.11. Re-audit 2026-06-12 (`docs/HONEST_AUDIT_V36.md`): all headline gates reproduced at HEAD; §6.4 rewritten + `scripts/audit_unsafe.py` gate added; 10 stale doc items synced (F2-F6, F8, G1-G3); benches clippy fixed (F1).*
*Corrected 2026-12-28 (HONEST_AUDIT_V37 Phase 0.11): module status, test totals, toolchain, GPU and hardware statements, the §5.3 context table, §7 error-code ranges, §9.1, §12 status, §13 measurements. Statements in §2, §3 "Version History" and the paragraph above describe earlier releases as they were reported at the time.*
*Phase 3 (2026-12-28): tiers for the engines, `docs/SUPPORT_MATRIX.md`, `docs/KNOWN_LIMITATIONS.md`; the dated plan and findings documents are in `docs/archive/`, and the paths in this file were changed with them; the 172 source files that no production code named are gone (tag `audit-v37-before-shrink` is the last commit that has them), §6.6 rule 7 and the gate step `unreferenced-files` keep it so.*
*Last Updated: 2026-12-28*
