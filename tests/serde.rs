//! The AST, the HIR and the errors serialize to JSON.

use serde_json::Value;

#[test]
fn ast_serializes() {
    let query = degremlin::parse("g.V().has('name', P.eq('marko')).out('knows')").unwrap();
    let json = serde_json::to_value(&query).unwrap();
    let text = json.to_string();
    assert!(text.contains("\"marko\""), "{text}");
    assert!(text.contains("\"knows\""), "{text}");
}

#[test]
fn hir_serializes() {
    let query = degremlin::parse("g.V().outE().as('e').inV().select('e')").unwrap();
    let hir = degremlin::hir::lower(&query);
    let json = serde_json::to_value(&hir).unwrap();
    let steps = &json["statements"][0]["traversal"]["steps"];
    let outputs: Vec<&str> = steps
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|s| s["output"].as_str())
        .collect();
    assert_eq!(outputs, ["Vertex", "Edge", "Vertex", "Edge"]);
}

#[test]
fn errors_serialize() {
    let err = degremlin::parse("g.V().outt()").unwrap_err();
    let json = serde_json::to_value(&err).unwrap();
    assert_eq!(json["span"], serde_json::json!({ "start": 6, "end": 10 }));
    assert!(matches!(json["kind"], Value::Object(_)), "{json}");
}
