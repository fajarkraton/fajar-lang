# Known limitations

What does not work yet, or does not work as older documents said. The page
is short on purpose: it holds what a user of `fj` runs into first. Each
line names the finding of [`HONEST_AUDIT_V37.md`](HONEST_AUDIT_V37.md)
behind it; the audit has the evidence and the order of repair, and
[`SUPPORT_MATRIX.md`](SUPPORT_MATRIX.md) has the counts per engine.

Checked on 2026-12-28: every statement under "The language" was reproduced
with a program of a few lines on the interpreter of that day.

## The language, as the reference runs it

`fj check` and `fj run` (the interpreter) are the reference. These are
its own defects.

- **Integer widths are not enforced.** Every integer is an `i64`:
  `let a: u8 = 300` is accepted and prints 300. A literal above the
  largest `i64` keeps its 64 bits: `18446744073709551615` prints `-1`
  (`types-6`, `interp-vm-2`).
- **An assignment to a part of a value is not checked.** A field of a
  struct that was bound without `mut` can be assigned, and a field
  declared `i32` takes a string (`types-3`).
- **`null` and `None` pass as any type.** `fn give() -> i64 { null }`
  and `let n: i64 = None` are accepted (`types-4`).
- **Only the first arm of a `match` is typed.**
  `match 3 { 1 => "one", _ => 5 }` is accepted (`types-5`).
- **References are not implemented.** `&x`, `&mut x` and `*r` are
  rejected with SE027.
- **The context checks go by the name of the builtin that is called.**
  In `@kernel`, `to_string(42)` is the error KE001, and `"a" + "b"`,
  which allocates too, is accepted. A `@device` function reached through
  an alias (`let f = infer`) or a pipeline is not seen (`types-2`,
  `contexts-ownership-2`).
- **A refinement type is checked at a `let` and at a parameter only**,
  not where a function returns or a variable is assigned again.
- **A closure sees a variable declared after it under the same name in
  the same block.** After `let x = 1`, `let f = || x` and `let x = 2`,
  `f()` is 2.
- **The value that `main` returns is not the exit status under
  `fj run`.** `fn main() -> i64 { 7 }` ends with status 0 there, and
  with status 7 as a built executable.
- **Recursion stops at about 950 nested calls** on the command line,
  with RE003.
- **Speed.** The interpreter walks the syntax tree: `fibonacci(30)`
  takes about five seconds in a release build.

## The other engines

The bytecode VM (`--vm`), Cranelift (`--jit`, `--native`, `fj build`)
and LLVM for hosted programs (`--llvm`, `fj build --backend llvm`) are
experimental, and each says so when it runs.

- **The VM runs a subset and refuses the rest**: methods, casts, `?`,
  f-strings, modules, loop labels, closures that use a variable of the
  function around them, named arguments, refinement types. What it does
  run it computes with the code of the interpreter (`interp-vm-6`).
- **Cranelift and LLVM for hosted programs give wrong results without
  saying so**, on 39 to 49 and on 20 to 33 of the 249 programs of the
  conformance corpus. Code that they generate has no array bounds
  checks and no overflow checks (`cranelift-1`, `backend-matrix-2`,
  `backend-matrix-4`, `llvm-5`, `llvm-9`).
- **LLVM is tier 1 for one use**: the kernel build (`--no-std`) that
  produces FajarOS. The corpus does not measure that path; the FajarOS
  build does.

## Commands

- `fj verify`, `fj bootstrap`, `fj sbom`, `fj build --security`, the
  wasm targets, and `fj audit` and `fj update` in a project have no
  implementation: they say so and end with status 4
  (`module-honesty-1`, `-3`, `-4`, `-6`, `-7`, `tooling-6`).
- `fj fmt` has no style options. `fj build --lint` scans a debug dump of
  the syntax tree (`module-honesty-3`). Installing a package does not
  compare the checksum that publishing records (`tooling-6`).

## Hardware and acceleration

- **The `gpu_*` builtins run on the CPU.** CUDA code exists behind the
  `cuda` feature, which no released binary enables (`gpu-accel-2`,
  `gpu-accel-6`).
- **The OS builtins of the interpreter work on a simulation**
  (`mem_alloc`, `port_inb`, `irq_enable` and the others; `os-runtime-7`).
- **FajarOS for the Radxa Dragon Q6A** was cross-compiled and booted
  under QEMU. The tracked log of the board shows Linux, not FajarOS
  (`os-runtime-9`).

## Documents, examples and source

- 74 of the 309 examples do not pass `fj check` and 2 stop with an error
  when they run; `tests/examples/exceptions.txt` lists each with its
  finding (`examples-docs-2`).
- 460 of the 719 `fajar` code blocks of the README, the tutorial, the
  examples page and the book do not pass `fj check` or do not run;
  `tests/examples/doc_blocks.txt` lists them (`examples-docs-3`).
- 68 of the 136 catalogued error codes have no program that makes `fj`
  report them; `tests/error_codes/no_program.txt` says why for each.
- 12 source files (11,700 lines) are named by no code that `fj` reaches;
  `scripts/unreferenced_allow.txt` lists them with the reason. Among them
  are the Rust module `selfhost` and the verification-condition code of
  `verify`, which three commands used until Phase 0 made those commands
  say that they are not implemented. The 160 files that the audit found
  (153,000 lines, `module-honesty-2`) were removed.
