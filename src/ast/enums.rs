//! The enum constants of gremlin-lang, such as `T.id` and `Direction.OUT`.
//!
//! Each [`EnumKind`] has a class name and a list of members. Most members can
//! be written bare (`id`) or qualified (`T.id`). The option constants of
//! `with` (`WithOptions`, `IO` and the algorithm options) and the `Model`
//! constants in value position are only written qualified.

use std::fmt;

/// The class of an enum constant.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub enum EnumKind {
    /// `T`: the element tokens `id`, `label`, `key` and `value`.
    T,
    /// `Scope`: `local` and `global`.
    Scope,
    /// `Barrier`: `normSack`.
    Barrier,
    /// `Merge`: the options of `mergeV` and `mergeE`.
    Merge,
    /// `Order`: `asc`, `desc` and `shuffle`.
    Order,
    /// `Direction`: `IN`, `OUT`, `BOTH`, `from` and `to`.
    Direction,
    /// `Cardinality`: `single`, `set` and `list`.
    Cardinality,
    /// `Column`: `keys` and `values`.
    Column,
    /// `Pop`: `first`, `last`, `all` and `mixed`.
    Pop,
    /// `Operator`: the operators of `sack` and `fold`.
    Operator,
    /// `Pick`: `any`, `none` and `unproductive`.
    Pick,
    /// `DT`: the date units of `dateAdd`.
    Dt,
    /// `GType`: the type names of `typeOf` and `asNumber`.
    GType,
    /// `Model`: the coordinate models of geometries.
    Model,
    /// `WithOptions`: the options of `valueMap`, `propertyMap` and `index`.
    WithOptions,
    /// `IO`: the options of the `io` step.
    Io,
    /// `ShortestPath`: the options of `shortestPath`.
    ShortestPath,
    /// `PageRank`: the options of `pageRank`.
    PageRank,
    /// `PeerPressure`: the options of `peerPressure`.
    PeerPressure,
    /// `ConnectedComponent`: the options of `connectedComponent`.
    ConnectedComponent,
}

/// The facts about one [`EnumKind`].
struct EnumInfo {
    /// The class name, as written before the `.`.
    class: &'static str,
    /// The members, as written after the `.`.
    members: &'static [&'static str],
    /// The members that may be written without the class name.
    bare: &'static [&'static str],
}

/// The members of `GType`, from the `traversalGType` rule.
const GTYPE_MEMBERS: &[&str] = &[
    "bigDecimal",
    "BIGDECIMAL",
    "bigInt",
    "BIGINT",
    "binary",
    "BINARY",
    "boolean",
    "BOOLEAN",
    "byte",
    "BYTE",
    "cartesian",
    "CARTESIAN",
    "char",
    "CHAR",
    "datetime",
    "DATETIME",
    "double",
    "DOUBLE",
    "duration",
    "DURATION",
    "edge",
    "EDGE",
    "float",
    "FLOAT",
    "geographic",
    "GEOGRAPHIC",
    "geometry",
    "GEOMETRY",
    "geometryCollection",
    "GEOMETRYCOLLECTION",
    "graph",
    "GRAPH",
    "int",
    "INT",
    "lineString",
    "LINESTRING",
    "list",
    "LIST",
    "long",
    "LONG",
    "map",
    "MAP",
    "multiLineString",
    "MULTILINESTRING",
    "multiPoint",
    "MULTIPOINT",
    "multiPolygon",
    "MULTIPOLYGON",
    "null",
    "NULL",
    "number",
    "NUMBER",
    "path",
    "PATH",
    "point",
    "POINT",
    "polygon",
    "POLYGON",
    "property",
    "PROPERTY",
    "set",
    "SET",
    "short",
    "SHORT",
    "string",
    "STRING",
    "tree",
    "TREE",
    "UUID",
    "uuid",
    "vertex",
    "VERTEX",
    "vproperty",
    "VPROPERTY",
];

impl EnumKind {
    /// Every kind, in the order a generic literal tries them.
    pub(crate) const ALL: &'static [EnumKind] = &[
        EnumKind::T,
        EnumKind::Cardinality,
        EnumKind::Direction,
        EnumKind::Merge,
        EnumKind::Pick,
        EnumKind::Dt,
        EnumKind::GType,
        EnumKind::Model,
        EnumKind::Scope,
        EnumKind::Barrier,
        EnumKind::Order,
        EnumKind::Column,
        EnumKind::Pop,
        EnumKind::Operator,
        EnumKind::WithOptions,
        EnumKind::Io,
        EnumKind::ShortestPath,
        EnumKind::PageRank,
        EnumKind::PeerPressure,
        EnumKind::ConnectedComponent,
    ];

    /// Returns the facts about the kind.
    fn info(self) -> EnumInfo {
        /// Builds an [`EnumInfo`] whose members may all be written bare.
        const fn all_bare(class: &'static str, members: &'static [&'static str]) -> EnumInfo {
            EnumInfo {
                class,
                members,
                bare: members,
            }
        }

        /// Builds an [`EnumInfo`] whose members must be qualified.
        const fn qualified(class: &'static str, members: &'static [&'static str]) -> EnumInfo {
            EnumInfo {
                class,
                members,
                bare: &[],
            }
        }

        match self {
            EnumKind::T => all_bare("T", &["id", "label", "key", "value"]),
            EnumKind::Scope => all_bare("Scope", &["local", "global"]),
            EnumKind::Barrier => all_bare("Barrier", &["normSack"]),
            EnumKind::Merge => all_bare("Merge", &["onCreate", "onMatch", "outV", "inV"]),
            EnumKind::Order => all_bare("Order", &["asc", "desc", "shuffle"]),
            EnumKind::Direction => all_bare("Direction", &["IN", "from", "OUT", "to", "BOTH"]),
            EnumKind::Cardinality => all_bare("Cardinality", &["single", "set", "list"]),
            EnumKind::Column => all_bare("Column", &["keys", "values"]),
            EnumKind::Pop => all_bare("Pop", &["first", "last", "all", "mixed"]),
            EnumKind::Operator => all_bare(
                "Operator",
                &[
                    "addAll", "and", "assign", "div", "max", "min", "minus", "mult", "or", "sum",
                    "sumLong",
                ],
            ),
            EnumKind::Pick => all_bare("Pick", &["any", "none", "unproductive"]),
            EnumKind::Dt => all_bare("DT", &["second", "minute", "hour", "day"]),
            EnumKind::GType => all_bare("GType", GTYPE_MEMBERS),
            EnumKind::Model => qualified("Model", &["CARTESIAN", "GEOGRAPHIC", "OTHER"]),
            EnumKind::WithOptions => qualified(
                "WithOptions",
                &[
                    "tokens", "none", "ids", "labels", "keys", "values", "all", "list", "map",
                    "indexer",
                ],
            ),
            EnumKind::Io => qualified("IO", &["reader", "writer", "gryo", "graphson", "graphml"]),
            EnumKind::ShortestPath => qualified(
                "ShortestPath",
                &["target", "edges", "distance", "maxDistance", "includeEdges"],
            ),
            EnumKind::PageRank => qualified("PageRank", &["edges", "times", "propertyName"]),
            EnumKind::PeerPressure => {
                qualified("PeerPressure", &["edges", "times", "propertyName"])
            }
            EnumKind::ConnectedComponent => qualified(
                "ConnectedComponent",
                &["component", "edges", "propertyName"],
            ),
        }
    }

    /// Returns the class name, such as `Direction`.
    #[must_use]
    pub fn class(self) -> &'static str {
        self.info().class
    }

    /// Returns the kind whose class name is `class`.
    #[must_use]
    pub fn from_class(class: &str) -> Option<EnumKind> {
        EnumKind::ALL.iter().copied().find(|k| k.class() == class)
    }

    /// Returns the member spelled `name`, if the kind has one.
    #[must_use]
    pub fn member(self, name: &str) -> Option<&'static str> {
        self.info().members.iter().copied().find(|m| *m == name)
    }

    /// Returns the member spelled `name`, if it may be written bare.
    #[must_use]
    pub fn bare_member(self, name: &str) -> Option<&'static str> {
        self.info().bare.iter().copied().find(|m| *m == name)
    }
}

impl fmt::Display for EnumKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.class())
    }
}

/// An enum constant, such as `T.id` or `asc`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct EnumValue {
    /// The class of the constant.
    pub kind: EnumKind,
    /// The member name, as written.
    pub name: &'static str,
    /// True if the constant is written with its class name, as in `T.id`.
    pub qualified: bool,
}

impl EnumValue {
    /// Returns true if the constant is `kind.name`.
    #[must_use]
    pub fn is(&self, kind: EnumKind, name: &str) -> bool {
        self.kind == kind && self.name == name
    }
}

impl fmt::Display for EnumValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.qualified {
            write!(f, "{}.", self.kind.class())?;
        }

        f.write_str(self.name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn class_lookup() {
        for &kind in EnumKind::ALL {
            assert_eq!(EnumKind::from_class(kind.class()), Some(kind));
        }
    }

    #[test]
    fn bare_members() {
        assert_eq!(EnumKind::T.bare_member("id"), Some("id"));
        assert_eq!(EnumKind::Model.bare_member("CARTESIAN"), None);
        assert_eq!(EnumKind::Model.member("CARTESIAN"), Some("CARTESIAN"));
    }
}
