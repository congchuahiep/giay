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

    /// Add or replace the rule of one kind.
    pub fn insert(&mut self, kind: BlockType, rule: BlockRule) {
        self.rules.insert(kind, rule);
    }

    /// The rules a document of text blocks starts with.
    pub fn standard() -> Self {
        let mut schema = Self::new(BlockType::paragraph());
        schema.insert(
            BlockType::list(),
            BlockRule {
                is_continuation: true,
            },
        );
        schema
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_list_item_continues_its_own_kind() {
        let schema = Schema::standard();

        assert_eq!(schema.continuation(BlockType::list()), BlockType::list());
    }

    #[test]
    fn a_heading_starts_the_default_kind() {
        let schema = Schema::standard();

        assert_eq!(
            schema.continuation(BlockType::heading()),
            BlockType::paragraph()
        );
    }

    #[test]
    fn a_kind_without_a_rule_starts_the_default_kind() {
        let schema = Schema::standard();

        assert_eq!(
            schema.continuation(BlockType::new("quote")),
            BlockType::paragraph()
        );
    }

    #[test]
    fn a_schema_can_start_another_kind() {
        let schema = Schema::new(BlockType::new("text"));

        assert_eq!(
            schema.continuation(BlockType::heading()),
            BlockType::new("text")
        );
    }
}
