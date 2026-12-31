//! The inline list edits: split, remove, toggle and normalize.

use std::ops::Range;

use crate::model::{GraphemeOffset, Inline, InlineText, MarkType, split_at_grapheme};

/// Merge the inline list into its canonical shape: no empty text run, and no
/// two text runs next to each other carrying the same marks.
///
/// A block's content is a list of runs. A text run holds one string and one set
/// of marks; an atom holds one grapheme and stands for a chip. Every edit can
/// leave the list correct but not canonical: splitting a run leaves two runs
/// with equal marks, removing text leaves an empty run, and toggling a mark can
/// make a run equal to its neighbour. This walks the list once and rebuilds it:
///
/// - a text run with an empty string is dropped;
/// - a text run whose marks equal the run just before it is joined into it;
/// - an atom stays where it is and separates the runs on its two sides, because
///   joining text across it would move the atom out of the middle of the string.
///
/// ```text
/// before: Text("ab", bold), Text("cd", bold)
/// after:  Text("abcd", bold)
///
/// before: Text("a"), Text(""), Text("b")
/// after:  Text("ab")
///
/// before: Text("a", bold), Atom("@bob"), Text("b", bold)
/// after:  unchanged
/// ```
///
/// The result is stable: running it again changes nothing.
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

/// Remove the graphemes in `range` from the inline list, removing an atom
/// inside the range whole.
///
/// The runs on both sides of the range are normalized afterwards.
pub(super) fn remove_range(inlines: &mut Vec<Inline>, range: Range<GraphemeOffset>) {
    if range.start >= range.end {
        return;
    }

    let mut tail = split_off(inlines, range.end);
    split_off(inlines, range.start);
    inlines.append(&mut tail);
    normalize(inlines);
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
                    let marks = inline.marks.clone();
                    let (head, tail) = split_at_grapheme(&inline.text, offset);
                    (marks, head.to_string(), (!tail.is_empty()).then(|| tail.to_string()))
                }
                Inline::Atom(_) => break,
            };
            inlines[position] = Inline::Text(InlineText::new(head, marks.clone()));
            let mut rest = inlines.split_off(position + 1);
            if let Some(tail) = tail {
                rest.insert(0, Inline::Text(InlineText::new(tail, marks)));
            }
            normalize(inlines);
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
    mark: MarkType,
) {
    if range.start >= range.end {
        return;
    }

    let mut tail = split_off(inlines, range.end);
    let mut middle = split_off(inlines, range.start);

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
                inline.marks = inline.marks.clone().with(mark, enabled);
            }
        }
    }

    inlines.append(&mut middle);
    inlines.append(&mut tail);
    normalize(inlines);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{AtomType, BlockAttrs, InlineAtom, Marks};

    fn text(content: &str, marks: &Marks) -> Inline {
        Inline::Text(InlineText::new(content, marks.clone()))
    }

    fn atom() -> Inline {
        Inline::Atom(InlineAtom::new(AtomType::new("mention"), BlockAttrs::default(), "@bob"))
    }

    const BOLD: MarkType = MarkType::new("bold");

    #[test]
    fn merges_neighbouring_text_with_the_same_marks() {
        let bold = Marks::default().with(BOLD, true);
        let mut inlines = vec![text("ab", &bold), text("cd", &bold)];

        normalize(&mut inlines);

        assert_eq!(inlines, [text("abcd", &bold)]);
    }

    #[test]
    fn drops_empty_text() {
        let none = Marks::default();
        let mut inlines = vec![text("a", &none), text("", &none), text("b", &none)];

        normalize(&mut inlines);

        assert_eq!(inlines, [text("ab", &none)]);
    }

    #[test]
    fn keeps_an_atom_between_the_runs_on_its_two_sides() {
        let bold = Marks::default().with(BOLD, true);
        let mut inlines = vec![text("a", &bold), atom(), text("b", &bold)];

        normalize(&mut inlines);

        assert_eq!(inlines, [text("a", &bold), atom(), text("b", &bold)]);
    }

    #[test]
    fn normalizing_twice_changes_nothing() {
        let bold = Marks::default().with(BOLD, true);
        let none = Marks::default();
        let mut inlines =
            vec![text("a", &none), text("", &none), text("b", &none), text("c", &bold)];

        normalize(&mut inlines);
        let once = inlines.clone();
        normalize(&mut inlines);

        assert_eq!(inlines, once);
    }
}
