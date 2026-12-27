#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum IndexType {
    Regular,
    Unique,
    Fulltext,
    Spatial,
}

/// An index of a [`Blueprint`](super::Blueprint).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IndexDefinition {
    pub(crate) name: String,
    pub(crate) columns: Vec<String>,
    pub(crate) index_type: IndexType,
}

impl IndexDefinition {
    /// Replaces the automatic name. [`Blueprint::drop_index`](super::Blueprint::drop_index)
    /// needs the same name. An empty name changes nothing.
    pub fn named(&mut self, name: impl Into<String>) -> &mut Self {
        let name = name.into();
        if !name.is_empty() {
            self.name = name;
        }
        self
    }
}
