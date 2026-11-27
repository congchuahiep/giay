//! The custom GPUI element that lays out and paints one rich-text block.
//!
//! Each block owns one of these elements. The element shapes the block's text,
//! writes a `TextLayout` into a document-wide map for hit-testing, and paints
//! selection, glyphs and the caret. Editing semantics live in `editor.rs`.

use std::cell::RefCell;
use std::collections::HashMap;
use std::ops::Range;
use std::rc::Rc;

use gpui::{
    App, AvailableSpace, Bounds, Element, ElementId, FontWeight, GlobalElementId, Hsla,
    InspectorElementId, IntoElement, LayoutId, PaintQuad, Pixels, Point, ShapedText, SharedString,
    Style, TextAlign, TextRun, UnderlineStyle, Window, font, point, px, size,
};

use crate::model::{BlockId, Marks, Position, RichText};

/// Everything hit-testing and IME need after layout has run for one block.
#[derive(Clone)]
pub struct TextLayout {
    /// Bounds of the text element in window coordinates.
    pub bounds: Bounds<Pixels>,
    /// Top-left of the text, used to convert between window and text-local
    /// coordinates.
    pub origin: Point<Pixels>,
    pub shaped: Rc<ShapedText>,
    pub line_height: Pixels,
    /// Actual document length in bytes. For a placeholder, this is zero.
    pub text_len: usize,
}

pub struct RichTextElement {
    pub block_id: BlockId,
    pub text: RichText,
    /// The part of the document selection that falls inside this block.
    pub selection: Option<Range<usize>>,
    /// UTF-8 range currently being composed by the IME, if it is in this block.
    pub marked: Option<Range<usize>>,
    /// The caret offset when this block owns the caret, else `None`.
    pub caret: Option<usize>,
    pub layout_slot: Rc<RefCell<HashMap<BlockId, TextLayout>>>,
    pub font_size: Pixels,
    pub line_height: Pixels,
    pub base_weight: FontWeight,
    pub text_color: Hsla,
    pub selection_color: Hsla,
    pub caret_color: Hsla,
    pub placeholder: SharedString,
    pub placeholder_color: Hsla,
}

impl IntoElement for RichTextElement {
    type Element = Self;

    fn into_element(self) -> Self::Element {
        self
    }
}

impl Element for RichTextElement {
    type RequestLayoutState = Rc<RefCell<Option<Rc<ShapedText>>>>;
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        _cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let showing_placeholder = self.text.is_empty();
        let (display_text, runs) = if showing_placeholder {
            let placeholder = if self.placeholder.is_empty() {
                SharedString::from(" ")
            } else {
                self.placeholder.clone()
            };
            let color = if self.placeholder.is_empty() {
                Hsla::default()
            } else {
                self.placeholder_color
            };
            (
                placeholder.clone(),
                vec![TextRun {
                    len: placeholder.len(),
                    font: font(".SystemUIFont"),
                    color,
                    ..Default::default()
                }],
            )
        } else {
            (
                self.text.text.clone().into(),
                build_runs(
                    &self.text,
                    self.text_color,
                    self.marked.as_ref(),
                    self.base_weight,
                ),
            )
        };

        let state = Rc::new(RefCell::new(None));
        let state_for_measure = state.clone();
        let font_size = self.font_size;
        let line_height = self.line_height;

        let mut style = Style::default();
        style.size.width = gpui::relative(1.0).into();

        let layout_id =
            window.request_measured_layout(style, move |known, available, window, _cx| {
                let wrap_width = known.width.or(match available.width {
                    AvailableSpace::Definite(width) => Some(width),
                    _ => None,
                });

                let shaped = match window.text_system().shape_text(
                    display_text.clone(),
                    font_size,
                    &runs,
                    wrap_width,
                    None,
                ) {
                    Ok(shaped) => shaped,
                    Err(_) => return size(px(0.0), line_height),
                };

                let natural = shaped.size(line_height);
                let width = known.width.or(wrap_width).unwrap_or(natural.width);
                let height = natural.height.max(line_height);

                *state_for_measure.borrow_mut() = Some(Rc::new(shaped));
                size(width, height)
            });

        (layout_id, state)
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        state: &mut Self::RequestLayoutState,
        _window: &mut Window,
        _cx: &mut App,
    ) -> Self::PrepaintState {
        let Some(shaped) = state.borrow_mut().take() else {
            return;
        };
        self.layout_slot.borrow_mut().insert(
            self.block_id,
            TextLayout {
                bounds,
                origin: bounds.origin,
                shaped,
                line_height: self.line_height,
                text_len: self.text.len(),
            },
        );
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        _prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        let slot = self.layout_slot.borrow();
        let Some(layout) = slot.get(&self.block_id) else {
            return;
        };
        let text = &layout.shaped;
        let origin = layout.origin;
        let line_height = layout.line_height;

        if let Some(selection) = self.selection.as_ref() {
            let start = selection.start.min(self.text.len());
            let end = selection.end.min(self.text.len()).max(start);

            for (line_index, line) in text.visual_lines().iter().enumerate() {
                let from = start.max(line.text_range.start);
                let to = end.min(line.text_range.end);
                if from > to {
                    continue;
                }
                if from == to && !(start <= line.text_range.start && end > line.text_range.end) {
                    continue;
                }

                let x0 = if from <= line.text_range.start {
                    line.offset
                } else {
                    text.visual_position_for_byte_index(from, line_height)
                        .map(|position| position.x)
                        .unwrap_or(line.offset)
                };
                let x1 = if to >= line.text_range.end {
                    line.offset + line.advance_width
                } else {
                    text.visual_position_for_byte_index(to, line_height)
                        .map(|position| position.x)
                        .unwrap_or(line.offset + line.advance_width)
                };
                if x1 <= x0 {
                    continue;
                }

                let y = origin.y + px(f32::from(line_height) * line_index as f32);
                let rect = Bounds::new(point(origin.x + x0, y), size(x1 - x0, line_height));
                window.paint_quad(PaintQuad::new(rect).background(self.selection_color));
            }
        }

        let _ = text.paint(
            origin,
            line_height,
            TextAlign::Left,
            Some(bounds),
            window,
            cx,
        );

        if let Some(caret) = self.caret {
            if let Some(position) =
                text.visual_position_for_byte_index(caret.min(layout.text_len), line_height)
            {
                let caret = Bounds::new(
                    point(origin.x + position.x, origin.y + position.y),
                    size(px(2.0), line_height),
                );
                window.paint_quad(PaintQuad::new(caret).background(self.caret_color));
            }
        }
    }
}

/// Turn run-length marks into the `TextRun`s the shaper expects.
///
/// The shaper requires the runs to cover the whole string and to end on UTF-8
/// boundaries, so this also splits at the IME marked range to draw the
/// composition underline.
fn build_runs(
    text: &RichText,
    color: Hsla,
    marked: Option<&Range<usize>>,
    base_weight: FontWeight,
) -> Vec<TextRun> {
    let font_for = |marks: Marks| {
        let mut font = font(".SystemUIFont");
        font.weight = base_weight;
        if marks.bold {
            font.weight = FontWeight::BOLD;
        }
        if marks.italic {
            font = font.italic();
        }
        font
    };

    let mut runs = Vec::new();
    for (span, marks) in text.spans() {
        let mut cuts = vec![span.start, span.end];
        if let Some(marked) = marked {
            cuts.push(marked.start.clamp(span.start, span.end));
            cuts.push(marked.end.clamp(span.start, span.end));
        }
        cuts.sort_unstable();
        cuts.dedup();

        for cut in cuts.windows(2) {
            let start = cut[0];
            let end = cut[1];
            if start >= end {
                continue;
            }
            let in_marked = marked.is_some_and(|marked| {
                marked.start <= start && end <= marked.end && marked.start < marked.end
            });
            let underline = if marks.underline || in_marked {
                Some(UnderlineStyle {
                    thickness: px(1.0),
                    color: Some(color),
                    wavy: false,
                })
            } else {
                None
            };
            runs.push(TextRun {
                len: end - start,
                font: font_for(*marks),
                color,
                background_color: None,
                underline,
                strikethrough: None,
                letter_spacing: None,
            });
        }
    }

    // Defensive: a `RichText` with text but no runs would otherwise leave the
    // shaper with an uncovered string.
    if runs.is_empty() && !text.is_empty() {
        runs.push(TextRun {
            len: text.len(),
            font: font_for(Marks::default()),
            color,
            ..Default::default()
        });
    }

    runs
}

/// Find the block and byte offset nearest to a window-space point.
pub fn hit_test(
    layouts: &HashMap<BlockId, TextLayout>,
    position: Point<Pixels>,
) -> Option<Position> {
    let mut best: Option<(f32, f32, BlockId)> = None;

    for (id, layout) in layouts {
        let bounds = layout.bounds;
        let dy = if position.y < bounds.top() {
            f32::from(bounds.top() - position.y)
        } else if position.y > bounds.bottom() {
            f32::from(position.y - bounds.bottom())
        } else {
            0.0
        };
        let dx = if position.x < bounds.left() {
            f32::from(bounds.left() - position.x)
        } else if position.x > bounds.right() {
            f32::from(position.x - bounds.right())
        } else {
            0.0
        };

        let better = match best {
            None => true,
            Some((best_dy, best_dx, _)) => dy < best_dy || (dy == best_dy && dx < best_dx),
        };
        if better {
            best = Some((dy, dx, *id));
        }
    }

    let (_, _, block) = best?;
    let layout = layouts.get(&block)?;
    let relative = point(position.x - layout.origin.x, position.y - layout.origin.y);
    let offset = layout
        .shaped
        .closest_byte_index_for_pixel_point(relative, layout.line_height)
        .unwrap_or_else(|offset| offset)
        .min(layout.text_len);
    Some(Position::new(block, offset))
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{FontWeight, hsla};

    fn color() -> Hsla {
        hsla(0.0, 0.0, 0.0, 1.0)
    }

    #[test]
    fn runs_cover_the_whole_text() {
        let text = RichText::plain("hello");
        let runs = build_runs(&text, color(), None, FontWeight::NORMAL);
        assert_eq!(runs.iter().map(|run| run.len).sum::<usize>(), text.len());
    }

    #[test]
    fn bold_splits_runs_and_sets_the_weight() {
        let mut text = RichText::plain("hello");
        text.update_marks(1..4, |marks| marks.bold = true);
        let runs = build_runs(&text, color(), None, FontWeight::NORMAL);
        assert_eq!(runs.len(), 3);
        assert_eq!(runs[1].font.weight, FontWeight::BOLD);
        assert_eq!(runs.iter().map(|run| run.len).sum::<usize>(), text.len());
    }

    #[test]
    fn marked_range_splits_and_underlines() {
        let text = RichText::plain("hello");
        let runs = build_runs(&text, color(), Some(&(1..3)), FontWeight::NORMAL);
        assert_eq!(runs.len(), 3);
        assert!(runs[1].underline.is_some());
        assert_eq!(runs.iter().map(|run| run.len).sum::<usize>(), text.len());
    }

    #[test]
    fn heading_weight_is_kept_for_plain_runs() {
        let text = RichText::plain("title");
        let runs = build_runs(&text, color(), None, FontWeight::SEMIBOLD);
        assert_eq!(runs.len(), 1);
        assert_eq!(runs[0].font.weight, FontWeight::SEMIBOLD);
    }
}
