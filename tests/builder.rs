//! Tests for the query builder: printed text, overload selection and errors.

use std::collections::{BTreeMap, HashMap};

use degremlin::ast::{StatementKind, Step, ToGremlin};
use degremlin::builder::{
    __, Cardinality, Column, GraphTraversal, Gremlin, Order, P, Pop, Scope, StrategyBuilder, T,
    TextP, WithOptions, args, class, g, var,
};

/// Builds `traversal`, checks its text, and returns the steps after the spawn method
/// of the parsed query.
fn built(traversal: &GraphTraversal, expected: &str) -> Vec<Step> {
    assert_eq!(traversal.to_gremlin(), expected);
    let query = traversal.build().expect("the traversal builds");
    let StatementKind::Traversal(root) = &query.statements[0].kind else {
        panic!("the query is a traversal");
    };

    root.steps.clone()
}

#[test]
fn has_builds_each_argument_form() {
    let t = g()
        .v(())
        .has("name")
        .has(("name", "marko"))
        .has(("age", P::gt(30)))
        .has(("name", __::identity()))
        .has(("person", "name", "marko"))
        .has((T::LABEL, "person"))
        .has((T::ID, P::within((1, 2))));
    let steps = built(
        &t,
        "g.V().has(\"name\").has(\"name\", \"marko\").has(\"age\", P.gt(30))\
         .has(\"name\", __.identity()).has(\"person\", \"name\", \"marko\")\
         .has(T.label, \"person\").has(T.id, P.within(1, 2))",
    );
    assert_eq!(steps.len(), 7);
}

#[test]
fn modulators_and_scopes() {
    let t = g()
        .v(())
        .order(())
        .by(("age", Order::DESC))
        .by(T::ID)
        .select((Pop::ALL, "a"))
        .select(Column::KEYS)
        .count(Scope::LOCAL)
        .range((Scope::LOCAL, 1, 3));
    let steps = built(
        &t,
        "g.V().order().by(\"age\", Order.desc).by(T.id).select(Pop.all, \"a\")\
         .select(Column.keys).count(Scope.local).range(Scope.local, 1, 3)",
    );
    assert_eq!(steps.len(), 7);
}

#[test]
fn numbers_keep_their_rust_type() {
    let t = g().inject((
        1_i8, 2_i16, 3_i32, 4_i64, 5_u64, 1.5_f32, 1.0_f64, -0.25_f64, 1e300_f64,
    ));
    built(
        &t,
        "g.inject(1b, 2s, 3, 4L, 5L, 1.5f, 1.0d, -0.25d, 1e300d)",
    );
    let t = g().inject((f64::NAN, f64::INFINITY, f64::NEG_INFINITY, i64::MIN));
    built(
        &t,
        "g.inject(NaN, Infinity, -Infinity, -9223372036854775808L)",
    );
}

#[test]
fn collections_and_literals() {
    let map = BTreeMap::from([("name", "marko"), ("lang", "java")]);
    let label_key = HashMap::from([(T::LABEL, "person")]);
    let t = g().inject((
        vec![1, 2],
        [true, false],
        map,
        label_key,
        None::<i32>,
        'x',
        "quote \" and \\ backslash",
    ));
    built(
        &t,
        "g.inject([1, 2], [true, false], [\"lang\": \"java\", \"name\": \"marko\"], \
         [(T.label): \"person\"], null, \"x\"c, \"quote \\\" and \\\\ backslash\")",
    );
}

#[test]
fn property_select_choose_and_option() {
    let t = g()
        .add_v("person")
        .property((Cardinality::LIST, "name", "marko"))
        .property(("age", 29))
        .choose((P::gt(30), __::out(()), __::in_(())))
        .choose(__::label())
        .option(("person", __::values("name")))
        .with(("weight", 0.5_f64))
        .select(("a", "b"));
    let steps = built(
        &t,
        "g.addV(\"person\").property(Cardinality.list, \"name\", \"marko\").property(\"age\", 29)\
         .choose(P.gt(30), __.out(), __.in()).choose(__.label()).option(\"person\", __.values(\"name\"))\
         .with(\"weight\", 0.5d).select(\"a\", \"b\")",
    );
    assert_eq!(steps.len(), 7);
}

#[test]
fn predicates_combine() {
    let t = g()
        .v(())
        .has(("age", P::gt(20).and(P::lt(40)).or(P::eq(50).negate())))
        .has(("name", TextP::starting_with("ma")))
        .where_(P::neq("a"));
    built(
        &t,
        "g.V().has(\"age\", P.gt(20).and(P.lt(40)).or(P.eq(50).negate()))\
         .has(\"name\", TextP.startingWith(\"ma\")).where(P.neq(\"a\"))",
    );
}

#[test]
fn source_methods_strategies_and_variables() {
    let t = g()
        .with_sack(1.0_f64)
        .with_strategies(
            StrategyBuilder::new("SubgraphStrategy").option("checkAdjacentVertices", false),
        )
        .without_strategies(class("ReadOnlyStrategy"))
        .v(var("xx1"))
        .value_map(())
        .with((WithOptions::TOKENS, WithOptions::ALL))
        .values(args(["a", "b", "c"]))
        .to_list();
    built(
        &t,
        "g.withSack(1.0d).withStrategies(new SubgraphStrategy(checkAdjacentVertices: false))\
         .withoutStrategies(ReadOnlyStrategy).V(xx1).valueMap().with(WithOptions.tokens, WithOptions.all)\
         .values(\"a\", \"b\", \"c\").toList()",
    );
}

#[test]
fn keyword_steps_have_a_trailing_underscore() {
    let t = g()
        .v(())
        .as_("a")
        .in_(())
        .where_(__::as_("a"))
        .match_((__::as_("a").out(()).as_("b"),));
    built(
        &t,
        "g.V().as(\"a\").in().where(__.as(\"a\")).match(__.as(\"a\").out().as(\"b\"))",
    );
}

#[test]
fn source_without_traversal_builds() {
    let source = g().with_side_effect(("x", 1));
    let query = source.build().expect("the source builds");
    assert!(matches!(query.statements[0].kind, StatementKind::Source(_)));
    assert_eq!(source.to_gremlin(), "g.withSideEffect(\"x\", 1)");
}

#[test]
fn wrong_arguments_do_not_build() {
    let err = g().v(()).out(P::gt(1)).build().unwrap_err();
    assert!(err.to_string().contains("out"), "unexpected error: {err}");
    assert!(g().v(()).range(("a", "b")).build().is_err());
    assert!(g().v(()).to_list().out(()).build().is_err());
    assert!(g().v(var("not a name")).build().is_err());
}

#[test]
fn built_query_equals_parsed_text() {
    let t = g()
        .v(1)
        .repeat(__::out("knows"))
        .times(2)
        .emit(())
        .path()
        .by("name")
        .fold(())
        .next(());
    let built = t.build().expect("the traversal builds");
    let parsed = degremlin::parse(&t.to_gremlin()).expect("the text parses");
    assert_eq!(built.to_gremlin(), parsed.to_gremlin());
    assert_eq!(built.statements[0].kind, parsed.statements[0].kind);
}

#[test]
fn raw_texts_cannot_inject_steps() {
    use degremlin::ErrorKind;

    let cases = [
        g().v(var("a).drop().V(b")),
        g().v(()).where_(__::out(var("x).drop().out(y"))),
        g().with_strategies(StrategyBuilder::new("X(a: 1)).drop().V("))
            .v(()),
        g().with_strategies(StrategyBuilder::new("SubgraphStrategy").option("a: 1).drop(", 1))
            .v(()),
        g().v(class("ReadOnly).drop(")),
    ];
    for traversal in cases {
        let err = traversal.build().unwrap_err();
        assert!(
            matches!(err.kind, ErrorKind::InvalidTraversal { .. }),
            "{traversal}: {err}"
        );
    }
}

#[test]
fn empty_collections_and_geo_predicates() {
    let t = g().inject((
        Vec::<i32>::new(),
        std::collections::BTreeSet::<i32>::new(),
        BTreeMap::<&str, i32>::new(),
    ));
    built(&t, "g.inject([], {}, [:])");
    let t = g().v(()).values(args(Vec::<&str>::new()));
    built(&t, "g.V().values()");
    let point = degremlin::parse("g.inject(Geometry(\"POINT (1 2)\"))").expect("geometry parses");
    let StatementKind::Traversal(root) = &point.statements[0].kind else {
        panic!("the query is a traversal");
    };
    let geometry = root.start.args[0].clone();
    let t = g()
        .v(())
        .has(("location", degremlin::builder::GeoP::geo_within(geometry)));
    built(
        &t,
        "g.V().has(\"location\", GeoP.geoWithin(Geometry(\"POINT (1 2)\")))",
    );
}

#[test]
fn unsigned_integers_print_as_long_when_they_fit() {
    let t = g().v(()).limit(10_usize).range((0_u64, u64::MAX));
    built(&t, "g.V().limit(10L).range(0L, 18446744073709551615n)");
}
