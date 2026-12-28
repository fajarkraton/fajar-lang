# Installation

## From Source (Recommended)

```bash
git clone https://github.com/fajarkraton/fajar-lang.git
cd fajar-lang
cargo build --release
```

The binary will be at `target/release/fj`.

### Feature Flags

```bash
# Default: the interpreter and the experimental bytecode VM
cargo build --release

# With the Cranelift backend (`fj run --native`, `fj build`)
cargo build --release --features native

# With LLVM backend (requires llvm-18-dev)
sudo apt-get install llvm-18-dev libpolly-18-dev libzstd-dev
cargo build --release --features llvm

# Both native backends
cargo build --release --features "native llvm"
```

## Verify Installation

```bash
fj --version
# fj 36.0.0

fj run examples/hello.fj
# Hello from Fajar Lang!
```

## System Requirements

- **Rust**: the version pinned in `rust-toolchain.toml` (1.98.1), which `cargo` installs by itself. The default build needs at least 1.90, `--features native` 1.91
- **OS**: Linux, macOS, Windows
- **Optional**: LLVM 18 (for `--features llvm`)
- **Optional**: QEMU (for cross-compilation testing: `qemu-system-aarch64`, `qemu-system-riscv64`)
- **Optional**: Cross-compilers for embedded targets

## Compilation Backends

| Engine | Flag | Needs | Status |
|--------|------|-------|--------|
| Interpreter | (default) | nothing | The reference: what a program means |
| Bytecode VM | `--vm` | nothing | Experimental; runs a subset and refuses the rest |
| Cranelift | `--native`, `fj build` | `--features native` | Experimental; no bounds or overflow checks |
| LLVM | `--llvm`, `fj build --backend llvm` | `--features llvm`, LLVM 18 | Builds FajarOS; O0 to O3 (LTO and PGO do not work) |

There is no WebAssembly output.

## Editor Setup

### VS Code

Install the "Fajar Lang" extension from the `editors/vscode/` directory:

```bash
cd editors/vscode
npm install && npm run build
# Then install the .vsix file in VS Code
```

The extension provides: syntax highlighting, snippets, LSP integration, debug configuration.
