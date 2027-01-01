//! One paragraph, heading or list item, and the inlines it is made of.
//!
//! Every public method here takes and returns grapheme offsets. Characters show
//! up only in the `char_*` helpers, because a mark belongs to a code point, and
//! bytes only where a `String` is cut; `model::text` owns the conversions.
//!
//! An atom is content with no characters of its own: it takes one grapheme
//! offset, stands for one placeholder character in the text offsets are counted
//! on, and carries the text a reader sees instead.

use std::collections::BTreeMap;
use std::ops::Range;

use uuid::Uuid;

use super::text::{GraphemeOffset, grapheme_to_char};
use super::{ATOM_PLACEHOLDER, Inline, InlineText, Marks};

/// Identifies a block for the lifetime of a document.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct BlockId(Uuid);

impl BlockId {
    /// Create a fresh Block ID
    pub fn new() -> Self {
        Self(Uuid::now_v7())
    }
}

impl BlockId {
    /// The UUID this id holds, which stays the same for the life of the block.
    pub fn get(self) -> Uuid {
        self.0
    }
}

/// The kind of a block, kept as a name so that a kind can be added without
/// changing the model.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct BlockType(&'static str);

impl BlockType {
    pub const fn new(name: &'static str) -> Self {
        Self(name)
    }
}

impl BlockType {
    /// The name a document stores the kind as.
    pub fn name(self) -> &'static str {
        self.0
    }
}

/// One attribute value, in a shape a saved document holds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AttrValue {
    Flag(bool),
    Number(i64),
    Text(String),
}

/// The attributes of one block, keyed by the name its kind gives them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BlockAttrs(BTreeMap<String, AttrValue>);

impl BlockAttrs {
    pub fn from_flag(key: impl Into<String>, value: bool) -> Self {
        Self::default().with_flag(key, value)
    }

    pub fn from_number(key: impl Into<String>, value: i64) -> Self {
        Self::default().with_number(key, value)
    }

    pub fn from_text(key: impl Into<String>, value: impl Into<String>) -> Self {
        Self::default().with_text(key, value)
    }

    pub fn with_flag(self, key: impl Into<String>, value: bool) -> Self {
        self.with(key, AttrValue::Flag(value))
    }

    pub fn with_number(self, key: impl Into<String>, value: i64) -> Self {
        self.with(key, AttrValue::Number(value))
    }

    pub fn with_text(self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.with(key, AttrValue::Text(value.into()))
    }
}

impl BlockAttrs {
    /// The flag under `key`, or `None` when the key is absent or holds another shape.
    pub fn flag(&self, key: &str) -> Option<bool> {
        match self.0.get(key) {
            Some(AttrValue::Flag(value)) => Some(*value),
            _ => None,
        }
    }

    /// The number under `key`, or `None` when the key is absent or holds another shape.
    pub fn number(&self, key: &str) -> Option<i64> {
        match self.0.get(key) {
            Some(AttrValue::Number(value)) => Some(*value),
            _ => None,
        }
    }

    /// The text under `key`, or `None` when the key is absent or holds another shape.
    pub fn text(&self, key: &str) -> Option<&str> {
        match self.0.get(key) {
            Some(AttrValue::Text(value)) => Some(value.as_str()),
            _ => None,
        }
    }

    /// Remove `key`, returning the remaining attributes.
    pub fn without(mut self, key: &str) -> Self {
        self.0.remove(key);
        self
    }
}

impl BlockAttrs {
    /// Every attribute this block carries, in key order.
    pub(crate) fn entries(&self) -> impl Iterator<Item = (&str, &AttrValue)> {
        self.0.iter().map(|(key, value)| (key.as_str(), value))
    }
}

impl BlockAttrs {
    fn with(mut self, key: impl Into<String>, value: AttrValue) -> Self {
        self.0.insert(key.into(), value);
        self
    }
}

/// One paragraph, heading or list item, and the blocks inside it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Block {
    pub(crate) id: BlockId,
    pub(crate) kind: BlockType,
    pub(crate) attrs: BlockAttrs,
    pub(crate) inlines: Vec<Inline>,
    pub(crate) children: Vec<Block>,
}

/// One block's kind, attributes, inlines and children, with no id.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BlockData {
    pub kind: BlockType,
    pub attrs: BlockAttrs,
    pub inlines: Vec<Inline>,
    pub(crate) children: Vec<BlockData>,
}

impl Block {
    /// The block `data` describes, with a fresh id for it and for every block
    /// inside it.
    pub(crate) fn from_data(mut data: BlockData) -> Self {
        let children = std::mem::take(&mut data.children);
        let mut block = Self::new(BlockId::new(), data.kind);
        block.attrs = data.attrs;
        block.inlines = data.inlines;
        block.children = children.into_iter().map(Self::from_data).collect();

        block
    }

    pub fn new(id: BlockId, kind: BlockType) -> Self {
        Self { id, kind, attrs: BlockAttrs::default(), inlines: Vec::new(), children: Vec::new() }
    }

    pub fn with_text(id: BlockId, kind: BlockType, text: &str) -> Self {
        let mut block = Self::new(id, kind);
        if !text.is_empty() {
            block.inlines.push(Inline::Text(InlineText::new(text, Marks::default())));
        }
        block
    }
}

impl Block {
    /// The attributes this block carries, as its kind names them.
    pub fn attrs(&self) -> &BlockAttrs {
        &self.attrs
    }

    /// The blocks inside this one, in order.
    pub fn children(&self) -> &[Block] {
        &self.children
    }

    /// Marks shared by every character in the grapheme `range`, or the marks at
    /// the start of an empty range.
    ///
    /// Atoms carry no marks, so they neither add to nor take away from the answer.
    pub fn common_marks(&self, range: Range<GraphemeOffset>) -> Marks {
        if range.start >= range.end {
            return self.marks_before_offset(range.start);
        }

        let mut result: Option<Marks> = None;
        let mut taken = 0;
        for inline in &self.inlines {
            let len = inline.len();
            let from = taken.max(range.start.get());
            let to = (taken + len).min(range.end.get());
            if from < to {
                if let Inline::Text(inline) = inline {
                    let start = grapheme_to_char(&inline.text, GraphemeOffset::new(from - taken));
                    let end = grapheme_to_char(&inline.text, GraphemeOffset::new(to - taken));
                    for _ in start..end.max(start) {
                        result = Some(match result {
                            Some(marks) => marks.intersect(&inline.marks),
                            None => inline.marks.clone(),
                        });
                    }
                }
            }
            taken += len;
        }

        result.unwrap_or_default()
    }

    /// A copy of this block and its children with fresh block IDs.
    pub fn duplicate(&self) -> Self {
        Self {
            id: BlockId::new(),
            kind: self.kind,
            attrs: self.attrs.clone(),
            inlines: self.inlines.clone(),
            children: self.children.iter().map(Self::duplicate).collect(),
        }
    }

    pub fn id(&self) -> BlockId {
        self.id
    }

    /// The pieces this block is made of, in order.
    pub fn inlines(&self) -> &[Inline] {
        &self.inlines
    }

    pub fn is_empty(&self) -> bool {
        self.inlines.is_empty()
    }

    pub fn kind(&self) -> BlockType {
        self.kind
    }

    /// The offset just past the last grapheme, which is also the block length.
    ///
    /// Graphemes are counted over the text a reader sees, with one offset per
    /// atom: a combining accent in its own inline still belongs to the letter
    /// before it.
    pub fn len_graphemes(&self) -> GraphemeOffset {
        GraphemeOffset::new(self.inlines.iter().map(Inline::len).sum())
    }

    /// The text this block is measured and indexed by: every atom is
    /// [`ATOM_PLACEHOLDER`], so an atom takes one grapheme offset.
    ///
    /// [`Self::text_plain`] is the same text with each atom replaced by what it
    /// stands for.
    pub fn text(&self) -> String {
        let mut text = String::new();
        for inline in &self.inlines {
            match inline {
                Inline::Text(inline) => text.push_str(&inline.text),
                Inline::Atom(_) => text.push(ATOM_PLACEHOLDER),
            }
        }
        text
    }

    /// The text a reader sees: text inlines as they are, atoms as the text they
    /// stand for.
    pub fn text_plain(&self) -> String {
        self.inlines.iter().map(|inline| inline.text()).collect()
    }
}

impl Block {
    /// The marks of the text before `index`, or [`Marks::default()`] at the start
    /// of the list.
    pub(crate) fn marks_before_offset(&self, index: GraphemeOffset) -> Marks {
        let mut taken = 0;
        let mut marks = Marks::default();
        for inline in &self.inlines {
            if taken >= index.get() {
                break;
            }
            let len = inline.len();
            if index.get() <= taken + len {
                marks = match inline {
                    Inline::Text(inline) => inline.marks.clone(),
                    Inline::Atom(_) => Marks::default(),
                };
            }
            taken += len;
        }
        marks
    }
}

impl BlockData {
    /// A block of `kind` holding `text` with no marks, no attributes and no children.
    pub fn from_text(kind: BlockType, text: &str) -> Self {
        let inlines = if text.is_empty() {
            Vec::new()
        } else {
            vec![Inline::Text(InlineText::new(text, Marks::default()))]
        };

        Self::new(kind, inlines)
    }

    /// A block of `kind` holding `inlines`, with no attributes and no children.
    pub fn new(kind: BlockType, inlines: Vec<Inline>) -> Self {
        Self { kind, attrs: BlockAttrs::default(), inlines, children: Vec::new() }
    }

    /// The same block, carrying `attrs`.
    pub fn with_attrs(mut self, attrs: BlockAttrs) -> Self {
        self.attrs = attrs;
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A kind the core knows nothing about.
    const TEXT: BlockType = BlockType::new("text");

    #[test]
    fn a_text_block_starts_as_one_inline() {
        let block = Block::with_text(BlockId::new(), TEXT, "hello");

        assert_eq!(block.text_plain(), "hello");
        assert_eq!(block.inlines().len(), 1);
        assert_eq!(block.len_graphemes(), GraphemeOffset::new(5));
    }

    #[test]
    fn an_empty_text_block_has_no_inlines() {
        let block = Block::with_text(BlockId::new(), TEXT, "");

        assert!(block.is_empty());
        assert_eq!(block.text_plain(), "");
    }

    #[test]
    fn duplicating_a_block_copies_children_with_fresh_ids() {
        let mut parent = Block::with_text(BlockId::new(), TEXT, "parent");
        parent.attrs = BlockAttrs::from_text("role", "top");
        let child = Block::with_text(BlockId::new(), TEXT, "child");
        let child_id = child.id();
        parent.children.push(child);

        let copy = parent.duplicate();

        assert_ne!(copy.id(), parent.id());
        assert_eq!(copy.kind(), TEXT);
        assert_eq!(copy.attrs().text("role"), Some("top"));
        assert_eq!(copy.text_plain(), "parent");
        assert_eq!(copy.children().len(), 1);
        assert_eq!(copy.children()[0].text_plain(), "child");
        assert_ne!(copy.children()[0].id(), child_id);
    }
}
