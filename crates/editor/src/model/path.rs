//! The position of one block in the tree.

use std::ops::Deref;

/// The position of a block in the tree: one child index per level from the top.
///
/// Paths compare in document order, so `[0]` comes before its child `[0, 0]`,
/// which comes before `[1]`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Path(Vec<usize>);

impl Path {
    /// The path made of `indices`, from the top level down.
    pub fn new(indices: impl Into<Vec<usize>>) -> Self {
        Self(indices.into())
    }
}

impl Path {
    /// The path of the block holding this one, or `None` at the top level.
    pub fn parent(&self) -> Option<Self> {
        let (_, parents) = self.0.split_last()?;

        (!parents.is_empty()).then(|| Self::new(parents.to_vec()))
    }
}

impl Deref for Path {
    type Target = [usize];

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}
