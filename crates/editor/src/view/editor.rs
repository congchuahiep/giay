//! The block list: one scrolling element per block.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use freya::prelude::*;
use ui_behaviours::{Scroll, use_scroll};

use crate::editing::{Editor, Point};
use crate::layout::GoalColumn;
use crate::model::BlockId;
use crate::plugin::{CaretSelection, Registry};

use super::block::{BlockLayout, BlockView};
use super::overlays::PluginOverlays;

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

        let blocks = {
            let state = editor.read();
            state
                .document()
                .blocks()
                .iter()
                .map(|block| (block.id(), block.kind()))
                .collect::<Vec<_>>()
        };

        let environment = BlockEnvironment {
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

        let content = scroll.content(
            rect().layout(self.layout.clone()).width(Size::fill()).spacing(2.).children(blocks),
        );
        rect()
            .width(Size::fill())
            .height(Size::fill())
            .child(scroll.viewport(rect().width(Size::fill()).height(Size::fill()).child(content)))
            .child(PluginOverlays::new(editor, plugins, geometry))
    }

    fn render_key(&self) -> DiffKey {
        self.key.clone().or(self.default_key())
    }
}

/// The handles shared by every block in one editor view.
#[derive(Clone, PartialEq)]
pub(super) struct BlockEnvironment {
    pub(super) caret_reveal: CaretReveal,
    pub(super) geometry: CaretSelection,
    pub(super) goal_column: GoalColumn,
    pub(super) layouts: BlockLayouts,
    pub(super) plugins: Registry,
    pub(super) scroll: Scroll,
}

/// Every block's layout, keyed by block.
#[derive(Clone, Default)]
pub(super) struct BlockLayouts {
    layouts: Rc<RefCell<HashMap<BlockId, BlockLayout>>>,
}

impl BlockLayouts {
    pub(super) fn get(&self, id: BlockId) -> Option<BlockLayout> {
        self.layouts.borrow().get(&id).cloned()
    }

    pub(super) fn remove(&self, id: BlockId) {
        self.layouts.borrow_mut().remove(&id);
    }

    pub(super) fn set(&self, id: BlockId, layout: BlockLayout) {
        self.layouts.borrow_mut().insert(id, layout);
    }
}

impl PartialEq for BlockLayouts {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.layouts, &other.layouts)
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
    use crate::model::{BlockData, BlockRule, BlockType, Document, GraphemeOffset};
    use crate::plugin::{BlockParts, BlockPlugin, Plugin, Registry};
    use freya::components::Theme;
    use freya::elements::paragraph::Paragraph;
    use freya_testing::prelude::*;

    const TEXT: BlockType = BlockType::new("test_text");
    const VOID: BlockType = BlockType::new("test_void");

    struct TextBlock;

    impl Plugin for TextBlock {
        fn block_at(&self) -> Option<&dyn BlockPlugin> {
            Some(self)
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

    fn launch(blocks: Vec<BlockData>, size: (f32, f32)) -> TestingRunner {
        let registry = Registry::new(vec![Box::new(TextBlock), Box::new(TallVoid)]);
        let editor = Editor::new(Document::from_blocks(blocks), registry.schema(TEXT));
        let mut runner = TestingRunner::new(
            move || {
                let editor = use_state(|| editor.clone());
                let registry = registry.clone();
                rect().expanded().child(EditorView::new(editor, registry))
            },
            size.into(),
            |runner| {
                runner.provide_root_context(|| State::create(light_theme()));
            },
            1.,
        )
        .0;
        runner.sync_and_update();
        runner.sync_and_update();
        runner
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
        runner.click_cursor((x, y));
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
                runner.provide_root_context(|| State::create(light_theme()));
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
        runner.scroll((180., 150.), (0., -100.));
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
        runner.click_cursor((20., click_y));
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

        runner.press_cursor((350., 10.));
        runner.move_cursor((350., 40.));
        let dragged = paragraph_area(&runner, "short 0").expect("first block");
        assert!(before.origin.y - dragged.origin.y > 0.);

        runner.release_cursor((350., 40.));
        runner.move_cursor((350., 100.));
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
                    let state = State::create(light_theme());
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
        let highlight = theme_state.read().color(ColorRole::TextHighlight);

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
        assert!((top.origin.y - 60.).abs() < 4., "void top was {}", top.origin.y);
        assert!(top.origin.y + 500. > 300.);
    }
}
