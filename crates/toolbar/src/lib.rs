//! The formatting toolbar: the block kinds it offers and the marks it toggles.

use block_callout::KIND as CALLOUT;
use block_heading::LEVEL as HEADING_LEVEL;
use block_list::{BULLET as LIST_BULLET, NUMBERED as LIST_NUMBERED, TASK as LIST_TASK};
use block_toc::KIND as TOC;
use editor::{BlockAttrs, Editor, MarkType};
use freya::prelude::*;
use mark::{BOLD, CODE, ITALIC, STRIKETHROUGH};
use theme::{ThemeColor, use_theme};
use ui::{Button, PressScaleExt};

/// The formatting toolbar above the block list.
#[derive(PartialEq)]
pub struct Toolbar {
    editor: State<Editor>,
    key: DiffKey,
}

impl Toolbar {
    /// The toolbar acting on `editor`, the same state the block list edits.
    pub fn new(editor: State<Editor>) -> Self {
        Self { editor, key: DiffKey::None }
    }
}

impl KeyExt for Toolbar {
    fn key_mut(&mut self) -> &mut DiffKey {
        &mut self.key
    }
}

impl Component for Toolbar {
    fn render(&self) -> impl IntoElement {
        let editor = self.editor;
        let theme = use_theme();
        let marks = editor.read().marks_at_selection();
        let (text_color, muted_color, background, border) = {
            let theme = theme.read();
            (
                theme.color(ThemeColor::Text),
                theme.color(ThemeColor::TextSecondary),
                theme.color(ThemeColor::BgPopup),
                theme.color(ThemeColor::Border),
            )
        };

        let block_buttons = [
            ("¶", block_paragraph::KIND, BlockAttrs::default()),
            ("“", block_quote::KIND, BlockAttrs::default()),
            ("💡", CALLOUT, BlockAttrs::default()),
            ("H1", block_heading::KIND, heading(1)),
            ("H2", block_heading::KIND, heading(2)),
            ("H3", block_heading::KIND, heading(3)),
            ("•", LIST_BULLET, BlockAttrs::default()),
            ("1.", LIST_NUMBERED, BlockAttrs::default()),
            ("☑", LIST_TASK, BlockAttrs::default()),
            ("{}", block_code::KIND, BlockAttrs::default()),
            ("TOC", TOC, BlockAttrs::default()),
        ];

        rect()
            .horizontal()
            .spacing(6.)
            .padding(Gaps::new_all(6.))
            .background(background)
            .backdrop_blur(32.)
            .corner_radius(8.)
            .border(Border::new().fill(border).width(1.).alignment(BorderAlignment::Inner))
            .shadow(Shadow::new().y(6.).blur(18.).color((0, 0, 0, 0.25)))
            .children(block_buttons.into_iter().map(|(label, kind, attrs)| {
                let mut editor = editor;
                Button::new()
                    .rounded_lg()
                    .on_press(move |_: Event<PressEventData>| {
                        let mut state = editor.write();
                        {
                            let mut tx = state.transaction();
                            tx.set_block_kind_at_selection(kind, attrs.clone());
                        }
                        state.refocus_at_selection();
                    })
                    .child(label)
                    .press_scale()
            }))
            .child(
                Button::new()
                    .rounded_lg()
                    .on_press(toggles(editor, BOLD))
                    .child(
                        label()
                            .font_weight(if marks.has(BOLD) {
                                FontWeight::BOLD
                            } else {
                                FontWeight::NORMAL
                            })
                            .text("B"),
                    )
                    .press_scale(),
            )
            .child(
                Button::new()
                    .rounded_lg()
                    .on_press(toggles(editor, ITALIC))
                    .child(
                        label()
                            .font_slant(if marks.has(ITALIC) {
                                FontSlant::Italic
                            } else {
                                FontSlant::Upright
                            })
                            .text("I"),
                    )
                    .press_scale(),
            )
            .child(
                Button::new()
                    .rounded_lg()
                    .on_press(toggles(editor, CODE))
                    .child(
                        label()
                            .color(if marks.has(CODE) { muted_color } else { text_color })
                            .text("</>"),
                    )
                    .press_scale(),
            )
            .child(
                Button::new()
                    .rounded_lg()
                    .on_press(toggles(editor, STRIKETHROUGH))
                    .child(
                        label()
                            .text_decoration(if marks.has(STRIKETHROUGH) {
                                TextDecoration::LineThrough
                            } else {
                                TextDecoration::None
                            })
                            .text("S"),
                    )
                    .press_scale(),
            )
    }

    fn render_key(&self) -> DiffKey {
        self.key.clone().or(self.default_key())
    }
}

/// The press handler that toggles `mark` over the selection.
fn toggles(editor: State<Editor>, mark: MarkType) -> impl Fn(Event<PressEventData>) {
    move |_: Event<PressEventData>| {
        let mut editor = editor;
        let mut state = editor.write();
        {
            let mut tx = state.transaction();
            tx.toggle_mark_at_selection(mark);
        }
        state.refocus_at_selection();
    }
}

/// The attributes a heading of `level` carries.
fn heading(level: i64) -> BlockAttrs {
    BlockAttrs::default().with_number(HEADING_LEVEL, level)
}
