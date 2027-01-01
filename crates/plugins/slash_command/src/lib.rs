//! Slash commands: the `/` query before the caret, the items it filters, and
//! the menu it opens.
//!
//! The query is not stored. It is read back from the text before the caret, so
//! there is no state that can drift out of sync with the document.

use std::{cell::RefCell, fmt, rc::Rc};

use editor::{
    BlockAttrs, BlockData, BlockType, CaretSelection, Editor, GraphemeOffset, Key, Modifiers,
    NamedKey, Plugin, Point,
};
use freya::prelude::*;
use plugin_utils::{QueryAtCaret, TriggerActivation};
use theme::Theme;
use ui_behaviours::{Listbox, Popup};

mod menu;

pub use menu::SlashMenu;

/// What a slash item does when it is chosen.
#[derive(Clone)]
pub enum SlashAction {
    /// Turn the current default empty block into `kind`, or insert a new
    /// `kind` block after the current block.
    CreateBlock { kind: BlockType, attrs: BlockAttrs },

    /// Run an app or plugin action.
    Run(fn(&mut Editor)),
}

impl fmt::Debug for SlashAction {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::CreateBlock { kind, attrs } => {
                f.debug_struct("CreateBlock").field("kind", kind).field("attrs", attrs).finish()
            }
            Self::Run(_) => f.debug_tuple("Run").finish(),
        }
    }
}

impl PartialEq for SlashAction {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (
                Self::CreateBlock { kind: a, attrs: a_attrs },
                Self::CreateBlock { kind: b, attrs: b_attrs },
            ) => a == b && a_attrs == b_attrs,
            (Self::Run(a), Self::Run(b)) => std::ptr::fn_addr_eq(*a, *b),
            _ => false,
        }
    }
}

/// One command shown in the slash menu.
#[derive(Clone)]
pub struct SlashItem {
    pub title: &'static str,
    pub description: &'static str,
    pub shortcut: Option<&'static str>,
    pub icon: Element,
    pub action: SlashAction,
}

impl SlashItem {
    /// This item with `shortcut` shown beside its title.
    pub fn with_shortcut(mut self, shortcut: &'static str) -> Self {
        self.shortcut = Some(shortcut);
        self
    }
}

impl SlashItem {
    /// A command that runs `action`.
    pub fn action(
        title: &'static str,
        description: &'static str,
        icon: Element,
        action: fn(&mut Editor),
    ) -> Self {
        Self { title, description, shortcut: None, icon, action: SlashAction::Run(action) }
    }

    /// A command that creates a block of `kind` with `attrs`.
    pub fn create_block(
        title: &'static str,
        description: &'static str,
        icon: Element,
        kind: BlockType,
        attrs: BlockAttrs,
    ) -> Self {
        Self {
            title,
            description,
            shortcut: None,
            icon,
            action: SlashAction::CreateBlock { kind, attrs },
        }
    }

    /// Run this item's action on `editor`.
    pub fn run(&self, editor: &mut Editor) {
        run_action(editor, self.action.clone());
    }
}

impl fmt::Debug for SlashItem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SlashItem")
            .field("title", &self.title)
            .field("description", &self.description)
            .field("shortcut", &self.shortcut)
            .field("action", &self.action)
            .finish_non_exhaustive()
    }
}

/// The slash-command plugin: the items it offers, the menu it draws, and the
/// `/query` that opens that menu.
pub struct SlashCommand {
    items: Rc<Vec<SlashItem>>,
    controls: Rc<RefCell<Option<Controls>>>,
    trigger: TriggerActivation,
}

impl SlashCommand {
    /// An empty slash-command plugin.
    pub fn new() -> Self {
        Self {
            items: Rc::new(Vec::new()),
            controls: Rc::new(RefCell::new(None)),
            trigger: TriggerActivation::new("/"),
        }
    }

    /// Add one item to the menu.
    pub fn with_item(mut self, item: SlashItem) -> Self {
        Rc::make_mut(&mut self.items).push(item);
        self
    }

    /// Add items to the menu in order.
    pub fn with_items(mut self, items: impl IntoIterator<Item = SlashItem>) -> Self {
        Rc::make_mut(&mut self.items).extend(items);
        self
    }
}

impl Default for SlashCommand {
    fn default() -> Self {
        Self::new()
    }
}

impl SlashCommand {
    /// The items registered in this plugin, in registration order.
    pub fn items(&self) -> &[SlashItem] {
        &self.items
    }
}

/// The listbox and popup handles of the mounted menu.
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct Controls {
    pub(crate) listbox: Listbox,
    pub(crate) popup: Popup,
}

impl Plugin for SlashCommand {
    fn on_key(&self, editor: &mut Editor, key: &Key, modifiers: Modifiers) -> bool {
        let Some(query) = self.trigger.current(editor) else {
            return false;
        };
        let controls = *self.controls.borrow();
        let Some(controls) = controls else {
            return false;
        };
        if !controls.popup.is_open() {
            return false;
        }

        if *key == Key::Named(NamedKey::Escape) {
            controls.popup.close();
            self.trigger.dismiss();
            return true;
        }

        if controls.listbox.handle_key(key, &modifiers) {
            return true;
        }

        if *key == Key::Named(NamedKey::Enter) && modifiers.is_empty() {
            let items = &self.items;
            let matches = matching(items, &query.text);
            let Some(index) =
                controls.listbox.highlighted().and_then(|position| matches.get(position).copied())
            else {
                return false;
            };
            let action = items[index].action.clone();
            let chosen = choose(editor, &query, action);
            if chosen {
                self.trigger.dismiss();
            }
            return chosen;
        }

        false
    }

    fn overlay(
        &self,
        editor: State<Editor>,
        _theme: &Theme,
        geometry: &CaretSelection,
    ) -> Option<Element> {
        if self.items.is_empty() {
            return None;
        }
        let (query, text) = {
            let state = editor.read();
            let query = self.trigger.update(&state)?;
            let text = state.block_text(query.block)?;
            (query, text)
        };
        let anchor = geometry.caret(query.block, query.range.end, &text)?;

        Some(
            SlashMenu::new(editor, self.items.clone(), query, anchor, self.controls.clone())
                .into_element(),
        )
    }
}

/// The indices of the items whose title fuzzy-matches `text`, ignoring case.
fn matching(items: &[SlashItem], text: &str) -> Vec<usize> {
    items
        .iter()
        .enumerate()
        .filter(|(_, item)| fuzzy_matches(item.title, text))
        .map(|(index, _)| index)
        .collect()
}

/// Whether every character of `query` appears in `title` in order, ignoring case.
fn fuzzy_matches(title: &str, query: &str) -> bool {
    let title = title.to_lowercase();
    let mut candidates = title.chars();
    query.to_lowercase().chars().all(|needle| candidates.any(|candidate| candidate == needle))
}

/// Remove the query from `query`, run `action`, and put the caret where the
/// change leaves it.
fn choose(editor: &mut Editor, query: &QueryAtCaret, action: SlashAction) -> bool {
    let start = query.range.start;
    {
        let mut tx = editor.transaction();
        tx.remove_range(query.block, query.range.clone());
    }
    editor.place_caret(Point { block_id: query.block, index: start }, false);
    run_action(editor, action);
    ensure_caret_after_void(editor);
    editor.refocus_at_selection();
    true
}

/// Apply one slash action to `editor`.
fn run_action(editor: &mut Editor, action: SlashAction) {
    match action {
        SlashAction::CreateBlock { kind, attrs } => create_block(editor, kind, attrs),
        SlashAction::Run(run) => run(editor),
    }
}

/// Turn the current default empty block into `kind`, or insert a new block of
/// `kind` after the current block.
fn create_block(editor: &mut Editor, kind: BlockType, attrs: BlockAttrs) {
    let caret = editor.caret();
    let default_kind = editor.default_kind();
    let replace = editor
        .block_at_caret()
        .is_some_and(|block| block.kind() == default_kind && block.is_empty());

    if replace {
        {
            let mut tx = editor.transaction();
            tx.set_block_kind(caret.block_id, kind, attrs);
        }
        editor.place_caret(Point { block_id: caret.block_id, index: GraphemeOffset::ZERO }, false);
        return;
    }

    let data = BlockData::new(kind, Vec::new()).with_attrs(attrs);
    let created = editor.transaction().insert_block_after(caret.block_id, data);
    if let Some(id) = created {
        editor.place_caret(Point { block_id: id, index: GraphemeOffset::ZERO }, false);
    }
}

/// Give the caret an editable block after a void block.
fn ensure_caret_after_void(editor: &mut Editor) {
    if !editor.is_void_at_caret() {
        return;
    }

    let block = editor.caret().block_id;
    let default_kind = editor.default_kind();
    let data = BlockData::new(default_kind, Vec::new());
    let created = editor.transaction().insert_block_after(block, data);
    if let Some(id) = created {
        editor.place_caret(Point { block_id: id, index: GraphemeOffset::ZERO }, false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use editor::{
        BlockPlugin, BlockRule, BlockType, Document, EditorView, Registry, Schema, len_graphemes,
    };
    use freya::elements::paragraph::Paragraph;
    use freya_testing::prelude::*;
    use theme::{ThemeColor, ThemeMode};

    fn test_theme() -> Theme {
        Theme::new(
            ThemeMode::Light,
            &[
                (ThemeColor::BgPopup, Color::from_rgb(250, 250, 250)),
                (ThemeColor::BgHover, Color::from_rgb(239, 239, 238)),
                (ThemeColor::BgSelected, Color::from_rgb(200, 220, 240)),
                (ThemeColor::Text, Color::from_rgb(30, 30, 30)),
                (ThemeColor::TextMuted, Color::from_rgb(150, 150, 150)),
            ],
        )
    }

    const TEXT: BlockType = BlockType::new("text");

    fn query(editor: &Editor) -> Option<QueryAtCaret> {
        QueryAtCaret::at(editor, "/")
    }
    const TARGET: BlockType = BlockType::new("target");
    const OTHER: BlockType = BlockType::new("other");
    const VOID: BlockType = BlockType::new("void");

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

    fn icon() -> Element {
        rect().width(Size::px(16.)).height(Size::px(16.)).into_element()
    }

    fn item(title: &'static str, level: i64) -> SlashItem {
        SlashItem::create_block(
            title,
            "description",
            icon(),
            TEXT,
            BlockAttrs::from_number("level", level),
        )
    }

    fn items() -> Vec<SlashItem> {
        vec![
            item("Heading 1", 1),
            item("Heading 2", 2),
            item("Heading 3", 3),
            SlashItem::create_block("Quote", "Quote block", icon(), OTHER, BlockAttrs::default()),
        ]
    }

    fn editor(text: &str) -> Editor {
        Editor::new(Document::from_blocks([BlockData::from_text(TEXT, text)]), Schema::new(TEXT))
    }

    fn caret_at_end(editor: &mut Editor, text: &str) {
        let block_id = editor.caret().block_id;
        editor.place_caret(
            Point { block_id, index: GraphemeOffset::new(len_graphemes(text)) },
            false,
        );
    }

    #[test]
    fn a_slash_at_an_empty_block_opens_a_query() {
        let mut state = editor("/");
        caret_at_end(&mut state, "/");
        let block = state.caret().block_id;

        assert_eq!(
            query(&state),
            Some(QueryAtCaret {
                block,
                range: GraphemeOffset::ZERO..GraphemeOffset::new(1),
                text: String::new(),
            })
        );
    }

    #[test]
    fn a_slash_before_a_word_opens_a_query_with_that_word() {
        let mut state = editor("/hea");
        caret_at_end(&mut state, "/hea");
        let block = state.caret().block_id;

        assert_eq!(
            query(&state),
            Some(QueryAtCaret {
                block,
                range: GraphemeOffset::ZERO..GraphemeOffset::new(4),
                text: "hea".to_string(),
            })
        );
    }

    #[test]
    fn a_slash_inside_a_word_opens_nothing() {
        let mut state = editor("a/b");
        caret_at_end(&mut state, "a/b");

        assert_eq!(query(&state), None);
    }

    #[test]
    fn a_space_after_the_query_closes_it() {
        let mut state = editor("/hea ");
        caret_at_end(&mut state, "/hea ");

        assert_eq!(query(&state), None);
    }

    #[test]
    fn a_selection_closes_the_query() {
        let mut state = editor("/hea");
        let block_id = state.caret().block_id;
        state.place_caret(Point { block_id, index: GraphemeOffset::ZERO }, false);
        state.place_caret(Point { block_id, index: GraphemeOffset::new(4) }, true);

        assert_eq!(query(&state), None);
    }

    #[test]
    fn a_verbatim_block_opens_nothing() {
        let code = BlockType::new("code");
        let mut schema = Schema::new(TEXT);
        schema.insert(code, BlockRule { is_verbatim: true, ..BlockRule::default() });
        let mut state =
            Editor::new(Document::from_blocks([BlockData::from_text(code, "/hea")]), schema);
        caret_at_end(&mut state, "/hea");

        assert_eq!(query(&state), None);
    }

    #[test]
    fn matching_ignores_case_and_filters_by_title() {
        let items = items();

        assert_eq!(matching(&items, ""), vec![0, 1, 2, 3]);
        assert_eq!(matching(&items, "hea"), vec![0, 1, 2]);
        assert_eq!(matching(&items, "QUO"), vec![3]);
        assert!(matching(&items, "zz").is_empty());
    }

    #[test]
    fn matching_accepts_fuzzy_title_subsequences() {
        let items = items();

        assert_eq!(matching(&items, "h1"), vec![0]);
        assert_eq!(matching(&items, "hd2"), vec![1]);
        assert_eq!(matching(&items, "h3"), vec![2]);
        assert_eq!(matching(&items, "qt"), vec![3]);
        assert!(matching(&items, "1h").is_empty());
    }

    #[test]
    fn creating_a_block_turns_an_empty_default_block_into_it() {
        let mut state = editor("");
        let id = state.caret().block_id;
        SlashItem::create_block("Target", "", icon(), TARGET, BlockAttrs::from_flag("flag", true))
            .run(&mut state);

        let block = state.document().block(id).expect("block");
        assert_eq!(block.kind(), TARGET);
        assert_eq!(block.attrs().flag("flag"), Some(true));
    }

    #[test]
    fn creating_a_block_after_a_non_empty_block_inserts_a_new_one() {
        let mut state = editor("hello");
        caret_at_end(&mut state, "hello");
        let first = state.caret().block_id;
        SlashItem::create_block("Target", "", icon(), TARGET, BlockAttrs::default())
            .run(&mut state);

        let blocks = state.document().blocks();
        assert_eq!(blocks.len(), 2);
        assert_eq!(blocks[0].id(), first);
        assert_eq!(blocks[0].text_plain(), "hello");
        assert_eq!(blocks[1].kind(), TARGET);
        assert_eq!(state.caret().block_id, blocks[1].id());
    }

    #[test]
    fn creating_a_block_after_a_non_default_block_inserts_a_new_one() {
        let other = BlockType::new("other");
        let mut schema = Schema::new(TEXT);
        schema.insert(other, BlockRule::default());
        let mut state =
            Editor::new(Document::from_blocks([BlockData::from_text(other, "")]), schema);
        let first = state.caret().block_id;
        SlashItem::create_block("Target", "", icon(), TARGET, BlockAttrs::default())
            .run(&mut state);

        let blocks = state.document().blocks();
        assert_eq!(blocks.len(), 2);
        assert_eq!(blocks[0].id(), first);
        assert_eq!(blocks[0].kind(), other);
        assert_eq!(blocks[1].kind(), TARGET);
    }

    #[test]
    fn a_run_item_calls_its_callback() {
        static CALLED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        fn action(_editor: &mut Editor) {
            CALLED.store(true, std::sync::atomic::Ordering::SeqCst);
        }

        let mut state = editor("");
        SlashItem::action("Run", "", icon(), action).run(&mut state);

        assert!(CALLED.load(std::sync::atomic::Ordering::SeqCst));
    }

    #[test]
    fn choosing_removes_the_query_and_moves_the_caret_to_a_new_block() {
        let mut state = editor("hello /quo");
        caret_at_end(&mut state, "hello /quo");
        let query = query(&state).expect("query");
        assert!(choose(
            &mut state,
            &query,
            SlashAction::CreateBlock { kind: TARGET, attrs: BlockAttrs::default() },
        ));

        let blocks = state.document().blocks();
        assert_eq!(blocks.len(), 2);
        assert_eq!(blocks[0].text_plain(), "hello ");
        assert_eq!(blocks[1].kind(), TARGET);
        assert_eq!(state.caret().block_id, blocks[1].id());
        assert_eq!(state.caret().index, GraphemeOffset::ZERO);
    }

    #[test]
    fn choosing_a_void_block_puts_the_caret_in_a_following_block() {
        let mut schema = Schema::new(TEXT);
        schema.insert(VOID, BlockRule { is_void: true, ..BlockRule::default() });
        let mut state =
            Editor::new(Document::from_blocks([BlockData::from_text(TEXT, "/")]), schema);
        caret_at_end(&mut state, "/");
        let query = query(&state).expect("query");
        assert!(choose(
            &mut state,
            &query,
            SlashAction::CreateBlock { kind: VOID, attrs: BlockAttrs::default() },
        ));

        let blocks = state.document().blocks();
        assert_eq!(blocks.len(), 2);
        assert_eq!(blocks[0].kind(), VOID);
        assert_eq!(blocks[1].kind(), TEXT);
        assert_eq!(state.caret().block_id, blocks[1].id());
    }

    fn launch(editor: Editor, slash: SlashCommand) -> (TestingRunner, State<Editor>) {
        let registry = Registry::new(vec![Box::new(TextBlock), Box::new(slash)]);
        TestingRunner::new(
            move || {
                let editor = use_consume::<State<Editor>>();
                let registry = registry.clone();
                rect().expanded().child(EditorView::new(editor, registry))
            },
            (500., 400.).into(),
            move |runner| {
                runner.provide_root_context(|| State::create(test_theme()));
                runner.provide_root_context(|| State::create(editor.clone()))
            },
            1.,
        )
    }

    fn launch_with_theme(
        editor: Editor,
        slash: SlashCommand,
    ) -> (TestingRunner, State<Editor>, State<Theme>) {
        let registry = Registry::new(vec![Box::new(TextBlock), Box::new(slash)]);
        let theme_handle = Rc::new(RefCell::new(None::<State<Theme>>));
        let captured = theme_handle.clone();
        let (runner, state) = TestingRunner::new(
            move || {
                let editor = use_consume::<State<Editor>>();
                let registry = registry.clone();
                rect().expanded().child(EditorView::new(editor, registry))
            },
            (500., 400.).into(),
            move |runner| {
                runner.provide_root_context(|| {
                    let theme = State::create(test_theme());
                    *captured.borrow_mut() = Some(theme);
                    theme
                });
                runner.provide_root_context(|| State::create(editor.clone()))
            },
            1.,
        );
        let theme = *theme_handle.borrow().as_ref().expect("theme state");
        (runner, state, theme)
    }

    fn sync(runner: &mut TestingRunner) {
        for _ in 0..4 {
            runner.sync_and_update();
        }
    }

    fn paragraph_area(runner: &TestingRunner) -> Area {
        runner
            .find(|node, element| Paragraph::try_downcast(element).map(|_| node.layout().area))
            .expect("paragraph")
    }

    fn label_area(runner: &TestingRunner, text: &str) -> Option<Area> {
        runner.find(|node, element| {
            Label::try_downcast(element)
                .filter(|label| label.text == text)
                .map(|_| node.layout().area)
        })
    }

    fn background_areas(runner: &TestingRunner, color: Color) -> Vec<Area> {
        runner.find_many(|node, element| {
            Rect::try_downcast(element)
                .filter(|rect| rect.style.background.as_color() == Some(color))
                .map(|_| node.layout().area)
        })
    }

    #[test]
    fn a_slash_item_shows_its_shortcut_in_the_muted_mono_style() {
        let slash = SlashCommand::new().with_item(item("Heading 1", 1).with_shortcut("#"));
        let editor = editor("");
        let (mut runner, _, theme) = launch_with_theme(editor, slash);
        sync(&mut runner);
        click_paragraph(&mut runner);

        runner.write_text("/");
        sync(&mut runner);

        let muted = theme.read().color(ThemeColor::TextMuted);
        let style = runner
            .find(|_, element| {
                Label::try_downcast(element)
                    .filter(|label| label.text == "#")
                    .map(|label| label.text_style_data)
            })
            .expect("shortcut label");
        assert_eq!(style.color.as_ref().and_then(|fill| fill.as_color()), Some(muted));
        assert_eq!(
            style.font_families.first().map(|family| family.as_ref()),
            Some(menu::MONO_FAMILY)
        );
    }

    #[test]
    fn slash_rows_keep_equal_height_and_place_the_shortcut_on_the_right() {
        let slash = SlashCommand::new()
            .with_item(item("Heading 1", 1).with_shortcut("#"))
            .with_item(item("Heading 2", 2).with_shortcut("##"))
            .with_item(item("Heading 3", 3).with_shortcut("###"));
        let editor = editor("");
        let (mut runner, _, theme) = launch_with_theme(editor, slash);
        sync(&mut runner);
        click_paragraph(&mut runner);

        runner.write_text("/");
        sync(&mut runner);

        let first = label_area(&runner, "Heading 1").expect("heading 1");
        let second = label_area(&runner, "Heading 2").expect("heading 2");
        let third = label_area(&runner, "Heading 3").expect("heading 3");
        let step_one = second.origin.y - first.origin.y;
        let step_two = third.origin.y - second.origin.y;
        assert!(
            (step_one - step_two).abs() < 0.5,
            "row heights differ: {step_one} then {step_two}"
        );

        let shortcut = label_area(&runner, "###").expect("shortcut label");
        let popup = theme.read().color(ThemeColor::BgPopup);
        let panel = background_areas(&runner, popup)
            .into_iter()
            .find(|area| (area.size.width - 300.).abs() < 0.5)
            .expect("popup panel");
        assert!(shortcut.origin.x > third.origin.x + third.size.width);
        assert!(
            shortcut.origin.x + shortcut.size.width <= panel.origin.x + panel.size.width + 0.5,
            "shortcut {shortcut:?} outside panel {panel:?}"
        );
    }

    #[test]
    fn the_selected_row_keeps_the_selected_surface_while_hovered() {
        let slash = SlashCommand::new().with_items(items());
        let editor = editor("");
        let (mut runner, _, theme) = launch_with_theme(editor, slash);
        sync(&mut runner);
        click_paragraph(&mut runner);

        runner.write_text("/");
        sync(&mut runner);
        let selected = theme.read().color(ThemeColor::BgSelected);
        let hover = theme.read().color(ThemeColor::BgHover);
        assert_eq!(background_areas(&runner, selected).len(), 1);

        let item = label_area(&runner, "Heading 1").expect("heading 1");
        let x = (item.origin.x + item.size.width / 2.) as f64;
        let y = (item.origin.y + item.size.height / 2.) as f64;
        runner.move_cursor_to((x, y));
        sync(&mut runner);

        assert_eq!(background_areas(&runner, selected).len(), 1);
        assert!(background_areas(&runner, hover).is_empty());
    }

    #[test]
    fn hovering_a_slash_item_uses_the_hover_surface() {
        let slash = SlashCommand::new().with_items(items());
        let editor = editor("");
        let (mut runner, _, theme) = launch_with_theme(editor, slash);
        sync(&mut runner);
        click_paragraph(&mut runner);

        runner.write_text("/hea");
        sync(&mut runner);
        let color = theme.read().color(ThemeColor::BgHover);
        let before = background_areas(&runner, color).len();
        let item = label_area(&runner, "Heading 2").expect("heading 2");
        let x = (item.origin.x + item.size.width / 2.) as f64;
        let y = (item.origin.y + item.size.height / 2.) as f64;
        runner.move_cursor_to((x, y));
        sync(&mut runner);

        assert!(background_areas(&runner, color).len() > before);
    }

    fn click_paragraph(runner: &mut TestingRunner) {
        let area = paragraph_area(runner);
        let x = (area.origin.x + area.size.width / 2.) as f64;
        let y = (area.origin.y + area.size.height / 2.) as f64;
        runner.click_at((x, y));
        for _ in 0..3 {
            runner.sync_and_update();
        }
    }

    #[test]
    fn items_are_kept_in_registration_order() {
        let slash = SlashCommand::new().with_item(item("Heading 1", 1)).with_items(items());
        let titles = slash.items().iter().map(|item| item.title).collect::<Vec<_>>();

        assert_eq!(titles, ["Heading 1", "Heading 1", "Heading 2", "Heading 3", "Quote"]);
    }

    #[test]
    fn typing_slash_opens_the_menu_at_the_caret() {
        let slash = SlashCommand::new().with_items(items());
        let editor = editor("");
        let (mut runner, _) = launch(editor, slash);
        sync(&mut runner);
        click_paragraph(&mut runner);

        runner.write_text("/");
        sync(&mut runner);

        let paragraph = paragraph_area(&runner);
        let item = label_area(&runner, "Heading 1").expect("slash item");
        assert!(item.origin.x < 100., "popup stayed centered: {item:?}");
        assert!(item.origin.y > paragraph.origin.y + paragraph.size.height);
        assert!(label_area(&runner, "description").is_none());
        assert!(label_area(&runner, "Quote block").is_none());
    }

    #[test]
    fn moving_the_caret_into_an_existing_slash_does_not_open_the_menu() {
        let slash = SlashCommand::new().with_items(items());
        let editor = editor("");
        let (mut runner, state) = launch(editor, slash);
        sync(&mut runner);
        click_paragraph(&mut runner);

        runner.write_text("/");
        sync(&mut runner);
        assert!(label_area(&runner, "Heading 1").is_some());

        runner.press_key(Key::Named(NamedKey::ArrowLeft));
        sync(&mut runner);
        assert!(label_area(&runner, "Heading 1").is_none());

        runner.press_key(Key::Named(NamedKey::ArrowRight));
        sync(&mut runner);

        assert!(label_area(&runner, "Heading 1").is_none());
        assert_eq!(state.read().document().blocks()[0].text_plain(), "/");
    }

    #[test]
    fn typing_a_query_filters_the_menu() {
        let slash = SlashCommand::new().with_items(items());
        let editor = editor("");
        let (mut runner, state) = launch(editor, slash);
        sync(&mut runner);
        click_paragraph(&mut runner);

        runner.write_text("/hea");
        sync(&mut runner);

        assert!(label_area(&runner, "Heading 1").is_some());
        assert!(label_area(&runner, "Heading 2").is_some());
        assert!(label_area(&runner, "Heading 3").is_some());
        assert!(label_area(&runner, "Quote").is_none());
        assert_eq!(state.read().document().blocks()[0].text_plain(), "/hea");
    }

    #[test]
    fn arrow_up_wraps_to_the_last_matching_item() {
        let slash = SlashCommand::new().with_items(items());
        let editor = editor("");
        let (mut runner, state) = launch(editor, slash);
        sync(&mut runner);
        click_paragraph(&mut runner);

        runner.write_text("/hea");
        sync(&mut runner);
        runner.press_key(Key::Named(NamedKey::ArrowUp));
        sync(&mut runner);
        runner.press_key(Key::Named(NamedKey::Enter));
        sync(&mut runner);

        let editor = state.read();
        let block = &editor.document().blocks()[0];
        assert_eq!(block.text_plain(), "");
        assert_eq!(block.attrs().number("level"), Some(3));
    }

    #[test]
    fn arrow_keys_move_the_highlight_and_enter_chooses() {
        let slash = SlashCommand::new().with_items(items());
        let editor = editor("");
        let (mut runner, state) = launch(editor, slash);
        sync(&mut runner);
        click_paragraph(&mut runner);

        runner.write_text("/hea");
        sync(&mut runner);
        runner.press_key(Key::Named(NamedKey::ArrowDown));
        sync(&mut runner);
        runner.press_key(Key::Named(NamedKey::Enter));
        sync(&mut runner);

        let editor = state.read();
        let block = editor.document().blocks()[0].clone();
        assert_eq!(block.text_plain(), "");
        assert_eq!(block.attrs().number("level"), Some(2));
        assert!(label_area(&runner, "Heading 1").is_none());
    }

    #[test]
    fn escape_closes_the_menu_without_changing_the_text() {
        let slash = SlashCommand::new().with_items(items());
        let editor = editor("");
        let (mut runner, state) = launch(editor, slash);
        sync(&mut runner);
        click_paragraph(&mut runner);

        runner.write_text("/hea");
        sync(&mut runner);
        assert!(label_area(&runner, "Heading 1").is_some());

        runner.press_key(Key::Named(NamedKey::Escape));
        sync(&mut runner);

        assert!(label_area(&runner, "Heading 1").is_none());
        let editor = state.read();
        let block = editor.document().blocks()[0].clone();
        assert_eq!(block.text_plain(), "/hea");
    }

    #[test]
    fn clicking_an_item_chooses_it() {
        let slash = SlashCommand::new().with_items(items());
        let editor = editor("");
        let (mut runner, state) = launch(editor, slash);
        sync(&mut runner);
        click_paragraph(&mut runner);

        runner.write_text("/hea");
        sync(&mut runner);
        let item = label_area(&runner, "Heading 3").expect("heading 3 item");
        let x = (item.origin.x + item.size.width / 2.) as f64;
        let y = (item.origin.y + item.size.height / 2.) as f64;
        runner.click_at((x, y));
        sync(&mut runner);

        let editor = state.read();
        let block = editor.document().blocks()[0].clone();
        assert_eq!(block.text_plain(), "");
        assert_eq!(block.attrs().number("level"), Some(3));
    }

    #[test]
    fn an_empty_command_does_not_open_a_menu() {
        let slash = SlashCommand::new();
        let controls = slash.controls.clone();
        let editor = editor("");
        let (mut runner, _) = launch(editor, slash);
        sync(&mut runner);
        click_paragraph(&mut runner);

        runner.write_text("/");
        sync(&mut runner);

        assert!(controls.borrow().is_none());
        assert!(label_area(&runner, "Heading 1").is_none());
    }

    #[test]
    fn unmounting_the_menu_clears_the_controls_handle() {
        let slash = SlashCommand::new().with_items(items());
        let controls = slash.controls.clone();
        let editor = editor("");
        let (mut runner, state) = launch(editor, slash);
        sync(&mut runner);
        click_paragraph(&mut runner);

        runner.write_text("/");
        sync(&mut runner);
        assert!(controls.borrow().is_some());

        let block = state.read().document().blocks()[0].id();
        runner.press_key(Key::Named(NamedKey::Backspace));
        sync(&mut runner);

        assert!(controls.borrow().is_none());
        assert_eq!(state.read().block_len(block), Some(GraphemeOffset::ZERO));
        assert!(label_area(&runner, "Heading 1").is_none());
    }
}
