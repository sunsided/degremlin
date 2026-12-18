//! The runtime values of the engine: literals, collections, elements and paths.

use std::cmp::Ordering;
use std::fmt;

/// A value that a traversal produces or reads: a literal, a collection or a graph
/// element.
///
/// Two equalities apply. [`PartialEq`] is the identity of the value, as Java `equals`:
/// `1` (int) and `1L` (long) differ, and NaN equals NaN. `dedup`, `group` and sets use
/// it. [`Object::compares_equal`] is the equality of the predicates `P.eq` and
/// `P.within`, where numbers of different types are equal by value.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub enum Object {
    /// `null`.
    Null,
    /// A boolean.
    Bool(bool),
    /// An 8-bit integer, Java `byte`.
    Byte(i8),
    /// A 16-bit integer, Java `short`.
    Short(i16),
    /// A 32-bit integer, Java `int`.
    Int(i32),
    /// A 64-bit integer, Java `long`.
    Long(i64),
    /// An integer of arbitrary precision, Java `BigInteger`. The engine holds it in an
    /// `i128`.
    BigInt(i128),
    /// A 32-bit float.
    Float(f32),
    /// A 64-bit float.
    Double(f64),
    /// A decimal of arbitrary precision, Java `BigDecimal`. The engine holds it in an
    /// `f64`, so it rounds as a double does.
    Decimal(f64),
    /// A character.
    Char(char),
    /// A string.
    String(String),
    /// A list.
    List(Vec<Object>),
    /// A set. The items are distinct and keep their insertion order.
    Set(Vec<Object>),
    /// A map. The keys are distinct and keep their insertion order.
    Map(Vec<(Object, Object)>),
    /// A vertex.
    Vertex(Element),
    /// An edge.
    Edge(Element),
    /// A property of a vertex.
    VertexProperty(Box<VertexProperty>),
    /// A property of an edge.
    Property(Box<Property>),
    /// The path of a traverser.
    Path(Path),
    /// An element token of the `T` enum, such as the `T.id` key of `elementMap`.
    Token(Token),
}

/// A vertex or an edge: its id and its label.
#[derive(Debug, Clone)]
pub struct Element {
    /// The id. Two elements of the same kind are the same element if their ids are
    /// equal.
    pub id: Box<Object>,
    /// The label.
    pub label: String,
}

impl Element {
    /// Returns the element with `id` and `label`.
    #[must_use]
    pub fn new(id: Object, label: impl Into<String>) -> Self {
        Self {
            id: Box::new(id),
            label: label.into(),
        }
    }
}

impl PartialEq for Element {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

/// A property of a vertex: `name -> marko`.
#[derive(Debug, Clone)]
pub struct VertexProperty {
    /// The id of the property. The graph assigns it.
    pub id: Object,
    /// The key.
    pub key: String,
    /// The value.
    pub value: Object,
    /// The vertex that has the property.
    pub vertex: Element,
}

impl PartialEq for VertexProperty {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id && self.vertex == other.vertex
    }
}

/// A property of an edge.
#[derive(Debug, Clone)]
pub struct Property {
    /// The key.
    pub key: String,
    /// The value.
    pub value: Object,
    /// The edge that has the property.
    pub edge: Element,
}

impl PartialEq for Property {
    fn eq(&self, other: &Self) -> bool {
        self.key == other.key && self.value == other.value
    }
}

/// The path of a traverser: the objects that it visited and the labels of each.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Path {
    /// The objects, in visit order, each with its `as` labels.
    pub steps: Vec<(Object, Vec<String>)>,
}

impl Path {
    /// Returns the objects of the path, in visit order.
    pub fn objects(&self) -> impl Iterator<Item = &Object> {
        self.steps.iter().map(|(object, _)| object)
    }

    /// Returns the objects labeled `label`, in visit order.
    pub fn labeled<'a>(&'a self, label: &'a str) -> impl Iterator<Item = &'a Object> {
        self.steps
            .iter()
            .filter(move |(_, labels)| labels.iter().any(|l| l == label))
            .map(|(object, _)| object)
    }
}

/// The element tokens of the `T` enum.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Token {
    /// `T.id`.
    Id,
    /// `T.label`.
    Label,
    /// `T.key`.
    Key,
    /// `T.value`.
    Value,
}

impl Token {
    /// Returns the token named `name`, as in `T.id`.
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "id" => Some(Self::Id),
            "label" => Some(Self::Label),
            "key" => Some(Self::Key),
            "value" => Some(Self::Value),
            _ => None,
        }
    }

    /// Returns the member name, such as `id`.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Id => "id",
            Self::Label => "label",
            Self::Key => "key",
            Self::Value => "value",
        }
    }
}

/// The value of a number, read as the widest type of its class.
#[derive(Debug, Clone, Copy)]
pub(crate) enum NumberValue {
    /// An integer: byte, short, int, long or big integer.
    Integer(i128),
    /// A float, double or decimal.
    Float(f64),
}

/// The numeric types, from the narrowest to the widest. A computation on two numbers
/// gives the wider type of the two.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum NumberType {
    /// `byte`.
    Byte,
    /// `short`.
    Short,
    /// `int`.
    Int,
    /// `long`.
    Long,
    /// `BigInteger`.
    BigInt,
    /// `float`.
    Float,
    /// `double`.
    Double,
    /// `BigDecimal`.
    Decimal,
}

impl Object {
    /// Returns the numeric type, if the object is a number.
    pub(crate) fn number_type(&self) -> Option<NumberType> {
        Some(match self {
            Self::Byte(_) => NumberType::Byte,
            Self::Short(_) => NumberType::Short,
            Self::Int(_) => NumberType::Int,
            Self::Long(_) => NumberType::Long,
            Self::BigInt(_) => NumberType::BigInt,
            Self::Float(_) => NumberType::Float,
            Self::Double(_) => NumberType::Double,
            Self::Decimal(_) => NumberType::Decimal,
            _ => return None,
        })
    }

    /// Returns the value, if the object is a number.
    pub(crate) fn number_value(&self) -> Option<NumberValue> {
        Some(match self {
            Self::Byte(n) => NumberValue::Integer(i128::from(*n)),
            Self::Short(n) => NumberValue::Integer(i128::from(*n)),
            Self::Int(n) => NumberValue::Integer(i128::from(*n)),
            Self::Long(n) => NumberValue::Integer(i128::from(*n)),
            Self::BigInt(n) => NumberValue::Integer(*n),
            Self::Float(n) => NumberValue::Float(f64::from(*n)),
            Self::Double(n) | Self::Decimal(n) => NumberValue::Float(*n),
            _ => return None,
        })
    }

    /// Returns true if the object is a number.
    #[must_use]
    pub fn is_number(&self) -> bool {
        self.number_type().is_some()
    }

    /// Returns true if the object is a vertex or an edge.
    #[must_use]
    pub fn is_element(&self) -> bool {
        matches!(self, Self::Vertex(_) | Self::Edge(_))
    }

    /// Returns the string, if the object is a string.
    #[must_use]
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Self::String(s) => Some(s),
            _ => None,
        }
    }

    /// Returns true if `self` and `other` are equal for a predicate such as `P.eq`.
    ///
    /// Numbers are equal if their values are equal, whatever their types: `1` equals
    /// `1L` and `1.0`. NaN equals nothing. Collections compare their items with this
    /// equality. Other objects use [`PartialEq`].
    #[must_use]
    pub fn compares_equal(&self, other: &Object) -> bool {
        if let (Some(a), Some(b)) = (self.number_value(), other.number_value()) {
            return compare_numbers(a, b) == Some(Ordering::Equal);
        }

        match (self, other) {
            (Self::List(a), Self::List(b)) => {
                a.len() == b.len() && a.iter().zip(b).all(|(x, y)| x.compares_equal(y))
            }
            (Self::Set(a), Self::Set(b)) => {
                a.len() == b.len() && a.iter().all(|x| b.iter().any(|y| x.compares_equal(y)))
            }
            (Self::Map(a), Self::Map(b)) => {
                a.len() == b.len()
                    && a.iter().all(|(k, v)| {
                        b.iter()
                            .any(|(k2, v2)| k.compares_equal(k2) && v.compares_equal(v2))
                    })
            }
            _ => self == other,
        }
    }

    /// Compares `self` with `other` for a predicate such as `P.lt`.
    ///
    /// Numbers compare by value, strings and characters by code point, and booleans
    /// with `false` before `true`. Returns `None` for objects that do not compare,
    /// such as a number and a string, or NaN and a number.
    #[must_use]
    pub fn compare(&self, other: &Object) -> Option<Ordering> {
        if let (Some(a), Some(b)) = (self.number_value(), other.number_value()) {
            return compare_numbers(a, b);
        }

        match (self, other) {
            (Self::Null, Self::Null) => Some(Ordering::Equal),
            (Self::String(a), Self::String(b)) => Some(a.cmp(b)),
            (Self::Char(a), Self::Char(b)) => Some(a.cmp(b)),
            (Self::Bool(a), Self::Bool(b)) => Some(a.cmp(b)),
            _ => None,
        }
    }

    /// Returns the total order of `order()`: objects of different types order by type,
    /// and objects of one type by value.
    ///
    /// The type order is the order of the Gremlin orderability semantics: null,
    /// boolean, number, string, vertex, edge, vertex property, property, path, set,
    /// list, map. A token such as `T.id` orders as the string of its name. NaN orders
    /// after every other number.
    #[must_use]
    pub fn order(&self, other: &Object) -> Ordering {
        let by_type = self.type_rank().cmp(&other.type_rank());
        if by_type != Ordering::Equal {
            return by_type;
        }

        match (self, other) {
            (Self::Vertex(a), Self::Vertex(b)) | (Self::Edge(a), Self::Edge(b)) => {
                a.id.order(&b.id)
            }
            (Self::VertexProperty(a), Self::VertexProperty(b)) => a.id.order(&b.id),
            (Self::Property(a), Self::Property(b)) => {
                a.key.cmp(&b.key).then_with(|| a.value.order(&b.value))
            }
            (Self::Path(a), Self::Path(b)) => order_items(a.objects(), b.objects()),
            (Self::List(a), Self::List(b)) | (Self::Set(a), Self::Set(b)) => {
                order_items(a.iter(), b.iter())
            }
            (Self::Map(a), Self::Map(b)) => a.len().cmp(&b.len()).then_with(|| {
                order_items(
                    a.iter().flat_map(|(k, v)| [k, v]),
                    b.iter().flat_map(|(k, v)| [k, v]),
                )
            }),
            (Self::Token(a), Self::Token(b)) => a.name().cmp(b.name()),
            (Self::Token(a), Self::String(b)) => a.name().cmp(b.as_str()),
            (Self::String(a), Self::Token(b)) => a.as_str().cmp(b.name()),
            _ => self
                .compare(other)
                .unwrap_or_else(|| order_nan(self, other)),
        }
    }

    /// Returns the rank of the type in the order of [`Object::order`].
    fn type_rank(&self) -> u8 {
        match self {
            Self::Null => 0,
            Self::Bool(_) => 1,
            Self::Byte(_)
            | Self::Short(_)
            | Self::Int(_)
            | Self::Long(_)
            | Self::BigInt(_)
            | Self::Float(_)
            | Self::Double(_)
            | Self::Decimal(_) => 2,
            Self::Char(_) | Self::String(_) | Self::Token(_) => 3,
            Self::Vertex(_) => 4,
            Self::Edge(_) => 5,
            Self::VertexProperty(_) => 6,
            Self::Property(_) => 7,
            Self::Path(_) => 8,
            Self::Set(_) => 9,
            Self::List(_) => 10,
            Self::Map(_) => 11,
        }
    }
}

/// Orders two numbers of which at least one is NaN: NaN after every other number.
fn order_nan(a: &Object, b: &Object) -> Ordering {
    let is_nan = |o: &Object| matches!(o.number_value(), Some(NumberValue::Float(f)) if f.is_nan());
    is_nan(a).cmp(&is_nan(b))
}

/// Orders two sequences item by item, then by length.
fn order_items<'a>(
    mut a: impl Iterator<Item = &'a Object>,
    mut b: impl Iterator<Item = &'a Object>,
) -> Ordering {
    loop {
        match (a.next(), b.next()) {
            (Some(x), Some(y)) => {
                let ordering = x.order(y);
                if ordering != Ordering::Equal {
                    return ordering;
                }
            }
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
        }
    }
}

/// Compares two number values. Integers compare exactly; a float compares as an
/// `f64`. Returns `None` if one of them is NaN.
pub(crate) fn compare_numbers(a: NumberValue, b: NumberValue) -> Option<Ordering> {
    match (a, b) {
        (NumberValue::Integer(x), NumberValue::Integer(y)) => Some(x.cmp(&y)),
        (x, y) => to_f64(x).partial_cmp(&to_f64(y)),
    }
}

/// Returns `value` as an `f64`, rounded to the nearest double.
#[expect(
    clippy::as_conversions,
    clippy::cast_precision_loss,
    reason = "a comparison of an integer with a float rounds the integer to a double, as Java does"
)]
pub(crate) fn to_f64(value: NumberValue) -> f64 {
    match value {
        NumberValue::Integer(i) => i as f64,
        NumberValue::Float(f) => f,
    }
}

impl PartialEq for Object {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Null, Self::Null) => true,
            (Self::Bool(a), Self::Bool(b)) => a == b,
            (Self::Byte(a), Self::Byte(b)) => a == b,
            (Self::Short(a), Self::Short(b)) => a == b,
            (Self::Int(a), Self::Int(b)) => a == b,
            (Self::Long(a), Self::Long(b)) => a == b,
            (Self::BigInt(a), Self::BigInt(b)) => a == b,
            (Self::Float(a), Self::Float(b)) => a.to_bits() == b.to_bits(),
            (Self::Double(a), Self::Double(b)) | (Self::Decimal(a), Self::Decimal(b)) => {
                a.to_bits() == b.to_bits()
            }
            (Self::Char(a), Self::Char(b)) => a == b,
            (Self::String(a), Self::String(b)) => a == b,
            (Self::List(a), Self::List(b)) => a == b,
            (Self::Set(a), Self::Set(b)) => a.len() == b.len() && a.iter().all(|x| b.contains(x)),
            (Self::Map(a), Self::Map(b)) => {
                a.len() == b.len() && a.iter().all(|entry| b.contains(entry))
            }
            (Self::Vertex(a), Self::Vertex(b)) | (Self::Edge(a), Self::Edge(b)) => a == b,
            (Self::VertexProperty(a), Self::VertexProperty(b)) => a == b,
            (Self::Property(a), Self::Property(b)) => a == b,
            (Self::Path(a), Self::Path(b)) => a == b,
            (Self::Token(a), Self::Token(b)) => a == b,
            _ => false,
        }
    }
}

impl fmt::Display for Object {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Null => f.write_str("null"),
            Self::Bool(b) => write!(f, "{b}"),
            Self::Byte(n) => write!(f, "{n}b"),
            Self::Short(n) => write!(f, "{n}s"),
            Self::Int(n) => write!(f, "{n}"),
            Self::Long(n) => write!(f, "{n}L"),
            Self::BigInt(n) => write!(f, "{n}n"),
            Self::Float(n) => write!(f, "{n:?}f"),
            Self::Double(n) => write!(f, "{n:?}d"),
            Self::Decimal(n) => write!(f, "{n:?}m"),
            Self::Char(c) => write!(f, "{c:?}"),
            Self::String(s) => write!(f, "{s:?}"),
            Self::List(items) => write_items(f, "[", items.iter(), "]"),
            Self::Set(items) => write_items(f, "{", items.iter(), "}"),
            Self::Map(entries) => {
                f.write_str("[")?;
                for (i, (key, value)) in entries.iter().enumerate() {
                    if i > 0 {
                        f.write_str(", ")?;
                    }

                    write!(f, "{key}: {value}")?;
                }

                f.write_str("]")
            }
            Self::Vertex(v) => write!(f, "v[{}]", v.id),
            Self::Edge(e) => write!(f, "e[{}]", e.id),
            Self::VertexProperty(vp) => write!(f, "vp[{}->{}]", vp.key, vp.value),
            Self::Property(p) => write!(f, "p[{}->{}]", p.key, p.value),
            Self::Path(path) => write_items(f, "path[", path.objects(), "]"),
            Self::Token(t) => write!(f, "T.{}", t.name()),
        }
    }
}

/// Writes `items` between `open` and `close`, separated by commas.
fn write_items<'a>(
    f: &mut fmt::Formatter<'_>,
    open: &str,
    items: impl Iterator<Item = &'a Object>,
    close: &str,
) -> fmt::Result {
    f.write_str(open)?;
    for (i, item) in items.enumerate() {
        if i > 0 {
            f.write_str(", ")?;
        }

        write!(f, "{item}")?;
    }

    f.write_str(close)
}
