//! The inline list edits: split, remove, toggle and normalize.

use std::ops::Range;

use crate::model::{GraphemeOffset, Inline, InlineText, Mark, split_at_grapheme};

use super::Editor;

impl Editor {
    /// Merge neighbouring text inlines that share marks, and drop empty ones, so the
    /// list never holds two adjacent text pieces with the same formatting.
    pub(super) fn normalize(inlines: &mut Vec<Inline>) {
        let mut merged: Vec<Inline> = Vec::with_capacity(inlines.len());
        for inline in inlines.drain(..) {
            match inline {
                Inline::Text(inline) if inline.text.is_empty() => {}
                Inline::Text(inline) => match merged.last_mut() {
                    Some(Inline::Text(last)) if last.marks == inline.marks => {
                        last.text.push_str(&inline.text);
                    }
                    _ => merged.push(Inline::Text(inline)),
                },
                atom => merged.push(atom),
            }
        }
        *inlines = merged;
    }

    /// Remove a grapheme range. An atom inside the range is removed whole.
    pub(super) fn remove_range(inlines: &mut Vec<Inline>, range: Range<GraphemeOffset>) {
        if range.start >= range.end {
            return;
        }

        let mut tail = Self::split_off(inlines, range.end);
        Self::split_off(inlines, range.start);
        inlines.append(&mut tail);
        Self::normalize(inlines);
    }

    /// Cut the inline list at a grapheme offset, keeping the part before it and
    /// returning the part from it.
    pub(super) fn split_off(inlines: &mut Vec<Inline>, index: GraphemeOffset) -> Vec<Inline> {
        let target = index.get();
        let mut taken = 0;

        for position in 0..inlines.len() {
            if taken == target {
                return inlines.split_off(position);
            }

            let len = inlines[position].len();
            if target < taken + len {
                let offset = GraphemeOffset::new(target - taken);
                let (marks, head, tail) = match &inlines[position] {
                    Inline::Text(inline) => {
                        let marks = inline.marks;
                        let (head, tail) = split_at_grapheme(&inline.text, offset);
                        (marks, head.to_string(), (!tail.is_empty()).then(|| tail.to_string()))
                    }
                    Inline::Atom(_) => break,
                };
                inlines[position] = Inline::Text(InlineText::new(head, marks));
                let mut rest = inlines.split_off(position + 1);
                if let Some(tail) = tail {
                    rest.insert(0, Inline::Text(InlineText::new(tail, marks)));
                }
                Self::normalize(inlines);
                return rest;
            }

            taken += len;
        }

        Vec::new()
    }

    /// Toggle a mark over a grapheme range. The range turns fully on unless every
    /// character in it already has the mark. Atoms are left alone.
    pub(super) fn toggle_mark_range(
        inlines: &mut Vec<Inline>,
        range: Range<GraphemeOffset>,
        mark: Mark,
    ) {
        if range.start >= range.end {
            return;
        }

        let mut tail = Self::split_off(inlines, range.end);
        let mut middle = Self::split_off(inlines, range.start);

        let mut has_text = false;
        let mut all = true;
        for inline in &middle {
            if let Inline::Text(inline) = inline {
                for _ in inline.text.chars() {
                    has_text = true;
                    all &= inline.marks.has(mark);
                }
            }
        }

        if has_text {
            let enabled = !all;
            for inline in &mut middle {
                if let Inline::Text(inline) = inline {
                    inline.marks = inline.marks.with(mark, enabled);
                }
            }
        }

        inlines.append(&mut middle);
        inlines.append(&mut tail);
        Self::normalize(inlines);
    }
}
