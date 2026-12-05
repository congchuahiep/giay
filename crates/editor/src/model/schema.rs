//! What each block kind makes the editor do, kept as data so that no layer has
//! to match on a kind name.

use std::collections::BTreeMap;

use super::BlockType;

/// What a block kind makes the editor do.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BlockRule {
    /// Whether Enter keeps the kind instead of starting the schema's default kind.
    pub is_continuation: bool,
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
        Self {
            default_kind,
            rules: BTreeMap::new(),
        }
    }
}

impl Schema {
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

    /// Add or replace the rule of one kind.
    pub fn insert(&mut self, kind: BlockType, rule: BlockRule) {
        self.rules.insert(kind, rule);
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
    fn a_continuation_rule_keeps_the_kind() {
        let mut schema = Schema::new(TEXT);
        schema.insert(
            list(),
            BlockRule {
                is_continuation: true,
            },
        );

        assert_eq!(schema.continuation(list()), list());
    }

    #[test]
    fn a_schema_can_start_another_kind() {
        let schema = Schema::new(BlockType::new("text"));

        assert_eq!(schema.continuation(list()), BlockType::new("text"));
    }
}
