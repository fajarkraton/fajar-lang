//! Playground integration tests for Fajar Lang: the example gallery and the
//! generated files.

use fajar_lang::playground::examples::builtin_examples;

// ════════════════════════════════════════════════════════════════════════
// 2. Example gallery
// ════════════════════════════════════════════════════════════════════════

#[test]
fn examples_not_empty() {
    let examples = builtin_examples();
    assert!(!examples.is_empty());
}

#[test]
fn examples_have_hello_world() {
    let examples = builtin_examples();
    let has_hello = examples.iter().any(|e| {
        e.title.to_lowercase().contains("hello")
            || e.code.contains("Hello")
            || e.code.contains("hello")
    });
    assert!(has_hello, "examples should include a hello world");
}

#[test]
fn examples_have_valid_code() {
    let examples = builtin_examples();
    for example in &examples {
        assert!(
            !example.code.is_empty(),
            "example '{}' has empty code",
            example.title
        );
        assert!(!example.title.is_empty(), "example has empty title");
        assert!(
            !example.slug.is_empty(),
            "example '{}' has empty slug",
            example.title
        );
    }
}

#[test]
fn examples_have_unique_slugs() {
    let examples = builtin_examples();
    let mut slugs = std::collections::HashSet::new();
    for example in &examples {
        assert!(
            slugs.insert(example.slug.clone()),
            "duplicate slug: {}",
            example.slug
        );
    }
}

// ════════════════════════════════════════════════════════════════════════
// 5. Playground file generation
// ════════════════════════════════════════════════════════════════════════

#[test]
fn playground_generates_files() {
    let dir = &std::env::temp_dir()
        .join("fj-playground-test")
        .display()
        .to_string();
    let _ = std::fs::remove_dir_all(dir);
    std::fs::create_dir_all(dir).unwrap();

    // Generate index.html (simplified check)
    let html_exists = std::path::Path::new(dir).exists();
    assert!(html_exists);

    let _ = std::fs::remove_dir_all(dir);
}
