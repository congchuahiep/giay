//! The plugins the editor knows.

use std::rc::Rc;

use freya::prelude::*;
use theme::Theme;

use crate::editing::Editor;
use crate::input::{KeyPlugin, TextPlugin};
use crate::model::{AtomType, Block, BlockType, InlineAtom, MarkType, Marks, Schema};

use super::caret_selection::CaretSelection;
use super::core::{AtomPlugin, BlockPlugin, MarkPlugin, Plugin};

/// The plugins the editor knows, in registration order.
#[derive(Clone)]
pub struct Registry(pub(super) Rc<Vec<Box<dyn Plugin>>>);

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

    /// The mark kind whose HTML tags include `tag`.
    pub fn mark_for_html_tag(&self, tag: &str) -> Option<MarkType> {
        for plugin in self.0.iter() {
            let Some(mark) = plugin.mark() else {
                continue;
            };
            for kind in mark.kinds() {
                if mark.html_tags(*kind).contains(&tag) {
                    return Some(*kind);
                }
            }
        }
        None
    }

    /// The plugin that provides `kind`.
    pub fn mark_plugin(&self, kind: MarkType) -> Option<&dyn MarkPlugin> {
        for plugin in self.0.iter() {
            let Some(mark) = plugin.mark() else {
                continue;
            };
            if mark.kinds().contains(&kind) {
                return Some(mark);
            }
        }
        None
    }

    /// The mark kind named `name`.
    pub fn mark_type(&self, name: &str) -> Option<MarkType> {
        for plugin in self.0.iter() {
            let Some(mark) = plugin.mark() else {
                continue;
            };
            for kind in mark.kinds() {
                if kind.name() == name {
                    return Some(*kind);
                }
            }
        }
        None
    }

    /// The elements the plugins draw over the block list.
    pub fn overlays(
        &self,
        editor: State<Editor>,
        theme: &Theme,
        geometry: &CaretSelection,
    ) -> Vec<Element> {
        self.0.iter().filter_map(|plugin| plugin.overlay(editor, theme, geometry)).collect()
    }

    /// The element a block is drawn as, and the text alone for a kind no plugin
    /// claims.
    pub fn render(&self, parts: super::BlockParts<'_>) -> Element {
        match self.block_plugin(parts.block.kind()) {
            Some(plugin) => plugin.render(parts),
            None => Element::from(parts.text),
        }
    }

    /// The schema the plugins in this registry ask for, with `default_kind` as
    /// the kind a kind without a rule falls back to.
    pub fn schema(&self, default_kind: BlockType) -> Schema {
        let mut schema = Schema::new(default_kind);

        for plugin in self.0.iter() {
            if let Some(block) = plugin.block_at() {
                schema.insert(block.kind(), block.rule());
            }
        }

        schema
    }

    /// The spans the plugin of `block` draws it with, or `None` for the
    /// default spans built from the runs.
    pub fn spans(&self, block: &Block, theme: &Theme) -> Option<Vec<Span<'static>>> {
        self.block_plugin(block.kind())?.spans(block, theme)
    }

    /// Apply every mark present in `marks` to `span`.
    pub fn style_span(
        &self,
        mut span: Span<'static>,
        marks: &Marks,
        theme: &Theme,
    ) -> Span<'static> {
        for plugin in self.0.iter() {
            let Some(mark) = plugin.mark() else {
                continue;
            };
            for kind in mark.kinds() {
                if marks.has(*kind) {
                    span = mark.style(*kind, span, theme);
                }
            }
        }
        span
    }

    /// Register every plugin's keymap actions in the nearest hotkey area.
    ///
    /// Call while a view renders inside a `keymap::HotkeyArea`.
    pub fn use_hotkeys(&self, editor: State<Editor>) {
        for plugin in self.0.iter() {
            plugin.use_hotkeys(editor);
        }
    }
}

impl Registry {
    pub(super) fn atom_type(&self, name: &str) -> Option<AtomType> {
        self.0.iter().find_map(|plugin| {
            let atom = plugin.atom()?;
            (atom.kind().name() == name).then_some(atom.kind())
        })
    }

    pub(super) fn block_plugin(&self, kind: BlockType) -> Option<&dyn BlockPlugin> {
        self.0.iter().find_map(|plugin| {
            let block = plugin.block_at()?;
            (block.kind() == kind).then_some(block)
        })
    }
}

impl Registry {
    fn atom_plugin(&self, kind: AtomType) -> Option<&dyn AtomPlugin> {
        self.0.iter().find_map(|plugin| {
            let atom = plugin.atom()?;
            (atom.kind() == kind).then_some(atom)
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

impl TextPlugin for Registry {
    fn on_text(&self, editor: &mut Editor, text: &str) -> bool {
        if editor.is_verbatim_at_caret() || editor.is_void_at_caret() {
            return false;
        }

        self.0.iter().any(|plugin| Plugin::on_text(plugin.as_ref(), editor, text))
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
    use crate::model::{BlockRule, MarkType, Marks};

    /// A kind the core knows nothing about.
    const TEXT: BlockType = BlockType::new("text");

    /// A plugin whose kind continues itself.
    struct Continues;

    impl Plugin for Continues {
        fn block_at(&self) -> Option<&dyn BlockPlugin> {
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
        fn block_at(&self) -> Option<&dyn BlockPlugin> {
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

    const HIGHLIGHT: MarkType = MarkType::new("highlight");

    struct DrawsHighlight;

    impl Plugin for DrawsHighlight {
        fn mark(&self) -> Option<&dyn MarkPlugin> {
            Some(self)
        }
    }

    impl MarkPlugin for DrawsHighlight {
        fn kinds(&self) -> &'static [MarkType] {
            &[HIGHLIGHT]
        }

        fn style(&self, _kind: MarkType, span: Span<'static>, _theme: &Theme) -> Span<'static> {
            span
        }

        fn html_tags(&self, _kind: MarkType) -> &'static [&'static str] {
            &["mark"]
        }
    }

    #[test]
    fn a_mark_lookup_follows_the_plugins_kinds_and_html_tags() {
        let registry = Registry::new(vec![Box::new(Continues), Box::new(DrawsHighlight)]);

        assert!(registry.mark_plugin(HIGHLIGHT).is_some());
        assert_eq!(registry.mark_type("highlight"), Some(HIGHLIGHT));
        assert_eq!(registry.mark_for_html_tag("mark"), Some(HIGHLIGHT));
        assert_eq!(registry.mark_type("missing"), None);
        let marks = Marks::default().with(HIGHLIGHT, true);
        let span = registry.style_span(
            Span::new("text".to_string()),
            &marks,
            &Theme::new(theme::ThemeMode::Light, &[]),
        );
        assert_eq!(span.text.as_ref(), "text");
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
