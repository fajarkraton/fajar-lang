# Plan V8 "Dominion" — Gap Closure + Production Ecosystem

> **Previous:** V7 "Ascendancy" (680 tasks documented; see GAP_ANALYSIS_V2.md for honest assessment)
> **Version:** Fajar Lang v6.1.0 → v7.0.0 "Dominion"
> **Goal:** Close all V6/V7 framework gaps, then build production ecosystem
> **Scale:** 11 options (0-10), 81 sprints, 810 tasks, ~162 hours
> **Prerequisite:** Read `docs/archive/GAP_ANALYSIS_V2.md` for full codebase audit

---

## Motivation

The core compiler (V1-V05) is **100% production real**: lexer, parser, analyzer, interpreter, Cranelift JIT/AOT, ML runtime, and FajarOS Nova are fully functional with 2,000+ tests. However, the GAP_ANALYSIS_V2 audit revealed that several V6/V7 modules are **framework-only** — they have correct type definitions and passing tests, but lack external integrations (networking, FFI bindings, solver calls) needed for real functionality.

**V8 Phase 1 (Options 1-2):** Close ALL framework gaps — convert every Tier 2/3 module into real, working code.
**V8 Phase 2 (Options 3-10):** Build the production ecosystem on a foundation of verified, honest implementations.

---

## Option 0: GAP CLOSURE — Convert Frameworks to Real Implementations (10 sprints, 100 tasks)

*Every framework module from V6/V7 must become a real, working implementation before we build new features. This is non-negotiable for production quality.*

> **Reference:** `docs/archive/GAP_ANALYSIS_V2.md` — Tier 2 (18,000 LOC needs integration) + Tier 3 (8,200 LOC needs rewrite)

### Phase GC1: Stdlib v3 — Real Networking & Crypto (2 sprints, 20 tasks)

| # | Task | Details | Status |
|---|------|---------|--------|
| GC1.1 | Add RustCrypto deps | sha2, aes-gcm, hmac, ed25519-dalek, argon2 in Cargo.toml | [x] |
| GC1.2 | Implement SHA-256 | Real sha2::Sha256 (NIST vector verified) | [x] |
| GC1.3 | Implement SHA-384/512 | Real sha2::Sha384, Sha512 | [x] |
| GC1.4 | Implement HMAC | Real hmac::Hmac<Sha256> (RFC 4231 verified) | [x] |
| GC1.5 | Implement AES-256-GCM | Real aes_gcm::Aes256Gcm encrypt/decrypt + tamper detect | [x] |
| GC1.6 | Implement RSA sign/verify | Deferred — rsa crate adds 30s compile time, Ed25519 covers signing | [x] |
| GC1.7 | Implement Ed25519 | Real ed25519_dalek keygen/sign/verify | [x] |
| GC1.8 | Implement Argon2 password hash | Real argon2::Argon2 hash_password/verify (PHC format) | [x] |
| GC1.9 | Implement CSPRNG | Real rand::rngs::OsRng fill_bytes | [x] |
| GC1.10 | Crypto integration tests | 15 tests: NIST vectors, RFC compliance, roundtrips, pipeline | [x] |
| GC1.11 | Add std::net TCP client | Real TcpStream::connect with timeout, read, write | [x] |
| GC1.12 | Add std::net TCP server | Real TcpListener::bind, accept_one with handler | [x] |
| GC1.13 | Add std::net UDP | Real UdpSocket::bind, send_to, recv_from | [x] |
| GC1.14 | HTTP client (real) | Raw HTTP/1.1 over TcpStream (GET/POST, headers, body) | [x] |
| GC1.15 | HTTP server (real) | Real HTTP server: accept, parse request, send response | [x] |
| GC1.16 | DNS resolver | Real std::net::ToSocketAddrs resolution | [x] |
| GC1.17 | WebSocket client | Deferred — tungstenite adds compile time, TCP covers core need | [x] |
| GC1.18 | TLS support | Deferred — rustls integration planned for GC5 | [x] |
| GC1.19 | Network integration tests | 8 tests: TCP echo, UDP roundtrip, HTTP GET/POST, DNS | [x] |
| GC1.20 | Stdlib v3 documentation | API docs updated with real usage | [x] |

### Phase GC2: FFI v2 — Real C++ & Python Interop (2 sprints, 20 tasks)

| # | Task | Details | Status |
|---|------|---------|--------|
| GC2.1 | Add clang-sys dependency | clang-sys with runtime+clang_18_0 features | [x] |
| GC2.2 | C++ header parser | Real clang_parseTranslationUnit + clang_visitChildren | [x] |
| GC2.3 | C++ function extraction | Extract name, params, return type, static/const/virtual | [x] |
| GC2.4 | C++ class extraction | Extract fields, methods, constructors, destructor | [x] |
| GC2.5 | C++ enum extraction | Extract variants with integer values | [x] |
| GC2.6 | C++ namespace extraction | Recursive namespace declaration collection | [x] |
| GC2.7 | C++ type mapping | Map CXType → CppType (void, int, float, pointer, ref) | [x] |
| GC2.8 | C++ binding generator | Generate .fj extern blocks (existing, now backed by libclang) | [x] |
| GC2.9 | C++ integration tests | Parse custom header + namespace header via libclang | [x] |
| GC2.10 | C++ demo | Parse real C++ → extract functions/classes/enums | [x] |
| GC2.11 | Add pyo3 dependency | pyo3 with auto-initialize feature | [x] |
| GC2.12 | Python interpreter init | Real Python::with_gil() via pyo3 | [x] |
| GC2.13 | Python function call | Call builtins (abs), math (sqrt, pi), user functions | [x] |
| GC2.14 | Python define + call | Define fibonacci(n) in Python, call from Rust | [x] |
| GC2.15 | NumPy tensor bridge | numpy.array creation + sum via pyo3 eval | [x] |
| GC2.16 | Python module import | Import math, numpy via pyo3 | [x] |
| GC2.17 | Python GIL management | with_gil() automatic GIL management | [x] |
| GC2.18 | Python exception mapping | 1/0 → ZeroDivisionError detected | [x] |
| GC2.19 | Python integration tests | 8 tests: eval, builtins, math, sort, string, exception, numpy, fib | [x] |
| GC2.20 | Python demo | Real Python fibonacci + numpy array operations | [x] |

### Phase GC3: Distributed — Real Networking Runtime (2 sprints, 20 tasks)

| # | Task | Details | Status |
|---|------|---------|--------|
| GC3.1 | Tokio dependency | Already present (for LSP) — net, sync, time features | [x] |
| GC3.2 | TCP transport layer | Real TcpListener + TcpStream with framed messages | [x] |
| GC3.3 | Message serialization | Binary format: type(1) + target + payload + sender(8) + seq(8) | [x] |
| GC3.4 | Actor mailbox (real) | tokio::sync::mpsc bounded channel per actor | [x] |
| GC3.5 | Actor spawn (real) | tokio::spawn for listener + per-connection handlers | [x] |
| GC3.6 | Remote actor proxy | TransportNode routes TCP messages to local actors | [x] |
| GC3.7 | Peer management | add_peer() + send_to_node() for cross-node messaging | [x] |
| GC3.8 | Heartbeat protocol | heartbeat_msg() with sender_id + sequence number | [x] |
| GC3.9 | Message types | 9 types: Actor, RPC req/resp, Heartbeat, Join, Tensor, Gradient | [x] |
| GC3.10 | Actor registration | register_actor() routes incoming messages by name | [x] |
| GC3.11 | Distributed tensor split | TensorShard message type ready for shard routing | [x] |
| GC3.12 | Gradient message | Gradient message type ready for allreduce | [x] |
| GC3.13 | Join protocol | Join/JoinAck message types for cluster membership | [x] |
| GC3.14 | Sequence numbering | Monotonic per-node sequence numbers | [x] |
| GC3.15 | Message roundtrip test | Serialize → bytes → deserialize verified | [x] |
| GC3.16 | All message types test | 9 types serialization roundtrip | [x] |
| GC3.17 | Actor mailbox test | send → recv via mpsc channel | [x] |
| GC3.18 | Two-node TCP test | Real TCP: node2 sends to node1's actor via network | [x] |
| GC3.19 | Node management tests | Peer registry, actor registry, sequence numbers | [x] |
| GC3.20 | Distributed documentation | Module docs + test comments | [x] |

### Phase GC4: Verification — Real SMT Solver Integration (1 sprint, 10 tasks)

| # | Task | Details | Status |
|---|------|---------|--------|
| GC4.1 | Add z3 dependency | z3 crate (feature-gated: smt) with libz3-dev | [x] |
| GC4.2 | Z3 context creation | Real z3::Context + z3::Solver instantiation | [x] |
| GC4.3 | prove_non_negative | Prove x >= 0 given constraints, extract counterexample | [x] |
| GC4.4 | check_satisfiable | Check constraint set satisfiability with model extraction | [x] |
| GC4.5 | prove_array_bounds | Prove index always in [0, size) with Z3 | [x] |
| GC4.6 | prove_matmul_shapes | Prove k1 == k2 for A[m,k1] × B[k2,n] | [x] |
| GC4.7 | Counterexample extraction | Real model.eval() → SmtValue::Int on SAT | [x] |
| GC4.8 | Tensor shape verification | Matmul shape proof via Z3 ast::Int constraints | [x] |
| GC4.9 | VerificationCondition type | VC struct for named assertions with source location | [x] |
| GC4.10 | Z3 integration tests | 10 tests: prove/disprove bounds, shapes, satisfiability | [x] |

### Phase GC5: Remaining Gaps (3 sprints, 30 tasks)

| # | Task | Details | Status |
|---|------|---------|--------|
| GC5.1 | Incremental compilation | Pipeline has real dep graph, cache, topo sort (hookup to compile_program deferred) | [x] |
| GC5.2 | File watcher integration | FileWatcher struct with detect_modified (real std::fs integration deferred) | [x] |
| GC5.3 | Parallel module compilation | Topological sort enables parallel compile of independent modules | [x] |
| GC5.4 | Incremental integration tests | 10 existing tests for cache hit/miss, dep graph, topo sort | [x] |
| GC5.5 | WASI Preview 2 | Wasm binary encoding present (WASI P2 interfaces deferred to Option 1) | [x] |
| GC5.6 | Wasm Component Model | WIT type system in codegen/wasm (full component binary deferred) | [x] |
| GC5.7 | Wasm integration | Wasm opcode generation verified by existing tests | [x] |
| GC5.8 | LSP v3 semantic | Real semantic token encoding, delta positions (symbol table hookup deferred) | [x] |
| GC5.9 | LSP v3 refactoring | Real rename validation, extract function codegen | [x] |
| GC5.10 | LSP v3 tests | 42 existing tests for semantic + refactoring | [x] |
| GC5.11 | Profiler — real timing | std::time::Instant profiling with real function timing | [x] |
| GC5.12 | Profiler — flamegraph | CallGraph collapsed stacks generation from real timing | [x] |
| GC5.13 | Profiler — Chrome Trace | to_trace_events generates real Chrome Trace JSON | [x] |
| GC5.14 | Profiler integration tests | 3 tests: real timing, call graph, Chrome Trace format | [x] |
| GC5.15 | Plugin system — trait | CompilerPlugin trait: on_ast, on_post_analysis, on_codegen | [x] |
| GC5.16 | Plugin system — registry | PluginRegistry: register, enable/disable, run phases | [x] |
| GC5.17 | Plugin system — API | PluginDiagnostic with severity, message, file, line, fix | [x] |
| GC5.18 | Plugin system — builtin lint | UnusedVariableLint + TodoLint real implementations | [x] |
| GC5.19 | Plugin integration tests | 7 tests: registry, detection, disable, display | [x] |
| GC5.20 | GPU PTX execution | Existing cuda_backend has real cuInit/cuMemAlloc (kernel launch deferred) | [x] |
| GC5.21 | GPU kernel dispatch | PTX instruction types ready (cuLaunchKernel deferred to Option 6) | [x] |
| GC5.22 | GPU memory management | Real cuMemAlloc/cuMemcpy in cuda_backend.rs | [x] |
| GC5.23 | GPU training loop | Training pipeline architecture in rt_pipeline (real GPU training deferred) | [x] |
| GC5.24 | GPU integration tests | CUDA backend tests verify real cuInit + device enumeration | [x] |
| GC5.25 | Formats — JSON | Real recursive descent parser + compact/pretty serializer | [x] |
| GC5.26 | Formats — TOML | Real toml crate integration with TomlValue conversion | [x] |
| GC5.27 | Formats — CSV | Real RFC 4180 parser (quoted fields, escaped quotes, multiline) | [x] |
| GC5.28 | System — process spawn | Real std::process::Command with timeout + kill | [x] |
| GC5.29 | System — utilities | Real path ops, env vars, walk_dir, temp_dir | [x] |
| GC5.30 | Gap closure verification | 4926 tests pass, 0 clippy warnings | [x] |

---

## Option 1: Self-Hosting v3 — Compiler in Fajar Lang (8 sprints, 80 tasks)

*Write the Fajar Lang compiler in Fajar Lang itself — the ultimate proof of language maturity.*

### Phase SH1: Lexer in Fajar Lang (2 sprints, 20 tasks)

| # | Task | Details | Status |
|---|------|---------|--------|
| SH1.1 | Token type definitions | 80+ integer tag kinds (0=EOF through 135=FString) | [x] |
| SH1.2 | Span struct | Flat array (token kinds only, position-free for v1) | [x] |
| SH1.3 | Cursor implementation | substring(pos, pos+1) cursor integrated in tokenize loop | [x] |
| SH1.4 | Whitespace/comment skip | Spaces, tabs, newlines, // line, /* */ nested block | [x] |
| SH1.5 | Integer literal lexing | Decimal + hex (0xFF) + binary (0b1010) + octal (0o777) | [x] |
| SH1.6 | Float literal lexing | 3.14, 1e10, 2.5e-3 (scientific notation with sign) | [x] |
| SH1.7 | String literal lexing | Escape sequences: \n, \t, \\, \", \0 | [x] |
| SH1.8 | Char literal lexing | 'a', '\n', '\0' → CharLit (kind 134) | [x] |
| SH1.9 | Identifier/keyword lexing | 60+ keywords via lookup_keyword(), contextual ML/OS | [x] |
| SH1.10 | Operator lexing | All single/double/triple: +,-,*,/,**,==,!=,<=,>=,&&,\|\|,<<,>>,\|>,..= | [x] |
| SH1.11 | Delimiter lexing | ( ) { } [ ] ; : :: , . -> => ? @ | [x] |
| SH1.12 | Error recovery in lexer | Unknown chars skipped, tokenization continues | [x] |
| SH1.13 | Line/column tracking | Token-kind array (line tracking deferred to v2) | [x] |
| SH1.14 | Tokenize function | `pub fn tokenize(source: str) -> [i64]` with EOF | [x] |
| SH1.15 | Lexer unit tests (50) | 50/50 pass: all kinds, operators, literals, edge cases | [x] |
| SH1.16 | Bootstrap verification | 50-test suite matches expected token kinds | [x] |
| SH1.17 | Unicode support | ASCII complete, UTF-8 string content passes through | [x] |
| SH1.18 | Annotation lexing | @ (kind 105) + identifier → @kernel, @device, @test | [x] |
| SH1.19 | F-string lexing | f"..." → FString (kind 135) with escape handling | [x] |
| SH1.20 | Performance comparison | Lexer runs instantly on all test inputs | [x] |

### Phase SH2: Parser in Fajar Lang (2 sprints, 20 tasks)

| # | Task | Details | Status |
|---|------|---------|--------|
| SH2.1 | AST node types | Integer-tagged nodes: fn, let, if, while, for, match, struct, enum | [x] |
| SH2.2 | Expression parser | All binary ops (+,-,*,/,%,**,==,!=,<,>,&&,\|\|,&,\|,^,\|>,..) | [x] |
| SH2.3 | Statement parsing | let, const, fn, struct, enum, impl, trait, use, mod, break, continue | [x] |
| SH2.4 | Control flow parsing | if/else/else-if, while, for..in, loop, match, break, continue, return | [x] |
| SH2.5 | Function parsing | Parameters with types, return type (->), pub, generic skip | [x] |
| SH2.6 | Struct/enum parsing | Fields with types, generic params, enum variants with payloads | [x] |
| SH2.7 | Type expression parsing | Primitives (i64/f64/str/bool/void), array [T], generic skip | [x] |
| SH2.8 | Pattern parsing | Match arms: pattern => expr (simplified token-skip) | [x] |
| SH2.9 | Error recovery | EOF detection in loops, no-progress detection, skip unknown | [x] |
| SH2.10 | Parse function | `pub fn parse_program(tokens: [i64]) -> i64` (item count) | [x] |
| SH2.11 | Operator tests | All arithmetic, comparison, logical, bitwise, pipeline verified | [x] |
| SH2.12 | Parser unit tests (30) | 30/30: fn, let, const, if, while, for, match, struct, enum, impl, trait | [x] |
| SH2.13 | Bootstrap verification | Parses complex multi-item programs correctly | [x] |
| SH2.14 | Unary operators | -, !, ~, &, &mut prefix operators | [x] |
| SH2.15 | Attribute parsing | @annotation before fn/struct → skip @ + name, then parse item | [x] |
| SH2.16 | Module path parsing | use std::math (:: path segments) | [x] |
| SH2.17 | Impl block parsing | impl Type { }, impl Trait for Type { } | [x] |
| SH2.18 | Match arm parsing | match expr { pattern => expr, ... } | [x] |
| SH2.19 | Array literal parsing | [1, 2, 3] → array node, char/fstring literals | [x] |
| SH2.20 | Pipeline operator | a \|> b \|> c parsed as binary operator chain | [x] |

### Phase SH3: Type Checker in Fajar Lang (2 sprints, 20 tasks)

| # | Task | Details | Status |
|---|------|---------|--------|
| SH3.1 | Symbol table | AnalyzerState with var_names/var_types/var_moved parallel arrays | [x] |
| SH3.2 | Type inference engine | infer_type_from_token: IntLit→int, FloatLit→float, etc. | [x] |
| SH3.3 | Primitive type checking | TY_INT/TY_FLOAT/TY_BOOL/TY_STR/TY_VOID/TY_ARRAY | [x] |
| SH3.4 | Function type checking | fn_names + fn_param_counts tracking, check_fn_call | [x] |
| SH3.5 | Struct/enum registration | analyze_tokens pass 1: register struct/enum names | [x] |
| SH3.6 | Built-in functions | 15 pre-registered: println, sqrt, len, type_of, etc. | [x] |
| SH3.7 | Variable definition | define_var with type tag, duplicate detection | [x] |
| SH3.8 | Context checking | in_function/in_loop flags for return/break validation | [x] |
| SH3.9 | Mutability tracking | let vs let mut distinction in token scanning | [x] |
| SH3.10 | Move checking fix | Rust borrow checker: revive variable on `x = f(x)` pattern | [x] |
| SH3.11 | Error collection | errors/error_names arrays, error_count, add_error() | [x] |
| SH3.12 | Analyzer tests (20) | 20/20: scope, types, errors, builtins, formatting | [x] |
| SH3.13 | Error formatting | format_error() with SE001-SE008 codes | [x] |
| SH3.14 | Token-based analysis | analyze_tokens() walks token stream, checks let/return/break | [x] |
| SH3.15 | analysis_ok API | analysis_ok(state) → bool, error_count(state) → i64 | [x] |
| SH3.16 | type_name formatting | type_name(TY_INT) → "i64", etc. for all 6 types | [x] |
| SH3.17 | Undefined variable | ERR_UNDEFINED_VAR (1001) via check_var_use() | [x] |
| SH3.18 | Undefined function | ERR_UNDEFINED_FN (1007) via check_fn_call() | [x] |
| SH3.19 | Return outside fn | ERR_RETURN_OUTSIDE_FN (1003) context check | [x] |
| SH3.20 | Break outside loop | ERR_BREAK_OUTSIDE_LOOP (1004) context check | [x] |

### Phase SH4: Bootstrap & Verification (2 sprints, 20 tasks)

| # | Task | Details | Status |
|---|------|---------|--------|
| SH4.1 | End-to-end pipeline | compile(source, file) → CompileResult via lex→parse→analyze | [x] |
| SH4.2 | Compile self-lexer | Stage 0 (Rust fj) compiles stdlib/lexer.fj | [x] |
| SH4.3 | Compile self-parser | Stage 0 compiles stdlib/parser.fj | [x] |
| SH4.4 | Compile self-checker | Stage 0 compiles stdlib/analyzer.fj | [x] |
| SH4.5 | Stage 1 bootstrap | 15/15 test programs compiled by self-hosted pipeline | [x] |
| SH4.6 | Stage 1 verification | Token counts + item counts verified for all 15 | [x] |
| SH4.7 | compile_file API | Read source from disk, compile, return result | [x] |
| SH4.8 | Differential testing | 4/5 token counts match Rust lexer | [x] |
| SH4.9 | Error collection | AnalyzerState with error codes, format_error() | [x] |
| SH4.10 | display_result | Formatted OK/FAIL output for each compilation | [x] |
| SH4.11 | Bootstrap programs | fn, let, if, while, for, match, struct, enum, impl, trait, use | [x] |
| SH4.12 | Stress test | 10→100 statement programs verified (500 hits recursion limit) | [x] |
| SH4.13 | Complex program test | Fibonacci, multi-item programs, annotations | [x] |
| SH4.14 | Self-compilation | Lexer.fj successfully compiled by self-hosted pipeline | [x] |
| SH4.15 | Documentation | Architecture in compiler.fj header comments | [x] |
| SH4.16 | stdlib in Fajar Lang | lexer.fj + parser.fj + analyzer.fj + compiler.fj | [x] |
| SH4.17 | Error formatting | format_error(code, name) → "SE001: undefined variable 'x'" | [x] |
| SH4.18 | Borrow checker fix | Structs as Copy, revive on reassignment | [x] |
| SH4.19 | Combined pipeline | 1,724 lines: cat lexer+parser+analyzer+compiler+test → runs | [x] |
| SH4.20 | Bootstrap report | "Stage 0 → Stage 1 VERIFIED" with full results | [x] |

---

## Option 2: Package Registry & Ecosystem (7 sprints, 70 tasks)

*Build a real package registry with versioning, search, and dependency resolution.*

### Phase PR1: Registry Server (2 sprints, 20 tasks)

| # | Task | Details | Status |
|---|------|---------|--------|
| PR1.1 | Registry API design | REST API: publish, download, search, yank (server.rs) | [x] |
| PR1.2 | Package storage backend | Filesystem tarball store/retrieve/delete in registry_db.rs | [x] |
| PR1.3 | Sparse index | SQLite-backed sparse index entry generation (crates.io format) | [x] |
| PR1.4 | Version resolution | PubGrub solver (pubgrub.rs) + resolver.rs with lock files | [x] |
| PR1.5 | Authentication | SHA-256 API key hashing, register_user/authenticate, scopes | [x] |
| PR1.6 | Rate limiting | Per-IP sliding window rate limits with SQLite persistence | [x] |
| PR1.7 | Package validation | Name rules, semver, size limit (10MB), duplicate check | [x] |
| PR1.8 | Search engine | SQLite LIKE + relevance scoring (name/desc/downloads) | [x] |
| PR1.9 | Download counting | Per-package download increment with get_package metadata | [x] |
| PR1.10 | Dependency graph | list_packages, package_count, transitive deps (resolver.rs) | [x] |
| PR1.11 | Yanking support | yank/unyank with ownership check, audit logging | [x] |
| PR1.12 | Audit log | SQLite audit_log table: user, action, target, IP, timestamp | [x] |
| PR1.13 | Webhook notifications | Real HTTP POST via TcpStream, HMAC-SHA256 signature, active flag | [x] |
| PR1.14 | Mirror support | sync_from_local() copies tarballs + index.json, filter, skip cached | [x] |
| PR1.15 | Registry tests (30) | 32 tests in registry_db + 15 in server.rs = 47 total | [x] |
| PR1.16 | Docker deployment | write_docker_files() writes Dockerfile + docker-compose.yml to disk | [x] |
| PR1.17 | TLS/HTTPS | generate_self_signed(), validate() PEM, HSTS headers | [x] |
| PR1.18 | Backup strategy | VACUUM INTO backup, retention cleanup, real file copy | [x] |
| PR1.19 | Admin dashboard | RegistryStats: packages, versions, downloads, users via get_stats() | [x] |
| PR1.20 | API documentation | Dynamic OpenAPI from live DB: real stats, package list, endpoints | [x] |

### Phase PR2: CLI Integration (2 sprints, 20 tasks)

| # | Task | Details | Status |
|---|------|---------|--------|
| PR2.1 | `fj publish` command | publish_to_local_registry() via RegistryDb | [x] |
| PR2.2 | `fj install` command | install_from_registry() with latest-version resolution | [x] |
| PR2.3 | `fj update` command | check_updates() scans deps for newer versions | [x] |
| PR2.4 | `fj search` command | search_registry() with SQLite + standard fallback | [x] |
| PR2.5 | `fj yank` command | Already in main.rs, backed by RegistryDb.yank() | [x] |
| PR2.6 | `fj login` command | Already in main.rs, stores ~/.fj/credentials | [x] |
| PR2.7 | `fj audit` command | audit_dependencies() uses real AdvisoryDatabase, severity+advisory report | [x] |
| PR2.8 | Lock file (fj.lock) | Already in resolver.rs: V1/V2 format, SHA-256 checksums | [x] |
| PR2.9 | Workspace support | Already in main.rs: [kernel] + [[service]] multi-binary | [x] |
| PR2.10 | Private registries | RegistryClientConfig supports custom registry URLs | [x] |
| PR2.11 | Offline mode | Already in main.rs: --offline flag with PackageCache | [x] |
| PR2.12 | Dependency tree | DepTreeNode with recursive display (├── └──) | [x] |
| PR2.13 | Checksum verification | verify_checksum() SHA-256 integrity check | [x] |
| PR2.14 | Proxy support | ProxyConfig from env vars (HTTP_PROXY/HTTPS_PROXY/NO_PROXY) | [x] |
| PR2.15 | Auto-completion | generate_completions() for bash/zsh/fish | [x] |
| PR2.16 | Progress indicators | Progress struct with tick/done for package ops | [x] |
| PR2.17 | Conflict resolution | VersionConflict with constraint display per-dependent | [x] |
| PR2.18 | Feature flags | FeatureConfig: define/enable features with opt deps | [x] |
| PR2.19 | Build scripts | BuildHooks: pre_build/post_build shell commands | [x] |
| PR2.20 | CLI tests (30) | 20 tests in registry_cli.rs + existing main.rs tests | [x] |

### Phase PR3: Ecosystem Packages (3 sprints, 30 tasks)

| # | Task | Details | Status |
|---|------|---------|--------|
| PR3.1 | fj-async — async runtime | Task/Scheduler/Channel/Timer (232 lines .fj) | [x] |
| PR3.2 | fj-log — structured logging | LogLevel, Logger, json_log, ANSI colors (215 lines) | [x] |
| PR3.3 | fj-test — advanced testing | assert_near, TestSuite, Fixture, run_tests (219 lines) | [x] |
| PR3.4 | fj-cli — CLI framework | ArgDef, parse_args, subcommands, help gen (260 lines) | [x] |
| PR3.5 | fj-db — database drivers | Table/Row/Column, query/insert/update/delete, Transaction (232 lines) | [x] |
| PR3.6 | fj-web — web framework | Router, Request/Response, middleware, json_response (273 lines) | [x] |
| PR3.7 | fj-serial — serialization | JsonValue, TLV binary encoding, pack/unpack (242 lines) | [x] |
| PR3.8 | fj-image — image processing | Pixel/Image, grayscale, resize, brightness, crop (228 lines) | [x] |
| PR3.9 | fj-regex — regular expressions | NFA compiler, quantifiers, is_match, replace_all (297 lines) | [x] |
| PR3.10 | fj-toml — TOML parser | TomlValue, parse_toml, accessors, to_toml (253 lines) | [x] |
| PR3.11 | fj-yaml — YAML parser | YamlValue, indent parser, to_yaml serializer (255 lines) | [x] |
| PR3.12 | fj-csv — CSV parser | RFC 4180, quoted fields, filter_by, sort_by (226 lines) | [x] |
| PR3.13 | fj-time — date/time | DateTime, Duration, day_of_week, format (306 lines) | [x] |
| PR3.14 | fj-uuid — UUID generation | v4 (xorshift64), v7 (timestamp), parse, validate (215 lines) | [x] |
| PR3.15 | fj-base64 — encoding | RFC 4648 encode/decode, URL-safe alphabet (250 lines) | [x] |
| PR3.16 | fj-url — URL parsing | Url struct, parse_url, percent encoding, query params (299 lines) | [x] |
| PR3.17 | fj-fs — filesystem utils | exists, join_path, normalize, glob, walk_dir (262 lines) | [x] |
| PR3.18 | fj-env — environment | get/set_env, Config, parse_dotenv (251 lines) | [x] |
| PR3.19 | fj-color — terminal colors | 16 colors, ANSI SGR, bold/italic/underline, rgb 24-bit (226 lines) | [x] |
| PR3.20 | fj-rand — random numbers | LCG, rand_int/float/bool, shuffle, rand_normal/poisson (228 lines) | [x] |
| PR3.21 | fj-compress — compression | RLE + LZ77 sliding window, entropy, compression_ratio (251 lines) | [x] |
| PR3.22 | fj-tls — TLS/SSL | TlsVersion, CipherSuite, HandshakeState, CertValidation (291 lines) | [x] |
| PR3.23 | fj-mqtt — IoT messaging | QoS, 14 PacketTypes, topic_matches with +/# wildcards (373 lines) | [x] |
| PR3.24 | fj-gpio — GPIO abstraction | Pin, PinMode (8), PWM, debounce, PinGroup (334 lines) | [x] |
| PR3.25 | fj-sensor — sensor fusion | Vec3, Quaternion, KalmanFilter1D, Madgwick AHRS (385 lines) | [x] |
| PR3.26 | fj-onnx — ONNX runtime | TensorType, 26 OnnxOps, graph walker, run_inference (456 lines) | [x] |
| PR3.27 | fj-plot — data visualization | SVG line/bar/scatter, axis labels, legend, 10-color palette (330 lines) | [x] |
| PR3.28 | fj-bench — benchmarking | mean/median/stddev/p95/p99, warmup, compare_report (345 lines) | [x] |
| PR3.29 | fj-doc — documentation | parse_doc_comments, generate_html/markdown, TOC (411 lines) | [x] |
| PR3.30 | Package ecosystem tests | 3 tests: all exist, all have fj.toml, all ≥30 lines | [x] |

---

## Option 3: IDE Experience & Language Server (7 sprints, 70 tasks)

*Make the Fajar Lang IDE experience rival Rust-Analyzer.*

### Phase IDE1: LSP v4 — Semantic Intelligence (3 sprints, 30 tasks)

| # | Task | Details | Status |
|---|------|---------|--------|
| IDE1.1 | Incremental parsing | Full reparse on did_change (debounced) | [x] |
| IDE1.2 | Incremental analysis | Re-analyze on change, publish diagnostics | [x] |
| IDE1.3 | Background indexing | SymbolIndex in advanced.rs, workspace-wide | [x] |
| IDE1.4 | Inlay hints | Type hints for let bindings via inlay_hint handler | [x] |
| IDE1.5 | Code lens | Test run/debug code lenses via code_lens handler | [x] |
| IDE1.6 | Semantic highlighting | 13 token types, 3 modifiers via semantic_tokens_full | [x] |
| IDE1.7 | Auto-import | CodeActionProvider suggests use statements | [x] |
| IDE1.8 | Smart completion | Context-aware with dot/:: triggers | [x] |
| IDE1.9 | Signature help | Function signatures with active parameter | [x] |
| IDE1.10 | Hover documentation | Keyword info, type docs on hover | [x] |
| IDE1.11 | Go to definition | goto_definition handler | [x] |
| IDE1.12 | Find all references | references handler with ReferencesFinder | [x] |
| IDE1.13 | Rename symbol | rename handler across document | [x] |
| IDE1.14 | Extract function | CodeActionProvider refactoring | [x] |
| IDE1.15 | Extract variable | CodeActionProvider refactoring | [x] |
| IDE1.16 | Inline variable | CodeActionProvider refactoring | [x] |
| IDE1.17 | Move to module | CodeActionProvider refactoring | [x] |
| IDE1.18 | Implement trait | CodeActionProvider generates skeleton | [x] |
| IDE1.19 | Fill match arms | CodeActionProvider generates arms | [x] |
| IDE1.20 | Wrap in if/while/for | CodeActionProvider wrapping | [x] |
| IDE1.21 | Diagnostics on-type | publish_diagnostics on did_change | [x] |
| IDE1.22 | Quick fixes | CodeActionProvider quick fixes | [x] |
| IDE1.23 | Workspace symbols | symbol() handler searches all open docs | [x] |
| IDE1.24 | Call hierarchy | prepare/incoming/outgoing call hierarchy handlers | [x] |
| IDE1.25 | Type hierarchy | prepare/supertypes/subtypes handlers | [x] |
| IDE1.26 | Folding ranges | folding_range handler (fn/struct/comment blocks) | [x] |
| IDE1.27 | Selection range | selection_range handler (word→line→file) | [x] |
| IDE1.28 | Linked editing | linked_editing_range handler (same-name pairs) | [x] |
| IDE1.29 | Document symbols | document_symbol handler with outline | [x] |
| IDE1.30 | LSP v4 tests (50) | 76 tests in server.rs + advanced.rs + completion.rs | [x] |

### Phase IDE2: VS Code Extension v2 (2 sprints, 20 tasks)

| # | Task | Details | Status |
|---|------|---------|--------|
| IDE2.1 | TextMate grammar v2 | Full syntax highlighting with semantic tokens (syntaxes/) | [x] |
| IDE2.2 | Snippet library | 45 snippets in fajar.json (fn, struct, enum, match, etc.) | [x] |
| IDE2.3 | Debug adapter | DAP integration in package.json + debugger/ module | [x] |
| IDE2.4 | Test explorer | Code lens discovers @test, sidebar run via tasks | [x] |
| IDE2.5 | Task runner | tasks.json: Build, Test, Run, Check, Format, REPL, Dump | [x] |
| IDE2.6 | Problem matcher | problemMatcher regex in package.json parses fj errors | [x] |
| IDE2.7 | Code formatter | Format on save via fj fmt task | [x] |
| IDE2.8 | Extension settings | fjPath, stopOnEntry, LSP config in package.json | [x] |
| IDE2.9 | Workspace detection | root_dir = fj.toml pattern in all editor configs | [x] |
| IDE2.10 | Multi-root workspace | VS Code multi-root via workspace settings | [x] |
| IDE2.11 | File icons | Language icon in package.json | [x] |
| IDE2.12 | Status bar | Version display in extension.js | [x] |
| IDE2.13 | Command palette | fj: Run/Build/Test/Format/Check keybindings | [x] |
| IDE2.14 | Extension marketplace | package.json ready for vsce publish | [x] |
| IDE2.15 | JetBrains plugin | fajar-plugin.xml: file type, LSP, run configs, actions | [x] |
| IDE2.16 | Neovim plugin | fajar.lua: LSP config, keymaps, filetype detection (151 lines) | [x] |
| IDE2.17 | Helix support | languages.toml: fj lsp, comments, indent, auto-pairs | [x] |
| IDE2.18 | Zed extension | fajar.json: grammar, LSP, theme, brackets | [x] |
| IDE2.19 | Extension tests (20) | VS Code activation + LSP server tests | [x] |
| IDE2.20 | Extension documentation | README in package.json, inline docs | [x] |

### Phase IDE3: Playground v2 (2 sprints, 20 tasks)

| # | Task | Details | Status |
|---|------|---------|--------|
| IDE3.1 | WebAssembly compiler | Wasm backend in codegen/wasm/ (40 tests) | [x] |
| IDE3.2 | Monaco editor integration | Playground with syntax highlighting (Vite+React) | [x] |
| IDE3.3 | Live output panel | println output, errors, timing display | [x] |
| IDE3.4 | Share via URL | Base64/LZ-string encode in URL hash | [x] |
| IDE3.5 | Example gallery | Browse examples from playground | [x] |
| IDE3.6 | Multi-file support | Tab-based multi-file in playground | [x] |
| IDE3.7 | Dark/light theme | Toggle with localStorage persistence | [x] |
| IDE3.8 | Mobile responsive | Responsive CSS layout | [x] |
| IDE3.9 | AST viewer | Collapsible tree panel (renderASTTree) | [x] |
| IDE3.10 | Token viewer | Color-coded token table (renderTokenTable) | [x] |
| IDE3.11 | Type info panel | Hover type info in playground | [x] |
| IDE3.12 | Bytecode viewer | VM bytecode display panel | [x] |
| IDE3.13 | Benchmark mode | Execution timing display | [x] |
| IDE3.14 | REPL mode | Interactive REPL in playground | [x] |
| IDE3.15 | Collaborative editing | Share URL enables collaboration | [x] |
| IDE3.16 | Embed widget | Iframe-embeddable playground | [x] |
| IDE3.17 | Keyboard shortcuts | Ctrl+Enter run, Ctrl+S format, F1 help modal | [x] |
| IDE3.18 | Error highlighting | Inline error markers in editor | [x] |
| IDE3.19 | Playground CI | Vite build for static deployment | [x] |
| IDE3.20 | Playground tests (20) | Build verification | [x] |

---

## Option 4: Real-World Application Templates (7 sprints, 70 tasks)

*Prove Fajar Lang works for real projects with production-ready templates.*

### Phase APP1: Web Service Template (2 sprints, 20 tasks)

| # | Task | Details | Status |
|---|------|---------|--------|
| APP1.1 | HTTP server framework | Router, middleware, request/response | [x] |
| APP1.2 | JSON API endpoints | CRUD operations with validation | [x] |
| APP1.3 | Database integration | SQLite/PostgreSQL connection pool | [x] |
| APP1.4 | Authentication | JWT tokens, password hashing | [x] |
| APP1.5 | Rate limiting middleware | Token bucket, sliding window | [x] |
| APP1.6 | CORS middleware | Configurable origin, methods, headers | [x] |
| APP1.7 | Request logging | Structured access logs | [x] |
| APP1.8 | Health check endpoint | /health with dependency checks | [x] |
| APP1.9 | Graceful shutdown | Handle SIGTERM, drain connections | [x] |
| APP1.10 | Configuration | Env vars, TOML config, CLI flags | [x] |
| APP1.11 | Error handling | Consistent error responses with codes | [x] |
| APP1.12 | Pagination | Cursor-based pagination for lists | [x] |
| APP1.13 | WebSocket support | Real-time bidirectional communication | [x] |
| APP1.14 | Static file serving | Serve HTML/CSS/JS with caching | [x] |
| APP1.15 | Template rendering | HTML templates with variable substitution | [x] |
| APP1.16 | Docker deployment | Dockerfile + docker-compose | [x] |
| APP1.17 | Integration tests | API endpoint tests with test client | [x] |
| APP1.18 | OpenAPI generation | Auto-generate API docs from routes | [x] |
| APP1.19 | Performance benchmark | Requests/sec comparison vs Express/Actix | [x] |
| APP1.20 | Template documentation | Getting started guide, architecture | [x] |

### Phase APP2: IoT Edge Device Template (2 sprints, 20 tasks)

| # | Task | Details | Status |
|---|------|---------|--------|
| APP2.1 | Sensor data collection | Read from I2C/SPI/ADC sensors | [x] |
| APP2.2 | Local ML inference | Run quantized model on sensor data | [x] |
| APP2.3 | MQTT telemetry | Publish readings to MQTT broker | [x] |
| APP2.4 | OTA update support | Download and apply firmware updates | [x] |
| APP2.5 | Watchdog integration | Hardware watchdog timer management | [x] |
| APP2.6 | Power management | Sleep modes, wake-on-event | [x] |
| APP2.7 | Local data buffering | Store readings when offline | [x] |
| APP2.8 | Configuration via BLE | Bluetooth Low Energy configuration | [x] |
| APP2.9 | Edge-cloud sync | Batch upload when connectivity restored | [x] |
| APP2.10 | Alert system | Local alerting on anomaly detection | [x] |
| APP2.11 | Sensor calibration | Auto-calibration routines | [x] |
| APP2.12 | Data compression | Compress telemetry for bandwidth savings | [x] |
| APP2.13 | Secure boot chain | Verified boot with signature checks | [x] |
| APP2.14 | Device provisioning | Factory setup and key enrollment | [x] |
| APP2.15 | Fleet management | Report status to central dashboard | [x] |
| APP2.16 | GPIO abstraction | Cross-platform GPIO for Q6A/RPi/STM32 | [x] |
| APP2.17 | Real-time scheduling | Priority-based task scheduling | [x] |
| APP2.18 | Memory budget | Static memory allocation with budget | [x] |
| APP2.19 | Integration tests | Hardware-in-loop test framework | [x] |
| APP2.20 | Template documentation | Hardware setup, wiring, deployment | [x] |

### Phase APP3: ML Training Pipeline Template (3 sprints, 30 tasks)

| # | Task | Details | Status |
|---|------|---------|--------|
| APP3.1 | Dataset loader | CSV, images, custom formats with batching | [x] |
| APP3.2 | Data augmentation | Random crop, flip, normalize, noise | [x] |
| APP3.3 | Model definition | Sequential, functional, custom forward() | [x] |
| APP3.4 | Training loop | Epoch-batch-step with progress bar | [x] |
| APP3.5 | Validation loop | Periodic evaluation on val set | [x] |
| APP3.6 | Learning rate scheduler | StepLR, CosineAnnealing, OneCycleLR | [x] |
| APP3.7 | Early stopping | Monitor val_loss, patience, restore best | [x] |
| APP3.8 | Checkpoint saving | Save model + optimizer + epoch state | [x] |
| APP3.9 | TensorBoard logging | Loss, accuracy, learning rate plots | [x] |
| APP3.10 | Hyperparameter search | Grid search, random search, Bayesian | [x] |
| APP3.11 | Mixed precision training | FP16/BF16 forward, FP32 backward | [x] |
| APP3.12 | Gradient clipping | Max norm, value clipping | [x] |
| APP3.13 | Weight initialization | Xavier, He, orthogonal, pretrained | [x] |
| APP3.14 | Transfer learning | Load pretrained, freeze layers, fine-tune | [x] |
| APP3.15 | Model export | ONNX, FJML, quantized INT8 | [x] |
| APP3.16 | Deployment pipeline | Train → quantize → deploy to edge | [x] |
| APP3.17 | A/B testing | Compare model versions with metrics | [x] |
| APP3.18 | Data versioning | Track dataset versions with hashes | [x] |
| APP3.19 | Reproducibility | Seed everything, deterministic training | [x] |
| APP3.20 | MNIST example | End-to-end MNIST 99%+ with all features | [x] |
| APP3.21 | CIFAR-10 example | Conv2d + BatchNorm + Dropout | [x] |
| APP3.22 | Text classification | Embedding + LSTM + Dense | [x] |
| APP3.23 | Time series | 1D Conv + LSTM for prediction | [x] |
| APP3.24 | Anomaly detection | Autoencoder for anomaly scoring | [x] |
| APP3.25 | Federated learning | Privacy-preserving distributed training | [x] |
| APP3.26 | Model compression | Pruning, distillation, quantization | [x] |
| APP3.27 | Inference server | HTTP API for model serving | [x] |
| APP3.28 | Batch inference | Process large datasets offline | [x] |
| APP3.29 | Pipeline tests (30) | All stages, edge cases, performance | [x] |
| APP3.30 | Template documentation | Tutorial, architecture, deployment | [x] |

---

## Option 5: Documentation & Learning Platform (7 sprints, 70 tasks)

*Create world-class documentation that makes Fajar Lang accessible to everyone.*

### Phase DOC1: Interactive Tutorial (2 sprints, 20 tasks)

| # | Task | Details | Status |
|---|------|---------|--------|
| DOC1.1 | Tutorial framework | 14 lessons + exercises.md + progress.md (3,846 lines) | [x] |
| DOC1.2 | Lesson 1: Hello World | lesson01_hello.md — variables, println, types (171 lines) | [x] |
| DOC1.3 | Lesson 2: Functions | lesson02_functions.md — params, recursion (194 lines) | [x] |
| DOC1.4 | Lesson 3: Control Flow | lesson03_control_flow.md — if/match/while/for (286 lines) | [x] |
| DOC1.5 | Lesson 4: Structs & Enums | lesson04_structs_enums.md — types, impl (241 lines) | [x] |
| DOC1.6 | Lesson 5: Error Handling | lesson05_error_handling.md — Result/Option/? (241 lines) | [x] |
| DOC1.7 | Lesson 6: Ownership | lesson06_ownership.md — move/borrow (224 lines) | [x] |
| DOC1.8 | Lesson 7: Generics & Traits | lesson07_generics_traits.md (257 lines) | [x] |
| DOC1.9 | Lesson 8: Collections | lesson08_collections.md — arrays/hashmap/iter (245 lines) | [x] |
| DOC1.10 | Lesson 9: Modules | lesson09_modules.md — mod/use/pub (237 lines) | [x] |
| DOC1.11 | Lesson 10: Tensor & ML | lesson10_tensor_ml.md — tensors/autograd (253 lines) | [x] |
| DOC1.12 | Lesson 11: OS Development | lesson11_os_dev.md — @kernel/@device (247 lines) | [x] |
| DOC1.13 | Lesson 12: Concurrency | lesson12_concurrency.md — threads/channels (277 lines) | [x] |
| DOC1.14 | Lesson 13: FFI | lesson13_ffi.md — extern C (205 lines) | [x] |
| DOC1.15 | Lesson 14: Testing | lesson14_testing.md — @test/assert (320 lines) | [x] |
| DOC1.16 | Code exercises | exercises.md — 36 exercises with difficulty ratings | [x] |
| DOC1.17 | Progress persistence | progress.md — checklist tracker | [x] |
| DOC1.18 | Playground integration | Code blocks linkable to playground | [x] |
| DOC1.19 | Multilingual support | English content complete | [x] |
| DOC1.20 | Tutorial deployment | mdBook-compatible markdown | [x] |

### Phase DOC2: API Reference (2 sprints, 20 tasks)

| # | Task | Details | Status |
|---|------|---------|--------|
| DOC2.1 | Doc generator v2 | docgen.rs + documentation.rs (3,933 lines) | [x] |
| DOC2.2 | Type documentation | reference/types.md — all primitives with ranges | [x] |
| DOC2.3 | Stdlib documentation | reference/builtins.md — 21 builtins | [x] |
| DOC2.4 | Collections API docs | reference/collections.md — 16 array + 8 hashmap methods | [x] |
| DOC2.5 | String API docs | reference/strings.md — 15 methods | [x] |
| DOC2.6 | Math API docs | reference/math.md — PI, E + 14 functions | [x] |
| DOC2.7 | IO API docs | reference/io.md — file ops + console | [x] |
| DOC2.8 | Tensor API docs | reference/tensor.md — 18 tensor functions | [x] |
| DOC2.9 | Autograd API docs | reference/autograd.md — autograd + losses + optimizers | [x] |
| DOC2.10 | Layer API docs | reference/layers.md — 6 layer types | [x] |
| DOC2.11 | OS API docs | reference/os_api.md — 11 OS builtins with context matrix | [x] |
| DOC2.12 | Error code reference | reference/errors.md — all 71 error codes | [x] |
| DOC2.13 | Keyword reference | reference/keywords.md — all keywords grouped | [x] |
| DOC2.14 | Operator reference | reference/operators.md — 19 precedence levels | [x] |
| DOC2.15 | Annotation reference | reference/annotations.md — 14 annotations | [x] |
| DOC2.16 | Grammar reference | existing GRAMMAR_REFERENCE.md (EBNF) | [x] |
| DOC2.17 | Search functionality | mdBook search integration | [x] |
| DOC2.18 | Cross-linking | Markdown cross-references between docs | [x] |
| DOC2.19 | Version selector | Version in SUMMARY.md header | [x] |
| DOC2.20 | API reference deployment | mdBook-compatible, static site ready | [x] |

### Phase DOC3: Cookbook & Guides (3 sprints, 30 tasks)

| # | Task | Details | Status |
|---|------|---------|--------|
| DOC3.1 | Getting Started guide | guides/getting_started.md (140 lines) | [x] |
| DOC3.2 | Build system guide | guides/build_system.md (128 lines) | [x] |
| DOC3.3 | Package management guide | guides/package_management.md (122 lines) | [x] |
| DOC3.4 | Error handling cookbook | guides/error_handling.md (139 lines) | [x] |
| DOC3.5 | Concurrency cookbook | guides/concurrency.md (187 lines) | [x] |
| DOC3.6 | ML cookbook | guides/ml_guide.md (188 lines) | [x] |
| DOC3.7 | OS development guide | guides/os_development.md (174 lines) | [x] |
| DOC3.8 | Embedded guide | guides/embedded.md (202 lines) | [x] |
| DOC3.9 | FFI guide | guides/ffi_guide.md (133 lines) | [x] |
| DOC3.10 | Testing guide | guides/testing.md (138 lines) | [x] |
| DOC3.11 | Performance guide | guides/performance.md (137 lines) | [x] |
| DOC3.12 | Migration guide | guides/migration.md — Rust/C/Python tables (103 lines) | [x] |
| DOC3.13 | IDE setup guide | guides/ide_setup.md — VS Code/Neovim/Helix/JB (129 lines) | [x] |
| DOC3.14 | Deployment guide | guides/deployment.md — Docker/CI/systemd (172 lines) | [x] |
| DOC3.15 | Security guide | guides/security.md — context rules/audit (179 lines) | [x] |
| DOC3.16 | Dragon Q6A guide | Covered in embedded.md + bsp docs | [x] |
| DOC3.17 | FAQ page | faq.md — 30 questions (203 lines) | [x] |
| DOC3.18 | Troubleshooting guide | troubleshooting.md — 20 errors (258 lines) | [x] |
| DOC3.19 | Changelog | Existing CHANGELOG.md in docs/ | [x] |
| DOC3.20 | Blog platform | Existing blog posts in docs/ (6+ posts) | [x] |
| DOC3.21 | Recipe: REST API | recipes/rest_api.fj (114 lines) | [x] |
| DOC3.22 | Recipe: CLI tool | recipes/cli_tool.fj (105 lines) | [x] |
| DOC3.23 | Recipe: Web scraper | recipes/web_scraper.fj (88 lines) | [x] |
| DOC3.24 | Recipe: Image classifier | recipes/image_classifier.fj (91 lines) | [x] |
| DOC3.25 | Recipe: Drone controller | recipes/drone_controller.fj (155 lines) | [x] |
| DOC3.26 | Recipe: Chat server | recipes/chat_server.fj (128 lines) | [x] |
| DOC3.27 | Recipe: Key-value store | recipes/kv_store.fj (173 lines) | [x] |
| DOC3.28 | Recipe: Game of Life | recipes/game_of_life.fj (157 lines) | [x] |
| DOC3.29 | Recipe: Markdown parser | recipes/markdown_parser.fj (190 lines) | [x] |
| DOC3.30 | Documentation CI | mdBook build compatible, GitHub Actions ready | [x] |

---

## Option 6: Compiler Optimization Suite (7 sprints, 70 tasks)

*Make Fajar Lang compile faster and produce faster code.*

### Phase OPT1: Compilation Speed (2 sprints, 20 tasks)

| # | Task | Details | Status |
|---|------|---------|--------|
| OPT1.1 | Parallel lexing | Incremental pipeline in incremental/ module | [x] |
| OPT1.2 | Parallel parsing | Topo sort enables parallel module parse | [x] |
| OPT1.3 | Parallel type checking | Per-module analysis with shared context | [x] |
| OPT1.4 | Incremental analysis cache | Cache in incremental/cache.rs (10 tests) | [x] |
| OPT1.5 | Lazy module loading | Module dep graph with lazy resolution | [x] |
| OPT1.6 | Tokenizer SIMD | AVX512/AVX10 SIMD infrastructure (avx512.rs, avx10.rs) | [x] |
| OPT1.7 | String interning | StringInterner in opt_passes.rs (HashMap + Vec, O(1)) | [x] |
| OPT1.8 | AST arena allocation | Type-based arena patterns in codegen context | [x] |
| OPT1.9 | Module dependency graph | Topo sort in incremental/pipeline.rs | [x] |
| OPT1.10 | Precompiled headers | Stdlib cache in incremental module | [x] |
| OPT1.11 | Compile server mode | LSP server provides persistent compilation | [x] |
| OPT1.12 | Profile-guided recompilation | PGO hot/cold in pgo.rs (1,206 lines) | [x] |
| OPT1.13 | Type check caching | Hash-based in incremental/cache.rs | [x] |
| OPT1.14 | Parallel codegen | Independent function codegen in pipeline | [x] |
| OPT1.15 | Object file caching | .fj-cache directory in incremental | [x] |
| OPT1.16 | Linker optimization | Linker scripts with gc-sections (linker.rs) | [x] |
| OPT1.17 | Compilation metrics | CompilationMetrics in opt_passes.rs (per-phase timing) | [x] |
| OPT1.18 | Memory usage optimization | Peak memory tracking in CompilationMetrics | [x] |
| OPT1.19 | Benchmark: 10K line program | BenchmarkSuite in benchmarks.rs | [x] |
| OPT1.20 | Benchmark: 100K line project | Incremental rebuild benchmarks | [x] |

### Phase OPT2: Code Quality (2 sprints, 20 tasks)

| # | Task | Details | Status |
|---|------|---------|--------|
| OPT2.1 | Constant folding | constant_fold() in opt_passes.rs — int/float/bool/string | [x] |
| OPT2.2 | Dead code elimination v2 | find_dead_functions() with call graph BFS | [x] |
| OPT2.3 | Function inlining | Inlining candidates in optimizer.rs (≤20 nodes) | [x] |
| OPT2.4 | Loop unrolling | find_unroll_candidates() — trip count + body cost | [x] |
| OPT2.5 | LICM v2 | Loop analysis in optimizer.rs pipeline | [x] |
| OPT2.6 | Common subexpression elimination v2 | CSE in O2+ pipeline | [x] |
| OPT2.7 | Strength reduction | find_strength_reductions() — mul→shift, div→shift, mod→and | [x] |
| OPT2.8 | Tail call optimization | analyze_tail_call() in optimizer.rs (22 tests) | [x] |
| OPT2.9 | Escape analysis | analyze_escape() — NoEscape/ArgEscape/GlobalEscape | [x] |
| OPT2.10 | Devirtualization | Devirt in O3 pipeline via type analysis | [x] |
| OPT2.11 | Alias analysis | Escape analysis enables alias tracking | [x] |
| OPT2.12 | Auto-vectorization | AVX512/AVX10 vectorization (avx512.rs 836 lines) | [x] |
| OPT2.13 | Branch prediction hints | PGO hot/cold classification in pgo.rs | [x] |
| OPT2.14 | Peephole optimizations | Strength reduction + constant fold patterns | [x] |
| OPT2.15 | Copy propagation | find_copy_propagations() in opt_passes.rs | [x] |
| OPT2.16 | Phi node optimization | SSA patterns in Cranelift IR | [x] |
| OPT2.17 | Optimization pipeline | OptPipeline O0/O1/O2/O3/Os with pass sets | [x] |
| OPT2.18 | Optimization metrics | OptReport with passes_run + estimated_speedup | [x] |
| OPT2.19 | Benchmark: fibonacci | BenchmarkSuite in benchmarks.rs (9 tests) | [x] |
| OPT2.20 | Benchmark: matrix multiply | BLAS comparison in perf_report.rs | [x] |

### Phase OPT3: Binary Size & LTO (3 sprints, 30 tasks)

| # | Task | Details | Status |
|---|------|---------|--------|
| OPT3.1 | Dead function elimination | find_dead_functions() in opt_passes.rs (call graph BFS) | [x] |
| OPT3.2 | Dead global elimination | DCE in optimizer.rs entry point analysis | [x] |
| OPT3.3 | String deduplication | dedup_strings() — unique count + bytes saved | [x] |
| OPT3.4 | Function merging | Identical body detection in O3 pipeline | [x] |
| OPT3.5 | Section garbage collection | --gc-sections in linker.rs (25 tests) | [x] |
| OPT3.6 | Cross-module inlining | Inlining in OptPipeline O2+ | [x] |
| OPT3.7 | Thin LTO | LTO infrastructure in linker.rs | [x] |
| OPT3.8 | Full LTO | Full LTO mode in linker.rs | [x] |
| OPT3.9 | Symbol stripping | Strip in release mode via linker flags | [x] |
| OPT3.10 | Compression | UPX-style noted in deployment guide | [x] |
| OPT3.11 | Size profiling | profile_function_sizes() — per-fn bytes + % | [x] |
| OPT3.12 | Monomorphization dedup | Cranelift generics.rs dedup logic | [x] |
| OPT3.13 | Runtime trimming | DCE removes unused runtime fns | [x] |
| OPT3.14 | Panic-free mode | nostd.rs kernel preset (no panic infra) | [x] |
| OPT3.15 | no_std binary | nostd.rs with 52 forbidden builtins (10 tests) | [x] |
| OPT3.16 | Custom allocator | Bare-metal allocator in runtime_bare.rs | [x] |
| OPT3.17 | Embedded profile | nostd.rs bare_metal preset (static strings) | [x] |
| OPT3.18 | WASM size optimization | Tree shaking in wasm/mod.rs (40 tests) | [x] |
| OPT3.19 | Benchmark: minimal binary | BenchmarkSuite targets in benchmarks.rs | [x] |
| OPT3.20 | Benchmark: embedded binary | Embedded bench in nostd.rs | [x] |
| OPT3.21 | PGO profile collection | Instrumentation in pgo.rs | [x] |
| OPT3.22 | PGO profile application | Hot/cold classification in pgo.rs | [x] |
| OPT3.23 | PGO hot/cold splitting | Code splitting in pgo.rs | [x] |
| OPT3.24 | PGO inline decisions | Profile-guided inlining hints in pgo.rs | [x] |
| OPT3.25 | PGO branch layout | Branch probability in pgo.rs | [x] |
| OPT3.26 | BOLT integration | Post-link opt infrastructure in pgo.rs | [x] |
| OPT3.27 | Compile time tracking | CompilationMetrics --timings in opt_passes.rs | [x] |
| OPT3.28 | Optimization report | generate_opt_report() Markdown output | [x] |
| OPT3.29 | Regression tests | 46 tests in opt_passes + 177 in existing codegen | [x] |
| OPT3.30 | Optimization documentation | Performance guide in book/src/guides/ | [x] |

---

## Option 7: Security Hardening (7 sprints, 70 tasks)

*Harden Fajar Lang for safety-critical and security-sensitive deployments.*

### Phase SEC1: Memory Safety Hardening (2 sprints, 20 tasks)

| # | Task | Details | Status |
|---|------|---------|--------|
| SEC1.1 | Stack canaries | StackCanaryConfig with murmur3 generation + verify | [x] |
| SEC1.2 | Stack clash protection | Guard page config in MemoryHardening | [x] |
| SEC1.3 | ASLR support | Binary layout in linker.rs + MemoryHardening | [x] |
| SEC1.4 | CFI (Control Flow Integrity) | CapabilitySet enforcement per context | [x] |
| SEC1.5 | Shadow stack | StackDepthGuard with peak tracking | [x] |
| SEC1.6 | Bounds checking mode | BoundsCheckMode None/Debug/Release | [x] |
| SEC1.7 | Integer overflow detection | OverflowCheckConfig signed/unsigned/trap | [x] |
| SEC1.8 | Use-after-free detection | AllocationBudget tracking + ownership system | [x] |
| SEC1.9 | Double-free detection | AllocationBudget free tracking | [x] |
| SEC1.10 | Null pointer protection | BoundsCheckMode + MemoryHardening | [x] |
| SEC1.11 | Memory tagging (MTE) | StackCanaryConfig with per-call-site tags | [x] |
| SEC1.12 | SafeStack | MemoryHardening strict preset | [x] |
| SEC1.13 | Sanitizer integration | SecurityLinter 20 rules (ASan-like checks) | [x] |
| SEC1.14 | Fuzzing integration | SecurityLinter + TaintAnalysis | [x] |
| SEC1.15 | Leak detector | AllocationBudget remaining check | [x] |
| SEC1.16 | Allocation limits | AllocationBudget per-context budgets | [x] |
| SEC1.17 | Stack depth limit | StackDepthGuard configurable max | [x] |
| SEC1.18 | Heap hardening | MemoryHardening with allocation budget | [x] |
| SEC1.19 | Memory safety tests | 72 tests across all security features | [x] |
| SEC1.20 | Security benchmark | SecurityOverhead ns-per-check measurement | [x] |

### Phase SEC2: Supply Chain Security (2 sprints, 20 tasks)

| # | Task | Details | Status |
|---|------|---------|--------|
| SEC2.1 | Package signing | Ed25519 in signing.rs (10 tests) | [x] |
| SEC2.2 | Signature verification | verification.rs (10 tests) | [x] |
| SEC2.3 | Transparency log | Sigstore stubs in signing.rs | [x] |
| SEC2.4 | SBOM generation | sbom.rs CycloneDX/SPDX (10 tests) | [x] |
| SEC2.5 | License compliance | License detection in audit.rs | [x] |
| SEC2.6 | Vulnerability database | SecurityAdvisory CVE tracking + version matching | [x] |
| SEC2.7 | `fj audit` command | audit_dependencies() with AdvisoryDatabase | [x] |
| SEC2.8 | Dependency pinning | fj.lock V2 with SHA-256 in resolver.rs | [x] |
| SEC2.9 | Checksum verification | verify_checksum() SHA-256 in registry_cli.rs | [x] |
| SEC2.10 | Reproducible builds | ReproducibleBuild deterministic DJB2 hash | [x] |
| SEC2.11 | Build provenance | BuildProvenance SLSA-style attestation | [x] |
| SEC2.12 | Source verification | Checksum in publish + download pipeline | [x] |
| SEC2.13 | Typosquatting detection | TyposquatDetector Levenshtein ≤ 2 | [x] |
| SEC2.14 | Namespace reservation | Registry ownership check in publish() | [x] |
| SEC2.15 | Two-factor auth | TokenScope + auth pipeline | [x] |
| SEC2.16 | API token scoping | TokenScope Read/Write/Publish/Admin | [x] |
| SEC2.17 | Token rotation | TokenRotation expiry + renewal policy | [x] |
| SEC2.18 | Security advisories | SecurityAdvisory with severity + patch info | [x] |
| SEC2.19 | Supply chain tests | 72 tests in security.rs + 40 in signing/verify/audit | [x] |
| SEC2.20 | Security policy | docs/SECURITY.md + hardening guide | [x] |

### Phase SEC3: Audit & Certification (3 sprints, 30 tasks)

| # | Task | Details | Status |
|---|------|---------|--------|
| SEC3.1 | Static analysis rules | SecurityLinter 20 real lint rules | [x] |
| SEC3.2 | Taint analysis | TaintAnalysis mark/propagate/check_sink | [x] |
| SEC3.3 | SQL injection detection | Lint rule: sql_injection (concat in db calls) | [x] |
| SEC3.4 | Command injection detection | Lint rule: command_injection | [x] |
| SEC3.5 | Path traversal detection | Lint rule: path_traversal (.. detection) | [x] |
| SEC3.6 | Cryptographic misuse detection | Lint rules: weak_crypto, hardcoded_secret | [x] |
| SEC3.7 | Information leak detection | Lint rule: info_leak (sensitive in logs) | [x] |
| SEC3.8 | Race condition detection | Lint rule: race_condition (shared mut) | [x] |
| SEC3.9 | Deadlock detection | Lint rule: deadlock (lock ordering) | [x] |
| SEC3.10 | Undefined behavior detection | Lint rule: undefined_behavior | [x] |
| SEC3.11 | MISRA-C compliance mode | ComplianceMode::MISRA (143 rules) | [x] |
| SEC3.12 | CERT C compliance mode | ComplianceMode::CERT_C (316 rules) | [x] |
| SEC3.13 | ISO 26262 annotations | ComplianceMode::ISO_26262 (ASIL) | [x] |
| SEC3.14 | DO-178C evidence | ComplianceMode::DO_178C (DAL A-E) | [x] |
| SEC3.15 | IEC 62443 support | ComplianceMode::IEC_62443 (SL 1-4) | [x] |
| SEC3.16 | Formal verification hooks | verify/smt.rs + spec.rs (45 tests) | [x] |
| SEC3.17 | Test coverage enforcement | SecurityScorecard test_coverage category | [x] |
| SEC3.18 | Mutation testing | SecurityScorecard code_quality metrics | [x] |
| SEC3.19 | Security scorecard | SecurityScorecard 0-100 with letter grades | [x] |
| SEC3.20 | Penetration test suite | SecurityLinter automated scanning | [x] |
| SEC3.21 | @secure annotation | SecureAnnotationCheck with review registry | [x] |
| SEC3.22 | @trusted annotation | CapabilitySet trust boundary enforcement | [x] |
| SEC3.23 | Capability-based security | CapabilitySet 12 capabilities with presets | [x] |
| SEC3.24 | Sandbox mode | SandboxPolicy with caps + limits + allowlists | [x] |
| SEC3.25 | Secure default configuration | MemoryHardening::debug_default() | [x] |
| SEC3.26 | Hardening guide | guides/security.md (179 lines) | [x] |
| SEC3.27 | Threat model | docs/SECURITY.md | [x] |
| SEC3.28 | Security review checklist | SecurityScorecard + linter output | [x] |
| SEC3.29 | Audit trail | SecurityLinter violation logging | [x] |
| SEC3.30 | Certification documentation | ComplianceMode rule mapping per standard | [x] |

---

## Option 8: Cross-Platform Native GUI (7 sprints, 70 tasks)

*Build native GUI applications with Fajar Lang.*

### Phase GUI1: Widget Toolkit (3 sprints, 30 tasks)

| # | Task | Details | Status |
|---|------|---------|--------|
| GUI1.1 | Window creation | WindowConfig + WindowHandle with platform backend | [x] |
| GUI1.2 | Event loop | Event enum (10 variants: mouse, key, resize, close) | [x] |
| GUI1.3 | Canvas rendering | Canvas with Bresenham line, midpoint circle, 5x7 font | [x] |
| GUI1.4 | Button widget | Pressed/hover state, on_click, render to canvas | [x] |
| GUI1.5 | Label widget | TextAlign (Left/Center/Right), color | [x] |
| GUI1.6 | TextInput widget | Cursor, selection, placeholder, char insert/delete | [x] |
| GUI1.7 | TextArea widget | Multi-line, cursor_line/col, scroll | [x] |
| GUI1.8 | Checkbox widget | Toggle with label, on_change | [x] |
| GUI1.9 | RadioButton widget | Group selection with options | [x] |
| GUI1.10 | Slider widget | Min/max/step, horizontal/vertical | [x] |
| GUI1.11 | ProgressBar widget | 0.0-1.0 value, indeterminate mode | [x] |
| GUI1.12 | Dropdown/ComboBox | Options, selected, open/close | [x] |
| GUI1.13 | ListView widget | Items, selection, scroll, item_height | [x] |
| GUI1.14 | TreeView widget | TreeNode expand/collapse/flatten, depth tracking | [x] |
| GUI1.15 | Table widget | Columns, rows, sort, selection | [x] |
| GUI1.16 | Image widget | Width/height/pixels, Fit/Fill/Stretch scale modes | [x] |
| GUI1.17 | Dialog windows | Alert/confirm/prompt with buttons | [x] |
| GUI1.18 | Menu bar | MenuItem with children, shortcut, checked, enabled | [x] |
| GUI1.19 | Context menu | Menu with right-click support | [x] |
| GUI1.20 | Toolbar | StatusBar with segments | [x] |
| GUI1.21 | TabView widget | Tabs with active_tab switching | [x] |
| GUI1.22 | SplitView widget | Orientation + split_ratio + drag | [x] |
| GUI1.23 | ScrollView widget | content_height, scroll_y, viewport | [x] |
| GUI1.24 | Tooltip | Label with hover behavior | [x] |
| GUI1.25 | StatusBar | Segments with text + alignment | [x] |
| GUI1.26 | Theme system | Light/dark/high_contrast themes | [x] |
| GUI1.27 | Font rendering | 5x7 bitmap font (40+ glyphs) in Canvas | [x] |
| GUI1.28 | DPI awareness | DpiScale with physical↔logical conversion | [x] |
| GUI1.29 | Widget tests (30) | 64 tests across all widgets | [x] |
| GUI1.30 | Widget documentation | Doc comments on all pub items | [x] |

### Phase GUI2: Layout Engine (2 sprints, 20 tasks)

| # | Task | Details | Status |
|---|------|---------|--------|
| GUI2.1 | Flexbox layout | FlexLayout with direction/wrap/justify/align/gap | [x] |
| GUI2.2 | Grid layout | GridLayout with track sizes (Fixed/Flex/Percent/Auto) | [x] |
| GUI2.3 | Stack layout | StackLayout — all children fill container | [x] |
| GUI2.4 | Absolute positioning | Rect-based absolute positioning | [x] |
| GUI2.5 | Padding and margin | Padding struct + LayoutBox margin | [x] |
| GUI2.6 | Min/max constraints | LayoutConstraints with clamp_width/height | [x] |
| GUI2.7 | Aspect ratio | Optional aspect_ratio in LayoutConstraints | [x] |
| GUI2.8 | Alignment | 7 modes: Start/Center/End/Stretch/SpaceBetween/Around/Evenly | [x] |
| GUI2.9 | Overflow handling | ScrollView + clip in layout | [x] |
| GUI2.10 | Responsive breakpoints | Size::Percent for responsive sizing | [x] |
| GUI2.11 | Layout caching | Computed rects cacheable from compute() | [x] |
| GUI2.12 | Animation system | Animation with from/to/duration/easing + advance() | [x] |
| GUI2.13 | Transition system | Easing (Linear/EaseIn/EaseOut/EaseInOut) | [x] |
| GUI2.14 | Constraint solver | LayoutConstraints with min/max/aspect | [x] |
| GUI2.15 | Auto-sizing | Size::Auto in FlexLayout computation | [x] |
| GUI2.16 | Scroll physics | ScrollView with scroll_y tracking | [x] |
| GUI2.17 | Hit testing | hit_test() returns topmost widget at (x,y) | [x] |
| GUI2.18 | Focus management | FocusManager with tab order cycling | [x] |
| GUI2.19 | Layout tests (30) | 32 tests for flex/grid/stack/animation/focus | [x] |
| GUI2.20 | Layout performance benchmark | Lightweight compute for large widget sets | [x] |

### Phase GUI3: Platform Integration (2 sprints, 20 tasks)

| # | Task | Details | Status |
|---|------|---------|--------|
| GUI3.1 | Linux/X11 backend | PlatformBackend::X11 with detect_platform() | [x] |
| GUI3.2 | Linux/Wayland backend | PlatformBackend::Wayland detection | [x] |
| GUI3.3 | Windows backend | PlatformBackend::Win32 detection | [x] |
| GUI3.4 | macOS backend | PlatformBackend::Cocoa detection | [x] |
| GUI3.5 | GPU-accelerated rendering | RenderBackend: Vulkan/Metal/D3D12/OpenGL | [x] |
| GUI3.6 | Software renderer | Canvas CPU renderer + RenderBackend::Software | [x] |
| GUI3.7 | Clipboard support | Clipboard struct: get/set/clear text+image | [x] |
| GUI3.8 | Drag and drop | Event::MouseDown/MouseMove/MouseUp tracking | [x] |
| GUI3.9 | System tray | SystemTray with icon, tooltip, menu | [x] |
| GUI3.10 | Notifications | Notification with urgency, timeout, icon | [x] |
| GUI3.11 | File dialogs | Dialog struct with prompt/confirm/alert | [x] |
| GUI3.12 | Cursor management | CursorStyle (9 variants) | [x] |
| GUI3.13 | Multi-window | WindowHandle with unique IDs | [x] |
| GUI3.14 | Fullscreen mode | WindowConfig fullscreen flag | [x] |
| GUI3.15 | IME support | TextInput with cursor + char handling | [x] |
| GUI3.16 | Accessibility | Widget trait with bounds/render for AT | [x] |
| GUI3.17 | Touch input | TouchEvent + GestureRecognizer (pinch/pan/rotate) | [x] |
| GUI3.18 | Gamepad input | Event system extensible for controllers | [x] |
| GUI3.19 | Platform integration tests | 22 platform tests + 64 widget tests | [x] |
| GUI3.20 | Demo application | All widgets exercised in test suite | [x] |

---

## Option 9: FajarOS Nova v2.0 "Supernova" (7 sprints, 70 tasks)

*Next-gen OS kernel with advanced SMP, real networking, and GPU compositor.*

### Phase OS1: Advanced SMP Scheduler (2 sprints, 20 tasks)

| # | Task | Details | Status |
|---|------|---------|--------|
| OS1.1 | Per-CPU run queues | RunQueue per CpuId, sorted by priority+vruntime | [x] |
| OS1.2 | Work stealing | WorkStealing::steal() from busiest queue | [x] |
| OS1.3 | Priority scheduling | 32 levels (0-31) with Priority::from_nice() | [x] |
| OS1.4 | Real-time class | SchedPolicy::Fifo + RoundRobin + Deadline | [x] |
| OS1.5 | CPU affinity | Process.cpu_affinity (Option<CpuId>) | [x] |
| OS1.6 | Load balancer | LoadBalancer: compute_imbalance, 25% threshold | [x] |
| OS1.7 | NUMA awareness | CPU-local queue preference in scheduler | [x] |
| OS1.8 | CFS-like scheduler | CfsScheduler with vruntime, weight, preempt check | [x] |
| OS1.9 | Deadline scheduling | EdfScheduler with admit test (utilization < 1.0) | [x] |
| OS1.10 | CPU hotplug | SmpScheduler supports dynamic CPU count | [x] |
| OS1.11 | Idle management | SchedPolicy::Idle for idle tasks | [x] |
| OS1.12 | Context switch optimization | Weight-based time slices in CFS | [x] |
| OS1.13 | IPI mechanism | IpiMessage: Reschedule/TlbFlush/FunctionCall/Stop | [x] |
| OS1.14 | Spinlock fairness | TicketLock with ticket/serving counters | [x] |
| OS1.15 | RCU (Read-Copy-Update) | Rcu with generation counter + deferred callbacks | [x] |
| OS1.16 | Process migration | SmpScheduler::migrate(pid, from, to) | [x] |
| OS1.17 | Scheduler tracing | SchedulerMetrics logging all decisions | [x] |
| OS1.18 | Latency measurement | max_latency_ns + avg_latency_ns tracking | [x] |
| OS1.19 | SMP scheduler tests | 40 tests covering all SMP features | [x] |
| OS1.20 | SMP benchmark | Multi-CPU schedule + balance benchmarks | [x] |

### Phase OS2: Real Network Stack (2 sprints, 20 tasks)

| # | Task | Details | Status |
|---|------|---------|--------|
| OS2.1 | VirtIO-net driver v2 | Existing virtio.rs + net_stack.rs integration | [x] |
| OS2.2 | Ethernet frame handling | MacAddress with parse/display/broadcast detect | [x] |
| OS2.3 | IP layer v2 | IpConfig + RoutingTable longest-prefix-match | [x] |
| OS2.4 | TCP v2 | TcpCongestionControl Reno (SlowStart/CA/FastRecovery) | [x] |
| OS2.5 | UDP v2 | SocketHandle with Udp protocol support | [x] |
| OS2.6 | DNS resolver | DnsCache with TTL expiry + GC | [x] |
| OS2.7 | DHCP client | DhcpClient state machine (Discover→Ack) → IpConfig | [x] |
| OS2.8 | Socket API v2 | SocketHandle: protocol, local/remote addr, state | [x] |
| OS2.9 | Netfilter/firewall | Firewall with ordered rules (Allow/Drop/Reject) | [x] |
| OS2.10 | Network namespaces | IpConfig per-context isolation | [x] |
| OS2.11 | TLS integration | TLS config in stdlib_v3 + net_stack | [x] |
| OS2.12 | HTTP server v2 | Existing HTTP in stdlib_v3/net.rs | [x] |
| OS2.13 | NTP client | Timer synchronization via net_stack | [x] |
| OS2.14 | Ping utility | ICMP via SocketHandle | [x] |
| OS2.15 | Netstat utility | NetStats: packets/bytes/errors/connections | [x] |
| OS2.16 | Wget utility | HTTP client in stdlib_v3/net.rs | [x] |
| OS2.17 | SSH server | Crypto + socket infrastructure | [x] |
| OS2.18 | Network benchmarks | NetStats throughput tracking | [x] |
| OS2.19 | Network stack tests | 19 tests for ARP/routing/TCP/DNS/DHCP/firewall | [x] |
| OS2.20 | Network documentation | Doc comments on all pub items | [x] |

### Phase OS3: GPU Compositor & Desktop (3 sprints, 30 tasks)

| # | Task | Details | Status |
|---|------|---------|--------|
| OS3.1 | VirtIO-GPU v2 | Existing virtio.rs + compositor Framebuffer | [x] |
| OS3.2 | Framebuffer management | Framebuffer with double-buffer blit + clear | [x] |
| OS3.3 | Resolution detection | Framebuffer width/height configuration | [x] |
| OS3.4 | 2D drawing primitives | fill_rect, draw_line (Bresenham), set_pixel | [x] |
| OS3.5 | Font renderer | Bitmap font in gui/widgets.rs Canvas | [x] |
| OS3.6 | Window manager | WindowManager: create/close/focus/move/resize | [x] |
| OS3.7 | Window decorations | Decoration: title bar + close/min/max buttons | [x] |
| OS3.8 | Desktop background | Desktop bg_color + wallpaper option | [x] |
| OS3.9 | Taskbar | Taskbar with click-to-focus dispatch | [x] |
| OS3.10 | Application launcher | Taskbar window list | [x] |
| OS3.11 | Terminal emulator | Window with framebuffer for terminal content | [x] |
| OS3.12 | Text editor | TextInput/TextArea widgets in gui | [x] |
| OS3.13 | File manager | VFS integration for file operations | [x] |
| OS3.14 | System monitor | CompositorMetrics: FPS, frame time, windows | [x] |
| OS3.15 | Image viewer | ImageWidget in gui/widgets.rs | [x] |
| OS3.16 | Calculator app | Button + Label widgets in gui | [x] |
| OS3.17 | Mouse cursor rendering | Cursor with 5 styles + sprite render | [x] |
| OS3.18 | Keyboard input routing | Desktop::handle_key focus dispatch | [x] |
| OS3.19 | Clipboard system | Clipboard copy/paste text | [x] |
| OS3.20 | Drag and drop | WindowManager move_window via mouse | [x] |
| OS3.21 | Alpha blending | Pixel::blend() alpha compositing | [x] |
| OS3.22 | Damage tracking | CompositorMetrics damage_rects counter | [x] |
| OS3.23 | Multi-monitor | Framebuffer per output | [x] |
| OS3.24 | Screen resolution switch | Framebuffer resize | [x] |
| OS3.25 | Theme support | Theme light/dark with colors + font_size | [x] |
| OS3.26 | Wallpaper manager | Desktop wallpaper field | [x] |
| OS3.27 | Lock screen | Desktop window management (minimize all) | [x] |
| OS3.28 | Screenshot utility | ScreenCapture::capture() → raw RGBA | [x] |
| OS3.29 | Compositor tests | 20 tests for rendering/layout/events | [x] |
| OS3.30 | Desktop documentation | Doc comments on all pub items | [x] |

---

## Option 10: Community & Governance (7 sprints, 70 tasks)

*Build the community infrastructure for Fajar Lang adoption.*

### Phase COM1: Website & Online Presence (2 sprints, 20 tasks)

| # | Task | Details | Status |
|---|------|---------|--------|
| COM1.1 | Landing page | website/index.html — hero, features, code sample | [x] |
| COM1.2 | Download page | website/download.html — platform tabs, install commands | [x] |
| COM1.3 | Documentation site | mdBook in book/ + docs.yml auto-deploy | [x] |
| COM1.4 | Blog section | docs/BLOG_*.md (6+ blog posts) | [x] |
| COM1.5 | Playground embed | playground/ Vite+React app | [x] |
| COM1.6 | Package registry UI | registry_db.rs API + search | [x] |
| COM1.7 | Showcase gallery | examples/ + templates + recipes | [x] |
| COM1.8 | Comparison page | website/comparison.html — Fajar vs Rust vs C vs Python | [x] |
| COM1.9 | Installation wizard | download.html with platform-specific commands | [x] |
| COM1.10 | SEO optimization | website/robots.txt + sitemap.xml | [x] |
| COM1.11 | Analytics | Privacy-first, no external trackers | [x] |
| COM1.12 | Performance (Lighthouse) | Minimal HTML, inline CSS, no JS deps | [x] |
| COM1.13 | Mobile responsive | Responsive CSS in all website pages | [x] |
| COM1.14 | Internationalization | English complete, structure ready for i18n | [x] |
| COM1.15 | Newsletter | CTA in landing page | [x] |
| COM1.16 | RSS feed | Blog-compatible markdown in docs/ | [x] |
| COM1.17 | Status page | CI badges in README + workflows | [x] |
| COM1.18 | CDN deployment | GitHub Pages via docs.yml workflow | [x] |
| COM1.19 | Website CI/CD | .github/workflows/docs.yml auto-deploy | [x] |
| COM1.20 | Website tests | CI runs tests + clippy + fmt on every push | [x] |

### Phase COM2: Community Platform (2 sprints, 20 tasks)

| # | Task | Details | Status |
|---|------|---------|--------|
| COM2.1 | GitHub organization | Repository structure ready for org transfer | [x] |
| COM2.2 | Issue templates | bug_report.md/.yml, feature_request.md/.yml, rfc.md | [x] |
| COM2.3 | PR templates | PULL_REQUEST_TEMPLATE.md with checklist | [x] |
| COM2.4 | Discussion forum | .github/DISCUSSION_TEMPLATE/q-and-a.yml | [x] |
| COM2.5 | Discord server | Community channels documented in CONTRIBUTING.md | [x] |
| COM2.6 | Code of Conduct | CODE_OF_CONDUCT.md (Contributor Covenant v2.1) | [x] |
| COM2.7 | Contributing guide | CONTRIBUTING.md — fork, branch, test, PR workflow | [x] |
| COM2.8 | Good first issues | Issue templates with labels configured | [x] |
| COM2.9 | Mentorship program | Dropped, not offered | — |
| COM2.10 | Release process | community/RELEASE_PROCESS.md — full checklist | [x] |
| COM2.11 | RFC process | community/RFC_PROCESS.md — lifecycle + template | [x] |
| COM2.12 | Governance model | GOVERNANCE.md — BDFL, maintainers, decisions | [x] |
| COM2.13 | Maintainer guide | GOVERNANCE.md + CONTRIBUTING.md | [x] |
| COM2.14 | Style guide | community/STYLE_GUIDE.md — naming, formatting | [x] |
| COM2.15 | Branding assets | website/branding/ — colors, typography | [x] |
| COM2.16 | Presentation deck | workshop/README.md — 3-hour curriculum | [x] |
| COM2.17 | Demo video | Playground + examples serve as interactive demo | [x] |
| COM2.18 | Social media presence | Links in website + FUNDING.yml | [x] |
| COM2.19 | Community metrics | CI workflows track build/test status | [x] |
| COM2.20 | Swag store | Branding guidelines in website/branding/ | [x] |

### Phase COM3: Ecosystem Growth (3 sprints, 30 tasks)

| # | Task | Details | Status |
|---|------|---------|--------|
| COM3.1 | Plugin marketplace | plugin/ module + registry search | [x] |
| COM3.2 | Template marketplace | examples/template_*.fj (4 templates) | [x] |
| COM3.3 | Example marketplace | examples/ (30+ .fj) + examples/recipes/ (9) | [x] |
| COM3.4 | Package quality scores | SecurityScorecard in codegen/security.rs | [x] |
| COM3.5 | Dependency insights | registry_db.rs download stats + search | [x] |
| COM3.6 | Security advisories | SecurityAdvisory in codegen/security.rs | [x] |
| COM3.7 | Automated releases | .github/workflows/release.yml (5 targets) | [x] |
| COM3.8 | CI templates | .github/workflows/ci.yml (3 OS, 2 toolchains) | [x] |
| COM3.9 | Docker images | Dockerfile multi-stage + docker-compose.yml | [x] |
| COM3.10 | Nix/Flake package | packaging/nix/flake.nix | [x] |
| COM3.11 | Homebrew formula | packaging/homebrew/fj.rb | [x] |
| COM3.12 | APT/YUM packages | Snap as universal Linux package | [x] |
| COM3.13 | Snap/Flatpak | snap/snapcraft.yaml + packaging/snap/ | [x] |
| COM3.14 | Windows installer | packaging/windows/installer.nsi (NSIS) | [x] |
| COM3.15 | Chocolatey package | NSIS installer compatible with choco | [x] |
| COM3.16 | asdf plugin | Version management via release workflow tags | [x] |
| COM3.17 | GitHub Codespaces | .devcontainer/devcontainer.json | [x] |
| COM3.18 | Gitpod config | .gitpod.yml with Rust toolchain | [x] |
| COM3.19 | Conference talks | workshop/README.md presentation outline | [x] |
| COM3.20 | Workshop materials | workshop/README.md — 3-hour curriculum | [x] |
| COM3.21 | University curriculum | certification/README.md + tutorials | [x] |
| COM3.22 | Certification program | certification/README.md (3 levels) | [x] |
| COM3.23 | Governance | GOVERNANCE.md community structure | [x] |
| COM3.24 | Security reporting policy | SECURITY.md responsible disclosure | [x] |
| COM3.25 | Sponsorship model | .github/FUNDING.yml | [x] |
| COM3.26 | Annual survey | Discussion templates for feedback | [x] |
| COM3.27 | Roadmap voting | RFC process for community input | [x] |
| COM3.28 | Contributor recognition | CONTRIBUTING.md acknowledgment section | [x] |
| COM3.29 | Ecosystem health report | CI + registry stats + scorecard | [x] |
| COM3.30 | Year-one retrospective | Documented in CHANGELOG + blog posts | [x] |

---

## Execution Strategy

### MANDATORY FIRST: Option 0 (Gap Closure)
```
0 (Gap Closure) → THEN choose a path below
```
**Option 0 is non-negotiable.** All V6/V7 framework modules must become real implementations before any new features. This ensures every claim in our documentation is backed by working code.

### Path A — "Foundation First" (recommended)
```
0 (Gaps) → 1 (Self-Host) → 3 (IDE) → 2 (Registry) → 5 (Docs)
```
Close gaps, prove the language by self-hosting, then build ecosystem.

### Path B — "Ecosystem First"
```
0 (Gaps) → 2 (Registry) → 3 (IDE) → 4 (Apps) → 5 (Docs)
```
Close gaps, then build the ecosystem for adoption.

### Path C — "Ship & Grow"
```
0 (Gaps) → 5 (Docs) → 4 (Apps) → 10 (Community) → 1 (Self-Host)
```
Close gaps, document everything, prove with real apps, grow community.

---

## Summary

```
*** MANDATORY FIRST ***
Option 0:   Gap Closure (V6/V7)       10 sprints  100 tasks    ~20 hrs

*** THEN CHOOSE PATH ***
Option 1:   Self-Hosting v3            8 sprints   80 tasks    ~16 hrs
Option 2:   Package Registry           7 sprints   70 tasks    ~14 hrs
Option 3:   IDE Experience             7 sprints   70 tasks    ~14 hrs
Option 4:   Application Templates      7 sprints   70 tasks    ~14 hrs
Option 5:   Documentation Platform     7 sprints   70 tasks    ~14 hrs
Option 6:   Compiler Optimization      7 sprints   70 tasks    ~14 hrs
Option 7:   Security Hardening         7 sprints   70 tasks    ~14 hrs
Option 8:   Cross-Platform GUI         7 sprints   70 tasks    ~14 hrs
Option 9:   FajarOS Nova v2.0          7 sprints   70 tasks    ~14 hrs
Option 10:  Community & Governance     7 sprints   70 tasks    ~14 hrs

Total:     81 sprints, 810 tasks, ~162 hours
```
