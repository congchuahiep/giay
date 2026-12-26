//! What each block kind makes the editor do, kept as data so that no layer has
//! to match on a kind name.

use std::collections::BTreeMap;

use super::BlockType;

/// How a block kind relates to child blocks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ChildrenRule {
    /// The kind holds no children.
    #[default]
    None,

    /// The kind holds any number of children of any kind, and `Tab` can move
    /// sibling blocks into it.
    Any,

    /// The kind always holds exactly one child of this kind, and that child
    /// stays in its slot.
    Single(BlockType),
}

/// What a block kind makes the editor do.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BlockRule {
    /// How a block of this kind relates to child blocks.
    pub children: ChildrenRule,

    /// Whether pressing `Enter` key (making a new block) keeps the kind instead of starting the
    /// schema's default kind.
    pub is_continuation: bool,

    /// Disallow block can store a Atom Inline, that is, the block text is stored as written,
    /// not as a structured document.
    ///
    /// Example
    /// -------
    /// A code block stores its text as written, the other plugin, like `@` for mention,
    /// can not be triggered by typing `@` in a code block. So that means code block plugin must
    /// set `is_verbatim` to `true`.
    pub is_verbatim: bool,

    /// Whether a block holds no editable text. The caret still stops inside it,
    /// but typing does nothing and the plugin draws the whole block.
    pub is_void: bool,
}

/// The block rules the editor knows, and the kind a kind without a rule falls
/// back to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Schema {
    default_kind: BlockType,
    rules: BTreeMap<BlockType, BlockRule>,
}

impl Schema {
    pub fn new(default_kind: BlockType) -> Self {
        Self { default_kind, rules: BTreeMap::new() }
    }
}

impl Schema {
    /// The kind named `name`, or `None` when no rule carries that name.
    pub fn block_type(&self, name: &str) -> Option<BlockType> {
        if self.default_kind.name() == name {
            return Some(self.default_kind);
        }

        self.rules.keys().copied().find(|kind| kind.name() == name)
    }

    /// The child rule of `kind`, defaulting to [`ChildrenRule::None`].
    pub fn children_rule(&self, kind: BlockType) -> ChildrenRule {
        self.rules.get(&kind).map(|rule| rule.children).unwrap_or_default()
    }

    /// The kind a new block gets: the same kind for a continuation, otherwise
    /// the default kind.
    pub fn continuation(&self, kind: BlockType) -> BlockType {
        match self.rules.get(&kind) {
            Some(rule) if rule.is_continuation => kind,
            _ => self.default_kind,
        }
    }

    /// The kind a block falls back to when it has no rule of its own.
    pub fn default_kind(&self) -> BlockType {
        self.default_kind
    }

    /// Add or replace the rule of `kind`.
    pub fn insert(&mut self, kind: BlockType, rule: BlockRule) {
        self.rules.insert(kind, rule);
    }

    /// Whether blocks of `kind` hold other blocks inside them.
    pub fn is_container(&self, kind: BlockType) -> bool {
        matches!(self.children_rule(kind), ChildrenRule::Any | ChildrenRule::Single(_))
    }

    /// Whether blocks of `kind` store their text as written.
    pub fn is_verbatim(&self, kind: BlockType) -> bool {
        match self.rules.get(&kind) {
            Some(rule) => rule.is_verbatim,
            None => false,
        }
    }

    /// Whether blocks of `kind` hold no editable text.
    pub fn is_void(&self, kind: BlockType) -> bool {
        match self.rules.get(&kind) {
            Some(rule) => rule.is_void,
            None => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A kind the core knows nothing about.
    const TEXT: BlockType = BlockType::new("text");

    fn list() -> BlockType {
        BlockType::new("list")
    }

    #[test]
    fn a_kind_without_a_rule_starts_the_default_kind() {
        let schema = Schema::new(TEXT);

        assert_eq!(schema.continuation(list()), TEXT);
    }

    #[test]
    fn a_container_rule_lets_a_kind_hold_children() {
        let mut schema = Schema::new(TEXT);
        schema.insert(list(), BlockRule { children: ChildrenRule::Any, ..BlockRule::default() });

        assert!(schema.is_container(list()));
        assert!(!schema.is_container(TEXT));
    }

    #[test]
    fn a_continuation_rule_keeps_the_kind() {
        let mut schema = Schema::new(TEXT);
        schema.insert(list(), BlockRule { is_continuation: true, ..BlockRule::default() });

        assert_eq!(schema.continuation(list()), list());
    }

    #[test]
    fn a_schema_can_start_another_kind() {
        let schema = Schema::new(BlockType::new("text"));

        assert_eq!(schema.continuation(list()), BlockType::new("text"));
    }

    #[test]
    fn a_single_child_rule_holds_one_child_of_a_fixed_kind() {
        let caption = BlockType::new("caption");
        let figure = BlockType::new("figure");
        let mut schema = Schema::new(TEXT);
        schema.insert(
            figure,
            BlockRule { children: ChildrenRule::Single(caption), ..BlockRule::default() },
        );

        assert_eq!(schema.children_rule(figure), ChildrenRule::Single(caption));
        assert!(schema.is_container(figure));
        assert_eq!(schema.children_rule(TEXT), ChildrenRule::None);
    }
}
