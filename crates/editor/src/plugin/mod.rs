//! What a plugin adds to the editor: block kinds, inline atom kinds, and the
//! input and UI that go with them.

use std::rc::Rc;

use freya::elements::paragraph::Paragraph;
use freya::prelude::*;

use crate::editing::Editor;
use crate::input::KeyPlugin;
use crate::model::{AtomType, Block, BlockRule, BlockType, InlineAtom, Schema};

/// The text element the editor built for a block, and where it is drawn.
pub struct BlockChrome<'a> {
    /// The block being drawn.
    pub block: &'a Block,
    /// The editing state the block belongs to.
    pub state: State<Editor>,
    /// The theme the block is drawn with.
    pub theme: &'a Theme,
    /// The paragraph, with the caret, the selection and the input handlers already set.
    pub text: Paragraph,
}

/// What a plugin adds to the editor.
///
/// A plugin may draw a block kind, an inline atom kind, or both, and it may claim
/// keys and draw chrome of its own.
pub trait Plugin {
    /// The atom plugin this plugin provides, if it provides one.
    fn atom(&self) -> Option<&dyn AtomPlugin> {
        None
    }

    /// The block plugin this plugin provides, if it provides one.
    fn block(&self) -> Option<&dyn BlockPlugin> {
        None
    }

    /// Whether the plugin handled the key; `false` lets the key reach the block
    /// of the caret and then the default table.
    fn on_key(&self, _editor: &mut Editor, _key: &Key, _modifiers: Modifiers) -> bool {
        false
    }

    /// The element the plugin draws over the block list, if it has one to draw.
    fn overlay(&self, _editor: State<Editor>, _theme: &Theme) -> Option<Element> {
        None
    }
}

/// What a block kind adds to the default text block.
pub trait BlockPlugin: Plugin {
    /// The kind this plugin draws.
    fn kind(&self) -> BlockType;

    /// Whether the plugin handled the key; `false` lets the key reach the
    /// default table.
    fn on_key(&self, _editor: &mut Editor, _key: &Key, _modifiers: Modifiers) -> bool {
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

/// What an inline atom kind adds to an atom.
pub trait AtomPlugin: Plugin {
    /// The kind this plugin draws.
    fn kind(&self) -> AtomType;

    /// The element an atom is drawn as, measured by the paragraph as an inline
    /// child.
    fn render(&self, atom: &InlineAtom, theme: &Theme) -> Element;
}

/// The plugins the editor knows, in registration order.
#[derive(Clone)]
pub struct Registry(Rc<Vec<Box<dyn Plugin>>>);

impl Registry {
    pub fn new(plugins: Vec<Box<dyn Plugin>>) -> Self {
        Self(Rc::new(plugins))
    }
}

impl Registry {
    /// The element an atom is drawn as, or `None` when no plugin claims its kind.
    pub fn atom(&self, atom: &InlineAtom, theme: &Theme) -> Option<Element> {
        self.atom_plugin(atom.kind()).map(|plugin| plugin.render(atom, theme))
    }

    /// The elements the plugins draw over the block list.
    pub fn overlays(&self, editor: State<Editor>, theme: &Theme) -> Vec<Element> {
        self.0.iter().filter_map(|plugin| plugin.overlay(editor, theme)).collect()
    }

    /// The element a block is drawn as, and the text alone for a kind no plugin
    /// claims.
    pub fn render(&self, chrome: BlockChrome<'_>) -> Element {
        match self.block_plugin(chrome.block.kind()) {
            Some(plugin) => plugin.render(chrome),
            None => Element::from(chrome.text),
        }
    }

    /// The schema the plugins in this registry ask for, with `default_kind` as
    /// the kind a kind without a rule falls back to.
    pub fn schema(&self, default_kind: BlockType) -> Schema {
        let mut schema = Schema::new(default_kind);

        for plugin in self.0.iter() {
            if let Some(block) = plugin.block() {
                schema.insert(block.kind(), block.rule());
            }
        }

        schema
    }

    /// The spans the plugin of `block` draws it with, or `None` for the default
    /// spans built from the runs.
    pub fn spans(&self, block: &Block, theme: &Theme) -> Option<Vec<Span<'static>>> {
        self.block_plugin(block.kind())?.spans(block, theme)
    }
}

impl Registry {
    fn atom_plugin(&self, kind: AtomType) -> Option<&dyn AtomPlugin> {
        self.0.iter().find_map(|plugin| {
            let atom = plugin.atom()?;
            (atom.kind() == kind).then_some(atom)
        })
    }

    fn block_plugin(&self, kind: BlockType) -> Option<&dyn BlockPlugin> {
        self.0.iter().find_map(|plugin| {
            let block = plugin.block()?;
            (block.kind() == kind).then_some(block)
        })
    }
}

impl KeyPlugin for Registry {
    fn on_key(&self, editor: &mut Editor, key: &Key, modifiers: Modifiers) -> bool {
        if self.0.iter().any(|plugin| Plugin::on_key(plugin.as_ref(), editor, key, modifiers)) {
            return true;
        }

        match editor.block_kind_at_caret().and_then(|kind| self.block_plugin(kind)) {
            Some(plugin) => BlockPlugin::on_key(plugin, editor, key, modifiers),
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

    impl Plugin for Continues {
        fn block(&self) -> Option<&dyn BlockPlugin> {
            Some(self)
        }
    }

    impl BlockPlugin for Continues {
        fn kind(&self) -> BlockType {
            BlockType::new("list")
        }

        fn rule(&self) -> BlockRule {
            BlockRule { is_continuation: true, ..BlockRule::default() }
        }
    }

    /// A plugin that draws a code block and nothing else.
    struct DrawsCode;

    impl Plugin for DrawsCode {
        fn block(&self) -> Option<&dyn BlockPlugin> {
            Some(self)
        }
    }

    impl BlockPlugin for DrawsCode {
        fn kind(&self) -> BlockType {
            BlockType::new("code")
        }
    }

    /// A plugin that draws a mention atom and nothing else.
    struct DrawsMention;

    impl Plugin for DrawsMention {
        fn atom(&self) -> Option<&dyn AtomPlugin> {
            Some(self)
        }
    }

    impl AtomPlugin for DrawsMention {
        fn kind(&self) -> AtomType {
            AtomType::new("mention")
        }

        fn render(&self, _atom: &InlineAtom, _theme: &Theme) -> Element {
            unimplemented!()
        }
    }

    #[test]
    fn a_lookup_walks_past_plugins_of_other_kinds() {
        let registry = Registry::new(vec![Box::new(Continues), Box::new(DrawsCode)]);

        assert!(registry.block_plugin(BlockType::new("code")).is_some());
        assert!(registry.block_plugin(BlockType::new("quote")).is_none());
        assert!(registry.atom_plugin(AtomType::new("mention")).is_none());
    }

    #[test]
    fn an_atom_lookup_walks_past_plugins_of_other_kinds() {
        let registry = Registry::new(vec![Box::new(Continues), Box::new(DrawsMention)]);

        assert!(registry.atom_plugin(AtomType::new("mention")).is_some());
        assert!(registry.atom_plugin(AtomType::new("equation")).is_none());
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
