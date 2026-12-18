//! Reads the Gremlin queries of the vendored Apache `TinkerPop` feature files.
//!
//! The conformance test and the benchmarks include this file with `#[path]`.

use std::path::{Path, PathBuf};

/// Returns the directory of the vendored upstream data.
pub fn upstream_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/upstream")
}

/// Returns every `.feature` file under `dir`, sorted.
pub fn feature_files(dir: &Path) -> Vec<PathBuf> {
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
pub fn docstrings(text: &str) -> Vec<String> {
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
