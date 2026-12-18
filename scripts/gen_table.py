"""Generate the method signature table of degremlin from Gremlin.g4.

Usage: python3 scripts/gen_table.py tests/upstream/Gremlin.g4 > src/ast/steps/table.rs
"""
import re
import sys

text = open(sys.argv[1]).read()
text = re.sub(r"/\*.*?\*/", "", text, flags=re.S)
text = re.sub(r"//[^\n]*", "", text)

# Lexer keyword texts: K_FOO: 'foo';
keywords = dict(re.findall(r"^(K_[A-Z_]+)\s*:\s*'([^']+)'\s*;", text, flags=re.M))

rules = {}
for name, body in re.findall(r"^\s*([a-zA-Z_][a-zA-Z0-9_]*)\s*\n?\s*:(.*?)\n\s*;", text, flags=re.S | re.M):
    alts = []
    depth = 0
    cur = ""
    for ch in body:
        if ch == "(":
            depth += 1
        elif ch == ")":
            depth -= 1
        if ch == "|" and depth == 0:
            alts.append(cur)
            cur = ""
        else:
            cur += ch
    alts.append(cur)
    rules[name] = [re.sub(r"#\s*\w+", "", a).strip() for a in alts]

KIND = {
    "stringLiteral": "Str",
    "stringNullableLiteral": "StrNull",
    "stringArgument": "StrArg",
    "stringNullableArgument": "StrNullArg",
    "integerLiteral": "Int",
    "integerArgument": "IntArg",
    "numericLiteral": "Num",
    "booleanLiteral": "Bool",
    "genericLiteral": "Lit",
    "genericArgument": "Arg",
    "genericMapLiteral": "Map",
    "genericMapArgument": "MapArg",
    "genericMapNullableArgument": "MapNullArg",
    "nestedTraversal": "Trav",
    "traversalPredicate": "Pred",
    "traversalScope": "Scope",
    "traversalT": "T",
    "traversalColumn": "Column",
    "traversalPop": "Pop",
    "traversalComparator": "Order",
    "traversalOrder": "Order",
    "traversalFunction": "Function",
    "traversalBiFunction": "BiFunction",
    "traversalDirection": "Direction",
    "traversalMerge": "Merge",
    "traversalCardinality": "Cardinality",
    "traversalDT": "Dt",
    "traversalGType": "GType",
    "traversalSackMethod": "Barrier",
    "dateLiteral": "Date",
    "traversalStrategy": "Strategy",
    "classType": "Class",
    "geometryArgument": "GeoArg",
    "(withOptionKeys | stringLiteral)": "WithKey",
    "(withOptionsValues | ioOptionsValues | genericLiteral)": "WithValue",
}
VARARGS = {
    "stringArgumentVarargs": ["One(StrArg)", "Many(StrArg)"],
    "stringNullableArgumentVarargs": ["Many(StrNullArg)"],
    "genericArgumentVarargs": ["Many(Arg)"],
    "stringNullableLiteralVarargs": ["Many(StrNull)"],
    "stringLiteralVarargs": ["One(Str)", "Many(Str)"],
    "nestedTraversalList": ["Many(Trav)"],
    "genericLiteralVarargs": ["Many(Lit)"],
    "traversalStrategyVarargs": ["Many(Strategy)"],
    "classTypeList": ["Many(Class)"],
}


def params(inner):
    """Translate the text between the parentheses of a method call."""
    out = []
    inner = inner.strip()
    # Split on top-level COMMA.
    parts, depth, cur = [], 0, ""
    for tok in re.findall(r"\([^()]*\)[?*]?|\S+", inner):
        if tok == "COMMA":
            parts.append(cur.strip())
            cur = ""
        else:
            cur += " " + tok
    if cur.strip():
        parts.append(cur.strip())
    for part in parts:
        m = re.fullmatch(r"\(COMMA (\w+)\)([?*])", part)
        if m:
            rule, rep = m.groups()
            if rule in VARARGS:
                out += VARARGS[rule]
            else:
                out.append(f"Many({KIND[rule]})")
            continue
        m = re.fullmatch(r"(\w+) \(COMMA (\w+)\)([?*])", part)
        if m:
            first, rule, rep = m.groups()
            out.append(f"One({KIND[first]})")
            if rule in VARARGS:
                out += VARARGS[rule]
            else:
                out.append(f"Many({KIND[rule]})")
            continue
        if part in VARARGS:
            out += VARARGS[part]
        elif part in KIND:
            out.append(f"One({KIND[part]})")
        else:
            raise SystemExit(f"unknown parameter text: {part!r} in {inner!r}")
    return out


def overloads(rule):
    result = []
    for alt in rules[rule]:
        m = re.fullmatch(r"(\(.*?\)|K_\w+)\s+LPAREN\s*(.*?)\s*RPAREN", alt, flags=re.S)
        if not m:
            raise SystemExit(f"cannot read {rule}: {alt!r}")
        head, inner = m.groups()
        # Collapse the `(COMMA x)` groups so that params() sees them whole.
        inner = re.sub(r"\(\s*", "(", inner)
        inner = re.sub(r"\s*\)", ")", inner)
        result.append((head, params(inner) if inner else []))
    return result


def method_name(head):
    token = re.findall(r"K_\w+", head)[-1]
    return keywords[token]


def namespace(head):
    if "K_TEXTP" in head:
        return "TextP"
    if "K_GEOP" in head:
        return "GeoP"
    if "K_P " in head or "K_P\t" in head or head.startswith("(K_P DOT"):
        return "P"
    return None


def emit_table(const, doc, parent, prefix):
    rows = []
    for alt in rules[parent]:
        alt = alt.strip()
        if not alt.startswith(prefix):
            continue
        rule = alt
        ovs = overloads(rule)
        name = method_name(ovs[0][0])
        rows.append((name, rule, ovs))
    print(f"/// {doc}")
    print("///")
    print(f"/// Generated from the `{parent}` rule of `Gremlin.g4`.")
    print(f"pub(crate) const {const}: &[Method] = &[")
    for name, rule, ovs in rows:
        print("    Method {")
        print(f'        name: "{name}",')
        print("        overloads: &[")
        for _, ps in ovs:
            print(f"            &[{', '.join(ps)}],")
        print("        ],")
        print("    },")
    print("];")
    print()


def emit_predicates():
    rows = []
    for alt in rules["traversalPredicate"]:
        alt = alt.strip()
        if not alt.startswith("traversalPredicate_"):
            continue
        ovs = overloads(alt)
        rows.append((method_name(ovs[0][0]), namespace(ovs[0][0]), ovs))
    print("/// The predicates of `P`, `TextP` and `GeoP`.")
    print("///")
    print("/// Generated from the `traversalPredicate` rule of `Gremlin.g4`.")
    print("pub(crate) const PREDICATES: &[Predicate] = &[")
    for name, ns, ovs in rows:
        print("    Predicate {")
        print(f'        name: "{name}",')
        print(f"        namespace: PredicateNamespace::{ns},")
        print("        overloads: &[")
        for _, ps in ovs:
            print(f"            &[{', '.join(ps)}],")
        print("        ],")
        print("    },")
    print("];")


print("//! The method signature table, generated from `Gremlin.g4`.")
print("//!")
print("//! Each [`Method`] lists the overloads of one method in the order of the")
print("//! grammar alternatives. `tests/grammar_coverage.rs` derives the same table")
print("//! from the vendored grammar and fails on any difference.")
print()
print("use super::Kind::{")
print("    Arg, Barrier, BiFunction, Bool, Cardinality, Class, Column, Date, Direction, Dt, Function,")
print("    GType, GeoArg, Int, IntArg, Lit, Map, MapArg, MapNullArg, Merge, Num, Order, Pop, Pred,")
print("    Scope, Str, StrArg, StrNull, StrNullArg, Strategy, T, Trav, WithKey, WithValue,")
print("};")
print("use super::Param::{Many, One};")
print("use super::{Method, Predicate, PredicateNamespace};")
print()
emit_table("SOURCE_METHODS", "The traversal source methods, such as `withSack`.", "traversalSourceSelfMethod", "traversalSourceSelfMethod_")
emit_table("SPAWN_METHODS", "The methods that start a traversal from `g`, such as `V`.", "traversalSourceSpawnMethod", "traversalSourceSpawnMethod_")
emit_table("STEPS", "The steps of a traversal, such as `out`.", "traversalMethod", "traversalMethod_")
emit_table("TERMINAL_METHODS", "The methods that end a traversal, such as `toList`.", "traversalTerminalMethod", "traversalTerminalMethod_")
emit_predicates()
