//! The core plugin contract: what a plugin is, and what a block, atom or mark
//! adds to it.

use std::collections::BTreeMap;

use freya::elements::paragraph::Paragraph;
use freya::prelude::*;
use theme::Theme;

use crate::editing::Editor;
use crate::model::{
    AtomType, Block, BlockData, BlockRule, BlockType, Inline, InlineAtom, MarkType,
};

use super::caret_selection::CaretSelection;
use super::registry::Registry;

/// The line-height multiplier of body text shared by paragraph, list, quote and
/// callout blocks.
pub const BODY_LINE_HEIGHT: f32 = 1.5;

/// The parts of a block a plugin draws from: the block, the state it belongs to,
/// the theme, the paragraph the editor already built, the elements the block's
/// children are drawn as, and the block selection and focus state.
pub struct BlockParts<'a> {
    /// The block being drawn.
    pub block: &'a Block,
    /// The editing state the block belongs to.
    pub state: State<Editor>,
    /// The theme the block is drawn with.
    pub theme: &'a Theme,
    /// The registry the block's plugin belongs to.
    pub plugins: &'a Registry,
    /// The paragraph, with the caret, the selection and the input handlers already set.
    pub text: Paragraph,
    /// The elements the block's children are drawn as, in order.
    pub children: Vec<Element>,
    /// The measured width and height of the block body inside the hit shell padding.
    pub content_size: Size2D,
    /// Whether the block is selected as a whole.
    pub is_block_selected: bool,
    /// Whether the selection focus is in this block.
    ///
    /// A collapsed selection focus is the caret. A block without children has
    /// equal paint and focus boxes. A block with children has a paint box
    /// covering its whole body, including children, and a focus box covering
    /// only the block's own content. Void blocks draw a focus ring around their
    /// content while this is true.
    pub is_caret_focused: bool,
}

/// One HTML element a paste reads, with the runs already carrying their marks.
pub struct HtmlElement {
    /// The lowercase tag name.
    pub tag: String,
    /// The attributes of the opening tag.
    pub attrs: BTreeMap<String, String>,
    /// The runs inside the element.
    pub inlines: Vec<Inline>,
    /// The block-level elements inside this one.
    pub children: Vec<HtmlElement>,
}

/// What a plugin adds to the editor.
///
/// A plugin may draw a block kind, an inline atom kind, a mark kind, or any
/// combination of them, and it may claim keys, keymap actions and draw UI of its
/// own.
pub trait Plugin {
    /// The atom plugin this plugin provides, if it provides one.
    fn atom(&self) -> Option<&dyn AtomPlugin> {
        None
    }

    /// The block plugin this plugin provides, if it provides one.
    fn block_at(&self) -> Option<&dyn BlockPlugin> {
        None
    }

    /// The mark plugin this plugin provides, if it provides one.
    fn mark(&self) -> Option<&dyn MarkPlugin> {
        None
    }

    /// Whether the plugin handled the key; `false` lets the key reach the block
    /// of the caret and then the default table.
    fn on_key(&self, _editor: &mut Editor, _key: &Key, _modifiers: Modifiers) -> bool {
        false
    }

    /// Whether the plugin handled `text` typed after insertion into the caret
    /// block; `false` lets the next plugin see it.
    fn on_text(&self, _editor: &mut Editor, _text: &str) -> bool {
        false
    }

    /// The element the plugin draws over the block list, if it has one to draw.
    ///
    /// `geometry` holds the measured caret rect of the block that holds the caret.
    fn overlay(
        &self,
        _editor: State<Editor>,
        _theme: &Theme,
        _geometry: &CaretSelection,
    ) -> Option<Element> {
        None
    }

    /// Register this plugin's keymap actions in the nearest hotkey area.
    ///
    /// Called while `EditorView` renders, so implementations may call
    /// `keymap::use_hotkey`. Hook calls must stay unconditional and in the same
    /// order on every render.
    fn use_hotkeys(&self, _editor: State<Editor>) {}
}

/// What a block kind adds to the default text block.
pub trait BlockPlugin: Plugin {
    /// The kind this plugin draws.
    fn kind(&self) -> BlockType;

    /// The block a pasted HTML element names, or `None` when this kind does not
    /// read that element.
    fn from_html(&self, _element: &HtmlElement) -> Option<BlockData> {
        None
    }

    /// The HTML element a block of this kind is written as, around `inner`.
    fn html(&self, _block: &Block, inner: &str) -> String {
        format!("<p>{inner}</p>")
    }

    /// Whether the plugin handled the key; `false` lets the key reach the
    /// default table.
    fn on_key(&self, _editor: &mut Editor, _key: &Key, _modifiers: Modifiers) -> bool {
        false
    }

    /// The elements a block is drawn as, around the text the editor built.
    fn render(&self, parts: BlockParts<'_>) -> Element {
        Element::from(parts.text.line_height(BODY_LINE_HEIGHT))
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

/// What an inline mark kind adds to the editor.
pub trait MarkPlugin: Plugin {
    /// The mark kinds this plugin provides.
    fn kinds(&self) -> &'static [MarkType];

    /// Apply `kind`'s style to a text run.
    fn style(&self, kind: MarkType, span: Span<'static>, theme: &Theme) -> Span<'static>;

    /// HTML tags for `kind`.
    ///
    /// The first tag is written on export; every tag is recognized on paste.
    fn html_tags(&self, _kind: MarkType) -> &'static [&'static str] {
        &[]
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
