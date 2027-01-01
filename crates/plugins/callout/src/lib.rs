//! The callout block kind: an icon, a tinted surface, and the blocks inside it.

pub mod hotkeys;
mod picker;

use editor::{
    BODY_LINE_HEIGHT, Block, BlockAttrs, BlockData, BlockParts, BlockPlugin, BlockRule, BlockType,
    ChildrenRule, Editor, HtmlElement, Key, Modifiers, Plugin,
};
use freya::prelude::*;
use theme::ThemeColor;

use picker::{Pickers, icon_picker, icon_picker_on_key, new_pickers};

/// The kind of a callout.
pub const KIND: BlockType = BlockType::new("callout");

/// The attribute a callout stores its icon in.
pub const ICON: &str = "icon";

/// The attribute a callout stores its color in.
pub const COLOR: &str = "color";

/// The icon a callout draws when it carries no icon the picker offers.
const DEFAULT_ICON: &str = "💡";

/// The color a callout draws when it carries no color the palette offers.
const DEFAULT_COLOR: &str = "grey";

/// The icons the picker offers, in order.
const ICONS: &[&str] = &["💡", "⚠️", "ℹ️", "✅", "📌", "📝", "🔥", "🚀", "🗣️"];

/// The colors a callout can name, in order, with the theme role each is drawn with.
const COLORS: &[(&str, ThemeColor)] = &[
    ("grey", ThemeColor::TextSecondary),
    ("blue", ThemeColor::TextAccent),
    ("green", ThemeColor::TextSuccess),
    ("yellow", ThemeColor::TextWarning),
    ("red", ThemeColor::TextDanger),
];

/// The alpha the tinted surface is drawn at.
const TINT_ALPHA: f32 = 0.12;

/// The space between the icon and the content, in pixels.
const GAP: f32 = 10.;

/// The padding inside the tinted surface, in pixels.
const PADDING: f32 = 12.;

/// The HTML attribute a callout writes its icon in.
const DATA_ICON: &str = "data-icon";

/// The HTML attribute a callout writes its color in.
const DATA_COLOR: &str = "data-color";

/// A callout: an icon and a tinted surface around a line of text and the blocks
/// inside it. Pressing `Ctrl+Enter` in the callout opens its icon picker.
pub struct Callout {
    pickers: Pickers,
}

impl Callout {
    /// Creates a callout plugin with no open icon picker.
    #[must_use]
    pub fn new() -> Self {
        Self { pickers: new_pickers() }
    }
}

impl Default for Callout {
    fn default() -> Self {
        Self::new()
    }
}

impl Plugin for Callout {
    fn block_at(&self) -> Option<&dyn BlockPlugin> {
        Some(self)
    }
}

impl BlockPlugin for Callout {
    fn from_html(&self, element: &HtmlElement) -> Option<BlockData> {
        (element.tag == "aside").then(|| {
            let mut attrs = BlockAttrs::default();
            if let Some(icon) = element.attrs.get(DATA_ICON) {
                attrs = attrs.with_text(ICON, icon.clone());
            }
            if let Some(color) = element.attrs.get(DATA_COLOR) {
                attrs = attrs.with_text(COLOR, color.clone());
            }

            BlockData::new(KIND, element.inlines.clone()).with_attrs(attrs)
        })
    }

    fn html(&self, block: &Block, inner: &str) -> String {
        format!(
            "<aside {DATA_ICON}=\"{}\" {DATA_COLOR}=\"{}\">{inner}</aside>",
            icon_of(block),
            color_of(block)
        )
    }

    fn kind(&self) -> BlockType {
        KIND
    }

    fn on_key(&self, editor: &mut Editor, key: &Key, modifiers: Modifiers) -> bool {
        icon_picker_on_key(&self.pickers, editor, key, modifiers)
    }

    fn render(&self, parts: BlockParts<'_>) -> Element {
        let role = role_of(parts.block);
        let accent = parts.theme.color(role);
        let icon = icon_picker(parts.block.id(), parts.state, self.pickers.clone());

        Element::from(
            rect()
                .width(Size::fill())
                .horizontal()
                .content(Content::Flex)
                .cross_align(Alignment::Start)
                .spacing(GAP)
                .padding(Gaps::new_all(PADDING))
                .background(accent.with_af32(TINT_ALPHA))
                .corner_radius(8.)
                .child(icon)
                .child(
                    rect()
                        .width(Size::fill())
                        .spacing(2.)
                        .child(parts.text.line_height(BODY_LINE_HEIGHT))
                        .children(parts.children),
                ),
        )
    }

    fn rule(&self) -> BlockRule {
        BlockRule { children: ChildrenRule::Any, ..BlockRule::default() }
    }
}

/// The icon `block` draws: its own when the picker offers it, otherwise the
/// default.
fn icon_of(block: &Block) -> &'static str {
    block
        .attrs()
        .text(ICON)
        .and_then(|icon| ICONS.iter().copied().find(|candidate| *candidate == icon))
        .unwrap_or(DEFAULT_ICON)
}

/// The name of the color `block` draws: its own when the palette offers it,
/// otherwise the default.
fn color_of(block: &Block) -> &str {
    block.attrs().text(COLOR).filter(|color| role_of_name(color).is_some()).unwrap_or(DEFAULT_COLOR)
}

/// The theme role the color named `name` is drawn with.
fn role_of_name(name: &str) -> Option<ThemeColor> {
    COLORS.iter().find_map(|(color, role)| (*color == name).then_some(*role))
}

/// The theme role `block` is drawn with.
fn role_of(block: &Block) -> ThemeColor {
    role_of_name(color_of(block)).unwrap_or(ThemeColor::TextSecondary)
}

#[cfg(test)]
mod tests {
    use super::*;
    use editor::{Document, Editor, EditorView, GraphemeOffset, Point, Registry, Schema};
    use freya::elements::paragraph::Paragraph;
    use freya_testing::prelude::*;
    use theme::{Theme, ThemeMode};

    /// The kind the editor falls back to.
    const TEXT: BlockType = BlockType::new("text");

    fn attrs(icon: &str, color: &str) -> BlockAttrs {
        BlockAttrs::from_text(ICON, icon).with_text(COLOR, color)
    }

    fn editor(blocks: &[(BlockType, BlockAttrs, &str)]) -> Editor {
        let mut schema = Schema::new(TEXT);
        schema.insert(KIND, Callout::new().rule());

        Editor::new(
            Document::from_blocks(blocks.iter().map(|(kind, attrs, text)| {
                BlockData::from_text(*kind, text).with_attrs(attrs.clone())
            })),
            schema,
        )
    }

    fn element(tag: &str, attrs: &[(&str, &str)]) -> HtmlElement {
        HtmlElement {
            tag: tag.to_string(),
            attrs: attrs.iter().map(|(key, value)| (key.to_string(), value.to_string())).collect(),
            inlines: Vec::new(),
            children: Vec::new(),
        }
    }

    #[test]
    fn a_callout_holds_blocks_inside_it() {
        assert_eq!(Callout::new().rule().children, ChildrenRule::Any);
    }

    #[test]
    fn enter_does_not_continue_a_callout() {
        assert!(!Callout::new().rule().is_continuation);
        assert!(!Callout::new().rule().is_void);
    }

    #[test]
    fn a_callout_reads_its_icon_and_color_from_html() {
        let element = element("aside", &[(DATA_ICON, "⚠️"), (DATA_COLOR, "red")]);
        let data = Callout::new().from_html(&element).unwrap();

        assert_eq!(data.kind, KIND);
        assert_eq!(data.attrs.text(ICON), Some("⚠️"));
        assert_eq!(data.attrs.text(COLOR), Some("red"));
    }

    #[test]
    fn a_callout_without_html_attrs_keeps_no_attrs() {
        let data = Callout::new().from_html(&element("aside", &[])).unwrap();

        assert_eq!(data.attrs, BlockAttrs::default());
    }

    #[test]
    fn a_callout_writes_its_icon_and_color() {
        let editor = editor(&[(KIND, attrs("⚠️", "red"), "a")]);
        let block = &editor.document().blocks()[0];

        assert_eq!(
            Callout::new().html(block, "a"),
            "<aside data-icon=\"⚠️\" data-color=\"red\">a</aside>"
        );
    }

    #[test]
    fn an_unknown_icon_or_color_falls_back_to_the_default() {
        let editor = editor(&[(KIND, attrs("?", "purple"), "")]);
        let block = &editor.document().blocks()[0];

        assert_eq!(icon_of(block), DEFAULT_ICON);
        assert_eq!(color_of(block), DEFAULT_COLOR);
    }

    #[test]
    fn a_paragraph_element_is_not_a_callout() {
        assert!(Callout::new().from_html(&element("p", &[])).is_none());
    }

    #[test]
    fn a_callout_aside_pastes_with_its_icon_color_and_child() {
        let registry = Registry::new(vec![Box::new(Callout::new())]);
        let mut editor = editor(&[(TEXT, BlockAttrs::default(), "")]);

        {
            let mut tx = editor.transaction();
            registry.paste(
                &mut tx,
                "<aside data-icon=\"⚠️\" data-color=\"red\">note<p>child</p></aside>",
            );
        }

        let block = &editor.document().blocks()[0];
        assert_eq!(block.kind(), KIND);
        assert_eq!(block.attrs().text(ICON), Some("⚠️"));
        assert_eq!(block.attrs().text(COLOR), Some("red"));
        assert_eq!(block.children().len(), 1);
        assert_eq!(block.children()[0].text_plain(), "child");
    }

    fn launch(editor: Editor) -> (TestingRunner, State<Editor>) {
        let registry = Registry::new(vec![Box::new(Callout::new())]);
        TestingRunner::new(
            move || {
                let editor = use_consume::<State<Editor>>();
                let registry = registry.clone();
                rect().expanded().child(EditorView::new(editor, registry))
            },
            (500., 400.).into(),
            move |runner| {
                runner.provide_root_context(|| State::create(Theme::new(ThemeMode::Light, &[])));
                runner.provide_root_context(|| State::create(editor.clone()))
            },
            1.,
        )
    }

    fn sync(runner: &mut TestingRunner) {
        for _ in 0..4 {
            runner.sync_and_update();
        }
    }

    fn label_area(runner: &TestingRunner, text: &str) -> Option<Area> {
        runner.find(|node, element| {
            Label::try_downcast(element)
                .filter(|label| label.text == text)
                .map(|_| node.layout().area)
        })
    }

    fn paragraph_area(runner: &TestingRunner, text: &str) -> Option<Area> {
        runner.find(|node, element| {
            Paragraph::try_downcast(element)
                .filter(|paragraph| {
                    paragraph.spans.iter().map(|span| span.text.as_ref()).collect::<String>()
                        == text
                })
                .map(|_| node.layout().area)
        })
    }

    fn open_picker(runner: &mut TestingRunner) {
        let area = paragraph_area(runner, "note").expect("callout text");
        runner.click_at((
            (area.origin.x + area.size.width / 2.) as f64,
            (area.origin.y + area.size.height / 2.) as f64,
        ));
        sync(runner);
        runner.send_event(PlatformEvent::Keyboard {
            name: KeyboardEventName::KeyDown,
            key: Key::Named(NamedKey::Enter),
            code: Code::Unidentified,
            modifiers: Modifiers::CONTROL,
        });
        sync(runner);
    }

    #[test]
    fn the_icon_picker_opens_with_a_shortcut_and_uses_six_square_columns() {
        let schema = Registry::new(vec![Box::new(Callout::new())]).schema(KIND);
        let editor =
            Editor::new(Document::from_blocks([BlockData::from_text(KIND, "note")]), schema);
        let (mut runner, _) = launch(editor);
        sync(&mut runner);
        assert!(label_area(&runner, "⚠️").is_none());

        open_picker(&mut runner);
        assert!(label_area(&runner, "⚠️").is_some());

        let cells = runner.find_many(|node, element| {
            Rect::try_downcast(element)
                .filter(|_| node.layout().area.size.width == 32.)
                .filter(|_| node.layout().area.size.height == 32.)
                .map(|_| node.layout().area)
        });
        assert_eq!(cells.len(), ICONS.len());
        let first_row = cells.iter().filter(|area| area.origin.y == cells[0].origin.y).count();
        assert_eq!(first_row, 6);
        let steps = cells
            .iter()
            .filter(|area| area.origin.y == cells[0].origin.y)
            .map(|area| area.origin.x)
            .collect::<Vec<_>>();
        for pair in steps.windows(2) {
            assert!((pair[1] - pair[0] - steps[1] + steps[0]).abs() < 0.01);
        }
    }

    #[test]
    fn the_icon_picker_moves_with_arrows_and_chooses_with_enter() {
        let schema = Registry::new(vec![Box::new(Callout::new())]).schema(KIND);
        let editor =
            Editor::new(Document::from_blocks([BlockData::from_text(KIND, "note")]), schema);
        let (mut runner, state) = launch(editor);
        sync(&mut runner);

        open_picker(&mut runner);
        runner.press_key(Key::Named(NamedKey::ArrowRight));
        sync(&mut runner);
        runner.press_key(Key::Named(NamedKey::Enter));
        sync(&mut runner);

        let block = state.read().document().blocks()[0].id();
        assert_eq!(state.read().document().block(block).unwrap().attrs().text(ICON), Some("⚠️"));
        assert!(label_area(&runner, "🚀").is_none());
    }

    #[test]
    fn escape_closes_the_icon_picker() {
        let schema = Registry::new(vec![Box::new(Callout::new())]).schema(KIND);
        let editor =
            Editor::new(Document::from_blocks([BlockData::from_text(KIND, "note")]), schema);
        let (mut runner, _) = launch(editor);
        sync(&mut runner);

        open_picker(&mut runner);
        assert!(label_area(&runner, "🚀").is_some());
        runner.press_key(Key::Named(NamedKey::Escape));
        sync(&mut runner);
        assert!(label_area(&runner, "🚀").is_none());
    }

    #[test]
    fn a_callout_aligns_its_icon_and_children_with_its_text() {
        let mut editor = editor(&[
            (KIND, BlockAttrs::default(), "note"),
            (TEXT, BlockAttrs::default(), "child"),
        ]);
        let child = editor.document().blocks()[1].id();
        editor.place_caret(Point { block_id: child, index: GraphemeOffset::ZERO }, false);
        {
            let mut tx = editor.transaction();
            tx.indent_at_selection();
        }
        let (mut runner, _) = launch(editor);
        sync(&mut runner);

        let text = paragraph_area(&runner, "note").expect("callout text");
        let child = paragraph_area(&runner, "child").expect("callout child");
        let icon = label_area(&runner, DEFAULT_ICON).expect("callout icon");
        assert!(
            (child.origin.x - text.origin.x).abs() < 1.,
            "child starts at {}, text at {}",
            child.origin.x,
            text.origin.x
        );
        let text_center = text.origin.y + text.size.height / 2.;
        let icon_center = icon.origin.y + icon.size.height / 2.;
        assert!(
            (icon_center - text_center).abs() < 1.5,
            "icon center is {icon_center}, first line center is {text_center}"
        );
    }

    #[test]
    fn clicking_callout_padding_places_the_caret_in_the_nearest_child() {
        let mut editor = editor(&[
            (KIND, BlockAttrs::default(), "note"),
            (TEXT, BlockAttrs::default(), "child"),
        ]);
        let child = editor.document().blocks()[1].id();
        editor.place_caret(Point { block_id: child, index: GraphemeOffset::ZERO }, false);
        {
            let mut tx = editor.transaction();
            tx.indent_at_selection();
        }
        let child_id = editor.document().blocks()[0].children()[0].id();
        let (mut runner, state) = launch(editor);
        sync(&mut runner);

        let child = paragraph_area(&runner, "child").expect("callout child");
        runner.click_at((8., (child.origin.y + child.size.height / 2.) as f64));
        sync(&mut runner);
        assert_eq!(state.read().caret(), Point { block_id: child_id, index: GraphemeOffset::ZERO });
    }

    #[test]
    fn a_callout_keeps_its_icon_color_and_child_through_copy_and_paste() {
        let mut source =
            editor(&[(KIND, attrs("⚠️", "red"), "note"), (TEXT, BlockAttrs::default(), "child")]);
        let callout = source.document().blocks()[0].id();
        let child = source.document().blocks()[1].id();
        source.place_caret(Point { block_id: child, index: GraphemeOffset::ZERO }, false);
        {
            let mut tx = source.transaction();
            tx.indent_at_selection();
        }
        source.place_caret(Point { block_id: callout, index: GraphemeOffset::ZERO }, false);
        source.place_caret(Point { block_id: child, index: GraphemeOffset::new(5) }, true);

        let registry = Registry::new(vec![Box::new(Callout::new())]);
        let (_, html) = registry.copy(&source).unwrap();

        let mut pasted = editor(&[(TEXT, BlockAttrs::default(), "")]);
        let target = pasted.document().blocks()[0].id();
        pasted.place_caret(Point { block_id: target, index: GraphemeOffset::ZERO }, false);
        {
            let mut tx = pasted.transaction();
            registry.paste(&mut tx, &html);
        }

        let block = &pasted.document().blocks()[0];
        assert_eq!(block.kind(), KIND);
        assert_eq!(block.attrs().text(ICON), Some("⚠️"));
        assert_eq!(block.attrs().text(COLOR), Some("red"));
        assert_eq!(block.children().len(), 1);
        assert_eq!(block.children()[0].text_plain(), "child");
    }
}
