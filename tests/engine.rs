//! Runs the `TinkerPop` feature files against the engine and [`MemoryGraph`].
//!
//! The test runs each scenario on the modern graph or the empty graph and compares the
//! results with the expected table. The other graphs (crew, grateful and so on) need
//! data files that the repository does not vendor, so their scenarios are skipped.
//!
//! `tests/engine_known_failures.txt` lists the scenarios that fail. The list can only
//! shrink: a new failure fails the test, and so does a listed scenario that passes.
//! Run with `ENGINE_BLESS=1` to rewrite the list.

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path as FsPath, PathBuf};

use degremlin::engine::{
    Element, EngineErrorKind, Graph, Limits, MemoryGraph, Object, Options, Path, Token,
    VertexProperty, run_mut_with, run_with,
};

/// The feature files directory.
const FEATURES: &str = "tests/upstream/features";

/// The known-failures file.
const KNOWN_FAILURES: &str = "tests/engine_known_failures.txt";

/// The Gremlin text that builds the modern graph, from the `TinkerPop` docs.
const MODERN: &str = r#"g.addV("person").property(T.id, 1).property("name", "marko").property("age", 29).as("marko").
  addV("person").property(T.id, 2).property("name", "vadas").property("age", 27).as("vadas").
  addV("software").property(T.id, 3).property("name", "lop").property("lang", "java").as("lop").
  addV("person").property(T.id, 4).property("name","josh").property("age", 32).as("josh").
  addV("software").property(T.id, 5).property("name", "ripple").property("lang", "java").as("ripple").
  addV("person").property(T.id, 6).property("name", "peter").property("age", 35).as('peter').
  addE("knows").from("marko").to("vadas").property(T.id, 7).property("weight", 0.5).
  addE("knows").from("marko").to("josh").property(T.id, 8).property("weight", 1.0).
  addE("created").from("marko").to("lop").property(T.id, 9).property("weight", 0.4).
  addE("created").from("josh").to("ripple").property(T.id, 10).property("weight", 1.0).
  addE("created").from("josh").to("lop").property(T.id, 11).property("weight", 0.4).
  addE("created").from("peter").to("lop").property(T.id, 12).property("weight", 0.2)"#;

/// One scenario of a feature file.
#[derive(Debug, Default)]
struct Scenario {
    /// The scenario name, unique across the feature files.
    name: String,
    /// The tags of the scenario.
    tags: Vec<String>,
    /// The graph name of `Given the … graph`.
    graph: String,
    /// The graph initializer, if any.
    initializer: Option<String>,
    /// The parameters: name and notation.
    params: Vec<(String, String)>,
    /// True if the scenario uses side effects that the harness does not supply.
    side_effects: bool,
    /// The traversal text.
    traversal: String,
    /// True for `When iterated next`.
    next: bool,
    /// The expectations, in the order of the feature file.
    then: Vec<Then>,
    /// The `the graph should return N for count of "…"` checks.
    counts: Vec<(usize, String)>,
}

/// The expected outcome of a scenario.
#[derive(Debug, Default)]
enum Then {
    /// No expectation the harness supports.
    #[default]
    Unsupported,
    /// The results, in any order.
    Unordered(Vec<String>),
    /// The results, in this order.
    Ordered(Vec<String>),
    /// The results are a subset of these rows.
    Of(Vec<String>),
    /// No results.
    Empty,
    /// This many results.
    Count(usize),
    /// The traversal fails.
    Error,
}

/// What happened to one scenario.
#[derive(Debug, PartialEq, Eq)]
enum Outcome {
    /// The results match.
    Pass,
    /// The scenario needs data or features that the harness does not have.
    Skip,
    /// The results do not match, with the reason.
    Fail(String),
}

#[test]
fn feature_files() {
    let modern = load_modern();
    let mut passed = 0_usize;
    let mut skipped = 0_usize;
    let mut failures = BTreeSet::new();
    let mut report = String::new();
    for scenario in scenarios() {
        match run_scenario(&scenario, &modern) {
            Outcome::Pass => passed = passed.saturating_add(1),
            Outcome::Skip => skipped = skipped.saturating_add(1),
            Outcome::Fail(reason) => {
                writeln!(report, "{}: {reason}", scenario.name).unwrap();
                failures.insert(scenario.name);
            }
        }
    }

    let total = passed + failures.len();
    println!("engine: {passed} of {total} scenarios pass, {skipped} skipped");
    if std::env::var_os("ENGINE_VERBOSE").is_some() {
        println!("{report}");
    }

    check_known_failures(&failures);
}

/// Compares `failures` with the known-failures file, or rewrites it with
/// `ENGINE_BLESS=1`.
fn check_known_failures(failures: &BTreeSet<String>) {
    if std::env::var_os("ENGINE_BLESS").is_some() {
        let mut text = String::from(
            "# Feature-file scenarios that the engine fails. Regenerate with ENGINE_BLESS=1.\n",
        );
        for name in failures {
            writeln!(text, "{name}").unwrap();
        }
        fs::write(KNOWN_FAILURES, text).unwrap();
        return;
    }

    let known: BTreeSet<String> = fs::read_to_string(KNOWN_FAILURES)
        .unwrap_or_default()
        .lines()
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(str::to_string)
        .collect();
    let new: Vec<&String> = failures.difference(&known).collect();
    let fixed: Vec<&String> = known.difference(failures).collect();
    assert!(new.is_empty(), "new engine failures: {new:#?}");
    assert!(
        fixed.is_empty(),
        "scenarios now pass; remove them from {KNOWN_FAILURES}: {fixed:#?}"
    );
}

/// Returns the modern graph.
fn load_modern() -> MemoryGraph {
    let mut graph = MemoryGraph::new();
    let query = degremlin::parse(MODERN).unwrap();
    run_mut_with(&mut graph, &query, &options(Vec::new())).unwrap();
    assert_eq!((graph.vertex_count(), graph.edge_count()), (6, 6));
    graph
}

/// Returns the run options with `params` and small limits.
fn options(params: Vec<(String, Object)>) -> Options {
    let mut options = Options::default().with_limits(
        Limits::default()
            .with_max_traversers(100_000)
            .with_max_loops(100),
    );
    options.params = params;
    options
}

/// Runs one scenario.
fn run_scenario(scenario: &Scenario, modern: &MemoryGraph) -> Outcome {
    if scenario.tags.iter().any(|t| t == "@GraphComputerOnly") || scenario.side_effects {
        return Outcome::Skip;
    }

    let mut graph = match scenario.graph.as_str() {
        "modern" => modern.clone(),
        "empty" => MemoryGraph::new(),
        _ => return Outcome::Skip,
    };
    if let Some(init) = &scenario.initializer {
        let result = degremlin::parse(init)
            .map_err(|e| e.to_string())
            .and_then(|q| {
                run_mut_with(&mut graph, &q, &options(Vec::new())).map_err(|e| e.to_string())
            });
        if let Err(err) = result {
            return Outcome::Fail(format!("initializer: {err}"));
        }
    }

    match run_checked(scenario, &mut graph) {
        Ok(()) => Outcome::Pass,
        Err(reason) => Outcome::Fail(reason),
    }
}

/// Runs the traversal and the count checks of `scenario`.
fn run_checked(scenario: &Scenario, graph: &mut MemoryGraph) -> Result<(), String> {
    let mut params = Vec::new();
    for (name, notation) in &scenario.params {
        params.push((name.clone(), parse_notation(notation, graph)?));
    }

    let query = degremlin::parse(&scenario.traversal).map_err(|e| format!("parse: {e}"))?;
    let result = run_mut_with(graph, &query, &options(params.clone()));
    if scenario.then.iter().any(|t| matches!(t, Then::Error)) {
        return match result {
            Err(err) if is_failure_kind(err.kind) => Ok(()),
            Err(err) => Err(err.to_string()),
            Ok(objects) => Err(format!("expected an error, got {} results", objects.len())),
        };
    }

    let mut objects = result.map_err(|e| e.to_string())?;
    if scenario.next {
        objects = match objects.into_iter().next() {
            Some(Object::List(items) | Object::Set(items)) => items,
            Some(other) => vec![other],
            None => Vec::new(),
        };
    }

    let objects: Vec<Object> = objects.into_iter().map(normalize).collect();
    if scenario.then.is_empty() {
        return Err("the scenario has no expectation".to_string());
    }

    for then in &scenario.then {
        check_results(then, &objects, graph)?;
    }
    for (count, text) in &scenario.counts {
        let query = degremlin::parse(text).map_err(|e| format!("parse count query: {e}"))?;
        let found = run_with(graph, &query, &options(params.clone())).map_err(|e| e.to_string())?;
        let found = match found.as_slice() {
            [Object::Long(n)] => usize::try_from(*n).unwrap_or(usize::MAX),
            other => other.len(),
        };
        if found != *count {
            return Err(format!(
                "count of `{text}`: expected {count}, found {found}"
            ));
        }
    }

    Ok(())
}

/// Returns true if `kind` is an error that a traversal can expect: a failure of the
/// query, not a gap or a limit of the engine.
fn is_failure_kind(kind: EngineErrorKind) -> bool {
    matches!(
        kind,
        EngineErrorKind::Invalid
            | EngineErrorKind::Arithmetic
            | EngineErrorKind::Graph
            | EngineErrorKind::ReadOnly
    )
}

/// Compares `objects` with the expectation `then`.
fn check_results(then: &Then, objects: &[Object], graph: &MemoryGraph) -> Result<(), String> {
    let expected = |rows: &[String]| -> Result<Vec<Object>, String> {
        rows.iter().map(|r| parse_notation(r, graph)).collect()
    };
    let show = || {
        objects
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join(", ")
    };
    match then {
        Then::Unsupported => Err("the expectation is not supported".to_string()),
        Then::Error => Ok(()),
        Then::Empty if objects.is_empty() => Ok(()),
        Then::Empty => Err(format!("expected no results, got [{}]", show())),
        Then::Count(n) if objects.len() == *n => Ok(()),
        Then::Count(n) => Err(format!("expected {n} results, got {}", objects.len())),
        Then::Ordered(rows) => {
            let expected = expected(rows)?;
            if expected.as_slice() == objects {
                Ok(())
            } else {
                Err(format!(
                    "expected ordered [{}], got [{}]",
                    rows.join(", "),
                    show()
                ))
            }
        }
        Then::Unordered(rows) => {
            let mut expected = expected(rows)?;
            let all_found = objects
                .iter()
                .all(|o| match expected.iter().position(|e| e == o) {
                    Some(index) => {
                        expected.swap_remove(index);
                        true
                    }
                    None => false,
                });
            if all_found && expected.is_empty() {
                Ok(())
            } else {
                Err(format!("expected [{}], got [{}]", rows.join(", "), show()))
            }
        }
        Then::Of(rows) => {
            let expected = expected(rows)?;
            if objects.iter().all(|o| expected.contains(o)) {
                Ok(())
            } else {
                Err(format!(
                    "expected a subset of [{}], got [{}]",
                    rows.join(", "),
                    show()
                ))
            }
        }
    }
}

/// Removes the labels of the paths in `object`, which the notation does not have.
fn normalize(object: Object) -> Object {
    match object {
        Object::Path(path) => Object::Path(Path {
            steps: path
                .steps
                .into_iter()
                .map(|(o, _)| (normalize(o), Vec::new()))
                .collect(),
        }),
        Object::List(items) => Object::List(items.into_iter().map(normalize).collect()),
        Object::Set(items) => Object::Set(items.into_iter().map(normalize).collect()),
        Object::Map(entries) => Object::Map(
            entries
                .into_iter()
                .map(|(k, v)| (normalize(k), normalize(v)))
                .collect(),
        ),
        other => other,
    }
}

/// Returns all scenarios of all feature files.
fn scenarios() -> Vec<Scenario> {
    let mut files = Vec::new();
    collect_features(FsPath::new(FEATURES), &mut files);
    files.sort();
    files
        .iter()
        .flat_map(|f| parse_feature(&fs::read_to_string(f).unwrap()))
        .collect()
}

/// Adds the `.feature` files under `dir` to `files`.
fn collect_features(dir: &FsPath, files: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            collect_features(&path, files);
        } else if path.extension().is_some_and(|e| e == "feature") {
            files.push(path);
        }
    }
}

/// Parses the scenarios of one feature file.
fn parse_feature(text: &str) -> Vec<Scenario> {
    let lines: Vec<&str> = text.lines().map(str::trim).collect();
    let mut scenarios = Vec::new();
    let mut tags = Vec::new();
    let mut current: Option<Scenario> = None;
    let mut i = 0;
    while let Some(&line) = lines.get(i) {
        i = i.saturating_add(1);
        if line.starts_with('@') {
            tags.extend(line.split_whitespace().map(str::to_string));
        } else if let Some(name) = line.strip_prefix("Scenario:") {
            scenarios.extend(current.take());
            current = Some(Scenario {
                name: name.trim().to_string(),
                tags: std::mem::take(&mut tags),
                ..Scenario::default()
            });
        } else if let Some(scenario) = current.as_mut() {
            parse_step(scenario, line, &lines, &mut i);
        }
    }

    scenarios.extend(current);
    scenarios
}

/// Reads a docstring that starts at `lines[*i]`, and moves `*i` past it.
fn docstring(lines: &[&str], i: &mut usize) -> String {
    let mut text = Vec::new();
    if lines.get(*i) == Some(&"\"\"\"") {
        *i = i.saturating_add(1);
        while let Some(line) = lines.get(*i) {
            *i = i.saturating_add(1);
            if *line == "\"\"\"" {
                break;
            }
            text.push(*line);
        }
    }

    text.join("\n")
}

/// Reads the rows of a table that starts at `lines[*i]`, without the header, and
/// moves `*i` past it.
fn table(lines: &[&str], i: &mut usize) -> Vec<String> {
    let mut rows = Vec::new();
    while let Some(line) = lines.get(*i).filter(|l| l.starts_with('|')) {
        *i = i.saturating_add(1);
        rows.push(line.trim_matches('|').trim().to_string());
    }

    rows.into_iter().skip(1).collect()
}

/// Applies one Gherkin step line to `scenario`.
fn parse_step(scenario: &mut Scenario, line: &str, lines: &[&str], i: &mut usize) {
    let step = line
        .trim_start_matches("Given ")
        .trim_start_matches("And ")
        .trim_start_matches("When ")
        .trim_start_matches("Then ");
    if let Some(graph) = step
        .strip_prefix("the ")
        .and_then(|s| s.strip_suffix(" graph"))
    {
        scenario.graph = graph.to_string();
    } else if step == "the graph initializer of" {
        scenario.initializer = Some(docstring(lines, i));
    } else if step == "the traversal of" {
        scenario.traversal = docstring(lines, i);
    } else if let Some(rest) = step.strip_prefix("using the parameter ") {
        if let Some((name, value)) = rest.split_once(" defined as ") {
            scenario.params.push((name.to_string(), unquote(value)));
        }
    } else if step.starts_with("using the side effect") {
        scenario.side_effects = true;
    } else if step == "iterated next" {
        scenario.next = true;
    } else if step == "the intent" {
        docstring(lines, i);
    } else {
        parse_then(scenario, step, lines, i);
    }
}

/// Applies one expectation step to `scenario`.
fn parse_then(scenario: &mut Scenario, step: &str, lines: &[&str], i: &mut usize) {
    if step == "the result should be unordered" {
        scenario.then.push(Then::Unordered(table(lines, i)));
    } else if step == "the result should be ordered" {
        scenario.then.push(Then::Ordered(table(lines, i)));
    } else if step == "the result should be of" {
        scenario.then.push(Then::Of(table(lines, i)));
    } else if step == "the result should be empty" {
        scenario.then.push(Then::Empty);
    } else if let Some(n) = step.strip_prefix("the result should have a count of ") {
        scenario
            .then
            .push(Then::Count(n.trim().parse().unwrap_or(usize::MAX)));
    } else if step.starts_with("the traversal will raise an error") {
        scenario.then.push(Then::Error);
    } else if let Some(rest) = step.strip_prefix("the graph should return ")
        && let Some((n, query)) = rest.split_once(" for count of ")
    {
        let count = n.trim().parse().unwrap_or(usize::MAX);
        scenario.counts.push((count, unquote(query)));
    }
}

/// Returns the text of a quoted step argument, with `\"` unescaped.
fn unquote(text: &str) -> String {
    text.trim().trim_matches('"').replace("\\\"", "\"")
}

/// Parses the result notation of the feature files, such as `v[marko]` or `d[1].l`.
fn parse_notation(text: &str, graph: &MemoryGraph) -> Result<Object, String> {
    let text = text.trim();
    match text {
        "null" => return Ok(Object::Null),
        "true" | "false" => return Ok(Object::Bool(text == "true")),
        _ => {}
    }

    let Some((prefix, rest)) = text.split_once('[') else {
        return Ok(Object::String(text.to_string()));
    };
    let Some(end) = closing_bracket(rest) else {
        return Ok(Object::String(text.to_string()));
    };
    let (inner, suffix) = (&rest[..end], &rest[end.saturating_add(1)..]);
    match prefix {
        "d" => number(inner, suffix.trim_start_matches('.')),
        "v" => element_ref(vertex(graph, inner)?, suffix, Object::Vertex),
        "e" => element_ref(edge(graph, inner)?, suffix, Object::Edge),
        "vp" => vertex_property(graph, inner),
        "l" => Ok(Object::List(list(inner, graph)?)),
        "s" => Ok(Object::Set(list(inner, graph)?)),
        "p" => {
            let steps = list(inner, graph)?
                .into_iter()
                .map(|o| (o, Vec::new()))
                .collect();
            Ok(Object::Path(Path { steps }))
        }
        "m" => {
            let value: serde_json::Value =
                serde_json::from_str(inner).map_err(|e| format!("map {inner}: {e}"))?;
            json_object(&value, graph)
        }
        "t" => Token::from_name(inner)
            .map(Object::Token)
            .ok_or_else(|| format!("token {inner}")),
        "M" => Ok(Object::String(format!("Merge.{inner}"))),
        "D" => Ok(Object::String(inner.to_uppercase())),
        "str" => Ok(Object::String(inner.to_string())),
        "c" | "char" | "dt" | "dur" | "bin" | "geo" | "uuid" | "prop" => {
            Err(format!("the notation {prefix}[ is not supported"))
        }
        _ => Ok(Object::String(text.to_string())),
    }
}

/// Returns the index of the `]` that closes the bracket opened before `text`.
fn closing_bracket(text: &str) -> Option<usize> {
    let mut depth = 0_i32;
    for (i, c) in text.char_indices() {
        match c {
            '[' | '{' => depth = depth.saturating_add(1),
            ']' if depth == 0 => return Some(i),
            ']' | '}' => depth = depth.saturating_sub(1),
            _ => {}
        }
    }

    None
}

/// Parses the comma-separated items of a list notation.
fn list(text: &str, graph: &MemoryGraph) -> Result<Vec<Object>, String> {
    let mut items = Vec::new();
    let mut depth = 0_i32;
    let mut start = 0;
    for (i, c) in text.char_indices() {
        match c {
            '[' | '{' => depth = depth.saturating_add(1),
            ']' | '}' => depth = depth.saturating_sub(1),
            ',' if depth == 0 => {
                items.push(&text[start..i]);
                start = i.saturating_add(1);
            }
            _ => {}
        }
    }
    if !text.trim().is_empty() {
        items.push(&text[start..]);
    }

    items
        .into_iter()
        .map(|i| parse_notation(i, graph))
        .collect()
}

/// Converts a JSON value of a map notation: strings are notation, too.
fn json_object(value: &serde_json::Value, graph: &MemoryGraph) -> Result<Object, String> {
    use serde_json::Value as J;
    Ok(match value {
        J::Null => Object::Null,
        J::Bool(b) => Object::Bool(*b),
        J::Number(n) => match n.as_i64() {
            Some(i) => i32::try_from(i).map_or(Object::Long(i), Object::Int),
            None => Object::Double(n.as_f64().unwrap_or(f64::NAN)),
        },
        J::String(s) => parse_notation(s, graph)?,
        J::Array(items) => Object::List(
            items
                .iter()
                .map(|i| json_object(i, graph))
                .collect::<Result<_, _>>()?,
        ),
        J::Object(entries) => Object::Map(
            entries
                .iter()
                .map(|(k, v)| Ok((parse_notation(k, graph)?, json_object(v, graph)?)))
                .collect::<Result<_, String>>()?,
        ),
    })
}

/// Parses a number notation `d[value].type`.
fn number(value: &str, kind: &str) -> Result<Object, String> {
    fn err<E>(_: E) -> String {
        "invalid number notation".to_string()
    }
    let float = || -> Result<f64, String> {
        match value {
            "NaN" => Ok(f64::NAN),
            "Infinity" => Ok(f64::INFINITY),
            "-Infinity" => Ok(f64::NEG_INFINITY),
            _ => value.parse::<f64>().map_err(err),
        }
    };
    Ok(match kind {
        "b" => Object::Byte(value.parse().map_err(err)?),
        "s" => Object::Short(value.parse().map_err(err)?),
        "i" => Object::Int(value.parse().map_err(err)?),
        "l" => Object::Long(value.parse().map_err(err)?),
        "n" => Object::BigInt(value.parse().map_err(err)?),
        "f" => Object::Float(value.parse().map_err(err)?),
        "d" | "" => Object::Double(float()?),
        "m" => Object::Decimal(float()?),
        other => return Err(format!("number type {other}")),
    })
}

/// Returns the element, its id, or its id as a string, for the suffix of `v[name]`
/// or `e[spec]`. `wrap` makes the element object.
fn element_ref(
    element: Element,
    suffix: &str,
    wrap: fn(Element) -> Object,
) -> Result<Object, String> {
    match suffix {
        "" => Ok(wrap(element)),
        ".id" => Ok(*element.id),
        ".sid" => Ok(Object::String(element.id.to_string())),
        other => Err(format!("element suffix {other}")),
    }
}

/// Returns the vertex whose `name` property is `name`.
fn vertex(graph: &MemoryGraph, name: &str) -> Result<Element, String> {
    graph
        .vertices()
        .into_iter()
        .find(|v| {
            graph
                .vertex_properties(v)
                .iter()
                .any(|p| p.key == "name" && p.value.as_str() == Some(name))
        })
        .ok_or_else(|| format!("no vertex named {name}"))
}

/// Returns the edge of the notation `out-label->in`, as an edge object wrapped by
/// [`element_ref`]. The suffix is handled by the caller.
fn edge(graph: &MemoryGraph, spec: &str) -> Result<Element, String> {
    let (out, rest) = spec.split_once('-').ok_or_else(|| format!("edge {spec}"))?;
    let (label, into) = rest
        .split_once("->")
        .ok_or_else(|| format!("edge {spec}"))?;
    let out = vertex(graph, out)?;
    let into = vertex(graph, into)?;
    graph
        .out_edges(&out)
        .into_iter()
        .find(|e| e.label == label && graph.edge_vertices(e).is_some_and(|(_, i)| i == into))
        .ok_or_else(|| format!("no edge {spec}"))
}

/// Returns the vertex property of the notation `name-key->value`.
fn vertex_property(graph: &MemoryGraph, spec: &str) -> Result<Object, String> {
    let (name, rest) = spec.split_once('-').ok_or_else(|| format!("vp {spec}"))?;
    let (key, value) = rest.split_once("->").ok_or_else(|| format!("vp {spec}"))?;
    let value = parse_notation(value, graph)?;
    graph
        .vertex_properties(&vertex(graph, name)?)
        .into_iter()
        .find(|p: &VertexProperty| p.key == key && p.value == value)
        .map(|p| Object::VertexProperty(Box::new(p)))
        .ok_or_else(|| format!("no vertex property {spec}"))
}
