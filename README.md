# Fajar Lang — Systems Programming Language for Embedded ML & OS Development

> **Status: experimental, pre-1.0, research-grade.** A statically-typed systems language exploring compile-time domain isolation between kernel and ML code via `@kernel`/`@device`/`@safe` context annotations. Not production-ready; no external production users yet.

Fajar Lang (`fj`) is a statically-typed systems programming language designed for embedded machine learning and operating system development. Built with a Rust-based compiler featuring native tensor operations, bare-metal support, and compile-time context isolation, Fajar Lang targets ARM64, x86_64 and RISC-V. Two dogfood operating systems — FajarOS Nova (x86_64) and FajarOS Surya (ARM64) — are written entirely in Fajar Lang as project-internal validators (not production OSes; no userspace ecosystem).

[![CI](https://github.com/fajarkraton/fajar-lang/actions/workflows/ci.yml/badge.svg)](https://github.com/fajarkraton/fajar-lang/actions/workflows/ci.yml)
[![Release v36.0.0](https://img.shields.io/badge/release-v36.0.0_COMPASS_%C2%A75_CLOSURE-brightgreen)](https://github.com/fajarkraton/fajar-lang/releases/tag/v36.0.0)
[![Stress](https://img.shields.io/badge/stress-5x_at_threads%3D64_PASS-success)](https://github.com/fajarkraton/fajar-lang/actions/workflows/ci.yml)
[![Unwrap](https://img.shields.io/badge/production_unwrap-0-success)]()
[![Doc Warnings](https://img.shields.io/badge/cargo_doc-0_warnings-success)]()
[![Doc Coverage](https://img.shields.io/badge/pub--item_docs-95.93%25-success)]()
[![Error Codes](https://img.shields.io/badge/error--code_coverage-gap_0-success)]()
[![LOC](https://img.shields.io/badge/LOC-408K_Rust-informational)]()
[![FajarOS](https://img.shields.io/badge/FajarOS-Nova_v4.0.0_FAJAROS__100PCT__COMPLETE-success)]()
[![Ring 3](https://img.shields.io/badge/Ring_3-user_mode_works-success)]()
[![CUDA](https://img.shields.io/badge/CUDA-RTX_4090_GPU_compute-76b900)]()
[![FajarQuant](https://img.shields.io/badge/FajarQuant-Phase_D_IntLLM_Base_PASS_PPL_54.1-orange)](https://github.com/fajarkraton/fajarquant)
[![JIT](https://img.shields.io/badge/JIT-Cranelift_and_LLVM-purple)]()
[![VS Code](https://img.shields.io/badge/VS_Code-Extension-007ACC?logo=visualstudiocode)](https://marketplace.visualstudio.com/items?itemName=primecore.fajar-lang)
[![License: Apache 2.0](https://img.shields.io/badge/License-Apache_2.0-yellow.svg)](LICENSE)
[![Made in Indonesia](https://img.shields.io/badge/Made_in-Indonesia-red)]()

---

## Table of Contents

- [Why Fajar Lang?](#why-fajar-lang)
- [Quick Start](#quick-start)
- [Feature Highlights](#feature-highlights)
- [Code Examples](#code-examples)
- [FajarOS — Operating Systems in Fajar Lang](#fajaros--operating-systems-in-fajar-lang)
- [Performance Benchmarks](#performance-benchmarks)
- [Language Comparison](#language-comparison)
- [CLI Reference](#cli-reference)
- [Project Structure](#project-structure)
- [Project Stats](#project-stats)
- [Release History](#release-history)
- [Documentation](#documentation)
- [Contributing](#contributing)
- [Community](#community)
- [License](#license)

---

## Why Fajar Lang?

Existing languages force you to choose: **Rust** for systems, **Python** for ML, **C** for embedded. Fajar Lang unifies all three domains with compile-time safety guarantees through its unique context annotation system:

- `@kernel` — OS primitives, raw memory, IRQ, syscalls. No heap, no tensors.
- `@device` — Tensor operations, autograd, inference. No raw pointers.
- `@safe` — The default. Calls both domains. The compiler enforces isolation.
- `@unsafe` — Full access when you need it. Requires explicit opt-in.

```fajar
@kernel fn read_sensor() -> [f32; 4] {
    let data = port_read!(0x3F00, 4)
    data
}

@device fn infer(x: Tensor) -> Tensor {
    x @ weights |> relu |> softmax
}

@safe fn bridge() -> Action {
    let raw = read_sensor()
    let result = infer(Tensor::from_slice(raw))
    Action::from_prediction(result)
}
```

**Design intent**: in `@kernel` context the compiler rejects heap allocation; in `@device` context it rejects raw pointer dereference. Type-level domain isolation means these classes of bugs are caught at compile time when contexts are explicitly annotated. Formal soundness proof is open work (see `docs/1/STRATEGIC_COMPASS.md` §6.1).

---

## Quick Start

### Install from source

> **Status, 2026-12-28.** An audit of the whole project
> ([`docs/HONEST_AUDIT_V37.md`](docs/HONEST_AUDIT_V37.md)) found statements
> on this page that the implementation did not back. The ones it checked
> are corrected below and say so. A feature that this page lists and the
> audit did not check is unverified, not confirmed. The reference engine is
> the interpreter (`fj run`); FajarOS is built with the LLVM backend.


```bash
git clone https://github.com/fajarkraton/fajar-lang.git
cd fajar-lang
cargo build --release                       # interpreter and bytecode VM
cargo build --release --features native     # + Cranelift: `fj run --native`, `fj build`
```

The Rust toolchain is pinned in `rust-toolchain.toml`; `cargo` installs it
by itself. The binary is at `target/release/fj`. Add it to your `PATH`:

```bash
export PATH="$PWD/target/release:$PATH"
```

### Run your first program

Create `hello.fj`:

```fajar
fn main() {
    println("Hello from Fajar Lang!")
}
```

```bash
fj run hello.fj
```

### Choose your backend

The interpreter is the reference: when another engine disagrees with it,
the interpreter is right. The engines below it are **experimental** for
hosted programs: each says so when it runs, compiles a subset of the
language, and still gives wrong results for some programs that the
interpreter runs correctly. [`docs/SUPPORT_MATRIX.md`](docs/SUPPORT_MATRIX.md)
has the counts per engine, generated from the conformance corpus, and
[`docs/KNOWN_LIMITATIONS.md`](docs/KNOWN_LIMITATIONS.md) says what does
not work yet, the reference included. The LLVM
backend is tier 1 for one use: the kernel build (`--no-std`) that produces
FajarOS.

```bash
# Tree-walking interpreter (the default and the reference)
fj run hello.fj

# Cranelift JIT, experimental (needs a build with --features native)
fj run --native hello.fj

# LLVM JIT, experimental (needs llvm-18-dev and a build with --features llvm)
fj run --llvm hello.fj

# Ahead of time, experimental: an executable from Cranelift, or from LLVM (O0 to O3)
fj build hello.fj
fj build --backend llvm --opt-level 2 hello.fj
fj build --release hello.fj                  # LLVM, O2, optimized as a whole program

# Profile-guided: instrument, run, merge the profile, build with it
fj build --backend llvm --opt-level 2 --pgo=generate hello.fj && ./hello
llvm-profdata merge -o hello.profdata default_*.profraw
fj build --backend llvm --opt-level 2 --pgo=use=hello.profdata hello.fj

# Bytecode VM: experimental, runs a subset and says what it refuses
fj run --vm hello.fj
```

`--lto` needs no special linker: a program is one module, so the compiler
optimizes it as a whole (`thin` and `full` do the same). `--pgo=generate`
needs the LLVM profile runtime (Debian/Ubuntu: `libclang-rt-18-dev`) and
says so when it is missing. The exit status of a built program is the value
of `main`, or 0 when `main` returns nothing.

### LLVM backend (optional)

```bash
sudo apt-get install llvm-18-dev libpolly-18-dev libzstd-dev
cargo build --release --features llvm
```

### Optional Feature Flags

```bash
cargo build --features gui          # Real OS windowing (winit + softbuffer)
cargo build --features llvm         # LLVM backend (needs llvm-18-dev)
cargo build --features vulkan       # Vulkan compute (needs Vulkan SDK)
```

### Start the REPL

```bash
fj repl
```

---

## Feature Highlights

### Language

- **Rust-inspired syntax** — familiar to systems programmers, no lifetime annotations required
- **Dual-context safety** — `@kernel` / `@device` / `@safe` / `@unsafe` enforced at compile time
- **Native tensor types** — `Tensor` is a first-class citizen with compile-time shape checking
- **Generics and traits** — monomorphized generics, trait objects (`dyn Trait`), async traits. Associated types in a trait do not parse yet, so there are no GATs (audit `module-honesty-10`)
- **Pattern matching** — exhaustive `match` on enums, structs, tuples with `Option<T>` / `Result<T,E>`
- **Algebraic effects** *(experimental)* — structured side-effect control with handlers and delimited continuations
- **Macro system** — `macro_rules!`, `format!`, `matches!`, `println!`, `assert_eq!`, `cfg!`, `#[derive(...)]`, token tree expansion engine
- **Generators** — `yield` keyword, `gen fn`, `GeneratorIter` (for-in compatible), `AsyncStream`, coroutines
- **Pipeline operator** — `x |> f |> g` for clean functional data flow
- **String interpolation** — `f"Hello {name}, result is {1 + 2}"`
- **Compile-time evaluation** — `const fn`, `comptime {}` blocks, gradual compile-time tensor shape checking (Compass §6.3 closed 2026-06-12: literal-arg constructors propagate concrete shapes through matmul/reshape/elementwise; `fn dense(x: Tensor<f64>[B, I], w: Tensor<f64>[I, O]) -> Tensor<f64>[B, O]` symbolic dims unify per call site, conflicts → `TE011`; dynamic shapes stay gradual — `tests/tensor_shape_ct.rs` is the 18-probe regression corpus)
- **Async/await** — real tokio I/O, async traits, streams, channels, spawn/join/select

### Compilation

- **2 native backends** — Cranelift (JIT + AOT) and LLVM (O0-O3), both behind feature flags and both experimental for hosted programs (see [`docs/SUPPORT_MATRIX.md`](docs/SUPPORT_MATRIX.md)); LLVM is tier 1 for the kernel build of FajarOS. No WebAssembly output exists in this crate (audit `module-honesty-6`)
- **LLVM O2/O3** — the optimization passes of LLVM itself: target-specific CPU codegen (`--target-cpu=native`), function attributes (inline/noinline/cold), noalias/nonnull/readonly on refs
- **Whole-program and profile-guided optimization** — `--lto` (done in the compiler: the program is one module), `--pgo=generate` then `--pgo=use=<file>` with `llvm-profdata`; `--release` selects LLVM, O2 and `--lto`
- **Cross-compilation** — ARM64, RISC-V, x86_64, Wasm, bare-metal targets with `--reloc`, `--code-model`, `--target-features`
- **WASI** — the WASI Preview 2 code lives in the extracted `fajar-wasi-p2` crate; `fj build --target wasm32-wasi-p2` says "not implemented"
- **`--incremental`** — skips the build when the file and the target are unchanged: a check of the whole file, not incremental compilation (audit `module-honesty-8`)
- **Security hardening** — not implemented: `--security` says so, and native code has no array bounds checks (audit `cranelift-1`)

### ML Runtime

- **70+ tensor operations** — matmul, conv2d, transpose, reshape, slice, concat, and more
- **Autograd** — tape-based reverse-mode automatic differentiation
- **Neural network layers** — Dense, Conv2d, MultiHeadAttention, BatchNorm, LSTM, GRU, Embedding and Dropout exist in the Rust runtime; most of them cannot be called from a `.fj` program yet (audit `ml-runtime-8`)
- **Optimizers** — SGD (with momentum), Adam, AdamW, RMSprop, learning rate schedulers
- **Training** — the shipped training examples end at chance accuracy; no `.fj` program reaches the "MNIST 90%+" that this page used to state (audit `ml-runtime-5`)
- **GPU** — the `gpu_*` builtins run on the CPU in every released binary; CUDA code sits behind the `cuda` feature, which no release enables (audit `gpu-accel-2`)
- **Not there** — pruning, distillation, model compression and export to ONNX, TFLite or GGUF, which this page listed: no builtin reached that code, and it was removed (V37 Phase 3.2)

### OS and Embedded

- **Memory management** — 4-level page tables, virtual/physical mapping, Copy-on-Write fork
- **Interrupts** — IDT, GDT, IRQ handlers, inline assembly (`asm!`)
- **Drivers** — VGA, serial, keyboard, PIT, NVMe, USB, VirtIO, I2C, SPI, DMA, CAN-FD
- **Optional network features** — `mqtt`, `ble`, `websocket`, `https` (feature flags). The RTOS (FreeRTOS, Zephyr, RTIC) and IoT (WiFi, LoRaWAN, OTA) modules that this page listed were removed in April 2026
- **Board support** — support code for the Radxa Dragon Q6A, STM32 and ESP32. No run on hardware is recorded in this repository; nRF52 and Raspberry Pi were listed here without code behind them (audit `os-runtime-9`)

### Tooling

- **REPL** — multi-line editing, `:type` inspection, `:help`, analyzer-aware
- **LSP** — type-driven completion (dot/:: context-aware), scope-aware rename, incremental analysis, cross-file go-to-definition, smart code actions (11 error codes), enhanced hover (fn signatures + struct defs + variable types), call hierarchy, 18 features total
- **DAP debugger** — breakpoints, stepping, variables, watch expressions, VS Code integration
- **Formatter** — `fj fmt` normalises indentation and spacing, keeps your line breaks and comments, and checks that the program is unchanged before it writes (no style options yet)
- **Test framework** — `@test`, `@should_panic`, `@ignore`, `fj test`
- **Doc generation** — `///` doc comments, `fj doc` HTML output
- **Package manager** — `fj.toml`, registry, `fj add/update/tree/audit`, git/path deps, workspaces, feature flags. `fj audit`, `fj update` and `fj sbom` say that they are not implemented, and there is no package signing (audit `tooling-6`)
- **VS Code extension** — syntax highlighting, snippets, LSP client

---

## Code Examples

### Hello World

```fajar
fn main() {
    println("Hello from Fajar Lang!")
}
```

### Fibonacci (Native Compiled)

```fajar
fn fibonacci(n: i64) -> i64 {
    if n <= 1 { n }
    else { fibonacci(n - 1) + fibonacci(n - 2) }
}

fn main() -> i64 {
    fibonacci(30)
}
```

### Neural Network Training

```fajar
fn forward(input: Tensor, w1: Tensor, w2: Tensor) -> Tensor {
    let hidden = tensor_relu(tensor_matmul(input, w1))
    tensor_softmax(tensor_matmul(hidden, w2))
}

fn main() {
    let w1 = tensor_xavier(4, 8)
    let w2 = tensor_xavier(8, 3)

    let mut epoch = 0
    while epoch < 5 {
        let input = tensor_rand(1, 4)
        let output = forward(input, w1, w2)
        println(f"Predicted: {tensor_argmax(output)}")
        epoch = epoch + 1
    }
}
```

### Concurrency with Mutex

```fajar
fn main() -> i64 {
    let m = Mutex::new(0)
    let t1 = thread_spawn(fn() -> i64 {
        mutex_lock(m)
        mutex_store(m, mutex_load(m) + 1)
        mutex_unlock(m)
        0
    })
    thread_join(t1)
    mutex_load(m)
}
```

### Async HTTP Server

```fajar
async fn serve(addr: str, port: i32) {
    let listener = tcp_bind(f"{addr}:{port}")
    loop {
        let stream = listener.accept().await
        let request = stream.read().await
        let response = match parse_route(request) {
            "/health" => json_response(200, "{\"status\": \"ok\"}"),
            "/predict" => run_inference(request),
            _ => json_response(404, "{\"error\": \"not found\"}")
        }
        stream.write(response).await
    }
}
```

### Algebraic Effects

```fajar
effect Console {
    fn read_line() -> str
    fn write_line(msg: str) -> void
}

fn greet(name: str) -> void / Console {
    perform Console.write_line(f"Hello, {name}!")
}

fn main() {
    handle greet("Fajar") {
        Console.write_line(msg) => {
            println(msg)
            resume
        }
    }
}
```

### Kernel and Device Bridge

```fajar
@kernel fn read_sensor() -> [f32; 4] {
    let data = port_read!(0x3F00, 4)
    data
}

@device fn infer(x: Tensor) -> Tensor {
    x @ weights |> relu |> softmax
}

@safe fn bridge() -> Action {
    let raw = read_sensor()
    let result = infer(Tensor::from_slice(raw))
    Action::from_prediction(result)
}
```

---

## FajarOS — Operating Systems in Fajar Lang

Two complete operating systems are written 100% in Fajar Lang, demonstrating the language's capability for real systems programming.

### FajarOS Nova (x86_64)

A bare-metal x86_64 operating system written 100% in Fajar Lang. Boots to an interactive shell with 105 working commands, Ring 3 user-mode programs, NVMe storage, and kernel-native FajarQuant quantization.

| Feature | Details |
|---------|---------|
| Kernel | 41,400+ LOC (154 `.fj` files), 1.15 MB LLVM O2 ELF |
| Shell | 105 commands tested (90/90 automated, 0 crashes) |
| Boot | 61 init stages via GRUB Multiboot2, boots to `nova>` prompt |
| Ring 3 | User-mode ELF via IRETQ + SYSCALL/SYSRETQ (SYS_EXIT returns to shell) |
| FajarQuant | Lloyd-Max 2-bit/4-bit quantization in `@kernel` context — `quant` command |
| Scheduler | Preemptive multitasking (PIT 100Hz, round-robin) |
| Memory | 128MB identity-mapped, frame allocator (hardware BSF/POPCNT), 4-level paging |
| ACPI | RSDP/XSDT/MADT parsing, CPU enumeration, page-mapped tables |
| Storage | NVMe (QEMU NVMe Ctrl 64MB) + ramdisk fallback |
| VFS | `/`, `/dev`, `/proc`, `/mnt` + symlinks + hardlinks |
| Network | TCP (RFC 793) + UDP + HTTP + socket API |
| GPU | VirtIO-GPU + Multiboot2 framebuffer (1024x768x32) |

The counts below come from the repository itself (`python3 scripts/numbers.py`); nothing else on this page states them.

<!-- numbers:begin -->
<!-- Generated by `python3 scripts/numbers.py --write`; `--check` fails when it is out of date. -->

| What | Count | How it is counted |
|---|---|---|
| Library tests | 3,899 | `cargo test --lib -- --list` |
| Integration tests | 2,942 in 87 files | `cargo test --tests -- --list`, the files of `tests/` |
| Doc tests | 11 | `cargo test --doc -- --list` |
| Tests in all | 6,852 | default features, on Linux |
| Subcommands of `fj` | 38 | `fj --help`, without `help` |
| Modules at the root of the library | 39 | `pub mod` in `src/lib.rs` |
| Rust source | about 256,000 lines in 216 files | `src/**/*.rs`, to the nearest thousand |
| Cargo features | 12 | `[features]` in `Cargo.toml`, without `default` |
| Examples | 309 | `examples/**/*.fj` |
| Programs of the conformance corpus | 249 | `tests/conformance/programs/**/*.fj` |
| Error codes | 136, of which a program prints 68 | `docs/ERROR_CODES.md`, `tests/error_codes/*.fj` |
| CI workflows | 6 | `.github/workflows/*.yml` |
| Documents at the top level of `docs/` | 98 | `docs/*.md` |

<!-- numbers:end -->
| Desktop | Compositor + animations + virtual desktops + 5 apps |
| Interrupts | PIC IRQ handlers (32-47), LAPIC spurious (255), 6 exception vectors |
| SMP | Multi-core boot (INIT-SIPI-SIPI) |
| ELF | ELF64 loader, PT_LOAD, exec from FAT32/ramfs |
| Processes | fork(CoW)/exec/waitpid, signals, job control |
| Pipes | Circular 4KB buffer, shell `\|` operator, redirects |
| Debug | GDB remote stub (RSP protocol, breakpoints, watchpoints) |
| Test | QEMU + KVM verified |

### FajarOS Surya (ARM64)

A microkernel OS targeting the Radxa Dragon Q6A (Qualcomm QCS6490). It is cross-compiled for ARM64 and boots under QEMU. The verification log in this repository shows Linux on the board, not FajarOS (audit `os-runtime-9`).

| Feature | Details |
|---------|---------|
| Architecture | Microkernel: `@kernel` + HAL drivers + `@safe` services + `@device` AI |
| Hardware | Radxa Dragon Q6A — Kryo 670, Adreno 643 GPU, Hexagon 770 NPU |
| Memory | MMU with 2MB identity-mapped blocks, EL0 user space |
| Scheduler | Preemptive with 10 syscalls, IPC message passing |
| AI Inference | QNN SDK (CPU + GPU backends), 24ms per inference |
| Shell | 65+ commands |
| Reported from the board under Linux, without a log in this repository | JIT fib(40) in 0.68s, QNN inference. ("GPIO blink" was listed here; the GPIO write is a simulated toggle.) |

---

## Performance Benchmarks

Whole-process wall time on an Intel Core i9-14900HX, release build with
`--features native,llvm`, measured 2026-12-28 while the machine was under
heavy load (best of three runs; expect ±20%). Start-up is 7 ms:

| Benchmark | Interpreter | Cranelift JIT | LLVM JIT |
|-----------|------------|---------------|----------|
| fibonacci(30) | 4.7 s | 12 ms | 12 ms |
| fibonacci(35) | 54 s | 49 ms | 45 ms |
| Loop 1M iterations | 0.43 s | 10 ms | 11 ms |

This table used to give "~500ms" and "~293ms" for the interpreter. The
three rows below were not measured again:

| Benchmark | Interpreter |
|-----------|------------|
| Lex 3000 tokens | 120us |
| Parse 300 statements | 190us |
| String concat 100 | 73us |

ARM64 benchmarks on Radxa Dragon Q6A (Qualcomm QCS6490, 8-core Kryo 670):

| Benchmark | Interpreter | Cranelift JIT | Speedup |
|-----------|------------|---------------|---------|
| fibonacci(30) | ~1000ms | 7.8ms | 128x |
| fibonacci(40) | - | 680ms | - |
| Loop 1M iterations | ~600ms | 12ms | 50x |
| QNN inference (INT8) | - | 24ms | - |
| Cold start to inference | - | 4ms | - |

---

## Language Comparison

| Feature | Fajar Lang | Rust | C | Python | Zig |
|---------|-----------|------|---|--------|-----|
| Static typing | Yes | Yes | Yes | No | Yes |
| Memory safety | Ownership (no lifetimes) | Ownership + lifetimes | Manual | GC | Manual |
| Native tensors | First-class `Tensor` type | Library (ndarray) | No | Library (NumPy) | No |
| Autograd | Built-in | No | No | Library (PyTorch) | No |
| OS kernel support | `@kernel` context | `#![no_std]` | Yes | No | Yes |
| GPU compute | Built-in (CUDA/Vulkan) | Library (wgpu) | Library | Library (CUDA) | No |
| Context isolation | `@kernel`/`@device`/`@safe` | No | No | No | No |
| Compile-time safety | Shape checking + context | Borrow checker | None | None | Comptime |
| Cross-compilation | ARM64, RISC-V, Wasm | Yes | Yes | No | Yes |
| REPL | Built-in | Third-party | No | Built-in | No |
| Package manager | Built-in (`fj add`) | Cargo | No (CMake) | pip | Zig build |
| Embedded ML inference | INT8 + NPU (QNN) | Manual | Manual | No | No |

---

## CLI Reference

| Command | Description |
|---------|-------------|
| `fj run <file.fj>` | Execute with the tree-walking interpreter (the reference) |
| `fj run --native <file.fj>` | Execute with the Cranelift JIT (experimental) |
| `fj run --llvm <file.fj>` | Execute with the LLVM JIT (experimental) |
| `fj run --vm <file.fj>` | Execute with the bytecode VM (experimental) |
| `fj repl` | Start interactive REPL |
| `fj check <file.fj>` | Type-check without executing |
| `fj build` | Build project from `fj.toml` |
| `fj new <name>` | Create a new project |
| `fj test` | Run `@test` functions |
| `fj fmt <file.fj>` | Format source code |
| `fj doc <file.fj>` | Generate HTML documentation |
| `fj watch <file.fj>` | Auto-run on file changes |
| `fj bench <file.fj>` | Run micro-benchmarks |
| `fj lsp` | Start Language Server Protocol server |
| `fj add <package>` | Add a package dependency |
| `fj gui <file.fj>` | Launch GUI window (`--features gui`) |
| `fj debug <file.fj>` | Start DAP debugger session |
| `fj profile <file.fj>` | Profile function call timings |
| `fj dump-tokens <file.fj>` | Inspect lexer output |
| `fj dump-ast <file.fj>` | Inspect parser AST |
| `fj install <package>` | Install package from registry |
| `fj search <query>` | Search package registry |
| `fj publish` | Publish package to registry |

---

## Project Structure

```
fajar-lang/
  src/
    lexer/              Tokenization (82+ token kinds)
    parser/             AST (Pratt + recursive descent, macros)
    analyzer/           Types, scope, borrow checker, NLL CFG
    interpreter/        Tree-walking evaluator + async runtime (tokio bridge)
    vm/                 Bytecode compiler + VM (44 opcodes, experimental)
    codegen/
      cranelift/        Cranelift JIT/AOT (150+ runtime fns, security canary)
      llvm/             LLVM backend (inkwell, O0-O3)
    runtime/
      os/               Memory, IRQ, syscall, paging, drivers
      ml/               Tensor, autograd, layers, optimizers, GPU
    gui/                Windowing (winit), widgets, layout, bitmap font
    debugger/           DAP server (breakpoints, stepping, time-travel)
    lsp/                LSP server (inlay hints, signature help, semantic tokens)
    formatter/          Code formatter
    package/            Package manager, registry
    profiler/           Function profiling (interpreter + Cranelift native)
    concurrency_v2/     Async actors (tokio::spawn + mpsc)
    stdlib_v3/          Crypto, networking, database, formats, regex
    bsp/                Board support packages (STM32, ESP32, Q6A)
    plugin/             Compiler plugin system (AST-phase)
    playground/         WASM playground (wasm-bindgen)
  stdlib/               Fajar Lang standard library (.fj source)
  examples/             example programs; 4 forward-looking in examples/aspirational/
  tests/                Integration tests (80 files — eval, ML, OS, safety, property)
  benches/              Criterion benchmarks
  packages/             37 standard packages
  editors/vscode/       VS Code extension
  book/                 mdBook documentation (40+ pages)
  playground/           Browser-based playground (Monaco + WASM)
  docs/                 reference, plans, findings, audits
```

### Companion crates

Long-tail subsystems live in standalone Apache-2.0 crates and are
wired into `fajar-lang` through rev-pinned Cargo git deps. Each
companion repo owns its own lib-test surface; fajar-lang keeps
public-API smoke tests in `tests/{wasi_p2,distributed}_integration.rs`
to catch upstream drift.

| Crate | Repo | Purpose | Used by |
|---|---|---|---|
| `fajar-wasi-p2` | [`fajarkraton/fajar-wasi-p2`](https://github.com/fajarkraton/fajar-wasi-p2) | WASI Preview 2 component build path | `fj build --target wasm32-wasi-p2` (deprecation grace window through v36.x; hard-removed in v37) |
| `fajar-distributed` | [`fajarkraton/fajar-distributed`](https://github.com/fajarkraton/fajar-distributed) | Raft + cluster + RPC + distributed tensors | Standalone — `cmd_run_cluster` removed per Compass §5.1 Option α; consumers depend on the crate directly |
| `fajarquant` | [`fajarkraton/fajarquant`](https://github.com/fajarkraton/fajarquant) | Quantization research algorithms + Phase D IntLLM training | Wired via path dep + re-export shim; 16 integ tests pin wire-up |

These crates were extracted to keep the core embedded ML focus
sharp — see `docs/archive/COMPASS_5_PATH_E_F_EXTRACTION_FINDINGS.md` (and
the `1/STRATEGIC_COMPASS.md` for the §5.1 verdict text).

---

## Performance Benchmarks

Fibonacci(35) single execution — Intel i9-14900HX. The Fajar Lang rows were measured on 2026-12-28 (see above); the C, Go and Python rows are from `benches/baselines/RESULTS.md`:

| Language | Backend | Time | vs C |
|----------|---------|------|------|
| C | gcc -O2 | 0.020s | 1.0x |
| Go | 1.24 | 0.056s | 2.8x |
| **Fajar Lang** | **Cranelift JIT** | **0.049s** | **2.5x** |
| Python | CPython 3.13 | 0.533s | 27x |
| Fajar Lang | Interpreter | 54s | Scripting mode |

> On this benchmark the Cranelift JIT is in the range of Go and faster than CPython. The rows were measured at different times and under different load: read the ratios as rough.
>
> Full results: [`benches/baselines/RESULTS.md`](benches/baselines/RESULTS.md)

---

## Project Stats

| Metric | Value |
|--------|-------|
| Release | **v36.0.0 "Compass §5 Closure"** (2026-05-13) — Compass §5 Path E + F extraction: `wasi_p2` and `distributed` modules re-homed to standalone crates ([fajar-wasi-p2](https://github.com/fajarkraton/fajar-wasi-p2), [fajar-distributed](https://github.com/fajarkraton/fajar-distributed)); `run-cluster` CLI removed. Combined with v35.6.0 (context-dimension `@safe` default) and v35.5.0 (type-system D-FULL), Compass §4.4 + §5 are fully closed. Sources: `docs/archive/COMPASS_5_PATH_E_F_EXTRACTION_FINDINGS.md`. **Note**: internal-engineering closure of the design Compass; not a production-deployment milestone. |
| Tests | 0 failures with default features (`cargo test`, pinned toolchain). The counts are in the table below. Earlier versions of this page said 16,121: that sum counted the library tests twice |
| Doc coverage | **95.93% pub-item** + **100% stdlib_v3** — strict-mode rustdoc passes; `scripts/check_doc_coverage.sh` + `scripts/check_stdlib_docs.sh` enforce |
| Error codes | A real program makes `fj` print each code that has one (`tests/error_codes/`); the others are listed with the reason, among them codes that are declared and never emitted — `python3 scripts/audit_error_codes.py --strict` |
| Tutorial | `docs/TUTORIAL.md` 10 chapters, basics → robot control loop |
| Examples | `.fj` files under `examples/`, including 4 forward-looking ones in `examples/aspirational/` and 6 multi-file project folders; each is checked and run by `tests/examples_gate.rs`, which lists the ones that fail |
| Benchmarks | 5 vs C/Rust/Go (fibonacci, bubble_sort, sum_loop, matrix_multiply, mandelbrot) — `bash benches/baselines/run_baselines.sh` |
| FajarQuant | Algorithm research repo at `fajarkraton/fajarquant`. Earlier "49-86% lower MSE vs TurboQuant" claim was a protocol artifact (post-hoc cache mutation); under canonical R-α.1 model surgery the result reverses. See `memory/feedback_research_integrity.md` and CLAUDE.md §6.9. Current FjQ Phase E in flight; published claims gated by `verify_paper_tables.py --strict`. |
| JIT | Cranelift native compilation (see Performance Benchmarks for actual numbers; "76× on fib(30)" was an early demo, current Cranelift JIT shows 12× over C — see `benches/baselines/RESULTS.md`) |
| GPU | Detection of an NVIDIA device through the driver library; computation runs on the CPU in every released binary (audit `gpu-accel-2`) |
| Error codes | 133 across 12 prefixes (LE, PE, SE, KE, DE, NE, TE, RE, ME, CE, IPC, EE) |
| Standard packages | 37 (math, nn, hal, http, json, crypto, mqtt, db, ...) — `ls packages/` |
| Built-in macros | 14 (`vec!`, `format!`, `matches!`, `println!`, `assert_eq!`, `cfg!`, `dbg!`, `todo!`, `env!`, `stringify!`, `concat!`, `assert!`, `include_str!`, `line!`) |
| Engines | The interpreter is the reference (tier 1). LLVM is tier 1 for the kernel build that produces FajarOS. The bytecode VM, Cranelift (JIT, AOT, `fj build`) and LLVM for hosted programs are experimental. What each engine does with the conformance corpus is in [`docs/SUPPORT_MATRIX.md`](docs/SUPPORT_MATRIX.md), which is generated from it |
| LLVM optimizations | O0-O3, Os, Oz, native CPU targeting, whole-program optimization (`--lto`), PGO generate/use |
| Cross-compile targets | ARM64, RISC-V, x86_64, bare-metal (no_std) |
| Package manager | `fj add/update/tree/audit/publish/install`, git/path deps, workspaces, features |
| Networking | WebSocket (tungstenite+TLS), MQTT (rumqttc), BLE (btleplug), HTTP/HTTPS |
| Async runtime | Real tokio I/O (sleep, http_get/post, spawn, join, select) |
| Generators | `yield` keyword, `gen fn`, `GeneratorIter`, `AsyncStream`, `Coroutine` |
| LSP features | 22 (semantic tokens, inlay hints, type-driven completion, scope-aware rename, workspace symbols, 11 code actions) |
| Macro system | Token trees, pattern matching (`$x:expr`), repetition (`$()*`), expansion, derive (7 traits) |
| WASI | The WASI Preview 2 code (WIT parser, component model) lives in the extracted [`fajar-wasi-p2`](https://github.com/fajarkraton/fajar-wasi-p2) crate. This crate writes no WebAssembly: `fj build --target wasm32-wasi-p2` says "not implemented" |
| GUI | winit + softbuffer, bitmap font, button interaction, flex layout |
| HTTP framework | Router + middleware + handler dispatch + HTTPS (native-tls) |
| Security | Context isolation (`@kernel`/`@device`) at compile time; a linter. Stack canaries and bounds checks in native code are not implemented (`--security` says so) |
| Documentation | The Markdown files at the top level of `docs/`; most are dated plans, findings and audits. Start with `docs/TUTORIAL.md`, `docs/FAJAR_LANG_SPEC.md` and `docs/ERROR_CODES.md` |
| FajarOS Nova (x86_64) | **v4.0.0** — 100% Fajar Lang (ZERO non-fj LOC since v33.2.0), 108K+ LOC, 183 .fj files, 35 kernel tests, **SMEP+SMAP+NX security triple closed**, ASLR, VFS write (RamFS+FAT32+ext2), Ring 3 user mode, NVMe, FajarQuant kernel-native, 14 LLM shell commands, Gemma 3 1B foundation audit-complete |
| FajarOS Surya (ARM64) | Cross-compiled to aarch64 ELF (82 KB), Q6A BSP (73 tests) |
| Hardware | Developed and tested on an Intel i9-14900HX with an NVIDIA RTX 4090. No run on embedded hardware is recorded in this repository |
| FFI | `extern` functions through the interpreter's FFI, and `fj bindgen` (its output is not usable yet, audit `module-honesty-11`). The C++, Python and Rust-trait bridges that this row listed were reached by no command and were removed (V37 Phase 3.2) |
| Verification | `@kernel`/`@device` context-isolation enforcement at compile time. **Not certified** to DO-178C / ISO-26262 — those standards require multi-year third-party audit and Fajar Lang has not undergone certification. |
| Effects | Algebraic effects + handlers — **experimental**, partial. Surface-level features work in examples; not yet stable for production. |
| GPU codegen | SPIR-V and PTX emitters exist in the tree. There is no kernel fusion and no automatic dispatch, and the "3x speedup" this page cited has no measurement behind it (audit `gpu-accel-6`). Embedded NPU paths are not wired |
| Maturity status | **Pre-1.0, research-grade, experimental.** No external production users. The audit of 2026-12-28 lists what is solid (the interpreter after the Phase 0 repairs, the LLVM path that builds FajarOS) and what is not; read it before relying on a feature |
| V27.5 additions | AI scheduler builtins, `@interrupt` ARM64+x86_64 wrappers, `@app`+`@host` annotations, `Cap<T>` linear type, refinement param checks, `fb_set_base`/`fb_scroll`, IPC stub generator |
| V28-V31 additions | **Compiler:** `@noinline`+`@inline`+`@cold` lexer + 5-layer silent-build prevention (V29.P1), `@no_vectorize` codegen attribute IR+disasm verified (V31.B.P2), `FJ_EMIT_IR` env var (pre-opt LLVM IR dump). **CLAUDE.md:** §6.10 FS Roundtrip Coverage Rule, §6.11 Training Script Interruption-Safety Rule. **FajarOS Nova v3.4.0→v3.7.0:** SMEP re-enabled (V29.P2), SMAP re-enabled (V29.P3), NX triple closure (V29.P3.P6), Gemma 3 1B Path D audit (V30.GEMMA3 12 phases PASS), ext2+FAT32 disk harness (V30.TRACK4). **FajarQuant Phase D IntLLM:** Mini v2 PPL 80.0, **Base c.1 PASS at val_loss 3.99 / PPL 54.1 by 0.21 nat margin** (Chinchilla-optimal 21.16 tok/p, 8h03m on RTX 4090 Laptop), Track B 5-layer interruption-safety (ckpt_every/--resume/StepWatchdog/HF timeout+retry/test-train-watchdog), nohup line-buffering hardening |

---

## Release History

| Version | Codename | Highlights |
|---------|----------|------------|
| [**v36.0.0**](https://github.com/fajarkraton/fajar-lang/releases/tag/v36.0.0) | **Compass §5 Closure** | **MAJOR version bump (2026-05-13).** Compass §5 Path E + F extraction: `src/wasi_p2/` (12 files, ~13.8K LOC) and `src/distributed/` (16 files, ~15.3K LOC) re-homed to standalone crates [`fajar-wasi-p2`](https://github.com/fajarkraton/fajar-wasi-p2) and [`fajar-distributed`](https://github.com/fajarkraton/fajar-distributed). `run-cluster` CLI subcommand removed. Compass §5.1 freezes removed dep-types, GPU non-PTX, and SMT-verification dead modules (~15.6K LOC across 14 modules). Net LOC: ~437K → ~408K (-29.6K). Module count: 54 → 40. 5 platform binaries (Linux x86_64/aarch64, macOS x86_64/arm64, Windows MSVC). Source: `docs/archive/COMPASS_5_PATH_E_F_EXTRACTION_FINDINGS.md`. |
| [**v35.6.0**](https://github.com/fajarkraton/fajar-lang/releases/tag/v35.6.0) | **@safe Default** | **Compass §4.4 context-dimension closed (2026-05-10).** `fn` without annotation = `@safe` (microkernel-isolated) by default. D-α decision: `@safe` is the ergonomic bridge layer, CAN call `@kernel`/`@device` directly (SE021/SE022 emission removed). 28 sites annotated across 8 files. Source: `docs/archive/KERNEL_MODE_PHASE_A_B0_FINDINGS.md` + `docs/decisions/2026-05-10-default-safe-bridge.md`. |
| [**v35.5.0**](https://github.com/fajarkraton/fajar-lang/releases/tag/v35.5.0) | **FJARR_LEAK D-FULL** | **Compass §4.4 type-system dimension closed (2026-05-10).** Affine semantics default-on; non-primitive types Move by default; reuse → explicit `.clone()`. COW `_FjArr` (rc+grow). Phase17 self-compile byte-equality preserved. Source: `docs/archive/FJARR_LEAK_PHASE_2_D_FULL_FINDINGS.md`. |
| [**v35.4.1**](https://github.com/fajarkraton/fajar-lang/releases/tag/v35.4.1) | **parser_ast byte_at cascade** | char_at + byte_at builtins; 94+43 substring sites migrated in parser_ast.fj; 10-20× chain-bootstrap parse performance. |
| [**v35.3.2**](https://github.com/fajarkraton/fajar-lang/releases/tag/v35.3.2) | **char_at analyzer fix** | Analyzer: `char_at` returns `Type::Char` (was `Str`). |
| [**v35.3.0**](https://github.com/fajarkraton/fajar-lang/releases/tag/v35.3.0) | **Full crypto** | All 31 crypto.rs fns reachable from .fj source + RSA + Ed25519 + X25519-dalek fix. |
| [**v35.2.0**](https://github.com/fajarkraton/fajar-lang/releases/tag/v35.2.0) | **FJARR_LEAK Phase 1+2 D-LITE** | Stage 2 self-host triple-test byte-identical; FJARR_LEAK arena migration (0 bytes lost); CALL_INDEX miscompile resolved; SE024 UseAfterMoveArray (opt-in via `--strict-ownership`). |
| [**v35.1.0**](https://github.com/fajarkraton/fajar-lang/releases/tag/v35.1.0) | **FJARR_LEAK Phase 1** | `_FjArr` realloc-leak class closed (88 bytes/array → 0); arena migration; 102 self-host tests; Stage 2 byte-equality preserved. |
| [**v34.0.0**](https://github.com/fajarkraton/fajar-lang/releases/tag/v34.0.0) | **Stage 2 Lite reproducibility** | **MAJOR version bump (2026-05-05).** v33.x was the Stage-1-Full self-host arc; v34.0.0 begins the Stage 2 arc with "Stage 2 Lite" — fj-source compiler chain proven deterministic, full self-host driver pipeline working in pure fj. NEW core builtin `run_command(cmd: str) -> i64` shells out via `/bin/sh -c` (Unix) or `cmd /C` (Windows), wired in interpreter dispatch + analyzer signature + stdlib allowlist. NEW `examples/selfhost_compiler.fj` chains read_file → parse_to_ast → emit_program → write_file → run_command(gcc) → run_command(binary), all in fj-source. NEW `tests/selfhost_stage2_reproducibility.rs` ships 6 tests (P1-P6) each compiling target via chain TWICE, asserts generated C source bytes are byte-identical + gcc-compiled binary returns expected exit code: P1 binop chain, P2 if-else (RC=111), P3 for-loop sum 0..10 (RC=45), P4 struct lit + field access (RC=30), P5 match enum variants (RC=200), P6 cross-fn + while factorial (RC=120). **6/6 PASS in 0.12s.** Honest scope (CLAUDE.md §6.6 R3): this is NOT a full Stage 2 triple-test. Standard triple-test (Rust/GCC/Go/Zig) requires Stage 1 binary compiles target compiler's OWN source → Stage 2 binary; verify Stage 1 == Stage 2 byte-identical. fj-source compiler can't compile its own source yet because codegen.fj doesn't lower interpreter-builtin features (`arr.push`, `len`, `concat!`, `substring`, struct method calls). R14 NEW (codegen enrichment for self-compile) tracked as genuine separate scope, ~3-7d realistic. Binary BYTE equality also NOT tested — gcc/linker embed path-dependent strings + timestamps that vary between runs (gcc/linker concern, not fj-source compiler concern). v34.0.0 ships maximally-honest intermediate milestone: **deterministic chain + full self-host driver plumbing**. Cumulative effort across v33.4.0..v34.0.0: ~9h Claude time, **14 self-host phases CLOSED**. Source: `docs/archive/SELFHOST_FJ_PHASE_{0..12}_FINDINGS.md`. |
| [**v33.8.0**](https://github.com/fajarkraton/fajar-lang/releases/tag/v33.8.0) | **match expression** | **Closes borderline case from v33.7.x deferred list (2026-05-05).** `match` was the only "honest deferred" item that survived perfection-rule self-check ("would reasonable user be surprised?" → YES, fundamental control flow). Adds `match subject { pat => body, _ => default }` covering: enum variant patterns (`Color::Red => 100`), integer literal patterns (`1 => 10, 2 => 20`), wildcard `_` for default, full composability as expression atom (let-rhs, return-arg, inside arithmetic — P31 `match{...} + 5 = 25` proves it). Codegen via GCC statement expression: `({ int64_t _match_<pos>; if((s == p1)) _match_<pos> = b1; else if(...); else _match_<pos> = 0; _match_<pos>; })`. Position-based tmp naming guarantees uniqueness across nested matches; defensive `else = 0` avoids UB when no wildcard arm. Phase 11 closed in ~30min vs 1-2h estimate (gcc statement-expression was the leverage). 5 NEW integration tests (P27-P31): match enum variants → 200; match int literals → 30; match wildcard fallback → 77; match in return position → 1; match in arithmetic → 25. **31/31 PASS in 0.21s** (incl. v33.7.x: P23 mut field write, P24-P26 else-if + comments). Honest still-deferred (genuine separate scope): match payload extraction `Some(x) => use x` (Stage-1-Subset enums excluded payloads by design), guard clauses `x if x > 5`, nested patterns, inclusive ranges `..=`, generics/closures/async/lifetimes (Subset-excluded), Stage 2 triple-test. Cumulative effort across v33.4.0..v33.8.0: ~8h Claude time, **13 self-host phases CLOSED**. Source: `docs/archive/SELFHOST_FJ_PHASE_{0..11}_FINDINGS.md`. |
| [**v33.7.0**](https://github.com/fajarkraton/fajar-lang/releases/tag/v33.7.0) | **Stage-1 Use-Site Closure** | **Closes "struct/enum DECL hollow" gap from v33.6.0 (2026-05-05).** Adds struct literal construction `Point{x:10,y:20}` (PascalCase ident + `{` triggers C99 designated init `(Point){.x=10,.y=20}`), struct field access `p.x` (postfix `.<ident>` chain, chainable `p.a.b`), enum variant access `Color::Green` → `Color_Green` (matches enum DECL output), `for x in start..end { body }` with new `BEGIN_FOR <var> <start> FOR_RANGE_TO <end>` AST → C `for (int64_t x = start; x < end; x++)`. emit_let now infers struct type from `BEGIN_STRUCT_LIT` first-atom (was defaulting to int64_t). REAL BUG FIXED: parse_expr_emit binop RHS detection only checked INT/IDENT/BEGIN_CALL — missed FLOAT/BOOL/STR/ENUM_VARIANT/BEGIN_STRUCT_LIT (caused P22 `m == Mode::On` to silently drop BINOP); fixed via new is_atom_start helper covering all 8 atom-start tags. 5 NEW integration tests (P18-P22): struct literal + field access (P18=30); enum variant use (P19=1); for loop sum 0..5 (P20=10); composability accumulator-with-struct-literal-in-for-loop (P21=15); enum variant in if-condition (P22=100). **22/22 PASS in 0.10s.** Honest still-deferred (genuine separate scope): match (R9 — pattern compilation ~100+ LOC; if-elif over variants covers 90%), mutable struct field write `p.x = 5` (R10 NEW, ~15 LOC ext), inclusive/step ranges, generics/closures/async/lifetimes (Subset-excluded), Stage 2 triple-test. Cumulative effort across v33.4.0..v33.7.0: ~7h Claude time, **11 self-host phases CLOSED**. Source: `docs/archive/SELFHOST_FJ_PHASE_{0..10}_FINDINGS.md`. |
| [**v33.6.0**](https://github.com/fajarkraton/fajar-lang/releases/tag/v33.6.0) | **Stage-1-Full Honest Closure** | **Closes all v33.5.0 `❌ honest-scope` items (2026-05-05).** Trigger: user's perfection-over-time rule — defects in headline claim ≠ legitimate deferrals. New extensions to `stdlib/parser_ast.fj` (+200 LOC: typed params via parse_params, while/assign stmts, str literal w/ escape, float w/ `<digits>.<digits>` lookahead, bool keyword detection, struct/enum top-level dispatchers) + `stdlib/codegen_driver.fj` (+150 LOC: emit_function_typed for cross-fn calls, emit_while+emit_assign, type-inferred emit_let for STR→`const char*` and FLOAT→`double`, emit_struct→`typedef struct`, emit_enum→`typedef enum`). 9 NEW integration tests (P9-P17): cross-fn `add(2,3)=5`; while loop counter→5; string literal stdout="hello"; bool branch→1; float w/ `let pi=3.14`; cross-fn+while factorial `fact(5)=120`; struct decl→13; enum decl→17; struct+enum together→19. **17/17 PASS in 0.15s.** Honest still-deferred (genuine separate scope): for/match (R9 NEW), generic fns/closures/async/lifetimes (excluded by Subset), struct field access `.x`, enum variant construction `::Variant`, Stage 2 triple-test. Cumulative effort across v33.4.0+v33.5.0+v33.6.0: ~6h Claude time, 10 self-host phases CLOSED. Source: `docs/archive/SELFHOST_FJ_PHASE_{0..9}_FINDINGS.md`. |
| [**v33.5.0**](https://github.com/fajarkraton/fajar-lang/releases/tag/v33.5.0) | **Stage-1-Full Self-Hosting** | **fj-source compiler compiles ARBITRARY Stage-1-Subset programs (2026-05-05).** Closes Phase 5 R7 "driver narrow" risk. New `stdlib/parser_ast.fj` (346 LOC, 16 fns) builds flat-tagged AST from any subset fj source string via direct substring extraction (ident text + literal values from source, not from `[i64]` token stream). New `stdlib/codegen_driver.fj` (200 LOC, 8 fns) walks the AST and drives `stdlib/codegen.fj`'s `emit_*` API to produce C; `println(...)` mapped to `fj_println_int(...)` C runtime helper. New `tests/selfhost_stage1_full.rs` ships 8 Rust integration tests, each passing a real fj source string (not a hardcoded driver) — P1-P5 from v33.4.0 plus 3 NEW shapes the v33.4.0 driver couldn't compile (P6 chained binop `x+y+z`=17; P7 multiplication `a*b`=42; P8 subtract-in-condition `x-y>10`=99). All 8 PASS in 0.11s. Honest gaps for future Stage-1-Full extension: multi-fn cross-fn calls (new R8), while/for/match, struct/enum, string/float/bool literals — each ~10-50 LOC fj on the established pattern. Cumulative effort across v33.4.0+v33.5.0: ~4.5h Claude time vs plan 5-15d (-99% variance). Sister Rust compiler stays as production reference. Source: `docs/archive/SELFHOST_FJ_PHASE_{0..8}_FINDINGS.md` + `docs/archive/SELFHOST_FJ_PRODUCTION_PLAN.md`. |
| [**v33.4.0**](https://github.com/fajarkraton/fajar-lang/releases/tag/v33.4.0) | **Stage-1-Subset Self-Hosting** | **fj-lang self-hosts at Stage-1-Subset level (2026-05-05).** stdlib/lexer.fj (513 LOC, 10 fns; bit-equivalent vs Rust on canonical input — 19/19 tokens match) + stdlib/parser.fj (784 LOC, 27 fns; 30/30 self-tests PASS covering all subset forms) + stdlib/analyzer.fj (432 LOC, 19 fns; 6/7 smoke; 8 of 16 SE codes) + stdlib/codegen.fj (321 LOC, 17 fns; emits valid C, gcc round-trip 2/2). New tests/selfhost_stage1_subset.rs: 5 Rust integration tests run full bootstrap chain (fj-source codegen → C → gcc → executable), each asserts exit code (P1=42, P2=7, P3=30, P4=111, P5=0+stdout=777). 7 phases CLOSED: audit (revealed Rust simulation theatre), subset lexer, subset parser, subset analyzer, subset codegen (pivoted Cranelift FFI → gcc backend), bootstrap chain wire, E2E test suite. **Honest scope**: Stage-1-Full requires parser AST-builder upgrade (~1d, deferred to post-v33.4.0); Stage 2 triple-test is roadmap-only; sister Rust compiler stays as production reference. Cumulative effort: ~3h Claude time vs plan 5-10d (-99%). Source: `docs/archive/SELFHOST_FJ_PHASE_{0..6}_FINDINGS.md` + `docs/archive/SELFHOST_FJ_PRODUCTION_PLAN.md`. |
| [**v33.3.0**](https://github.com/fajarkraton/fajar-lang/releases/tag/v33.3.0) | **FajarQuant Algorithm 100% Fajar Lang** | **FajarQuant Rust algorithm crate (~2,649 LOC) ported to pure Fajar Lang stdlib (2026-05-05).** New `stdlib/fajarquant.fj` (986 LOC, 39 fj functions, 7 modules: hierarchical, scalar_baseline, fused_attention, turboquant LCG+beta+lloyd+quant, kivi per-channel keys + per-token values, adaptive PCA via power iteration). 70+ bit-equivalent I/O pairs verified vs Rust at FULL f64 precision (e.g. fused_attention output `1.1165579545845175` exact 16/16 decimals; PCA covariance + eigenvectors all bit-exact). One fj-lang core change: analyzer registers `wrapping_*` + `saturating_*` integer arithmetic builtins (interpreter dispatched correctly; analyzer was missing the signature registration; surfaced by FajarQuant LCG port). Sister Rust crate `fajarquant 0.4.0` continues for crates.io distribution. **Out-of-scope (locked-in)**: Python training (PyTorch ecosystem, different lifecycle phase), vendored microsoft/BitNet TL2 C++ kernel (F.11 PERMANENT-DEFERRED). Cumulative effort: ~115 minutes vs 10.5-17d original plan estimate (-99% variance). 10 NEW integration tests in `tests/fajarquant_fj_stdlib_bit_equivalent.rs`. Source: `docs/archive/FAJARQUANT_FJ_PORT_PHASE_*_FINDINGS.md` + `docs/archive/FAJARQUANT_RUST_TO_FJ_PLAN.md`. |
| [**v33.2.0**](https://github.com/fajarkraton/fajar-lang/releases/tag/v33.2.0) | **FAJAROS_100PCT TERMINAL COMPLETE** | **9/9 fj-lang LLVM compiler gaps closed (2026-05-05)**: G-A LLVM atomics, G-B `@naked` modifier, G-C `@no_mangle`, G-G `global_asm!()`, G-H raw strings, G-I asm raw strings, G-K `@no_vectorize` modifier-stack, **G-M --code-model kernel implies `noredzone`** (NEW; prevents IRQ red-zone corruption), G-N `@naked` codegen `noinline + ret undef`. **FajarOS Nova kernel build path now ZERO non-fj LOC**: vecmat_v8.c (585 LOC) DELETED + all 4 C mailbox functions migrated to pure fj (km_vecmat_packed_v8, tfm_attention_score, tfm_rope_apply_at, mdl_ram_lmhead_argmax_v8_tied). 1572-entry RoPE sin LUT moved from C to global_asm rodata in `kernel/compute/rope_lut.fj`. Insight: "G-L EXC:14 in 295M-iter loop" was the same red-zone-corruption-under-IRQ class as G-M. 8974 lib tests, 0 clippy / 0 fmt / 0 unwrap warnings, 5/5 gemma3-e2e PASS. Source: `docs/archive/FAJAROS_100PCT_FJ_PHASE_*_FINDINGS.md` series. |
| [**v33.1.1**](https://github.com/fajarkraton/fajar-lang/releases/tag/v33.1.1) | **Inline asm dialect fix** | options(att_syntax) explicit dialect; documented `$ → $$` escape for LLVM inline asm template (LLVM uses `$0`/`$1` for constraint refs). Surfaced as silent codegen failure in Phase 6.6 console_putchar after clean rebuild — cached `.o.saved` had been masking 0-byte combined.o for 1+ session. |
| [**v33.1.0**](https://github.com/fajarkraton/fajar-lang/releases/tag/v33.1.0) | **FAJAROS_100PCT partial** | 8/9 compiler gaps closed; Phase 6.6 12/17 fajaros runtime stubs migrated to `@naked fn` (5 cluster-stubs principled-retained in `global_asm!()` for tightly-coupled IDT/TSS/PIT/ISR cluster). Phases CLOSED: 0,1,2,3,4.A,4.B,4.C,5,7. New tests: `at_no_vectorize_stacks_with_kernel`. |
| [**v33.0.0**](https://github.com/fajarkraton/fajar-lang/releases/tag/v33.0.0) | **Perfection-Plan Complete** | **FAJAR_LANG_PERFECTION_PLAN P0-P9 closed engineering-side (2026-05-03).** All 10 phases shipped, 22/25 work-items PASS, 3 await founder external action. Cumulative effort ~14h actual vs 218-336h plan estimate (~95% under). Adds: ~280 new tests (`error_code_coverage`, `polonius_property_tests`, `fuzz_target_canary` + 3 fuzz_targets, `editor_packages`, `lsp_v3_semantic_tokens`, `error_display_golden`, `release_workflow`, 2 `@no_vectorize` codegen tests); 5 audit/prevention scripts (`audit_error_codes.py`, `check_doc_coverage.sh`, `check_stdlib_docs.sh`, `check_publish_ready.sh`, `run_baselines.sh`); 13 docs (`HONEST_AUDIT_V33.md` + 9 phase findings + `TUTORIAL.md` 10 chapters + `CRATES_IO_PUBLISH_PLAN.md` + `LLVM_O2_VECMAT_MISCOMPILE_REPRO.md`); 6 real-project example folders (3 NEW: calculator-cli, tcp-echo-server, embedded-mnist); 5 baseline benchmarks vs C/Rust/Go (matrix_multiply + mandelbrot NEW). Quality state: 7626 lib + 2498+ integ tests 0 fail / 0 flake, 162 LLVM tests, 0 production unwrap, 0 clippy / 0 fmt / 0 rustdoc warning, 95.79% pub-item doc coverage, 100% stdlib_v3 doc coverage, 0 error-code coverage gap. |
| [**v32.1.0**](https://github.com/fajarkraton/fajar-lang/releases/tag/v32.1.0) | **P0-P6 milestone (tag-only)** | Mid-cycle milestone tag marking P0-P5 + P6 closure of FAJAR_LANG_PERFECTION_PLAN. **Tag-only release** — release.yml build failed due to `llvm_compile_float_literal` test having stale assertion (`contains("3.14")` on `make_float_lit(1.25)`); fixed in v33.0.0 via P8 opportunistic side-fix. Use v33.0.0 for binary downloads. |
| [**v31.0.0**](https://github.com/fajarkraton/fajar-lang/releases/tag/v31.0.0) | **Phase D + Track B** | **8-day catch-up consolidating V28-V31 across compiler + OS + quant. Compiler: `@noinline`+`@inline`+`@cold` lexer (V29.P1, closes silent-build-failure class via 5-layer prevention chain), `@no_vectorize` lexer+parser+codegen IR+disasm verified (V31.B.P2), `FJ_EMIT_IR` env var. CLAUDE.md +§6.10 (FS Roundtrip Coverage Rule, surfaced by V30.T4) +§6.11 (Training Script Interruption-Safety Rule, surfaced by FajarQuant c.1 hang). FajarOS Nova v3.4.0→v3.7.0: SMEP re-enabled (V29.P2, 35/35 kernel tests), SMAP re-enabled (V29.P3), NX triple closure (V29.P3.P6, `make test-security-triple-regression` 6-invariant gate), Gemma 3 1B audit-complete via Path D (V30.GEMMA3, 12 phases PASS, foundation ships), ext2+FAT32 disk roundtrip 9-invariant gate (V30.TRACK4, surfaces V31 latent ext2_create bug closed in V31.D Track D). FajarQuant Phase D IntLLM (separate repo `fajarkraton/fajarquant`): Mini v2 val_loss 4.38 (PPL 80.0), **Base c.1 PASS at val_loss 3.9903 (PPL 54.1) by 0.21 nat margin** — 3× wider than c.2's 0.071 nat, production-grade (Chinchilla-optimal 21.16 tok/p, 8h03m on RTX 4090 Laptop). Track B 5-layer interruption-safety (V31.C.P6.1-P6.6: ckpt_every/--resume/StepWatchdog/HF timeout+retry/test-train-watchdog regression gate/nohup line-buffering hardening). Medium config trimmed to Chinchilla-optimal 1.49B tokens (91K steps × 16,384 tok), training in flight at v31 cut.** |
| [**v27.5.0**](https://github.com/fajarkraton/fajar-lang/releases/tag/v27.5.0) | **Compiler Prep** | **V28-V33 prerequisites: AI scheduler builtins (`tensor_workload_hint`, `schedule_ai_task`), `@interrupt` ISR wrappers (ARM64 + x86_64 + target dispatcher) wired into AOT pipeline, `fb_set_base`/`fb_scroll` VESA framebuffer extensions, IPC service stub generator (`ServiceStub::from_service_def`), `@app` + `@host` annotations, refinement predicate checking extended to function params, `Cap<T>` linear/affine capability type. 16 new V27.5 E2E integration tests + `v27_5_regression` CI job. 5.6h actual vs 196h est (-97%) — 6/10 reported gaps were already implemented (audit correction pattern).** |
| [**v27.0.0**](https://github.com/fajarkraton/fajar-lang/releases/tag/v27.0.0) | **Hardened** | **V27 deep re-audit closed 5 gaps: 10 cargo doc warnings → 0, `call_main()` now rejects non-Function main with TypeError (was silent Null), Cargo.toml 24.0.0 → 27.0.0 version sync, 12 untested feature flags get integration tests (`tests/feature_flag_tests.rs`), `scripts/check_version_sync.sh` prevents future drift. 7,611 lib tests pass with 0 warnings.** |
| [**v26.1.0-phase-a**](https://github.com/fajarkraton/fajar-lang/releases/tag/v26.1.0-phase-a) | **Final (Phase A)** | **V26 Phase A1+A2+A3 complete: pre-commit hook, CI flake-stress (80/80 stress runs at `--test-threads=64`), 14 wall-clock test flakes hardened, production `.unwrap()` audit (4,062 → 174 → 3 → 0, all replaced with `.expect()`), `clippy::unwrap_used` lint at crate root, 3 `const_*` modules wired. Modules: 54 [x] / 0 [sim] / 0 [f] / 0 [s]. CLAUDE.md §6.7 + §6.8 Plan Hygiene Rules. 7,581 lib + 2,374 integ tests.** |
| [**v25.1.0**](https://github.com/fajarkraton/fajar-lang/releases/tag/v25.1.0) | **Production** | **V25 Production Plan v5.0 + 4 rounds of hands-on re-audit. HashMap auto-create, K8s deploy target, WGSL CodebookDot shader. FajarQuant Phase C complete: real Gemma 4 E2B 50-prompt 3-way comparison vs KIVI + TurboQuant (FajarQuant **wins at 2-bit 80.14 ppl** and **3-bit 75.65 ppl**, design tradeoff at 4-bit). Ablation: PCA 4-6%, fused attention 524,288× memory reduction, hierarchical 48.7% bit savings @ 10K context. Paper finalized (5-page LaTeX, real numbers). **`@kernel` transitive heap taint FIXED** (V17 critical bug closed). LLVM release JIT (LTO=false), println segfault, f-string codegen. ~7,581 lib tests.** |
| [**v24.0.0**](https://github.com/fajarkraton/fajar-lang/releases/tag/v24.0.0) | **Quantum** | **CUDA RTX 4090 GPU compute (9 PTX kernels, tiled matmul, async streams). FajarQuant Phase 5-7 wired (8 safety tests, paper benchmarks, GPU codebook dot product). AVX2 SIMD + AES-NI builtins via LLVM inline asm (LLVM-only). PTX sm_89 (Ada Lovelace) + BF16/FP8. ~3× speedup at 1024×1024 matmul on RTX 4090. ~7,572 tests.** |
| [**v23.0.0**](https://github.com/fajarkraton/fajar-lang/releases/tag/v23.0.0) | **Boot** | **FajarOS boots to shell (105 commands, 90 auto-tested). Ring 3 user mode (IRETQ+SYSCALL+SYSRETQ→shell resume). FajarQuant kernel-native. NVMe storage. 22 bugs fixed: LLVM asm constraint ordering, iretq selectors, PIC/LAPIC handlers, entry block alloca, frame allocator BSF/POPCNT. x86_64-user standalone ELF target. 7,572 tests.** |
| [v20.8.0](https://github.com/fajarkraton/fajar-lang/releases/tag/v20.8.0) | Perfection | FajarQuant, JIT 76x speedup, GPU detection (RTX 4090), 131/131 features audit, plugin CLI, strict mode. 10,400+ tests. |
| **v12.1.0** | **Delivery** | **V15: Multi-step effect continuations (replay-with-cache), resume() no-arg, effect type/arity checking, ML shorthand builtins (tanh/concat/accuracy), .forward() method dispatch, bindgen typedef struct fix, `fj run --check-only`, `fj registry-init`, LSP effect keywords, 22+ new .fj examples. 8,092 tests.** |
| **v12.0.0** | **Infinity** | **V14: Algebraic effects + handlers, dependent types (Pi/Sigma/refinement), GPU compute shaders (SPIR-V/PTX/fusion), LSP v4 (semantic tokens, inlay hints, completions), package registry (Sigstore signing, SBOM, audit). 8,074 tests, all CLI-integrated.** |
| **v11.0.0** | **Beyond** | **V13: Const generics, incremental compilation, WASI P2 component model, FFI v2 (C++/Python/Rust), SMT verification (DO-178C), distributed runtime (Raft), self-hosting compiler** |
| **v10.0.0** | **Transcendence** | **V12: LLVM O2/O3+LTO+PGO, macro system, generators (yield/gen fn/streams), WASI P1, package ecosystem, LSP excellence** |
| [v9.0.1](https://github.com/fajarkraton/fajar-lang/releases/tag/v9.0.1) | Ascension | 100% production: real BLE connect/read/write, async_spawn/join/select, HTTPS server (native-tls), 7,468 tests |
| [v9.0.0](https://github.com/fajarkraton/fajar-lang/releases/tag/v9.0.0) | Ascension | V10 features: async/await real tokio I/O, HTTP server framework, regex stdlib, LSP enhanced, 4 real-world examples |
| [v8.0.0](https://github.com/fajarkraton/fajar-lang/releases/tag/v8.0.0) | Dominion | All gaps closed: real WebSocket (tungstenite+TLS), MQTT (rumqttc), BLE (btleplug), GUI text+interaction, compiler wiring |
| [v7.0.0](https://github.com/fajarkraton/fajar-lang/releases/tag/v7.0.0) | Integrity | Full production audit, 214→0 kernel errors, native OS compile, 14 IoT builtins, security hardening, WASM playground |
| [v6.1.0](https://github.com/fajarkraton/fajar-lang/releases/tag/v6.1.0) | Illumination | V8 "Dominion" 810 tasks, self-hosting, package registry, IDE, security, GUI |
| [v5.5.0](https://github.com/fajarkraton/fajar-lang/releases/tag/v5.5.0) | Illumination | Async/await patterns, declarative macros, derive patterns, advanced traits, const fn |
| [v5.4.0](https://github.com/fajarkraton/fajar-lang/releases/tag/v5.4.0) | Zenith | FajarOS Nova 20K LOC, GPU compute, ext2, TCP, init system, packages |
| [v5.3.0](https://github.com/fajarkraton/fajar-lang/releases/tag/v5.3.0) | Bastion | NVMe, FAT32, USB, VFS, network stack, multi-user, GDB stub |
| [v5.2.0](https://github.com/fajarkraton/fajar-lang/releases/tag/v5.2.0) | Nexus | fork/exec/waitpid, pipes, signals, job control, scripting |
| [v5.0.0](https://github.com/fajarkraton/fajar-lang/releases/tag/v5.0.0) | Sovereignty | Multi-binary build, @safe enforcement, 9-dtype tensors, typed IPC |
| [v3.2.0](https://github.com/fajarkraton/fajar-lang/releases/tag/v3.2.0) | Surya Rising | Q6A edge deployment, FajarOS Nova, VirtIO/VFS/network drivers |
| [v3.0.0](https://github.com/fajarkraton/fajar-lang/releases/tag/v3.0.0) | Singularity | HKT, structured concurrency, GPU codegen (PTX/SPIR-V) |
| [v2.0.0](https://github.com/fajarkraton/fajar-lang/releases/tag/v2.0.0) | Transcendence | Dependent types, linear types, formal verification, tiered JIT |
| [v1.0.0](https://github.com/fajarkraton/fajar-lang/releases/tag/v1.0.0) | Genesis | First stable release, fuzzing, cross-platform, LSP, C/Python interop |
| [v0.6.0](https://github.com/fajarkraton/fajar-lang/releases/tag/v0.6.0) | Horizon | LLVM backend, debugger, BSP, RTOS, LSTM/GRU |
| [v0.5.0](https://github.com/fajarkraton/fajar-lang/releases/tag/v0.5.0) | Ascendancy | Test framework, trait objects, iterators, string interpolation |
| [v0.3.0](https://github.com/fajarkraton/fajar-lang/releases/tag/v0.3.0) | Dominion | Concurrency, async/await, ML native, self-hosting, bare metal |

---

## Documentation

| Resource | Link |
|----------|------|
| Language Specification | [`docs/FAJAR_LANG_SPEC.md`](docs/FAJAR_LANG_SPEC.md) |
| Grammar Reference (EBNF) | [`docs/GRAMMAR_REFERENCE.md`](docs/GRAMMAR_REFERENCE.md) |
| Architecture | [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md) |
| Error Code Catalog | [`docs/ERROR_CODES.md`](docs/ERROR_CODES.md) |
| Standard Library API | [`docs/STDLIB_SPEC.md`](docs/STDLIB_SPEC.md) |
| Security Model | [`docs/SECURITY.md`](docs/SECURITY.md) |
| Examples Guide | [`docs/EXAMPLES.md`](docs/EXAMPLES.md) |
| mdBook (40+ pages) | [`book/`](book/) |
| Support matrix (what each engine does with the conformance corpus) | [`docs/SUPPORT_MATRIX.md`](docs/SUPPORT_MATRIX.md) |
| Known limitations | [`docs/KNOWN_LIMITATIONS.md`](docs/KNOWN_LIMITATIONS.md) |
| The audit and the order of repair | [`docs/HONEST_AUDIT_V37.md`](docs/HONEST_AUDIT_V37.md) |
| Plans and findings of earlier phases | [`docs/archive/`](docs/archive/) |

---

## Contributing

We welcome contributions! See [CONTRIBUTING.md](CONTRIBUTING.md) for the full guide.

```bash
# Build
cargo build

# Test (the counts are in the table under Project Stats)
cargo test --lib              # lib only
cargo test --tests            # the library tests and all integration test files
cargo test --features native  # adds Cranelift native codegen tests

# Lint
cargo clippy -- -D warnings

# Format
cargo fmt
```

Commit format: `<type>(<scope>): <description>` (e.g., `feat(analyzer): add GAT constraint checking`)

---

## About the Author

**Muhamad Fajar Putranto, SE., SH., MH.** — serial entrepreneur with 28+ years of professional experience spanning taxation, technology, and innovation.

| Year | Milestone |
|------|-----------|
| 1996 | Started career at Indonesia's Directorate General of Taxes (DJP) |
| ~2008 | Founded **[IndoFace](https://indoface.wordpress.com/)** — Indonesian social network with **180,000+ members** (status updates, photo sharing, blog, voting, classified ads). One of Indonesia's pioneering homegrown social platforms |
| 2012 | Co-founded **[TaxPrime](https://www.taxprime.net/)** — now Indonesia's largest independent tax consulting firm (240+ professionals, 27 ex-DJP/Customs officials). Collaborating firm of [Andersen Global](https://andersen.com/) and member of [PrimeGlobal](https://www.primeglobal.net/) (300 firms, 110+ countries) |
| 2012 | Founded **[PrimeCore.id](https://www.primecore.id/)** — Global Business Solutions (affiliate of TaxPrime). Strategic business development, ESG & sustainability advisory, legal restructuring, global mobility, independent board services. Offices in Jakarta, Gresik, Surabaya, Cikarang. Ecosystem: TaxPrime, [Associa](https://www.primecore.id/) (HR), [TheTitan.Asia](https://www.primecore.id/) (private wealth), [InkubatorX](https://www.primecore.id/) (enterprise) |
| 2021-2024 | **[ITR World Tax "Highly Regarded"](https://www.itrworldtax.com/Lawyer/TaxPrime/Muhamad-Fajar-Putranto-Indonesia/Profile/7273)** — Tax Controversy Leader, 4 consecutive years. **World TP "Transfer Pricing Expert"** (2021) |
| 2022 | **[Indonesia Most Inspirational Taxpayers](https://www.taxprime.net/awards/the-most-inspirational-taxpayer/)** — Majalah Pajak, Tax Practitioner category |
| 2023 | Founded **[InkubatorX](https://www.pajak.com/ekonomi/inkubatorx-riset-akselerasi-pengembangan-hilirisasi/)** — ecosystem company (digital economy, renewable energy, nano technology). Developed **Nanosix** (nano curcumin, nano coconut water, biodiesel nano additive) |
| 2023 | **Wakil Ketua Dewan Pembina [ACEXI](https://acexi.org/)** (Asosiasi Ahli Emisi Karbon Indonesia) — Vice Chair of the Board of Trustees. Carbon emission expert association with MoU with BKI & BSN. Focus: capacity building, policy advocacy, ESG standardization, sustainability verification |
| 2025 | Elected **[Ketua Umum IKANAS STAN](https://www.pajak.com/ekonomi/fajar-putranto-terpilih-jadi-ketua-ikanas-stan-siap-konsolidasi/)** 2025-2028 — leading ~80,000 alumni of Indonesia's State College of Accountancy |
| 2026 | Created **Fajar Lang** — systems programming language for embedded ML & OS development. Built **FajarOS** — bare-metal OS on x86_64 and ARM64 (Radxa Dragon Q6A) |

> *"From tax auditor to social network founder, from global business advisory to carbon emission governance, to programming language creator — the journey of building things that matter."*

---

## Community

- **GitHub:** [github.com/fajarkraton/fajar-lang](https://github.com/fajarkraton/fajar-lang)
- **Issues:** [github.com/fajarkraton/fajar-lang/issues](https://github.com/fajarkraton/fajar-lang/issues)
- **Discussions:** [github.com/fajarkraton/fajar-lang/discussions](https://github.com/fajarkraton/fajar-lang/discussions)
- **Email:** fajar@primecore.id
- **Security:** [report a vulnerability privately](https://github.com/fajarkraton/fajar-lang/security/advisories/new)

### Dibuat di Indonesia

Fajar Lang adalah bahasa pemrograman sistem yang dibuat di Indonesia, dirancang untuk pengembangan embedded ML dan sistem operasi. Nama "Fajar" berarti "dawn" (fajar) dalam Bahasa Indonesia — mewakili era baru dalam pemrograman sistem yang menggabungkan keamanan, kecerdasan buatan, dan pemrograman bare-metal dalam satu bahasa.

---

## License

Apache License 2.0. See [LICENSE](LICENSE) and [NOTICE](NOTICE) for details.

Copyright 2026 Muhamad Fajar Putranto

Relicensed from MIT to Apache 2.0 on 2026-04-24 to add explicit patent grant
clause (industry standard for ML/compiler/systems projects). Past commits
remain MIT per their original terms; future commits are Apache 2.0.
