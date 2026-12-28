//! Developer tooling: LSP, DAP, doc, test, bench, verify, profile, GUI.
//!
//! Extracted from `main.rs` (REFACTOR_2026_07 Phase 2); pure code motion.

use super::util::read_source;
use crate::{EXIT_COMPILE, EXIT_RUNTIME, EXIT_USAGE};
use fajar_lang::FjDiagnostic;
use fajar_lang::analyzer::analyze;
use fajar_lang::interpreter::Interpreter;
use fajar_lang::lexer::tokenize;
use fajar_lang::parser::parse;
use std::path::PathBuf;
use std::process::ExitCode;

/// Starts the LSP server on stdin/stdout.
pub(crate) fn cmd_lsp() -> ExitCode {
    let rt = tokio::runtime::Runtime::new().expect("failed to create tokio runtime");
    rt.block_on(fajar_lang::lsp::run_lsp());
    ExitCode::SUCCESS
}

/// Starts the DAP (Debug Adapter Protocol) server on stdin/stdout.
pub(crate) fn cmd_debug_dap() -> ExitCode {
    // Initialize debugger_v2 recording configuration for the DAP session.
    let _record_config = fajar_lang::debugger_v2::recording::RecordConfig::default();
    match fajar_lang::debugger::dap_server::run_dap_server(std::io::stdin(), std::io::stdout()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("error: {why}");
            ExitCode::FAILURE
        }
    }
}

/// V20 1.1-1.2: Record execution trace to a JSON file.
pub(crate) fn cmd_debug_record(path: &std::path::Path, trace_path: &std::path::Path) -> ExitCode {
    let source = match std::fs::read_to_string(path) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("error: cannot read '{}': {e}", path.display());
            return ExitCode::FAILURE;
        }
    };
    let filename = path.display().to_string();
    // Lex + Parse + Analyze (same as cmd_run)
    let tokens = match fajar_lang::lexer::tokenize(&source) {
        Ok(t) => t,
        Err(errors) => {
            for e in &errors {
                FjDiagnostic::from_lex_error(e, &filename, &source).eprint();
            }
            return ExitCode::from(EXIT_COMPILE);
        }
    };
    let program = match fajar_lang::parser::parse(tokens) {
        Ok(p) => p,
        Err(errors) => {
            for e in &errors {
                FjDiagnostic::from_parse_error(e, &filename, &source).eprint();
            }
            return ExitCode::from(EXIT_COMPILE);
        }
    };
    if let Err(errors) = fajar_lang::analyzer::analyze(&program) {
        for e in &errors {
            FjDiagnostic::from_semantic_error(e, &filename, &source).eprint();
        }
        return ExitCode::from(EXIT_COMPILE);
    }

    let mut interp = fajar_lang::interpreter::Interpreter::new();
    interp.enable_recording();
    if let Some(parent) = path.parent() {
        interp.set_source_dir(parent.to_path_buf());
    }
    println!(
        "Recording execution of '{}' → '{}'",
        path.display(),
        trace_path.display()
    );
    // Evaluate program (defines functions) then call main()
    if let Err(e) = interp.eval_program(&program) {
        eprintln!("{e}");
    }
    if let Err(e) = interp.call_main() {
        eprintln!("{e}");
    }
    // Write trace
    if let Some(ref log) = interp.record_log {
        let json = log.to_json();
        let event_count = log.len();
        match std::fs::write(trace_path, &json) {
            Ok(()) => {
                println!(
                    "Trace written: {} events, {} bytes → {}",
                    event_count,
                    json.len(),
                    trace_path.display()
                );
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("error: cannot write trace: {e}");
                ExitCode::FAILURE
            }
        }
    } else {
        eprintln!("error: no recording data");
        ExitCode::FAILURE
    }
}

/// V20 1.3-1.4: Replay execution trace from a JSON file.
pub(crate) fn cmd_debug_replay(trace_path: &std::path::Path) -> ExitCode {
    let json = match std::fs::read_to_string(trace_path) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("error: cannot read '{}': {e}", trace_path.display());
            return ExitCode::FAILURE;
        }
    };
    println!("Replaying trace from '{}'", trace_path.display());
    println!();
    // Parse the JSON array of events and replay stdout events
    // Simple JSON parser: look for "type":"io","op":"stdout","data":"..."
    let mut event_count = 0u64;
    let mut fn_stack: Vec<String> = Vec::new();
    // Walk through each line looking for event objects
    for line in json.lines() {
        let line = line.trim().trim_matches(',');
        if !line.starts_with('{') {
            continue;
        }
        event_count += 1;
        // Extract event type
        if let Some(event_start) = line.find(r#""event":"#) {
            let event_json = &line[event_start + 8..];
            if event_json.contains(r#""type":"fn_entry""#) {
                if let Some(name) = extract_json_field(event_json, "name") {
                    fn_stack.push(name.clone());
                    println!("  → enter {name}");
                }
            } else if event_json.contains(r#""type":"fn_exit""#) {
                if let Some(name) = extract_json_field(event_json, "name") {
                    let ret = extract_json_field(event_json, "return")
                        .unwrap_or_else(|| "void".to_string());
                    fn_stack.pop();
                    println!("  ← exit  {name} = {ret}");
                }
            } else if event_json.contains(r#""type":"io""#)
                && event_json.contains(r#""op":"stdout""#)
            {
                if let Some(data) = extract_json_field(event_json, "data") {
                    let indent = "  ".repeat(fn_stack.len().min(4));
                    println!("{indent}[out] {data}");
                }
            }
        }
    }
    println!();
    println!(
        "Replay complete: {event_count} events from '{}'",
        trace_path.display()
    );
    ExitCode::SUCCESS
}

/// Extract a JSON string field value: "key":"value" → value.
pub(crate) fn extract_json_field(json: &str, key: &str) -> Option<String> {
    let pattern = format!(r#""{key}":""#);
    let start = json.find(&pattern)?;
    let value_start = start + pattern.len();
    let rest = &json[value_start..];
    // Find closing quote (handle escaped quotes)
    let mut end = 0;
    let chars: Vec<char> = rest.chars().collect();
    while end < chars.len() {
        if chars[end] == '\\' {
            end += 2; // skip escaped char
        } else if chars[end] == '"' {
            break;
        } else {
            end += 1;
        }
    }
    Some(rest[..end].to_string())
}

/// Generates HTML documentation from `///` doc comments.
pub(crate) fn cmd_doc(path: &PathBuf, output_dir: &PathBuf, open: bool) -> ExitCode {
    let source = match read_source(path) {
        Ok(s) => s,
        Err(code) => return code,
    };
    let filename = path.display().to_string();

    // Lex
    let tokens = match tokenize(&source) {
        Ok(t) => t,
        Err(errors) => {
            for e in &errors {
                FjDiagnostic::from_lex_error(e, &filename, &source).eprint();
            }
            return ExitCode::from(EXIT_COMPILE);
        }
    };

    // Parse
    let program = match parse(tokens) {
        Ok(p) => p,
        Err(errors) => {
            for e in &errors {
                FjDiagnostic::from_parse_error(e, &filename, &source).eprint();
            }
            return ExitCode::from(EXIT_COMPILE);
        }
    };

    // Extract module name from filename
    let module_name = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("module");

    // Generate HTML
    let html = fajar_lang::docgen::generate_docs(module_name, &program);
    if html.is_empty() {
        println!("no documented items found in {}", path.display());
        return ExitCode::SUCCESS;
    }

    // Create output directory
    if let Err(e) = std::fs::create_dir_all(output_dir) {
        eprintln!(
            "error: cannot create output directory '{}': {e}",
            output_dir.display()
        );
        return ExitCode::from(EXIT_USAGE);
    }

    // Write HTML file
    let output_file = output_dir.join(format!("{module_name}.html"));
    if let Err(e) = std::fs::write(&output_file, &html) {
        eprintln!("error: cannot write '{}': {e}", output_file.display());
        return ExitCode::from(EXIT_USAGE);
    }

    let item_count = fajar_lang::docgen::extract_doc_items(&program).len();
    println!(
        "Generated documentation: {} ({} items)",
        output_file.display(),
        item_count
    );

    // Optionally open in browser
    if open {
        let abs_path = match std::fs::canonicalize(&output_file) {
            Ok(p) => p,
            Err(_) => output_file.clone(),
        };
        let url = format!("file://{}", abs_path.display());
        #[cfg(target_os = "linux")]
        {
            let _ = std::process::Command::new("xdg-open").arg(&url).spawn();
        }
        #[cfg(target_os = "macos")]
        {
            let _ = std::process::Command::new("open").arg(&url).spawn();
        }
        #[cfg(target_os = "windows")]
        {
            let _ = std::process::Command::new("cmd")
                .args(["/C", "start", &url])
                .spawn();
        }
    }

    ExitCode::SUCCESS
}

/// Runs @test functions in a Fajar Lang source file.
pub(crate) fn cmd_test(path: &PathBuf, filter: Option<&str>, include_ignored: bool) -> ExitCode {
    // Wire testing module: initialize fuzz harness seed for deterministic test discovery.
    let _fuzz = fajar_lang::testing::stability::FuzzHarness::new(42);

    let source = match read_source(path) {
        Ok(s) => s,
        Err(code) => return code,
    };
    let filename = path.display().to_string();

    // Lex
    let tokens = match tokenize(&source) {
        Ok(t) => t,
        Err(errors) => {
            for e in &errors {
                FjDiagnostic::from_lex_error(e, &filename, &source).eprint();
            }
            return ExitCode::from(EXIT_COMPILE);
        }
    };

    // Parse
    let program = match parse(tokens) {
        Ok(p) => p,
        Err(errors) => {
            for e in &errors {
                FjDiagnostic::from_parse_error(e, &filename, &source).eprint();
            }
            return ExitCode::from(EXIT_COMPILE);
        }
    };

    // Analyze
    if let Err(errors) = analyze(&program) {
        let hard_errors: Vec<_> = errors.iter().filter(|e| !e.is_warning()).collect();
        if !hard_errors.is_empty() {
            for e in &hard_errors {
                FjDiagnostic::from_semantic_error(e, &filename, &source).eprint();
            }
            return ExitCode::from(EXIT_COMPILE);
        }
    }

    // Discover @test functions
    let mut tests: Vec<&fajar_lang::parser::ast::FnDef> = Vec::new();
    for item in &program.items {
        if let fajar_lang::parser::ast::Item::FnDef(fndef) = item {
            if fndef.is_test {
                // Apply filter
                if let Some(pattern) = filter {
                    if !fndef.name.contains(pattern) {
                        continue;
                    }
                }
                tests.push(fndef);
            }
        }
    }

    if tests.is_empty() {
        println!("no tests found in {}", path.display());
        return ExitCode::SUCCESS;
    }

    println!(
        "\nrunning {} test(s) from {}\n",
        tests.len(),
        path.display()
    );

    let mut passed = 0u32;
    let mut failed = 0u32;
    let mut ignored = 0u32;
    let mut failures: Vec<String> = Vec::new();

    for test_fn in &tests {
        let name = &test_fn.name;

        // Check @ignore
        if test_fn.is_ignored && !include_ignored {
            println!("  test {} ... \x1b[33mignored\x1b[0m", name);
            ignored += 1;
            continue;
        }

        // Create a fresh interpreter and load all non-test functions
        let mut interp = Interpreter::new();
        if let Some(parent) = path.parent() {
            interp.set_source_dir(parent.to_path_buf());
        }
        // Load all program definitions (functions, structs, etc.)
        let _ = interp.eval_program(&program);

        // Call the test function
        let result = interp.call_fn(name, vec![]);

        if test_fn.should_panic {
            // @should_panic: expect an error
            match result {
                Err(_) => {
                    println!(
                        "  test {} ... \x1b[32mok\x1b[0m (panicked as expected)",
                        name
                    );
                    passed += 1;
                }
                Ok(_) => {
                    println!(
                        "  test {} ... \x1b[31mFAILED\x1b[0m (expected panic but succeeded)",
                        name
                    );
                    failures.push(format!("{}: expected panic but test succeeded", name));
                    failed += 1;
                }
            }
        } else {
            // Normal test: expect success
            match result {
                Ok(_) => {
                    println!("  test {} ... \x1b[32mok\x1b[0m", name);
                    passed += 1;
                }
                Err(e) => {
                    println!("  test {} ... \x1b[31mFAILED\x1b[0m", name);
                    failures.push(format!("{}: {}", name, e));
                    failed += 1;
                }
            }
        }
    }

    // Summary
    println!();

    // Wire in testing infrastructure: report conformance runner availability.
    let conformance = fajar_lang::testing::stability::ConformanceRunner::new();
    let conformance_count = conformance.test_count();

    if failures.is_empty() {
        println!(
            "test result: \x1b[32mok\x1b[0m. {} passed; {} failed; {} ignored (conformance suite: {} tests available)",
            passed, failed, ignored, conformance_count
        );
        ExitCode::SUCCESS
    } else {
        println!("failures:");
        for f in &failures {
            println!("  {}", f);
        }
        println!();
        println!(
            "test result: \x1b[31mFAILED\x1b[0m. {} passed; {} failed; {} ignored (conformance suite: {} tests available)",
            passed, failed, ignored, conformance_count
        );
        ExitCode::from(EXIT_RUNTIME)
    }
}

/// Runs micro-benchmarks on a Fajar Lang program.
///
/// Every function without parameters, except `main`, is a benchmark. The
/// program goes through the front end once and is loaded once; a benchmark
/// is then a call of its function. A program that does not compile, or a
/// benchmark that ends in a run-time error, fails the command: timings used
/// to be printed for code that never ran.
pub(crate) fn cmd_bench(path: &PathBuf, filter: Option<&str>) -> ExitCode {
    let checked = match super::util::front_end(path) {
        Ok(checked) => checked,
        Err(code) => return code,
    };

    let bench_fns: Vec<&str> = checked
        .program
        .items
        .iter()
        .filter_map(|item| match item {
            fajar_lang::parser::ast::Item::FnDef(f) => Some(f),
            _ => None,
        })
        .filter(|f| f.name != "main" && f.params.is_empty())
        .filter(|f| filter.is_none_or(|pattern| f.name.contains(pattern)))
        .map(|f| f.name.as_str())
        .collect();
    if bench_fns.is_empty() {
        println!("No benchmark functions found (functions with no parameters, excluding main).");
        return ExitCode::SUCCESS;
    }

    let mut interp = Interpreter::new();
    if let Some(parent) = path.parent() {
        interp.set_source_dir(parent.to_path_buf());
    }
    if let Err(e) = interp.eval_source(&checked.source) {
        eprintln!("error: cannot load '{}': {e}", checked.filename);
        return ExitCode::from(EXIT_RUNTIME);
    }

    println!(
        "\nrunning {} benchmark{}",
        bench_fns.len(),
        if bench_fns.len() == 1 { "" } else { "s" }
    );
    for name in bench_fns {
        if let Err(code) = run_benchmark(&mut interp, name) {
            return code;
        }
    }
    println!();
    ExitCode::SUCCESS
}

/// Calls the benchmark function `name` once to warm up and then ten times
/// under the clock, and prints the average. Fails on the first run-time
/// error.
fn run_benchmark(interp: &mut Interpreter, name: &str) -> Result<(), ExitCode> {
    const ITERATIONS: u32 = 10;
    let failed = |e: fajar_lang::interpreter::RuntimeError| {
        eprintln!("error: benchmark '{name}' failed: {e}");
        ExitCode::from(EXIT_RUNTIME)
    };
    interp.call_fn(name, Vec::new()).map_err(failed)?;
    let start = std::time::Instant::now();
    for _ in 0..ITERATIONS {
        interp.call_fn(name, Vec::new()).map_err(failed)?;
    }
    let elapsed = start.elapsed();
    println!(
        "bench {:<40} ... \x1b[33m{:>12?}\x1b[0m/iter ({ITERATIONS} iters, {elapsed:.2?} total)",
        name,
        elapsed / ITERATIONS
    );
    Ok(())
}

pub(crate) fn cmd_hw_info() -> ExitCode {
    let profile = fajar_lang::hw::HardwareProfile::detect();
    print!("{}", profile.display_info());

    // V14 Phase 12: Show FFI library detection
    println!("\n--- External Libraries ---");
    let libs = fajar_lang::ffi_v2::detect_external_libraries();
    for lib in &libs {
        let status = if lib.available {
            "available"
        } else {
            "not found"
        };
        let ver = lib
            .version
            .as_deref()
            .map(|v| format!(" ({v})"))
            .unwrap_or_default();
        println!("  {:<15} {status}{ver}", lib.name);
    }
    if let Some(qemu) = fajar_lang::ffi_v2::detect_qemu() {
        println!("  {:<15} available ({qemu})", "qemu");
    } else {
        println!("  {:<15} not found", "qemu");
    }

    ExitCode::SUCCESS
}

pub(crate) fn cmd_hw_json() -> ExitCode {
    let profile = fajar_lang::hw::HardwareProfile::detect();
    match profile.to_json() {
        Ok(json) => {
            println!("{json}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("error: failed to serialize hardware profile: {e}");
            ExitCode::from(EXIT_RUNTIME)
        }
    }
}

/// `fj verify`: not implemented.
///
/// The command ran the analyzer and then printed a report made of
/// constants: every function "VERIFIED" against integer overflow, every
/// `@kernel` and `@device` function "context safety: verified", and
/// "Memory safety: PASS", whatever the program. Nothing was proven.
///
/// It still runs the front end, so that a program with errors is reported
/// as such, says which checks those are, and then fails: contracts and
/// overflow are not proven by anything.
pub(crate) fn cmd_verify(path: &PathBuf, format: &str, _verbose: bool, _strict: bool) -> ExitCode {
    let checked = match super::util::front_end(path) {
        Ok(checked) => checked,
        Err(code) => return code,
    };
    let functions = checked
        .program
        .items
        .iter()
        .filter(|item| matches!(item, fajar_lang::parser::ast::Item::FnDef(_)))
        .count();
    if format == "json" {
        println!("{{");
        println!("  \"file\": \"{}\",", checked.filename);
        println!("  \"functions\": {functions},");
        println!("  \"checked_by_analyzer\": [\"types\", \"contexts\", \"ownership\"],");
        println!("  \"not_proven\": [\"contracts\", \"integer_overflow\", \"memory_safety\"],");
        println!("  \"status\": \"not_implemented\"");
        println!("}}");
    } else {
        println!(
            "{}: {functions} functions; types, contexts and ownership checked by the analyzer: no errors",
            checked.filename
        );
    }
    super::util::not_implemented(
        "fj verify",
        "contracts (@requires, @ensures), integer overflow and memory safety are not \
         proven. `fj check` reports what the analyzer checks",
    )
}

/// V14: `fj run --cluster` — run in distributed cluster mode.
/// V14: `fj bindgen` — generate FFI bindings from C/C++/Python/Rust headers.
pub(crate) fn cmd_bindgen(
    path: &std::path::Path,
    lang: Option<&str>,
    output: Option<&std::path::Path>,
    _safe_wrappers: bool,
) -> ExitCode {
    use fajar_lang::ffi_v2::bindgen::{BindgenConfig, BindgenLanguage, run_bindgen};

    // Read source file
    let source = match std::fs::read_to_string(path) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("error: cannot read '{}': {e}", path.display());
            return ExitCode::from(EXIT_USAGE);
        }
    };

    // Detect language from extension or --lang flag
    let language = match lang {
        Some("c") => BindgenLanguage::C,
        Some("cpp") | Some("c++") => BindgenLanguage::Cpp,
        Some("python") | Some("py") => BindgenLanguage::Python,
        Some("rust") | Some("rs") => BindgenLanguage::Rust,
        Some(other) => {
            eprintln!("error: unknown language '{other}'. Use: c, cpp, python, rust");
            return ExitCode::from(EXIT_USAGE);
        }
        None => {
            // Auto-detect from extension
            match path.extension().and_then(|e| e.to_str()) {
                Some("h") => BindgenLanguage::C,
                Some("hpp") | Some("hxx") => BindgenLanguage::Cpp,
                Some("pyi") => BindgenLanguage::Python,
                Some("rs") => BindgenLanguage::Rust,
                _ => {
                    eprintln!(
                        "error: cannot detect language for '{}'. Use --lang flag.",
                        path.display()
                    );
                    return ExitCode::from(EXIT_USAGE);
                }
            }
        }
    };

    // Determine output path
    let out_path = match output {
        Some(p) => p.display().to_string(),
        None => {
            let stem = path.file_stem().unwrap_or_default().to_string_lossy();
            format!("{stem}_bindings.fj")
        }
    };

    let config = BindgenConfig::new(&path.display().to_string(), language, &out_path);
    let result = run_bindgen(&config, &source);

    // V18 2.9: Generate FFI-ready bindings with ffi_load_library + ffi_call
    let lib_name = path
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .to_string();
    println!("// Auto-generated by `fj bindgen {}`", path.display());
    println!("// Language: {}", config.language);
    println!("// Items: {}", result.bindings.len());
    println!("// Usage: fj run {out_path}");
    println!();
    println!("// Load the native library");
    println!("let __lib = ffi_load_library(\"lib{lib_name}.so\")");
    println!();

    // Generate function wrappers that use ffi_register + ffi_call
    for binding in &result.bindings {
        // Extract function name from source (look for "fn <name>")
        if let Some(fn_start) = binding.fajar_source.find("fn ") {
            let after_fn = &binding.fajar_source[fn_start + 3..];
            let fn_name: String = after_fn
                .chars()
                .take_while(|c| c.is_alphanumeric() || *c == '_')
                .collect();
            if !fn_name.is_empty() {
                // Count params
                let param_count = binding.fajar_source.matches(':').count().saturating_sub(0); // rough param count
                println!("// Register: {fn_name}");
                println!("ffi_register(0, \"{fn_name}\", \"{fn_name}\", {param_count})");
            }
        }
        println!("{}", binding.fajar_source);
        println!();
    }

    // Summary
    eprintln!(
        "Generated {} binding(s) from {} ({} -> {})",
        result.bindings.len(),
        path.display(),
        config.language,
        out_path,
    );

    ExitCode::SUCCESS
}

/// PQ10.9: Profile CLI command.
pub(crate) fn cmd_profile(path: &PathBuf, top: usize, format: &str) -> ExitCode {
    let source = match read_source(path) {
        Ok(s) => s,
        Err(code) => return code,
    };
    let filename = path.display().to_string();

    // Parse and analyze
    let tokens = match tokenize(&source) {
        Ok(t) => t,
        Err(errors) => {
            for e in &errors {
                FjDiagnostic::from_lex_error(e, &filename, &source).eprint();
            }
            return ExitCode::from(EXIT_COMPILE);
        }
    };
    let program = match parse(tokens) {
        Ok(p) => p,
        Err(errors) => {
            for e in &errors {
                FjDiagnostic::from_parse_error(e, &filename, &source).eprint();
            }
            return ExitCode::from(EXIT_COMPILE);
        }
    };
    if let Err(errors) = analyze(&program) {
        for e in &errors {
            FjDiagnostic::from_semantic_error(e, &filename, &source).eprint();
        }
        return ExitCode::from(EXIT_COMPILE);
    }

    // Create profiling session
    use fajar_lang::profiler::instrument::ProfileSession;
    let mut session = ProfileSession::new();

    // Record top-level execution
    session.enter_fn("<program>", &filename, 1);

    // Execute with interpreter
    let mut interp = fajar_lang::interpreter::Interpreter::new();
    let start = std::time::Instant::now();
    let result = interp.eval_program(&program);
    let elapsed = start.elapsed();

    session.exit_fn();

    match result {
        Ok(_) => {}
        Err(e) => {
            eprintln!("runtime error: {e}");
            return ExitCode::from(EXIT_RUNTIME);
        }
    }

    // Output
    match format {
        "chrome" => {
            println!("{}", session.to_trace());
        }
        "speedscope" => {
            println!("{}", session.to_speedscope_json());
        }
        _ => {
            println!("=== Profile Report ===");
            println!(
                "File: {} | Execution: {:.2}ms",
                filename,
                elapsed.as_secs_f64() * 1000.0
            );
            println!("Calls: {}", session.call_count());
            println!();
            println!("{}", session.report(top));
        }
    }

    ExitCode::SUCCESS
}

/// interpreter's captured GUI state is rendered in a real OS window via
/// `winit` + `softbuffer` (feature-gated behind `gui`).
pub(crate) fn cmd_gui(path: &PathBuf) -> ExitCode {
    let source = match read_source(path) {
        Ok(s) => s,
        Err(code) => return code,
    };

    let mut interp = Interpreter::new_capturing();
    if let Err(e) = interp.eval_source(&source) {
        eprintln!("error: {e}");
        return ExitCode::from(EXIT_COMPILE);
    }
    if let Err(e) = interp.call_main() {
        eprintln!("runtime error: {e}");
        return ExitCode::from(EXIT_RUNTIME);
    }

    // Retrieve GUI state set by gui_* builtins.
    let mut gui_state = interp.take_gui_state();

    // Apply flex layout if gui_layout() was called.
    if gui_state.layout_mode == "row" || gui_state.layout_mode == "column" {
        use fajar_lang::gui::layout::{FlexDirection, FlexLayout, LayoutBox, Size};

        let direction = if gui_state.layout_mode == "row" {
            FlexDirection::Row
        } else {
            FlexDirection::Column
        };
        let layout = FlexLayout {
            direction,
            gap: gui_state.layout_gap as f32,
            padding: fajar_lang::gui::layout::Padding::uniform(gui_state.layout_padding as f32),
            ..Default::default()
        };
        let children: Vec<LayoutBox> = gui_state
            .widgets
            .iter()
            .map(|w| LayoutBox {
                preferred_width: Size::Fixed(w.w as f32),
                preferred_height: Size::Fixed(w.h as f32),
                ..Default::default()
            })
            .collect();
        let container = fajar_lang::gui::layout::Rect::new(
            0.0,
            0.0,
            gui_state.width as f32,
            gui_state.height as f32,
        );
        let rects = layout.compute(&children, container);
        for (widget, rect) in gui_state.widgets.iter_mut().zip(rects.iter()) {
            widget.x = rect.x as u32;
            widget.y = rect.y as u32;
            widget.w = rect.width as u32;
            widget.h = rect.height as u32;
        }
    }

    if gui_state.widgets.is_empty() {
        // No GUI widgets created — just print output.
        for line in interp.get_output() {
            println!("{line}");
        }
        println!("(no GUI widgets created — use gui_window/gui_label/gui_button in your program)");
        return ExitCode::SUCCESS;
    }

    // Print interpreter output before launching window.
    for line in interp.get_output() {
        println!("{line}");
    }

    // Launch real OS window.
    let config = fajar_lang::gui::platform::WindowConfig {
        title: gui_state.title.clone(),
        width: gui_state.width,
        height: gui_state.height,
        ..Default::default()
    };

    println!(
        "[gui] Opening window: \"{}\" ({}x{}), {} widget(s)",
        config.title,
        config.width,
        config.height,
        gui_state.widgets.len()
    );

    // Button state: index → (hovered, pressed).
    let mut button_states: std::collections::HashMap<usize, (bool, bool)> =
        std::collections::HashMap::new();
    // Reusable canvas (allocated once, resized on demand).
    let mut canvas: Option<fajar_lang::gui::widgets::Canvas> = None;
    // Keep interpreter alive for callback invocation.
    let mut interp = interp;

    fajar_lang::gui::platform::run_windowed_interactive(
        config,
        move |buf: &mut [u32], w: u32, h: u32, events: &[fajar_lang::gui::platform::InputEvent]| {
            use fajar_lang::gui::platform::InputEvent;
            use fajar_lang::gui::widgets::{Canvas, Color, Rect};

            // Allocate or resize canvas.
            let c = canvas.get_or_insert_with(|| Canvas::new(w, h, Color::new(45, 45, 45)));
            if c.width != w || c.height != h {
                *c = Canvas::new(w, h, Color::new(45, 45, 45));
            } else {
                c.clear(Color::new(45, 45, 45));
            }

            // Process mouse events → update button hover/pressed state.
            for event in events {
                for (i, widget) in gui_state.widgets.iter().enumerate() {
                    if widget.kind != "button" {
                        continue;
                    }
                    let state = button_states.entry(i).or_insert((false, false));
                    match event {
                        InputEvent::MouseMove { x, y } => {
                            state.0 = *x >= widget.x as f32
                                && *x < (widget.x + widget.w) as f32
                                && *y >= widget.y as f32
                                && *y < (widget.y + widget.h) as f32;
                        }
                        InputEvent::MouseDown { .. } => {
                            if state.0 {
                                state.1 = true;
                            }
                        }
                        InputEvent::MouseUp { .. } => {
                            if state.0 && state.1 {
                                // Invoke callback function if defined.
                                if let Some(ref cb) = widget.on_click {
                                    let call = format!("{cb}()");
                                    if let Err(e) = interp.eval_source(&call) {
                                        eprintln!("[gui] callback {cb}() error: {e}");
                                    }
                                } else {
                                    println!("[gui] Button \"{}\" clicked", widget.text);
                                }
                            }
                            state.1 = false;
                        }
                    }
                }
            }

            // Render each widget using Canvas (with text).
            for (i, widget) in gui_state.widgets.iter().enumerate() {
                let rect = Rect::new(
                    widget.x as f32,
                    widget.y as f32,
                    widget.w as f32,
                    widget.h as f32,
                );
                match widget.kind.as_str() {
                    "label" => {
                        let tx = widget.x as i32 + 2;
                        let ty = widget.y as i32 + (widget.h as i32 - 7) / 2;
                        c.draw_text(tx, ty, &widget.text, Color::WHITE);
                    }
                    "button" => {
                        let (hovered, pressed) =
                            button_states.get(&i).copied().unwrap_or((false, false));
                        let bg = if pressed {
                            Color::new(40, 80, 160)
                        } else if hovered {
                            Color::new(80, 140, 220)
                        } else {
                            Color::new(64, 128, 192)
                        };
                        c.fill_rect(&rect, bg);
                        c.draw_rect(&rect, Color::new(32, 96, 160));
                        let tx = widget.x as i32 + 4;
                        let ty = widget.y as i32 + (widget.h as i32 - 7) / 2;
                        c.draw_text(tx, ty, &widget.text, Color::WHITE);
                    }
                    "rect" => {
                        let color = Color::with_alpha(
                            ((widget.color >> 16) & 0xFF) as u8,
                            ((widget.color >> 8) & 0xFF) as u8,
                            (widget.color & 0xFF) as u8,
                            ((widget.color >> 24) & 0xFF) as u8,
                        );
                        c.fill_rect(&rect, color);
                    }
                    _ => {
                        c.fill_rect(&rect, Color::GRAY);
                    }
                }
            }

            // Copy Canvas pixels → softbuffer u32 buffer.
            for (pixel, src) in buf.iter_mut().zip(c.pixels.iter()) {
                *pixel = src.to_argb_u32();
            }
        },
    );

    ExitCode::SUCCESS
}
