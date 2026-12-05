//! What a block kind adds to the default text block, and the table that maps a
//! kind to its plugin.

use std::rc::Rc;

use freya::prelude::*;

use crate::editing::DocumentEditor;
use crate::input::KeyPlugin;
use crate::model::{Block, BlockRule, BlockType, Schema};

/// The font size, the weight and the marker a block is drawn with.
#[derive(Clone, PartialEq)]
pub struct BlockStyle {
    pub font_size: f32,
    pub is_heading: bool,
    pub marker: Option<String>,
}

impl Default for BlockStyle {
    fn default() -> Self {
        Self {
            font_size: 16.0,
            is_heading: false,
            marker: None,
        }
    }
}

/// What a block kind adds to the default text block.
pub trait BlockPlugin {
    /// The kind this plugin draws.
    fn kind(&self) -> BlockType;

    /// Whether the plugin handled the key; `false` lets the key reach the
    /// default table.
    fn on_key(&self, _editor: &mut DocumentEditor, _key: &Key, _modifiers: Modifiers) -> bool {
        false
    }

    /// The rule the editor keeps for this kind.
    fn rule(&self) -> BlockRule {
        BlockRule::default()
    }

    /// The style a block of this kind is drawn with.
    fn style(&self, _editor: &DocumentEditor, _block: &Block) -> BlockStyle {
        BlockStyle::default()
    }
}

/// The plugins the view knows, one per block kind.
#[derive(Clone)]
pub struct Registry(Rc<Vec<Box<dyn BlockPlugin>>>);

impl Registry {
    pub fn new(plugins: Vec<Box<dyn BlockPlugin>>) -> Self {
        Self(Rc::new(plugins))
    }
}

impl Registry {
    /// The schema the plugins in this registry ask for, with `default_kind` as
    /// the kind a kind without a rule falls back to.
    pub fn schema(&self, default_kind: BlockType) -> Schema {
        let mut schema = Schema::new(default_kind);

        for plugin in self.0.iter() {
            schema.insert(plugin.kind(), plugin.rule());
        }

        schema
    }

    /// The style a block is drawn with, and the default style for a kind no
    /// plugin claims.
    pub fn style(&self, editor: &DocumentEditor, block: &Block) -> BlockStyle {
        match self.plugin(block.kind()) {
            Some(plugin) => plugin.style(editor, block),
            None => BlockStyle::default(),
        }
    }
}

impl Registry {
    fn plugin(&self, kind: BlockType) -> Option<&dyn BlockPlugin> {
        self.0
            .iter()
            .map(|plugin| plugin.as_ref())
            .find(|plugin| plugin.kind() == kind)
    }
}

impl KeyPlugin for Registry {
    fn on_key(&self, editor: &mut DocumentEditor, key: &Key, modifiers: Modifiers) -> bool {
        let Some(kind) = editor.block_kind_at_caret() else {
            return false;
        };

        match self.plugin(kind) {
            Some(plugin) => plugin.on_key(editor, key, modifiers),
            None => false,
        }
    }
}

impl PartialEq for Registry {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{BlockId, Document, Schema};

    /// A kind the core knows nothing about.
    const TEXT: BlockType = BlockType::new("text");

    /// A plugin whose kind continues itself.
    struct Continues;

    impl BlockPlugin for Continues {
        fn kind(&self) -> BlockType {
            BlockType::new("list")
        }

        fn rule(&self) -> BlockRule {
            BlockRule {
                is_continuation: true,
            }
        }
    }

    #[test]
    fn the_schema_carries_the_rules_the_plugins_ask_for() {
        let registry = Registry::new(vec![Box::new(Continues)]);

        let schema = registry.schema(TEXT);

        assert_eq!(
            schema.continuation(BlockType::new("list")),
            BlockType::new("list")
        );
    }

    #[test]
    fn a_kind_no_plugin_claims_is_drawn_as_a_paragraph() {
        let registry = Registry::new(Vec::new());
        let editor = DocumentEditor::new(Document::new(TEXT), Schema::new(TEXT));
        let block = Block::new(BlockId::new(0), BlockType::new("quote"));

        let style = registry.style(&editor, &block);

        assert_eq!(style.font_size, 16.0);
        assert!(!style.is_heading);
        assert!(style.marker.is_none());
    }

    #[test]
    fn the_schema_falls_back_to_the_kind_the_caller_chooses() {
        let registry = Registry::new(Vec::new());

        let schema = registry.schema(TEXT);

        assert_eq!(schema.continuation(BlockType::new("list")), TEXT);
    }
}
