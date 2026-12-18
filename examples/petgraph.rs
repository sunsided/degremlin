//! Runs Gremlin traversals against a petgraph `StableGraph`.
//!
//! The example wraps a `StableGraph` in a store that implements the engine traits
//! `Graph` and `GraphMut`. It loads the `TinkerPop` "modern" graph with a traversal
//! from the query builder, runs read queries, changes the graph with Gremlin, and
//! reads the change back through petgraph.
//!
//! ```text
//! cargo run --example petgraph --features engine,builder
//! ```

use std::process::ExitCode;

use degremlin::builder::{__, GraphTraversal, Gremlin, Order, P, Scope, T, g};
use degremlin::engine::{
    Cardinality, Element, EngineError, Graph, GraphError, GraphMut, Object, Property,
    VertexProperty, run, run_mut,
};
use petgraph::Direction;
use petgraph::stable_graph::{EdgeIndex, NodeIndex, StableGraph};

/// The weight of a petgraph node: a vertex and its properties.
#[derive(Debug, Clone)]
struct Node {
    /// The vertex: its Gremlin id and label.
    element: Element,
    /// The properties: id, key and value, in insertion order.
    properties: Vec<(Object, String, Object)>,
}

/// The weight of a petgraph edge: an edge and its properties.
#[derive(Debug, Clone)]
struct Link {
    /// The edge: its Gremlin id and label.
    element: Element,
    /// The properties: key and value, in insertion order.
    properties: Vec<(String, Object)>,
}

/// A property graph on a petgraph `StableGraph`. A stable graph keeps its indexes
/// valid when nodes and edges are removed.
#[derive(Debug, Default)]
struct PetGraph {
    /// The graph.
    graph: StableGraph<Node, Link>,
    /// The last id that the store gave to an element or a property without an id.
    last_id: i64,
}

impl PetGraph {
    /// Returns the node index of `vertex`.
    ///
    /// shortcut: a linear scan; keep a map from Gremlin ids to indexes for big graphs.
    fn node(&self, vertex: &Element) -> Option<NodeIndex> {
        self.graph.node_indices().find(|&i| {
            self.graph
                .node_weight(i)
                .is_some_and(|n| n.element == *vertex)
        })
    }

    /// Returns the edge index of `edge`. A linear scan, as for [`PetGraph::node`].
    fn link(&self, edge: &Element) -> Option<EdgeIndex> {
        self.graph.edge_indices().find(|&i| {
            self.graph
                .edge_weight(i)
                .is_some_and(|l| l.element == *edge)
        })
    }

    /// Returns a new id.
    fn fresh_id(&mut self) -> Object {
        self.last_id = self.last_id.saturating_add(1);
        Object::Long(self.last_id)
    }

    /// Returns the node weight of `vertex`, for a change.
    fn node_mut(&mut self, vertex: &Element) -> Result<&mut Node, GraphError> {
        let index = self.node(vertex).ok_or_else(|| missing(&vertex.id))?;
        self.graph
            .node_weight_mut(index)
            .ok_or_else(|| missing(&vertex.id))
    }

    /// Returns the edge weight of `edge`, for a change.
    fn link_mut(&mut self, edge: &Element) -> Result<&mut Link, GraphError> {
        let index = self.link(edge).ok_or_else(|| missing(&edge.id))?;
        self.graph
            .edge_weight_mut(index)
            .ok_or_else(|| missing(&edge.id))
    }

    /// Returns the edges of `vertex` in `direction`.
    fn incident(&self, vertex: &Element, direction: Direction) -> Vec<Element> {
        let Some(index) = self.node(vertex) else {
            return Vec::new();
        };

        self.graph
            .edges_directed(index, direction)
            .map(|e| e.weight().element.clone())
            .collect()
    }
}

/// Returns the error for an element that does not exist.
fn missing(id: &Object) -> GraphError {
    GraphError::new(format!("element {id} does not exist"))
}

impl Graph for PetGraph {
    fn vertices(&self) -> Vec<Element> {
        self.graph
            .node_weights()
            .map(|n| n.element.clone())
            .collect()
    }

    fn edges(&self) -> Vec<Element> {
        self.graph
            .edge_weights()
            .map(|l| l.element.clone())
            .collect()
    }

    fn vertex(&self, id: &Object) -> Option<Element> {
        self.graph
            .node_weights()
            .find(|n| *n.element.id == *id)
            .map(|n| n.element.clone())
    }

    fn edge(&self, id: &Object) -> Option<Element> {
        self.graph
            .edge_weights()
            .find(|l| *l.element.id == *id)
            .map(|l| l.element.clone())
    }

    fn vertex_properties(&self, vertex: &Element) -> Vec<VertexProperty> {
        let Some(node) = self.node(vertex).and_then(|i| self.graph.node_weight(i)) else {
            return Vec::new();
        };

        node.properties
            .iter()
            .map(|(id, key, value)| VertexProperty {
                id: id.clone(),
                key: key.clone(),
                value: value.clone(),
                vertex: node.element.clone(),
            })
            .collect()
    }

    fn edge_properties(&self, edge: &Element) -> Vec<Property> {
        let Some(link) = self.link(edge).and_then(|i| self.graph.edge_weight(i)) else {
            return Vec::new();
        };

        link.properties
            .iter()
            .map(|(key, value)| Property {
                key: key.clone(),
                value: value.clone(),
                edge: link.element.clone(),
            })
            .collect()
    }

    fn out_edges(&self, vertex: &Element) -> Vec<Element> {
        self.incident(vertex, Direction::Outgoing)
    }

    fn in_edges(&self, vertex: &Element) -> Vec<Element> {
        self.incident(vertex, Direction::Incoming)
    }

    fn edge_vertices(&self, edge: &Element) -> Option<(Element, Element)> {
        let (out, into) = self.graph.edge_endpoints(self.link(edge)?)?;
        let element = |i: NodeIndex| self.graph.node_weight(i).map(|n| n.element.clone());
        Some((element(out)?, element(into)?))
    }
}

impl GraphMut for PetGraph {
    fn add_vertex(&mut self, id: Option<Object>, label: &str) -> Result<Element, GraphError> {
        let id = match id {
            Some(id) if self.vertex(&id).is_some() => {
                return Err(GraphError::new(format!("vertex {id} already exists")));
            }
            Some(id) => id,
            None => self.fresh_id(),
        };
        let element = Element::new(id, label);
        self.graph.add_node(Node {
            element: element.clone(),
            properties: Vec::new(),
        });

        Ok(element)
    }

    fn add_edge(
        &mut self,
        id: Option<Object>,
        label: &str,
        out: &Element,
        into: &Element,
    ) -> Result<Element, GraphError> {
        let from = self.node(out).ok_or_else(|| missing(&out.id))?;
        let to = self.node(into).ok_or_else(|| missing(&into.id))?;
        let id = id.unwrap_or_else(|| self.fresh_id());
        let element = Element::new(id, label);
        self.graph.add_edge(
            from,
            to,
            Link {
                element: element.clone(),
                properties: Vec::new(),
            },
        );

        Ok(element)
    }

    fn add_vertex_property(
        &mut self,
        vertex: &Element,
        cardinality: Cardinality,
        key: &str,
        value: Object,
    ) -> Result<(), GraphError> {
        let id = self.fresh_id();
        let node = self.node_mut(vertex)?;
        match cardinality {
            Cardinality::Single => node.properties.retain(|(_, k, _)| k != key),
            Cardinality::Set
                if node
                    .properties
                    .iter()
                    .any(|(_, k, v)| k == key && *v == value) =>
            {
                return Ok(());
            }
            Cardinality::Set | Cardinality::List => {}
        }

        node.properties.push((id, key.to_string(), value));
        Ok(())
    }

    fn set_edge_property(
        &mut self,
        edge: &Element,
        key: &str,
        value: Object,
    ) -> Result<(), GraphError> {
        let link = self.link_mut(edge)?;
        link.properties.retain(|(k, _)| k != key);
        link.properties.push((key.to_string(), value));
        Ok(())
    }

    fn remove_vertex(&mut self, vertex: &Element) -> Result<(), GraphError> {
        if let Some(index) = self.node(vertex) {
            self.graph.remove_node(index);
        }

        Ok(())
    }

    fn remove_edge(&mut self, edge: &Element) -> Result<(), GraphError> {
        if let Some(index) = self.link(edge) {
            self.graph.remove_edge(index);
        }

        Ok(())
    }

    fn remove_vertex_property(&mut self, property: &VertexProperty) -> Result<(), GraphError> {
        let node = self.node_mut(&property.vertex)?;
        node.properties.retain(|(id, _, _)| *id != property.id);
        Ok(())
    }

    fn remove_edge_property(&mut self, edge: &Element, key: &str) -> Result<(), GraphError> {
        self.link_mut(edge)?.properties.retain(|(k, _)| k != key);
        Ok(())
    }
}

/// Returns `t`, which ends with `addV`, followed by the id and the name of the new
/// vertex.
fn named(t: GraphTraversal, id: i32, name: &str) -> GraphTraversal {
    t.property((T::ID, id)).property(("name", name))
}

/// Returns `t` followed by the steps that add a person, labeled with the name.
fn person(t: GraphTraversal, id: i32, name: &str, age: i32) -> GraphTraversal {
    named(t.add_v("person"), id, name)
        .property(("age", age))
        .as_(name)
}

/// Returns `t` followed by the steps that add software, labeled with the name.
fn software(t: GraphTraversal, id: i32, name: &str) -> GraphTraversal {
    named(t.add_v("software"), id, name)
        .property(("lang", "java"))
        .as_(name)
}

/// Returns `t` followed by the steps that add an edge between two labeled vertices.
fn link(
    t: GraphTraversal,
    id: i32,
    label: &str,
    from: &str,
    to: &str,
    weight: f64,
) -> GraphTraversal {
    t.add_e(label)
        .from(from)
        .to(to)
        .property((T::ID, id))
        .property(("weight", weight))
}

/// Returns the traversal that builds the `TinkerPop` "modern" graph.
fn modern() -> GraphTraversal {
    let marko = named(g().add_v("person"), 1, "marko")
        .property(("age", 29))
        .as_("marko");
    let t = person(marko, 2, "vadas", 27);
    let t = person(software(t, 3, "lop"), 4, "josh", 32);
    let t = person(software(t, 5, "ripple"), 6, "peter", 35);
    let t = link(t, 7, "knows", "marko", "vadas", 0.5);
    let t = link(t, 8, "knows", "marko", "josh", 1.0);
    let t = link(t, 9, "created", "marko", "lop", 0.4);
    let t = link(t, 10, "created", "josh", "ripple", 1.0);
    let t = link(t, 11, "created", "josh", "lop", 0.4);
    link(t, 12, "created", "peter", "lop", 0.2)
}

/// Builds `traversal`, runs it against `graph` and prints the results.
fn show(title: &str, graph: &PetGraph, traversal: &GraphTraversal) -> Result<(), EngineError> {
    let results = run(graph, &traversal.build()?)?;
    println!("{title}:");
    for result in results {
        println!("  {result}");
    }

    Ok(())
}

/// Loads the modern graph, queries it, and changes it.
fn demo() -> Result<(), EngineError> {
    let mut graph = PetGraph::default();
    run_mut(&mut graph, &modern().build()?)?;
    println!(
        "petgraph holds {} nodes and {} edges",
        graph.graph.node_count(),
        graph.graph.edge_count()
    );

    show(
        "friends of marko older than 30",
        &graph,
        &g().v(1).out("knows").has(("age", P::gt(30))).values("name"),
    )?;
    show(
        "software by number of creators",
        &graph,
        &g().v(())
            .has_label("software")
            .project(("name", "creators"))
            .by("name")
            .by(__::in_("created").count(()))
            .order(())
            .by(("creators", Order::DESC)),
    )?;
    show(
        "paths of length 2 from marko",
        &graph,
        &g().v(1).repeat(__::out(())).times(2).path().by("name"),
    )?;
    show(
        "names grouped by label",
        &graph,
        &g().v(())
            .group(())
            .by(T::LABEL)
            .by(__::values("name").fold(()))
            .order(Scope::LOCAL),
    )?;

    run_mut(&mut graph, &g().v(()).has(("name", "lop")).drop().build()?)?;
    println!(
        "after dropping lop: {} nodes and {} edges",
        graph.graph.node_count(),
        graph.graph.edge_count()
    );

    Ok(())
}

fn main() -> ExitCode {
    match demo() {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("error: {err}");
            ExitCode::FAILURE
        }
    }
}
