//! Conformance gate against the Apache `TinkerPop` 4.0.0-beta.4 test data.
//!
//! `tests/upstream/` holds the Gherkin feature files of `gremlin-test` and
//! the grammar test files of `gremlin-language` (see its `README.md`).
//!
//! For each Gremlin query of the feature files (the docstrings after
//! `the traversal of` and `the graph initializer of`) this test checks:
//!
//! - `lossless`: the CST text equals the input;
//! - `parse`: `degremlin::parse` accepts the query;
//! - `roundtrip`: printing the AST and parsing the result gives the same
//!   printed text, so printing keeps the query;
//! - `analyze` (feature `hir`): the analysis reports no errors.
//!
//! For the grammar test files it checks:
//!
//! - `value`: every line of `gremlin-values.txt` parses as a value;
//! - `reject-value`: no line of `incorrect-gremlin-values.txt` does;
//! - `reject`: no line of `incorrect-traversals.txt` parses as a query.
//!
//! Known failures are listed in `tests/upstream/known_failures.txt`. The test
//! fails on any failure not in the list and on any listed entry that now
//! passes, so the list can only shrink. Regenerate it with
//! `CONFORMANCE_BLESS=1 cargo test --test conformance`.

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use degremlin::ast::ToGremlin;

/// One query of the corpus.
struct Case {
    /// A stable id: the hex FNV-1a hash of the query text.
    id: String,
    /// The query text.
    source: String,
    /// Where the query comes from, for messages.
    origin: String,
}

/// Returns the directory of the vendored upstream data.
fn upstream_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/upstream")
}

/// Returns the 64-bit FNV-1a hash of `text` as 16 hex digits. The hash is
/// stable across Rust versions, unlike the standard hasher.
fn stable_id(text: &str) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in text.bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }

    format!("{hash:016x}")
}

/// Returns every `.feature` file under `dir`, sorted.
fn feature_files(dir: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).expect("the features directory is readable") {
            let path = entry.expect("the directory entry is readable").path();
            if path.is_dir() {
                stack.push(path);
            } else if path.extension().is_some_and(|e| e == "feature") {
                files.push(path);
            }
        }
    }

    files.sort();
    files
}

/// Returns the docstrings that follow a `the traversal of` or `the graph
/// initializer of` step in `text`.
fn docstrings(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut lines = text.lines();
    while let Some(line) = lines.next() {
        let line = line.trim();
        if !(line.ends_with("the traversal of") || line.ends_with("the graph initializer of")) {
            continue;
        }

        if lines.next().map(str::trim) != Some("\"\"\"") {
            continue;
        }

        let body: Vec<&str> = lines
            .by_ref()
            .take_while(|l| l.trim() != "\"\"\"")
            .collect();
        out.push(body.join("\n"));
    }

    out
}

/// Loads the unique queries of the feature files, in file order.
fn feature_cases() -> Vec<Case> {
    let root = upstream_dir().join("features");
    let mut seen = BTreeSet::new();
    let mut cases = Vec::new();
    for file in feature_files(&root) {
        let text = std::fs::read_to_string(&file).expect("the feature file is readable");
        let origin = file
            .strip_prefix(&root)
            .unwrap_or(&file)
            .display()
            .to_string();
        for source in docstrings(&text) {
            let id = stable_id(&source);
            if seen.insert(id.clone()) {
                cases.push(Case {
                    id,
                    source,
                    origin: origin.clone(),
                });
            }
        }
    }

    cases
}

/// Returns the non-empty, non-comment lines of a grammar test file.
fn grammar_lines(name: &str) -> Vec<String> {
    let path = upstream_dir().join("grammar").join(name);
    std::fs::read_to_string(path)
        .expect("the grammar test file is readable")
        .lines()
        .filter(|l| !l.trim().is_empty() && !l.starts_with('#'))
        .map(str::to_string)
        .collect()
}

/// Returns the problem of `source` under `check`, or `None` if it passes.
/// A panic counts as a problem.
fn run_check(check: &str, source: &str) -> Option<String> {
    std::panic::catch_unwind(|| run_check_inner(check, source))
        .unwrap_or_else(|_| Some(String::from("panicked")))
}

/// Runs `check` on `source` without catching panics.
fn run_check_inner(check: &str, source: &str) -> Option<String> {
    match check {
        "lossless" => {
            let cst = degremlin::parse_cst(source);
            (cst.tree.to_string() != source).then(|| "the CST text differs from the input".into())
        }
        "parse" => degremlin::parse(source)
            .err()
            .map(|e| first_line(&e.to_string())),
        "roundtrip" => roundtrip(source),
        #[cfg(feature = "hir")]
        "analyze" => {
            let query = degremlin::parse(source).ok()?;
            degremlin::analyze(&query)
                .err()
                .map(|e| first_line(&e.to_string()))
        }
        "value" => degremlin::parse(&format!("g.inject({source})"))
            .err()
            .map(|e| first_line(&e.to_string())),
        "reject-value" => degremlin::parse(&format!("g.inject({source})"))
            .is_ok()
            .then(|| "accepted".into()),
        "reject" => degremlin::parse(source).is_ok().then(|| "accepted".into()),
        _ => None,
    }
}

/// Checks that printing the AST of `source` gives a query that parses to
/// the same AST. Without the `serde` feature, it compares the printed text
/// of both ASTs instead, which misses a printer that changes a value the
/// same way twice.
fn roundtrip(source: &str) -> Option<String> {
    let ast = degremlin::parse(source).ok()?;
    let printed = ast.to_gremlin();
    let reparsed = match degremlin::parse(&printed) {
        Ok(query) => query,
        Err(e) => {
            let message = first_line(&e.to_string());
            return Some(format!(
                "the printed query does not parse: {printed}: {message}"
            ));
        }
    };

    (shape(&ast) != shape(&reparsed)).then(|| format!("printing changes the AST: {printed}"))
}

/// Returns the AST as JSON without spans, which printing changes.
#[cfg(feature = "serde")]
fn shape(query: &degremlin::Query) -> serde_json::Value {
    /// Removes the span fields of `value` and its children.
    fn strip(value: &mut serde_json::Value) {
        match value {
            serde_json::Value::Object(fields) => {
                fields.retain(|key, _| !key.ends_with("span"));
                fields.values_mut().for_each(strip);
            }
            serde_json::Value::Array(items) => items.iter_mut().for_each(strip),
            _ => {}
        }
    }

    let mut value = serde_json::to_value(query).expect("the AST serializes");
    strip(&mut value);
    value
}

/// Returns the printed query, as a stand-in for the AST without `serde`.
#[cfg(not(feature = "serde"))]
fn shape(query: &degremlin::Query) -> String {
    query.to_gremlin()
}

/// Returns the first line of `text`.
fn first_line(text: &str) -> String {
    text.lines().next().unwrap_or_default().to_string()
}

/// Returns the query checks that apply with the enabled features.
fn query_checks() -> Vec<&'static str> {
    let mut checks = vec!["lossless", "parse", "roundtrip"];
    if cfg!(feature = "hir") {
        checks.push("analyze");
    }

    checks
}

/// Runs every check and returns the failures as `check id  # message | query`
/// lines, sorted.
fn failures() -> (Vec<String>, usize) {
    let mut out = Vec::new();
    let mut total = 0;
    let cases = feature_cases();
    for case in &cases {
        for check in query_checks() {
            total += 1;
            if let Some(problem) = run_check(check, &case.source) {
                out.push(failure_line(
                    check,
                    &case.id,
                    &problem,
                    &case.source,
                    &case.origin,
                ));
            }
        }
    }

    for (check, file) in [
        ("value", "gremlin-values.txt"),
        ("reject-value", "incorrect-gremlin-values.txt"),
        ("reject", "incorrect-traversals.txt"),
    ] {
        for line in grammar_lines(file) {
            total += 1;
            if let Some(problem) = run_check(check, &line) {
                out.push(failure_line(
                    check,
                    &stable_id(&line),
                    &problem,
                    &line,
                    file,
                ));
            }
        }
    }

    out.sort();
    (out, total)
}

/// Formats one failure line of the known-failures file.
fn failure_line(check: &str, id: &str, problem: &str, source: &str, origin: &str) -> String {
    let flat: String = source.split_whitespace().collect::<Vec<_>>().join(" ");
    let short: String = flat.chars().take(100).collect();
    let problem: String = problem.chars().take(120).collect();
    format!("{check} {id}  # {origin}: {problem} | {short}")
}

/// Returns the `check id` key of a failure line.
fn key(line: &str) -> String {
    line.split_whitespace()
        .take(2)
        .collect::<Vec<_>>()
        .join(" ")
}

/// Counts the analysis warnings over the corpus. A warning on a valid
/// upstream query is a likely false positive, so they must stay rare.
#[cfg(feature = "hir")]
#[test]
fn analysis_warnings_stay_rare() {
    let cases = feature_cases();
    let mut warnings = Vec::new();
    for case in &cases {
        let Ok(query) = degremlin::parse(&case.source) else {
            continue;
        };
        for diagnostic in degremlin::hir::lower(&query).diagnostics {
            warnings.push(failure_line(
                "warning",
                &case.id,
                &diagnostic.kind().to_string(),
                &case.source,
                &case.origin,
            ));
        }
    }

    println!(
        "{} analysis warnings over {} queries",
        warnings.len(),
        cases.len()
    );
    for warning in &warnings {
        println!("  {warning}");
    }

    assert!(
        warnings.len() * 100 <= cases.len(),
        "more than 1% of the corpus queries warn"
    );
}

#[test]
fn conformance() {
    let known_path = upstream_dir().join(if cfg!(feature = "hir") {
        "known_failures.txt"
    } else {
        "known_failures_no_hir.txt"
    });
    let (failures, total) = failures();

    if std::env::var_os("CONFORMANCE_BLESS").is_some() {
        let mut text = String::from(
            "# Known conformance failures; see tests/conformance.rs.\n\
             # Format: <check> <id>  # <origin>: <problem> | <query>\n\
             # Regenerate with: CONFORMANCE_BLESS=1 cargo test --test conformance\n",
        );
        for line in &failures {
            let _ = writeln!(text, "{line}");
        }

        std::fs::write(&known_path, text).expect("the known-failures file is writable");
        return;
    }

    let known: BTreeSet<String> = std::fs::read_to_string(&known_path)
        .unwrap_or_default()
        .lines()
        .filter(|l| !l.starts_with('#') && !l.trim().is_empty())
        .map(key)
        .collect();
    let found: BTreeSet<String> = failures.iter().map(|l| key(l)).collect();
    let new: Vec<&String> = failures
        .iter()
        .filter(|l| !known.contains(&key(l)))
        .collect();
    let fixed: Vec<&String> = known.iter().filter(|k| !found.contains(*k)).collect();

    println!(
        "conformance: {} of {total} checks pass, {} known failures",
        total - failures.len(),
        failures.len()
    );
    assert!(
        new.is_empty() && fixed.is_empty(),
        "new failures:\n{}\n\nfixed (remove from {}):\n{}",
        new.iter()
            .take(50)
            .map(|s| s.as_str())
            .collect::<Vec<_>>()
            .join("\n"),
        known_path.display(),
        fixed
            .iter()
            .map(|s| s.as_str())
            .collect::<Vec<_>>()
            .join("\n"),
    );
}
