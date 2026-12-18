#![no_main]

//! Printing a parsed query and parsing the result gives back the same AST.
//!
//! Comparing the trees, not only the printed text, matters: a printer that
//! changed a value would print a query that means something else, and that
//! query would print the same way again.

use degremlin::ast::ToGremlin;
use libfuzzer_sys::fuzz_target;
use serde_json::Value;

/// Returns the AST as JSON without spans, which printing changes.
fn shape(query: &degremlin::Query) -> Value {
    /// Removes the span fields of `value` and its children.
    fn strip(value: &mut Value) {
        match value {
            Value::Object(fields) => {
                fields.retain(|key, _| !key.ends_with("span"));
                fields.values_mut().for_each(strip);
            }
            Value::Array(items) => items.iter_mut().for_each(strip),
            _ => {}
        }
    }

    let mut value = serde_json::to_value(query).expect("the AST serializes");
    strip(&mut value);
    value
}

fuzz_target!(|data: &[u8]| {
    let Ok(source) = std::str::from_utf8(data) else {
        return;
    };
    let Ok(ast) = degremlin::parse(source) else {
        return;
    };

    let printed = ast.to_gremlin();
    let reparsed = degremlin::parse(&printed).unwrap_or_else(|e| {
        panic!(
            "the printed query does not parse: {e}\n  input:   {source:?}\n  printed: {printed:?}"
        )
    });
    assert_eq!(
        shape(&ast),
        shape(&reparsed),
        "printing changed the AST\n  input:   {source:?}\n  printed: {printed:?}"
    );
});
