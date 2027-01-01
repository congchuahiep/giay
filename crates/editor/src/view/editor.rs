//! The block list: one scrolling surface with a centered, width-capped
//! content column.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use freya::prelude::*;
use keymap::use_hotkey_area;
use ui_behaviours::{Scroll, use_scroll};

use crate::editing::{Editor, Point};
use crate::layout::GoalColumn;
use crate::model::{Block, BlockId};
use crate::plugin::{CaretSelection, Registry};

use super::block::{BlockView, fill_blank_bottom};
use super::overlays::PluginOverlays;

/// Minimum height of the transparent blank footer below the block list.
const BLANK_FOOTER_MIN_HEIGHT: f32 = 320.;

/// Maximum width of the centered content column holding blocks, in pixels.
const EDITOR_CONTENT_MAX_WIDTH: f32 = 800.;

/// The block list: one scrolling element per block.
#[derive(PartialEq)]
pub struct EditorView {
    editor: State<Editor>,
    registry: Registry,
    layout: LayoutData,
    key: DiffKey,
}

impl EditorView {
    /// The block list for `editor`, drawing each block with the plugin the
    /// registry holds for its kind.
    pub fn new(editor: State<Editor>, registry: Registry) -> Self {
        let layout = LayoutData::default();

        Self { editor, registry, layout, key: DiffKey::None }
    }
}

impl KeyExt for EditorView {
    fn key_mut(&mut self) -> &mut DiffKey {
        &mut self.key
    }
}

impl LayoutExt for EditorView {
    fn layout_mut(&mut self) -> &mut LayoutData {
        &mut self.layout
    }
}

impl ContainerExt for EditorView {}

impl Component for EditorView {
    fn render(&self) -> impl IntoElement {
        let editor = self.editor;
        let layouts = use_hook(BlockLayouts::default);
        let goal = use_hook(GoalColumn::default);
        let plugins = use_hook(|| self.registry.clone());
        let geometry = use_hook(CaretSelection::new);
        let scroll = use_scroll().with_speed(0.4);
        let caret_reveal = use_hook(CaretReveal::default);
        let editor_height = use_state(|| 0_f32);
        let blocks_height = use_state(|| 0_f32);
        let area = use_hotkey_area();
        plugins.use_hotkeys(editor);

        let blocks = {
            let state = editor.read();
            state
                .document()
                .blocks()
                .iter()
                .map(|block| (block.id(), block.kind()))
                .collect::<Vec<_>>()
        };

        let environment = EditorEnvironment {
            caret_reveal: caret_reveal.clone(),
            geometry: geometry.clone(),
            goal_column: goal.clone(),
            layouts: layouts.clone(),
            plugins: plugins.clone(),
            scroll,
        };

        let blocks = blocks
            .into_iter()
            .map(|(id, kind)| BlockView::new(id, kind, editor, environment.clone()));

        let on_blocks_sized = {
            let mut blocks_height = blocks_height;
            move |event: Event<SizedEventData>| {
                blocks_height.set_if_modified(event.area.size.height);
            }
        };
        let blocks = rect()
            .width(Size::fill())
            .on_sized(EventHandler::new(on_blocks_sized).stacked())
            .children(blocks);

        let footer_height = (editor_height() - blocks_height()).max(BLANK_FOOTER_MIN_HEIGHT);
        let on_footer_mouse_down = {
            let mut editor = editor;
            let signal = caret_reveal.clone();
            move |event: Event<MouseEventData>| {
                event.stop_propagation();
                let last = {
                    let state = editor.read();
                    state.document().blocks().last().map(Block::id)
                };
                let Some(last) = last else {
                    return;
                };
                let point = {
                    let mut state = editor.write();
                    fill_blank_bottom(&mut state, last)
                };
                if let Some(point) = point {
                    signal.record(point, RevealOrigin::Pointer);
                }
            }
        };
        let footer = rect()
            .width(Size::fill())
            .height(Size::px(footer_height))
            .on_mouse_down(on_footer_mouse_down);

        // The surface spans the whole scrolling width so background gestures
        // such as rubber band selection can live here. The content column
        // centers the block list at a readable width inside it.
        let editor_content = rect()
            .width(Size::fill())
            .max_width(Size::px(EDITOR_CONTENT_MAX_WIDTH))
            .vertical()
            .child(blocks);
        let editor_surface = rect()
            .width(Size::fill())
            .vertical()
            .child(
                rect()
                    .width(Size::fill())
                    .horizontal()
                    .main_align(Alignment::Center)
                    .child(editor_content),
            )
            .child(footer);
        let content = scroll.content(
            rect().layout(self.layout.clone()).width(Size::fill()).vertical().child(editor_surface),
        );
        let on_editor_sized = {
            let mut editor_height = editor_height;
            move |event: Event<SizedEventData>| {
                editor_height.set_if_modified(event.area.size.height);
            }
        };
        rect()
            .width(Size::fill())
            .height(Size::fill())
            .on_sized(EventHandler::new(on_editor_sized).stacked())
            .on_key_down(area.on_key_down())
            .child(scroll.viewport(rect().width(Size::fill()).height(Size::fill()).child(content)))
            .child(PluginOverlays::new(editor, plugins, geometry))
    }

    fn render_key(&self) -> DiffKey {
        self.key.clone().or(self.default_key())
    }
}

/// The handles shared by every block in one editor view.
#[derive(Clone, PartialEq)]
pub(super) struct EditorEnvironment {
    pub(super) caret_reveal: CaretReveal,
    pub(super) geometry: CaretSelection,
    pub(super) goal_column: GoalColumn,
    pub(super) layouts: BlockLayouts,
    pub(super) plugins: Registry,
    pub(super) scroll: Scroll,
}

/// One block's measured pieces, kept with its id in [`BlockLayouts`].
#[derive(Clone, Default)]
struct BlockMeasurement {
    /// The paragraph this block left in its holder after layout.
    holder: ParagraphHolder,
    /// The outer area of the block's hit shell in the window.
    block_area: Option<Area>,
    /// The area of the block's paragraph element in the window.
    paragraph_area: Option<Area>,
}

/// Every block's measured pieces, keyed by block.
#[derive(Clone, Default)]
pub(super) struct BlockLayouts {
    blocks: Rc<RefCell<HashMap<BlockId, BlockMeasurement>>>,
}

impl BlockLayouts {
    pub(super) fn area(&self, id: BlockId) -> Option<Area> {
        self.blocks.borrow().get(&id).and_then(|measurement| measurement.block_area)
    }

    pub(super) fn holder(&self, id: BlockId) -> Option<ParagraphHolder> {
        self.blocks.borrow().get(&id).map(|measurement| measurement.holder.clone())
    }

    pub(super) fn paragraph(&self, id: BlockId) -> Option<Area> {
        self.blocks.borrow().get(&id).and_then(|measurement| measurement.paragraph_area)
    }

    pub(super) fn remove(&self, id: BlockId) {
        self.blocks.borrow_mut().remove(&id);
    }

    pub(super) fn set_area(&self, id: BlockId, area: Area) {
        self.blocks.borrow_mut().entry(id).or_default().block_area = Some(area);
    }

    pub(super) fn set_holder(&self, id: BlockId, holder: ParagraphHolder) {
        self.blocks.borrow_mut().entry(id).or_default().holder = holder;
    }

    pub(super) fn set_paragraph(&self, id: BlockId, area: Area) {
        self.blocks.borrow_mut().entry(id).or_default().paragraph_area = Some(area);
    }
}

impl PartialEq for BlockLayouts {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.blocks, &other.blocks)
    }
}

/// Where the caret moved from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum RevealOrigin {
    /// Caret movement caused by a key, with the reveal padding.
    Keyboard,
    /// Caret placement by a pointer, with no reveal padding.
    Pointer,
}

/// The caret move a block can use as a reveal trigger.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct CaretRevealKey {
    pub(super) origin: RevealOrigin,
    pub(super) point: Point,
    seq: u64,
}

/// The latest caret movement, shared by the blocks of one editor.
#[derive(Clone, Default)]
pub(super) struct CaretReveal {
    latest: Rc<Cell<Option<CaretRevealKey>>>,
}

impl CaretReveal {
    pub(super) fn latest(&self) -> Option<CaretRevealKey> {
        self.latest.get()
    }

    pub(super) fn record(&self, point: Point, origin: RevealOrigin) {
        let seq = self.latest.get().map_or(1, |key| key.seq + 1);
        self.latest.set(Some(CaretRevealKey { origin, point, seq }));
    }
}

impl PartialEq for CaretReveal {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.latest, &other.latest)
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;
    use crate::editing::Editor;
    use crate::model::{
        BlockData, BlockRule, BlockType, ChildrenRule, Document, GraphemeOffset, MarkType,
    };
    use crate::plugin::{BlockParts, BlockPlugin, Plugin, Registry};
    use freya::elements::paragraph::Paragraph;
    use freya_testing::prelude::*;
    use keymap::{HotkeyAction, KeyChord, use_hotkey};
    use theme::{Theme, ThemeColor, ThemeMode};

    fn test_theme() -> Theme {
        Theme::new(
            ThemeMode::Light,
            &[
                (ThemeColor::BgHighlight, Color::from_rgb(40, 80, 120)),
                (ThemeColor::Text, Color::from_rgb(30, 30, 30)),
            ],
        )
    }

    const TEXT: BlockType = BlockType::new("test_text");
    const VOID: BlockType = BlockType::new("test_void");
    const CONTAINER: BlockType = BlockType::new("test_container");
    const STACK_CONTAINER: BlockType = BlockType::new("test_stack_container");
    const SINGLE_CONTAINER: BlockType = BlockType::new("test_single_container");
    const SINGLE_CHILD: BlockType = BlockType::new("test_single_child");
    const BOLD: MarkType = MarkType::new("bold");
    const TOGGLE_BOLD: HotkeyAction = HotkeyAction::new(
        "test.mark_bold",
        "Toggle bold",
        &[KeyChord::character('b', Modifiers::CONTROL)],
    );

    struct TextBlock;

    impl Plugin for TextBlock {
        fn block_at(&self) -> Option<&dyn BlockPlugin> {
            Some(self)
        }
    }

    struct BoldHotkey;

    impl Plugin for BoldHotkey {
        fn use_hotkeys(&self, editor: State<Editor>) {
            use_hotkey(
                &TOGGLE_BOLD,
                move || {
                    let mut editor = editor;
                    let mut state = editor.write();
                    let mut tx = state.transaction();
                    tx.toggle_mark_at_selection(BOLD);
                },
                true,
            );
        }
    }

    impl BlockPlugin for TextBlock {
        fn kind(&self) -> BlockType {
            TEXT
        }
    }

    struct TallVoid;

    impl Plugin for TallVoid {
        fn block_at(&self) -> Option<&dyn BlockPlugin> {
            Some(self)
        }
    }

    impl BlockPlugin for TallVoid {
        fn kind(&self) -> BlockType {
            VOID
        }

        fn render(&self, _parts: BlockParts<'_>) -> Element {
            rect()
                .width(Size::fill())
                .height(Size::px(500.))
                .child(label().text("Void"))
                .into_element()
        }

        fn rule(&self) -> BlockRule {
            BlockRule { is_void: true, ..BlockRule::default() }
        }
    }

    struct Container;

    impl Plugin for Container {
        fn block_at(&self) -> Option<&dyn BlockPlugin> {
            Some(self)
        }
    }

    impl BlockPlugin for Container {
        fn kind(&self) -> BlockType {
            CONTAINER
        }

        fn render(&self, parts: BlockParts<'_>) -> Element {
            let BlockParts { text, children, .. } = parts;
            rect()
                .width(Size::fill())
                .vertical()
                .padding(Gaps::new(0., 0., 12., 0.))
                .child(text.height(Size::px(0.)))
                .children(children)
                .into_element()
        }

        fn rule(&self) -> BlockRule {
            BlockRule { children: ChildrenRule::Any, ..BlockRule::default() }
        }
    }

    struct StackContainer;

    impl Plugin for StackContainer {
        fn block_at(&self) -> Option<&dyn BlockPlugin> {
            Some(self)
        }
    }

    impl BlockPlugin for StackContainer {
        fn kind(&self) -> BlockType {
            STACK_CONTAINER
        }

        fn render(&self, parts: BlockParts<'_>) -> Element {
            let BlockParts { text, children, .. } = parts;
            rect()
                .width(Size::fill())
                .vertical()
                .padding(Gaps::new(0., 0., 0., 20.))
                .spacing(8.)
                .child(text)
                .children(children)
                .into_element()
        }

        fn rule(&self) -> BlockRule {
            BlockRule { children: ChildrenRule::Any, ..BlockRule::default() }
        }
    }

    struct SingleContainer;

    impl Plugin for SingleContainer {
        fn block_at(&self) -> Option<&dyn BlockPlugin> {
            Some(self)
        }
    }

    impl BlockPlugin for SingleContainer {
        fn kind(&self) -> BlockType {
            SINGLE_CONTAINER
        }

        fn render(&self, parts: BlockParts<'_>) -> Element {
            let BlockParts { text, children, .. } = parts;
            rect()
                .width(Size::fill())
                .vertical()
                .padding(Gaps::new(0., 0., 12., 0.))
                .child(text.height(Size::px(0.)))
                .children(children)
                .into_element()
        }

        fn rule(&self) -> BlockRule {
            BlockRule { children: ChildrenRule::Single(SINGLE_CHILD), ..BlockRule::default() }
        }
    }

    struct SingleChild;

    impl Plugin for SingleChild {
        fn block_at(&self) -> Option<&dyn BlockPlugin> {
            Some(self)
        }
    }

    impl BlockPlugin for SingleChild {
        fn kind(&self) -> BlockType {
            SINGLE_CHILD
        }
    }

    fn launch(blocks: Vec<BlockData>, size: (f32, f32)) -> TestingRunner {
        let registry = Registry::new(vec![Box::new(TextBlock), Box::new(TallVoid)]);
        launch_with_state(blocks, registry, size).0
    }

    fn launch_with_state(
        blocks: Vec<BlockData>,
        registry: Registry,
        size: (f32, f32),
    ) -> (TestingRunner, State<Editor>) {
        let editor = Editor::new(Document::from_blocks(blocks), registry.schema(TEXT));
        let state_slot = Rc::new(RefCell::new(None::<State<Editor>>));
        let state_handle = state_slot.clone();
        let (mut runner, _) = TestingRunner::new(
            move || {
                let editor = use_consume::<State<Editor>>();
                let registry = registry.clone();
                rect().expanded().child(EditorView::new(editor, registry))
            },
            size.into(),
            move |runner| {
                runner.provide_root_context(|| State::create(test_theme()));
                runner.provide_root_context(move || {
                    let state = State::create(editor.clone());
                    *state_handle.borrow_mut() = Some(state);
                    state
                });
            },
            1.,
        );
        for _ in 0..4 {
            runner.sync_and_update();
        }
        let state = (*state_slot.borrow()).expect("editor state");
        (runner, state)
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

    fn click_area(runner: &mut TestingRunner, area: Area) {
        let x = (area.origin.x + area.size.width / 2.) as f64;
        let y = (area.origin.y + area.size.height / 2.) as f64;
        runner.click_at((x, y));
        for _ in 0..4 {
            runner.sync_and_update();
        }
    }

    fn press_down(runner: &mut TestingRunner) {
        runner.press_key(Key::Named(NamedKey::ArrowDown));
        for _ in 0..4 {
            runner.sync_and_update();
        }
    }

    #[test]
    fn an_unhandled_key_reaches_a_window_global_listener() {
        let registry = Registry::new(vec![Box::new(TextBlock)]);
        let editor = Editor::new(
            Document::from_blocks([BlockData::from_text(TEXT, "text")]),
            registry.schema(TEXT),
        );
        let seen = Rc::new(Cell::new(false));
        let listener = seen.clone();
        let mut runner = TestingRunner::new(
            move || {
                let editor = use_consume::<State<Editor>>();
                let registry = registry.clone();
                let listener = listener.clone();
                rect()
                    .expanded()
                    .on_global_key_down(move |_: Event<KeyboardEventData>| listener.set(true))
                    .child(EditorView::new(editor, registry))
            },
            (400., 300.).into(),
            move |runner| {
                runner.provide_root_context(|| State::create(test_theme()));
                runner.provide_root_context(|| State::create(editor.clone()));
            },
            1.,
        )
        .0;
        runner.sync_and_update();
        runner.sync_and_update();
        let area = paragraph_area(&runner, "text").expect("paragraph");
        click_area(&mut runner, area);

        runner.press_key(Key::Named(NamedKey::F12));
        for _ in 0..4 {
            runner.sync_and_update();
        }

        assert!(seen.get());
    }

    #[test]
    fn editor_hotkeys_toggle_marks_for_the_focused_block() {
        let registry = Registry::new(vec![Box::new(TextBlock), Box::new(BoldHotkey)]);
        let (mut runner, state) =
            launch_with_state(vec![BlockData::from_text(TEXT, "text")], registry, (400., 300.));
        let area = paragraph_area(&runner, "text").expect("paragraph");
        click_area(&mut runner, area);
        let mut editor = state;
        editor.write().select_all();
        for _ in 0..4 {
            runner.sync_and_update();
        }

        runner.send_event(PlatformEvent::Keyboard {
            name: KeyboardEventName::KeyDown,
            key: Key::Character("b".into()),
            code: Code::Unidentified,
            modifiers: Modifiers::CONTROL,
        });
        for _ in 0..4 {
            runner.sync_and_update();
        }

        assert!(state.peek().marks_at_selection().has(BOLD));
    }

    #[test]
    fn keyboard_caret_moves_reveal_one_line_at_a_time_in_a_tall_block() {
        let mut blocks: Vec<_> =
            (0..20).map(|index| BlockData::from_text(TEXT, &format!("short {index}"))).collect();
        let long = "long ".repeat(200);
        blocks.push(BlockData::from_text(TEXT, &long));
        let mut runner = launch(blocks, (360., 300.));

        let first = paragraph_area(&runner, "short 0").expect("first block");
        click_area(&mut runner, first);

        for _ in 0..19 {
            press_down(&mut runner);
        }
        let long_before_entry = paragraph_area(&runner, &long).expect("long block");

        press_down(&mut runner);
        let long_after_entry = paragraph_area(&runner, &long).expect("long block");
        let entry_scroll = long_before_entry.origin.y - long_after_entry.origin.y;
        assert!(entry_scroll > 0.);
        assert!(entry_scroll < 80., "entry scroll was {entry_scroll}");
        assert!(long_after_entry.origin.y >= 60.);

        for _ in 0..3 {
            press_down(&mut runner);
        }
        let long_after_lines = paragraph_area(&runner, &long).expect("long block");
        let line_scroll = long_after_entry.origin.y - long_after_lines.origin.y;
        assert!(line_scroll > 0.);
        assert!(line_scroll < 100., "line scroll was {line_scroll}");
    }

    #[test]
    fn pointer_reveal_only_scrolls_a_clipped_line() {
        let blocks: Vec<_> =
            (0..30).map(|index| BlockData::from_text(TEXT, &format!("short {index}"))).collect();
        let mut runner = launch(blocks, (360., 300.));
        runner.scroll_at((180., 150.), (0., -100.));
        for _ in 0..2 {
            runner.sync_and_update();
        }

        let areas: Vec<(usize, Area)> = (0..30)
            .filter_map(|index| {
                paragraph_area(&runner, &format!("short {index}")).map(|area| (index, area))
            })
            .collect();
        let inside = areas
            .iter()
            .find(|(_, area)| {
                area.origin.y >= 0.
                    && area.origin.y + area.size.height > 240.
                    && area.origin.y + area.size.height < 300.
            })
            .expect("fully visible block");
        click_area(&mut runner, inside.1);
        let inside_after =
            paragraph_area(&runner, &format!("short {}", inside.0)).expect("fully visible block");
        assert_eq!(inside.1.origin.y, inside_after.origin.y);

        let clipped = areas
            .iter()
            .find(|(_, area)| area.origin.y < 300. && area.origin.y + area.size.height > 300.)
            .expect("clipped block");
        let click_y = ((clipped.1.origin.y + 300.) / 2.) as f64;
        runner.click_at((20., click_y));
        for _ in 0..4 {
            runner.sync_and_update();
        }
        let clipped_after =
            paragraph_area(&runner, &format!("short {}", clipped.0)).expect("clipped block");
        let moved = clipped.1.origin.y - clipped_after.origin.y;
        assert!(moved > 0. && moved < 22., "pointer scroll was {moved}");
        assert!(clipped_after.origin.y + clipped_after.size.height <= 301.);
    }

    #[test]
    fn a_new_block_is_revealed_when_it_mounts() {
        let blocks: Vec<_> =
            (0..30).map(|index| BlockData::from_text(TEXT, &format!("short {index}"))).collect();
        let mut runner = launch(blocks, (360., 300.));

        let first = paragraph_area(&runner, "short 0").expect("first block");
        click_area(&mut runner, first);
        for _ in 0..19 {
            press_down(&mut runner);
        }
        runner.press_key(Key::Named(NamedKey::Home));
        for _ in 0..2 {
            runner.sync_and_update();
        }

        runner.press_key(Key::Named(NamedKey::Enter));
        for _ in 0..4 {
            runner.sync_and_update();
        }

        let new_line = paragraph_area(&runner, "short 19").expect("new block");
        assert!(new_line.origin.y + new_line.size.height <= 241., "new line was {new_line:?}");
        assert!(new_line.origin.y >= 60.);
    }

    #[test]
    fn scrollbar_drag_scrolls_the_block_list() {
        let blocks: Vec<_> =
            (0..30).map(|index| BlockData::from_text(TEXT, &format!("short {index}"))).collect();
        let mut runner = launch(blocks, (360., 300.));
        let before = paragraph_area(&runner, "short 0").expect("first block");

        runner.press_at((350., 10.));
        runner.move_cursor_to((350., 40.));
        runner.sync_and_update();
        let dragged = paragraph_area(&runner, "short 0").expect("first block");
        assert!(before.origin.y - dragged.origin.y > 0.);

        runner.release_at((350., 40.));
        runner.move_cursor_to((350., 100.));
        assert_eq!(
            paragraph_area(&runner, "short 0").expect("first block").origin.y,
            dragged.origin.y,
        );
    }

    #[test]
    fn selecting_all_text_in_a_block_keeps_text_highlights() {
        let registry = Registry::new(vec![Box::new(TextBlock), Box::new(TallVoid)]);
        let editor = Editor::new(
            Document::from_blocks([
                BlockData::from_text(TEXT, "one"),
                BlockData::from_text(TEXT, "two"),
            ]),
            registry.schema(TEXT),
        );
        let first = editor.document().blocks()[0].id();
        let theme_handle = Rc::new(RefCell::new(None::<State<Theme>>));
        let theme_state = theme_handle.clone();
        let (mut runner, mut state) = TestingRunner::new(
            move || {
                let editor = use_consume::<State<Editor>>();
                let registry = registry.clone();
                rect().expanded().child(EditorView::new(editor, registry))
            },
            (400., 300.).into(),
            move |runner| {
                runner.provide_root_context(|| {
                    let state = State::create(test_theme());
                    *theme_state.borrow_mut() = Some(state);
                    state
                });
                runner.provide_root_context(move || State::create(editor.clone()))
            },
            1.,
        );
        for _ in 0..4 {
            runner.sync_and_update();
        }
        let theme_state = *theme_handle.borrow().as_ref().expect("theme state");
        let highlight = theme_state.read().color(ThemeColor::BgHighlight);

        {
            let mut editor = state.write();
            editor.place_caret(Point { block_id: first, index: GraphemeOffset::ZERO }, false);
            editor.place_caret(Point { block_id: first, index: GraphemeOffset::new(3) }, true);
        }
        for _ in 0..4 {
            runner.sync_and_update();
        }

        assert!(!state.read().is_block_selected(first));
        let highlights = runner
            .find(|_, element| {
                Paragraph::try_downcast(element)
                    .filter(|paragraph| {
                        paragraph.spans.iter().map(|span| span.text.as_ref()).collect::<String>()
                            == "one"
                    })
                    .map(|paragraph| paragraph.highlights.clone())
            })
            .expect("selected text paragraph");
        assert_eq!(highlights, vec![(0, 3)]);
        assert!(
            runner
                .find(|node, element| {
                    Rect::try_downcast(element)
                        .filter(|rect| rect.style.background.as_color() == Some(highlight))
                        .map(|_| node.layout().area)
                })
                .is_none()
        );
    }

    #[test]
    fn tall_void_block_keeps_its_top_in_view() {
        let mut blocks: Vec<_> =
            (0..10).map(|index| BlockData::from_text(TEXT, &format!("short {index}"))).collect();
        blocks.push(BlockData::new(VOID, Vec::new()));
        let mut runner = launch(blocks, (360., 300.));

        let first = paragraph_area(&runner, "short 0").expect("first block");
        click_area(&mut runner, first);

        for _ in 0..10 {
            press_down(&mut runner);
        }

        let top = label_area(&runner, "Void").expect("void block");
        assert!((top.origin.y - 64.).abs() < 4., "void top was {}", top.origin.y);
        assert!(top.origin.y + 500. > 300.);
    }

    fn default_registry() -> Registry {
        Registry::new(vec![
            Box::new(TextBlock),
            Box::new(TallVoid),
            Box::new(Container),
            Box::new(StackContainer),
            Box::new(SingleContainer),
            Box::new(SingleChild),
        ])
    }

    #[test]
    fn blocks_have_a_shared_hit_shell_and_touch() {
        let (runner, _) = launch_with_state(
            vec![BlockData::from_text(TEXT, "one"), BlockData::from_text(TEXT, "two")],
            default_registry(),
            (300., 300.),
        );
        let first = paragraph_area(&runner, "one").expect("first paragraph");
        let second = paragraph_area(&runner, "two").expect("second paragraph");

        assert!((first.origin.x - 4.).abs() < 1.);
        assert!((second.origin.x - 4.).abs() < 1.);
        assert!((first.size.height - 24.).abs() < 1.);
        assert!((second.origin.y - first.origin.y - 32.).abs() < 1.);
    }

    #[test]
    fn block_hit_shell_shows_a_text_cursor() {
        let (mut runner, _) = launch_with_state(
            vec![BlockData::from_text(TEXT, "one")],
            default_registry(),
            (300., 300.),
        );
        let paragraph = paragraph_area(&runner, "one").expect("paragraph");

        runner.move_cursor_to((
            f64::from(paragraph.origin.x - 2.),
            f64::from(paragraph.origin.y + 8.),
        ));
        for _ in 0..2 {
            runner.sync_and_update();
        }

        assert_eq!(runner.cursor_icon(), CursorIcon::Text);
    }

    #[test]
    fn editor_content_is_centered_and_capped_at_eight_hundred_pixels() {
        let (runner, _) = launch_with_state(
            vec![BlockData::from_text(TEXT, "wide")],
            default_registry(),
            (1000., 300.),
        );
        let paragraph = paragraph_area(&runner, "wide").expect("paragraph");

        assert!(
            (paragraph.origin.x - 104.).abs() < 1.,
            "paragraph starts at {}",
            paragraph.origin.x
        );
        assert!(
            (paragraph.size.width - 792.).abs() < 1.,
            "paragraph width is {}",
            paragraph.size.width
        );
    }

    #[test]
    fn editor_content_uses_the_available_width_below_eight_hundred_pixels() {
        let (runner, _) = launch_with_state(
            vec![BlockData::from_text(TEXT, "narrow")],
            default_registry(),
            (400., 300.),
        );
        let paragraph = paragraph_area(&runner, "narrow").expect("paragraph");

        assert!((paragraph.origin.x - 4.).abs() < 1.);
        assert!((paragraph.size.width - 392.).abs() < 1.);
    }

    #[test]
    fn blank_footer_in_the_side_gutter_inserts_a_paragraph() {
        let (mut runner, state) = launch_with_state(
            vec![BlockData::from_text(TEXT, "one")],
            default_registry(),
            (1000., 700.),
        );
        let first = paragraph_area(&runner, "one").expect("paragraph");
        assert!((first.origin.x - 104.).abs() < 1.);

        runner.click_at((20., 650.));
        for _ in 0..4 {
            runner.sync_and_update();
        }

        let state = state.read();
        let blocks = state.document().blocks();
        assert_eq!(blocks.len(), 2);
        assert_eq!(state.caret().block_id, blocks[1].id());
    }

    #[test]
    fn nested_blocks_align_with_the_top_level_content() {
        let inner = BlockData {
            kind: CONTAINER,
            attrs: Default::default(),
            inlines: Vec::new(),
            children: vec![BlockData::from_text(TEXT, "nested")],
        };
        let outer = BlockData {
            kind: CONTAINER,
            attrs: Default::default(),
            inlines: Vec::new(),
            children: vec![inner],
        };
        let (runner, _) = launch_with_state(
            vec![outer, BlockData::from_text(TEXT, "top")],
            default_registry(),
            (300., 300.),
        );
        let nested = paragraph_area(&runner, "nested").expect("nested paragraph");
        let top = paragraph_area(&runner, "top").expect("top paragraph");

        assert!(
            (nested.origin.x - top.origin.x).abs() < 1.,
            "nested paragraph starts at {}, top-level at {}",
            nested.origin.x,
            top.origin.x
        );
    }

    #[test]
    fn clicking_padding_places_the_nearest_caret() {
        let (mut runner, state) = launch_with_state(
            vec![BlockData::from_text(TEXT, "one"), BlockData::from_text(TEXT, "two")],
            default_registry(),
            (300., 300.),
        );
        let first = paragraph_area(&runner, "one").expect("first paragraph");
        let _second = paragraph_area(&runner, "two").expect("second paragraph");
        let first_id = state.read().document().blocks()[0].id();
        let second_id = state.read().document().blocks()[1].id();

        runner.click_at((2., 2.));
        runner.sync_and_update();
        assert_eq!(state.read().caret(), Point { block_id: first_id, index: GraphemeOffset::ZERO });

        runner.click_at((
            (first.origin.x + first.size.width + 2.) as f64,
            (first.origin.y + first.size.height + 2.) as f64,
        ));
        runner.sync_and_update();
        assert_eq!(
            state.read().caret(),
            Point { block_id: first_id, index: GraphemeOffset::new(3) }
        );

        let boundary = first.origin.y + first.size.height + 4.;
        runner.click_at((5., (boundary - 1.) as f64));
        runner.sync_and_update();
        assert_eq!(state.read().caret().block_id, first_id);

        runner.click_at((5., (boundary + 1.) as f64));
        runner.sync_and_update();
        assert_eq!(
            state.read().caret(),
            Point { block_id: second_id, index: GraphemeOffset::ZERO }
        );
    }

    #[test]
    fn clicking_padding_after_scrolling_uses_the_moved_paragraph() {
        let blocks: Vec<_> =
            (0..12).map(|index| BlockData::from_text(TEXT, &format!("short {index}"))).collect();
        let (mut runner, state) = launch_with_state(blocks, default_registry(), (360., 300.));
        runner.scroll_at((180., 150.), (0., -100.));
        for _ in 0..4 {
            runner.sync_and_update();
        }
        let third_id = state.read().document().blocks()[3].id();
        let paragraph = paragraph_area(&runner, "short 3").expect("third paragraph");
        assert!(paragraph.origin.y > 4.);

        runner.click_at(((paragraph.origin.x + 6.) as f64, (paragraph.origin.y - 2.) as f64));
        for _ in 0..4 {
            runner.sync_and_update();
        }
        assert_eq!(state.read().caret().block_id, third_id);
    }

    #[test]
    fn dragging_from_padding_waits_for_a_paragraph() {
        let (mut runner, state) = launch_with_state(
            vec![BlockData::from_text(TEXT, "abcdef")],
            default_registry(),
            (300., 300.),
        );
        let paragraph = paragraph_area(&runner, "abcdef").expect("paragraph");
        let pad_x = paragraph.origin.x + 10.;
        let pad_y = paragraph.origin.y - 2.;

        runner.press_at((pad_x as f64, pad_y as f64));
        for _ in 0..4 {
            runner.sync_and_update();
        }
        let pressed = state.read().get_selection_points();
        assert_eq!(pressed.0, pressed.1);
        let anchor = pressed.0;
        assert_eq!(anchor.block_id, state.read().document().blocks()[0].id());

        runner.move_cursor_to(((pad_x + 20.) as f64, pad_y as f64));
        for _ in 0..4 {
            runner.sync_and_update();
        }
        assert_eq!(state.read().get_selection_points(), (anchor, anchor));

        let focus_x = (paragraph.origin.x + paragraph.size.width - 2.) as f64;
        let focus_y = (paragraph.origin.y + paragraph.size.height / 2.) as f64;
        runner.move_cursor_to((focus_x, focus_y));
        for _ in 0..4 {
            runner.sync_and_update();
        }
        let (start, end) = state.read().get_selection_points();
        assert_eq!(start, anchor);
        assert_eq!(start.block_id, end.block_id);
        assert!(end.index > start.index);

        runner.release_at((focus_x, focus_y));
        runner.sync_and_update();
    }

    #[test]
    fn the_blank_footer_focuses_an_empty_default_or_inserts_one() {
        let (mut runner, state) = launch_with_state(
            vec![BlockData::from_text(TEXT, "one")],
            default_registry(),
            (400., 700.),
        );
        let first = paragraph_area(&runner, "one").expect("first paragraph");
        let first_id = state.read().document().blocks()[0].id();

        runner.click_at((200., 650.));
        for _ in 0..4 {
            runner.sync_and_update();
        }
        let inserted = {
            let state = state.read();
            let blocks = state.document().blocks();
            assert_eq!(blocks.len(), 2);
            assert_eq!(blocks[1].kind(), TEXT);
            assert!(blocks[1].inlines().is_empty());
            assert_eq!(
                state.caret(),
                Point { block_id: blocks[1].id(), index: GraphemeOffset::ZERO }
            );
            blocks[1].id()
        };

        click_area(&mut runner, first);
        assert_eq!(state.read().caret().block_id, first_id);
        runner.click_at((200., 650.));
        for _ in 0..4 {
            runner.sync_and_update();
        }
        assert_eq!(state.read().document().blocks().len(), 2);
        assert_eq!(state.read().caret().block_id, inserted);
        assert_eq!(state.read().caret().index, GraphemeOffset::ZERO);
    }

    #[test]
    fn the_blank_footer_has_a_minimum_height_of_320px() {
        let blocks: Vec<_> =
            (0..8).map(|index| BlockData::from_text(TEXT, &format!("short {index}"))).collect();
        let (mut runner, _) = launch_with_state(blocks, default_registry(), (400., 300.));
        let first = paragraph_area(&runner, "short 0").expect("first paragraph");

        runner.scroll_at((200., 150.), (0., -1000.));
        for _ in 0..4 {
            runner.sync_and_update();
        }
        let scrolled = paragraph_area(&runner, "short 0").expect("first paragraph");
        let max_offset = 8. * 32. + 320. - 300.;
        assert!((scrolled.origin.y - (first.origin.y - max_offset)).abs() < 2.);
    }

    #[test]
    fn clicking_container_padding_uses_the_nearest_descendant_line() {
        let mut container = BlockData::from_text(STACK_CONTAINER, "outer");
        container.children.push(BlockData::from_text(TEXT, "child"));
        let (mut runner, state) =
            launch_with_state(vec![container], default_registry(), (320., 300.));
        let outer_id = state.read().document().blocks()[0].id();
        let child_id = state.read().document().blocks()[0].children()[0].id();
        let outer = paragraph_area(&runner, "outer").expect("outer paragraph");
        let child = paragraph_area(&runner, "child").expect("child paragraph");

        runner.click_at((
            (child.origin.x - 10.) as f64,
            (child.origin.y + child.size.height / 2.) as f64,
        ));
        for _ in 0..4 {
            runner.sync_and_update();
        }
        assert_eq!(state.read().caret(), Point { block_id: child_id, index: GraphemeOffset::ZERO });

        runner.click_at((
            (outer.origin.x - 10.) as f64,
            (outer.origin.y + outer.size.height / 2.) as f64,
        ));
        for _ in 0..4 {
            runner.sync_and_update();
        }
        assert_eq!(state.read().caret(), Point { block_id: outer_id, index: GraphemeOffset::ZERO });
    }

    #[test]
    fn clicking_the_gap_inside_a_container_picks_the_closer_line() {
        let mut container = BlockData::from_text(STACK_CONTAINER, "outer");
        container.children.push(BlockData::from_text(TEXT, "child"));
        let (mut runner, state) =
            launch_with_state(vec![container], default_registry(), (320., 300.));
        let outer_id = state.read().document().blocks()[0].id();
        let child_id = state.read().document().blocks()[0].children()[0].id();
        let outer = paragraph_area(&runner, "outer").expect("outer paragraph");
        let child = paragraph_area(&runner, "child").expect("child paragraph");
        let x = (child.origin.x - 10.) as f64;
        let outer_bottom = outer.origin.y + outer.size.height;
        let child_top = child.origin.y;
        assert!(child_top > outer_bottom);

        runner.click_at((x, (outer_bottom + 1.) as f64));
        for _ in 0..4 {
            runner.sync_and_update();
        }
        assert_eq!(state.read().caret(), Point { block_id: outer_id, index: GraphemeOffset::ZERO });

        runner.click_at((x, (child_top - 1.) as f64));
        for _ in 0..4 {
            runner.sync_and_update();
        }
        assert_eq!(state.read().caret(), Point { block_id: child_id, index: GraphemeOffset::ZERO });
    }

    #[test]
    fn clicking_nested_container_padding_uses_its_own_descendant() {
        let mut inner = BlockData::from_text(STACK_CONTAINER, "inner");
        inner.children.push(BlockData::from_text(TEXT, "deep"));
        let mut outer = BlockData::from_text(STACK_CONTAINER, "outer");
        outer.children.push(inner);
        let (mut runner, state) = launch_with_state(vec![outer], default_registry(), (360., 300.));
        let inner = {
            let state = state.read();
            let block = &state.document().blocks()[0];
            block.children()[0].id()
        };
        let deep_id = {
            let state = state.read();
            let block = &state.document().blocks()[0];
            block.children()[0].children()[0].id()
        };
        let inner_paragraph = paragraph_area(&runner, "inner").expect("inner paragraph");
        let deep = paragraph_area(&runner, "deep").expect("deep paragraph");

        runner.click_at((
            (deep.origin.x - 35.) as f64,
            (deep.origin.y + deep.size.height / 2.) as f64,
        ));
        for _ in 0..4 {
            runner.sync_and_update();
        }
        assert_eq!(state.read().caret().block_id, deep_id);

        runner.click_at((
            (deep.origin.x - 10.) as f64,
            (inner_paragraph.origin.y + inner_paragraph.size.height / 2.) as f64,
        ));
        for _ in 0..4 {
            runner.sync_and_update();
        }
        assert_eq!(state.read().caret().block_id, inner);
    }

    #[test]
    fn clicking_container_padding_can_reach_an_empty_descendant() {
        let mut container = BlockData::from_text(STACK_CONTAINER, "outer");
        container.children.push(BlockData::from_text(TEXT, ""));
        let (mut runner, state) =
            launch_with_state(vec![container], default_registry(), (320., 300.));
        let child_id = {
            let state = state.read();
            let block = &state.document().blocks()[0];
            block.children()[0].id()
        };
        let empty = paragraph_area(&runner, "").expect("empty paragraph");

        runner.click_at((
            (empty.origin.x - 10.) as f64,
            (empty.origin.y + empty.size.height / 2.) as f64,
        ));
        for _ in 0..4 {
            runner.sync_and_update();
        }
        assert_eq!(state.read().caret(), Point { block_id: child_id, index: GraphemeOffset::ZERO });
    }

    #[test]
    fn clicking_container_padding_after_scrolling_uses_the_moved_child() {
        let mut blocks: Vec<_> =
            (0..10).map(|index| BlockData::from_text(TEXT, &format!("short {index}"))).collect();
        let mut container = BlockData::from_text(STACK_CONTAINER, "outer");
        container.children.push(BlockData::from_text(TEXT, "child"));
        blocks.push(container);
        let (mut runner, state) = launch_with_state(blocks, default_registry(), (360., 300.));
        runner.scroll_at((180., 150.), (0., -200.));
        for _ in 0..4 {
            runner.sync_and_update();
        }
        let child_id = {
            let state = state.read();
            let block = &state.document().blocks()[10];
            block.children()[0].id()
        };
        let child = paragraph_area(&runner, "child").expect("child paragraph");
        assert!(child.origin.y > 4., "scrolled child is at {}", child.origin.y);

        runner.click_at((
            (child.origin.x - 10.) as f64,
            (child.origin.y + child.size.height / 2.) as f64,
        ));
        for _ in 0..4 {
            runner.sync_and_update();
        }
        assert_eq!(state.read().caret(), Point { block_id: child_id, index: GraphemeOffset::ZERO });
    }

    #[test]
    fn a_container_blank_bottom_inserts_a_paragraph_after_its_last_child() {
        let container = BlockData {
            kind: CONTAINER,
            attrs: Default::default(),
            inlines: Vec::new(),
            children: vec![BlockData::from_text(TEXT, "child")],
        };
        let (mut runner, state) =
            launch_with_state(vec![container], default_registry(), (300., 300.));
        let child = paragraph_area(&runner, "child").expect("child paragraph");
        let click_y = child.origin.y + child.size.height + 10.;

        runner.click_at((150., click_y as f64));
        for _ in 0..4 {
            runner.sync_and_update();
        }
        let state = state.read();
        let blocks = state.document().blocks();
        assert_eq!(blocks.len(), 1);
        let children = blocks[0].children();
        assert_eq!(children.len(), 2);
        assert_eq!(children[1].kind(), TEXT);
        assert!(children[1].inlines().is_empty());
        assert_eq!(
            state.caret(),
            Point { block_id: children[1].id(), index: GraphemeOffset::ZERO }
        );
    }

    #[test]
    fn a_single_container_does_not_create_a_blank_child() {
        let child = BlockData::from_text(SINGLE_CHILD, "child");
        let container = BlockData {
            kind: SINGLE_CONTAINER,
            attrs: Default::default(),
            inlines: Vec::new(),
            children: vec![child],
        };
        let (mut runner, state) =
            launch_with_state(vec![container], default_registry(), (300., 300.));
        let child = paragraph_area(&runner, "child").expect("child paragraph");
        let child_id = state.read().document().blocks()[0].children()[0].id();
        let click_y = child.origin.y + child.size.height + 10.;

        runner.click_at((150., click_y as f64));
        for _ in 0..4 {
            runner.sync_and_update();
        }
        let state = state.read();
        let blocks = state.document().blocks();
        assert_eq!(blocks.len(), 1);
        assert_eq!(blocks[0].children().len(), 1);
        assert_eq!(blocks[0].children()[0].id(), child_id);
    }

    const MARGINED: BlockType = BlockType::new("test_margined");
    const MARKER: Color = Color::from_rgb(1, 2, 3);

    struct MarginedBlock;

    impl Plugin for MarginedBlock {
        fn block_at(&self) -> Option<&dyn BlockPlugin> {
            Some(self)
        }

        fn overlay(
            &self,
            editor: State<Editor>,
            _theme: &Theme,
            geometry: &CaretSelection,
        ) -> Option<Element> {
            let state = editor.read();
            let caret = state.caret();
            let text = state.block_text(caret.block_id)?;
            let anchor = geometry.caret(caret.block_id, caret.index, &text)?;
            drop(state);

            Some(
                rect()
                    .position(Position::new_global().left(anchor.origin.x).top(anchor.origin.y))
                    .width(Size::px(1.))
                    .height(Size::px(anchor.size.height))
                    .background(MARKER)
                    .into_element(),
            )
        }
    }

    impl BlockPlugin for MarginedBlock {
        fn kind(&self) -> BlockType {
            MARGINED
        }

        fn render(&self, parts: BlockParts<'_>) -> Element {
            Element::from(parts.text.font_size(36.).margin(Gaps::new(24., 0., 4., 0.)))
        }
    }

    #[test]
    fn the_caret_anchor_ignores_the_paragraph_margin() {
        let registry = Registry::new(vec![Box::new(MarginedBlock)]);
        let mut editor = Editor::new(
            Document::from_blocks([BlockData::from_text(MARGINED, "Xin chào /")]),
            registry.schema(MARGINED),
        );
        let block = editor.document().blocks()[0].id();
        let end = editor.block_len(block).unwrap();
        editor.place_caret(Point { block_id: block, index: end }, false);
        let (mut runner, _) = TestingRunner::new(
            move || {
                let editor = use_consume::<State<Editor>>();
                let registry = registry.clone();
                rect().expanded().child(EditorView::new(editor, registry))
            },
            (500., 300.).into(),
            move |runner| {
                runner.provide_root_context(|| State::create(test_theme()));
                runner.provide_root_context(move || State::create(editor.clone()));
            },
            1.,
        );
        for _ in 0..4 {
            runner.sync_and_update();
        }

        let paragraph = runner
            .find(|node, element| {
                Paragraph::try_downcast(element).map(|_| node.layout().visible_area())
            })
            .expect("paragraph");
        let marker = runner
            .find(|node, element| {
                Rect::try_downcast(element)
                    .filter(|rect| rect.style.background.as_color() == Some(MARKER))
                    .map(|_| node.layout().area)
            })
            .expect("caret marker");

        assert!(
            marker.origin.y >= paragraph.origin.y - 0.5,
            "marker {marker:?} above visible paragraph {paragraph:?}"
        );
        assert!(
            marker.origin.y < paragraph.origin.y + paragraph.size.height,
            "marker {marker:?} below visible paragraph {paragraph:?}"
        );
    }

    #[test]
    fn a_root_blank_bottom_inserts_after_an_empty_non_default_block() {
        let (mut runner, state) = launch_with_state(
            vec![BlockData::from_text(TEXT, "one"), BlockData::new(VOID, Vec::new())],
            default_registry(),
            (400., 700.),
        );

        runner.click_at((200., 600.));
        for _ in 0..4 {
            runner.sync_and_update();
        }
        let state = state.read();
        let blocks = state.document().blocks();
        assert_eq!(blocks.len(), 3);
        assert_eq!(blocks[1].kind(), VOID);
        assert_eq!(blocks[2].kind(), TEXT);
        assert!(blocks[2].inlines().is_empty());
        assert_eq!(state.caret(), Point { block_id: blocks[2].id(), index: GraphemeOffset::ZERO });
    }
}
