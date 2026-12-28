# BENCHMARKS

> Performance Targets & Measurement — Fajar Lang v3.0

---

## 1. Performance Philosophy

Prioritas: **CORRECTNESS > SAFETY > PERFORMANCE**

Fajar Lang menyediakan 4 execution backend dengan trade-off berbeda:

| Backend | Speed | Startup | Use Case |
|---------|-------|---------|----------|
| Interpreter (tree-walk) | Slow | Instant | REPL, debugging, prototyping |
| Bytecode VM | Medium | Fast | Portable execution |
| Cranelift (JIT/AOT) | Fast | Medium | Development, embedded |
| LLVM (AOT) | Fastest | Slow | Production, release builds |

---

## 2. Compiler Pipeline Benchmarks

| Benchmark | Input | Target |
|-----------|-------|--------|
| Lexer throughput | 10K lines | < 10ms |
| Parser throughput | 10K lines | < 20ms |
| Analyzer throughput | 10K lines | < 50ms |
| Full pipeline (Cranelift JIT) | hello.fj | < 5ms |
| Full pipeline (LLVM AOT) | hello.fj | < 500ms |
| Incremental recompile | Single file change | < 100ms |
| REPL response | Single expression | < 10ms |
| Error reporting | File with 10 errors | < 10ms |

---

## 3. Execution Benchmarks

> The rows of this table are targets and estimates from the v3.0 plan, not
> measurements, except the two marked **measured** (2026-12-28, release
> build with `--features native,llvm`, i9-14900HX under load, whole-process
> wall time of `fj run`, `fj run --native`, `fj run --llvm`; best of three).
> The interpreter figure for fibonacci(30) used to read "~500ms".

| Benchmark | Interpreter | Native (Cranelift) | Native (LLVM -O2) |
|-----------|------------|-------------------:|-------------------:|
| fibonacci(20) | ~26ms | < 1ms | < 0.5ms |
| fibonacci(30) **measured** | 4.7 s | 12 ms | 12 ms |
| fibonacci(35) **measured** | 54 s | 49 ms | 45 ms |
| factorial(20) | ~10ms | < 0.1ms | < 0.05ms |
| Loop 1M iterations **measured** | 0.43 s | 10 ms | 11 ms |
| String concat 10K | ~1s | < 50ms | < 20ms |
| Array sort 10K | ~2s | < 100ms | < 50ms |
| Struct creation 100K | ~3s | < 150ms | < 80ms |

---

## 4. Tensor/ML Benchmarks

| Benchmark | CPU (ndarray) | GPU (wgpu/CUDA) |
|-----------|--------------|-----------------|
| matmul 100x100 | < 1ms | < 0.1ms |
| matmul 1000x1000 | < 100ms | < 5ms |
| Forward MNIST (784-128-10) | < 5ms | < 0.5ms |
| Backward MNIST | < 10ms | < 1ms |
| XOR training 1K epochs | < 500ms | < 50ms |
| MNIST training 1 epoch | < 30s | < 3s |
| relu 1M elements | < 1ms | < 0.1ms |
| softmax 10K elements | < 1ms | < 0.1ms |
| INT8 inference (784-128-10) | < 0.5ms | N/A |
| LSTM forward (seq=32) | < 10ms | < 1ms |

---

## 5. Memory Usage Benchmarks

| Scenario | Target Memory |
|----------|---------------|
| Compiler idle | < 10 MB |
| Compile 1K line file | < 50 MB |
| Compile 10K line file | < 200 MB |
| REPL session (1 hour) | < 100 MB |
| Tensor 1000x1000 f32 | ~4 MB |
| Training loop 100 epochs | Stable (no leak) |
| LSP server idle | < 50 MB |
| LSP with 100 files | < 200 MB |

---

## 6. Cross-Compilation Benchmarks

| Target | Build Time | Binary Size |
|--------|-----------|-------------|
| x86_64-linux (native) | Baseline | ~8 MB |
| aarch64-linux | +10% | ~8 MB |
| riscv64-linux | +15% | ~9 MB |
| thumbv7em-none (bare metal) | +5% | < 1 MB |
| wasm32-wasi | +20% | < 2 MB |

---

## 7. Measurement Tools

```bash
# Criterion benchmarks
cargo bench

# Run with timing
fj run --time examples/fibonacci.fj

# Profile with flamegraph
cargo install flamegraph
cargo flamegraph --bin fajar-lang -- run examples/fibonacci.fj

# Memory profiling
cargo install cargo-valgrind
cargo valgrind test

# Built-in profiler
fj run --profile examples/mnist.fj
# Outputs: call counts, avg time per function, hotspots
```

---

*Benchmarks Version: 3.0 | Updated: 2026-03-12 (v3.0 — all backends, GPU, cross-compilation)*

---

## V15 Baseline Measurements (Interpreter Mode)

> System: x86_64 Linux 6.17, Intel i9-14900HX, Rust 1.87 | Date: 2026-04-01

| Benchmark | Result | Notes |
|-----------|--------|-------|
| Cold startup (`fj run hello.fj`) | ~158ms | Includes Rust runtime init |
| fib(25) — naive recursion | ~0.5s | 75,025 calls |
| fib(30) — naive recursion | ~11s | 832,040 calls (tree-walking) |
| matmul(64×64) | ~200ms | ndarray backend |
| MNIST training (3×5 batches) | ~1s | Dense(784,128)→relu→Dense(128,10) |
| Effect handle (10 ops) | <1ms | Replay-with-cache |
| Cargo test suite (8,102 tests) | ~1.2s | 0 failures, 0 clippy warnings |

### V14 H3.3: Memory Usage (Peak RSS)

> Measured with `/usr/bin/time -v` on x86_64 Linux 6.17, Intel i9-14900HX, 64GB RAM | 2026-04-02

| Scenario | Peak RSS | Notes |
|----------|----------|-------|
| `cargo build --release` (468K LOC) | ~3,100 MB | Full compilation, 74s wall time |
| `fj run hello.fj` | ~7.4 MB | Minimal runtime footprint |
| `fj run mnist_demo.fj` | ~10.8 MB | Dense layers + tensor ops |
| `fj lsp` startup | ~5.8 MB | tower-lsp idle |
| Release binary size | 13 MB | Stripped x86_64 ELF |

### V14 H3.6: LSP Response Time

> Measured on 500-line synthetic files, release build | 2026-04-02

| Operation | File Size | Latency | Budget |
|-----------|-----------|---------|--------|
| Semantic tokens | 500 fns | <30ms | <200ms |
| Inlay hints | 500 lets | <20ms | <100ms |
| Code lens (@test + refs) | 200 fns | <10ms | <50ms |
| Folding ranges | 600 lines | <10ms | <50ms |
| Diagnostics (lex+parse) | 10K lines | <500ms | <500ms |

### V14 H3.9: WASI Component Size

> Measured with `fj build --target wasm32-wasi-p2` | 2026-04-02

| Component | Size | Notes |
|-----------|------|-------|
| Minimal (1 export, no body) | 39 bytes | Valid WASM component header + wasi:cli/run |
| With 1 import (wasi:cli/stdout) | <1 KB | Import section adds ~100 bytes |
| CLI tool (wc.fj) | 39 bytes | Stub component — full codegen requires wasm backend |

Note: Current WASI P2 compiler emits valid component headers with correct WASM magic,
types, imports, and exports. Full function body codegen (wasm instructions) is deferred
to native wasm backend integration. Component structure is spec-compliant.
