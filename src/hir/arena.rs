//! An interner for step labels and side-effect keys.

use std::collections::HashMap;

/// The id of an interned label or side-effect key.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct LabelId(u32);

/// Deduplicates label strings and hands out compact [`LabelId`]s.
#[derive(Debug, Clone, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct Interner {
    /// The strings, indexed by id.
    names: Vec<String>,
    /// The id of each string.
    #[cfg_attr(feature = "serde", serde(skip))]
    ids: HashMap<String, LabelId>,
}

impl Interner {
    /// Returns the id of `name`, interning it first if needed.
    ///
    /// # Panics
    ///
    /// Panics if more than `u32::MAX` distinct names are interned. A query
    /// cannot hold that many, because its length is far below 4 GiB times
    /// the shortest label.
    pub fn intern(&mut self, name: &str) -> LabelId {
        if let Some(&id) = self.ids.get(name) {
            return id;
        }

        let id =
            LabelId(u32::try_from(self.names.len()).expect("fewer than 2^32 labels per query"));
        self.names.push(name.to_string());
        self.ids.insert(name.to_string(), id);
        id
    }

    /// Returns the string of `id`.
    #[must_use]
    pub fn resolve(&self, id: LabelId) -> &str {
        usize::try_from(id.0)
            .ok()
            .and_then(|i| self.names.get(i))
            .map_or("", String::as_str)
    }

    /// Returns the id of `name`, if it is interned.
    #[must_use]
    pub fn get(&self, name: &str) -> Option<LabelId> {
        self.ids.get(name).copied()
    }

    /// Returns the number of interned names.
    #[must_use]
    pub fn len(&self) -> usize {
        self.names.len()
    }

    /// Returns true if no name is interned.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.names.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interning() {
        let mut interner = Interner::default();
        let a = interner.intern("a");
        assert_eq!(interner.intern("a"), a);
        assert_ne!(interner.intern("b"), a);
        assert_eq!(interner.resolve(a), "a");
        assert_eq!(interner.len(), 2);
    }
}
