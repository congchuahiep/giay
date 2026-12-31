//! Inline formatting that lives on the runs of a block.
//!
//! Marks are a flat set, never a tree: a run carries the whole combination it
//! needs, rather than one format nested inside another. Ranges overlap in
//! practice and a tree can only fake that by splitting itself into structure it
//! did not have, so the model splits into runs instead. `Marks::intersect` then
//! answers "does the whole range have this mark" without walking any ancestors,
//! and the invariant "two neighbouring runs never share marks" keeps the run
//! list in one canonical form.

/// The name of one inline mark kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct MarkType(&'static str);

impl MarkType {
    /// The mark kind named `name`.
    pub const fn new(name: &'static str) -> Self {
        Self(name)
    }
}

impl MarkType {
    /// The name the document stores the kind as.
    pub fn name(self) -> &'static str {
        self.0
    }
}

/// The marks carried by one text run, sorted and without duplicates.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Marks {
    marks: Vec<MarkType>,
}

impl Marks {
    /// Whether the set contains `mark`.
    pub fn has(&self, mark: MarkType) -> bool {
        self.marks.contains(&mark)
    }

    /// The marks present in both sets.
    pub fn intersect(&self, other: &Self) -> Self {
        Self { marks: self.marks.iter().copied().filter(|mark| other.has(*mark)).collect() }
    }

    /// Every mark in the set, in name order.
    pub fn iter(&self) -> impl Iterator<Item = MarkType> + '_ {
        self.marks.iter().copied()
    }

    /// The same set with `mark` added or removed.
    pub fn with(mut self, mark: MarkType, enabled: bool) -> Self {
        match self.marks.binary_search(&mark) {
            Ok(index) if !enabled => {
                self.marks.remove(index);
            }
            Err(index) if enabled => {
                self.marks.insert(index, mark);
            }
            _ => {}
        }
        self
    }
}
