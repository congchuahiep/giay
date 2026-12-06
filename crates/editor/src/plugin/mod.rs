//! What a block kind adds to the default text block, and the table that maps a
//! kind to its plugin.

use std::rc::Rc;

use freya::elements::paragraph::Paragraph;
use freya::prelude::*;

use crate::editing::DocumentEditor;
use crate::input::KeyPlugin;
use crate::model::{Block, BlockRule, BlockType, Schema};

/// The text element the editor built for a block, and where it is drawn.
pub struct BlockChrome<'a> {
    /// The block being drawn.
    pub block: &'a Block,
    /// The editing state the block belongs to.
    pub state: State<DocumentEditor>,
    /// The theme the block is drawn with.
    pub theme: &'a Theme,
    /// The paragraph, with the caret, the selection and the input handlers already set.
    pub text: Paragraph,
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

    /// The element a block is drawn as, around the text the editor built.
    fn render(&self, chrome: BlockChrome<'_>) -> Element {
        Element::from(chrome.text)
    }

    /// The rule the editor keeps for this kind.
    fn rule(&self) -> BlockRule {
        BlockRule::default()
    }

    /// The spans a block's text is drawn with, or `None` to draw one span per
    /// run. The spans must cover the block's text exactly, or the caret and the
    /// selection land on the wrong characters.
    fn spans(&self, _block: &Block, _theme: &Theme) -> Option<Vec<Span<'static>>> {
        None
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
    /// The element a block is drawn as, and the text alone for a kind no plugin
    /// claims.
    pub fn render(&self, chrome: BlockChrome<'_>) -> Element {
        match self.plugin(chrome.block.kind()) {
            Some(plugin) => plugin.render(chrome),
            None => Element::from(chrome.text),
        }
    }

    /// The schema the plugins in this registry ask for, with `default_kind` as
    /// the kind a kind without a rule falls back to.
    pub fn schema(&self, default_kind: BlockType) -> Schema {
        let mut schema = Schema::new(default_kind);

        for plugin in self.0.iter() {
            schema.insert(plugin.kind(), plugin.rule());
        }

        schema
    }

    /// The spans the plugin of `block` draws it with, or `None` for the default
    /// spans built from the runs.
    pub fn spans(&self, block: &Block, theme: &Theme) -> Option<Vec<Span<'static>>> {
        self.plugin(block.kind())?.spans(block, theme)
    }
}

impl Registry {
    fn plugin(&self, kind: BlockType) -> Option<&dyn BlockPlugin> {
        self.0.iter().map(|plugin| plugin.as_ref()).find(|plugin| plugin.kind() == kind)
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

    /// A kind the core knows nothing about.
    const TEXT: BlockType = BlockType::new("text");

    /// A plugin whose kind continues itself.
    struct Continues;

    impl BlockPlugin for Continues {
        fn kind(&self) -> BlockType {
            BlockType::new("list")
        }

        fn rule(&self) -> BlockRule {
            BlockRule { is_continuation: true }
        }
    }

    #[test]
    fn the_schema_carries_the_rules_the_plugins_ask_for() {
        let registry = Registry::new(vec![Box::new(Continues)]);

        let schema = registry.schema(TEXT);

        assert_eq!(schema.continuation(BlockType::new("list")), BlockType::new("list"));
    }

    #[test]
    fn the_schema_falls_back_to_the_kind_the_caller_chooses() {
        let registry = Registry::new(Vec::new());

        let schema = registry.schema(TEXT);

        assert_eq!(schema.continuation(BlockType::new("list")), TEXT);
    }
}
