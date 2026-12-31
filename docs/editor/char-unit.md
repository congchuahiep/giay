# Byte, char, grapheme, UTF-16: who owns which unit

A unit is not a property of text; it is a **contract at a boundary**: who is allowed to produce that number, and who is allowed to read it. The repo has exactly four owners, and each one needs a unit for its own reason.

| Unit     | Owner                                | Why that owner needs it                                                 | Representative code                             |
| -------- | ------------------------------------ | ----------------------------------------------------------------------- | ----------------------------------------------- |
| grapheme | `editing/` and the public API of `Block` | the caret only stops at boundaries the eye sees                     | `editor.insert_text(block, caret.index, "ế") -> Option<GraphemeOffset>` |
| char     | `model/`, inside `Block`             | `Marks` attach to something countable that joins back into a `String`   | `piece.text.chars()`                            |
| byte     | `model/`, inside `Block`             | Rust's string slicing APIs (`insert_str`, `replace_range`) take byte indices | `grapheme_to_byte(&plain, index)`          |
| UTF-16   | `view/`, `layout/` and `input/`      | Skia's `SkParagraph` addresses text in UTF-16                           | `grapheme_to_utf16(&text, offset)`              |

## 1. Grapheme: the interaction unit

A grapheme is what a reader sees as one character: a letter, a letter with a diacritic, an emoji built from several code points, a flag. It is the highest layer: every offset the `editing` layer uses is a grapheme.

```rust
// model/text.rs - the offset has its own type, so it cannot mix with byte/char/UTF-16
pub struct GraphemeOffset(usize);

// editing/selection.rs
pub struct Point {
    pub block_id: BlockId,
    pub index: GraphemeOffset, // grapheme, not char and not UTF-16
}

// editing/editor.rs - each block projects the one selection onto itself
pub fn caret_offset_in(&self, block: BlockId) -> Option<GraphemeOffset> { /* grapheme */ }
pub fn selection_range_in(&self, block: BlockId) -> Option<Range<GraphemeOffset>> { /* grapheme */ }
```

`GraphemeOffset` is a newtype, not an alias, so the compiler stops a `usize` that came from a byte, char or UTF-16 offset from being passed by mistake. A length is an offset too: `len_graphemes()` returns the offset just after the last grapheme, so `Point::index` is always comparable with it.

`Block` only returns graphemes from its read functions; insertion lives on `Transaction` and returns the position after the insert instead of making the caller add it up:

```rust
// editing/transaction.rs
pub fn insert_text(
    &mut self,
    block: BlockId,
    index: GraphemeOffset,
    text: &str,
) -> Option<GraphemeOffset> {
    let target = self.block_mut(block)?;
    let marks = target.marks_before_offset(index);
    let mut tail = inline::split_off(&mut target.inlines, index);
    let caret = GraphemeOffset::new(len_graphemes(&format!("{}{text}", target.text())));
    target.inlines.push(Inline::Text(InlineText::new(text, marks)));
    target.inlines.append(&mut tail);
    inline::normalize(&mut target.inlines);

    Some(caret)
}
```

An atom is a grapheme too: `Inline::Atom` takes exactly one offset, no matter how long its content is, because in the text that offsets are counted on it is `U+FFFC` (`ATOM_PLACEHOLDER`).

Why not use char for the caret: `👨‍👩‍👧‍👦` is 7 chars, so pressing `←` once from the end of the cluster would put the caret in the middle of the ZWJ sequence; Backspace would then delete one person of the family. With graphemes the whole cluster is one step, and `toggle_mark_at_selection` over it bolds all of it.

## 2. char: the unit marks attach to

`Block` holds `Vec<Inline>`: `Inline::Text(InlineText)` is a `String` + `Marks`, and `Inline::Atom(InlineAtom)` is content with no characters of its own. Editing in the middle of a run does not explode the text into a list of `(char, Marks)`: the block cuts the inline list at a grapheme offset, and the cut down to bytes stays inside `model/text.rs`.

```rust
// editing/inline.rs
pub(super) fn split_off(inlines: &mut Vec<Inline>, index: GraphemeOffset) -> Vec<Inline> {
    // cuts one text inline at a grapheme boundary, returns the tail to the caller
}

pub(super) fn toggle_mark_range(
    inlines: &mut Vec<Inline>,
    range: Range<GraphemeOffset>,
    mark: MarkType,
) {
    let mut tail = split_off(inlines, range.end);
    let mut middle = split_off(inlines, range.start);
    // every char in the text inlines in the middle takes the mark; atoms have no chars and are skipped
    inlines.append(&mut middle);
    inlines.append(&mut tail);
    normalize(inlines);
}
```

Still char, and for a reason: a mark attaches to a code point, so a decomposed `ế` is 3 chars, and turning the mark on for that grapheme means all 3 chars take it. What changed is that there is no intermediate cell list: cutting at grapheme boundaries already guarantees that every char of a grapheme sits in the same run, so changing the run's marks changes the whole grapheme.

An atom has no chars, so it carries no marks and `common_marks` skips it: bolding over `a[atom]b` only changes the marks of `a` and `b`.

## 3. byte: the unit of memory

Rust's `String` stores UTF-8, and its slicing APIs take byte indices. So every insert or remove maps grapheme -> byte before touching the `String`:

```rust
// editing/inline.rs
pub(super) fn remove_range(inlines: &mut Vec<Inline>, range: Range<GraphemeOffset>) {
    let mut tail = split_off(inlines, range.end);
    split_off(inlines, range.start);
    inlines.append(&mut tail);
    normalize(inlines);
}
```

Bytes have nothing to do with a database: it is the _in-memory_ unit, and only `model/text.rs` touches it now, in `split_at_grapheme` and `slice_graphemes` (a wrong byte panics because it cuts through a UTF-8 code point).

## 4. UTF-16: the unit of the drawing engine

Freya uses Skia's `SkParagraph`, an engine written for Flutter, so it addresses text in UTF-16 code units (Dart strings are UTF-16). This is the engine's choice, not Freya's, and it shows in Freya's source: `measured_cursor_rect` accumulates `grapheme.encode_utf16().count()` to build the range for `get_rects_for_range`, while `cursor_index_at_point` returns Skia's `.position`.

Only `view`, `layout` and `input` touch UTF-16, and only to draw, measure or take input:

```rust
// view/block.rs: draws the caret, the highlight and the preedit
let text = block.text();
let caret = state.caret_offset_in(id).map(|offset| grapheme_to_utf16(&text, offset));
let highlights = state.selection_range_in(id).map(|range| {
    (grapheme_to_utf16(&text, range.start), grapheme_to_utf16(&text, range.end))
});

// layout/hit.rs: a click becomes an offset
utf16_to_grapheme(text, inner.paragraph.cursor_index_at_point((x, y)))
```

`text()`, not `text_plain()`: that is the text `SkParagraph` addresses, where every atom is exactly one `U+FFFC`, the same character Freya inserts for an inline child. Using `text_plain()` here would shift every offset as soon as a block has an atom.

`cursor_index_at_point` may return an offset in the middle of a grapheme (between a surrogate pair, or between a letter and a diacritic), so `utf16_to_grapheme` clamps to the start of the grapheme containing that offset; that is why the function exists and is not just a division.

## Rules for new code

The only question to ask: **which layer am I in?**

- Writing in `editing/`, or calling the public API of `Block`/`Editor` → **grapheme**, i.e. `GraphemeOffset`, not `usize`.
- Writing in `Block` or `model/text.rs` → you are _implementing_ unit conversion, working with **char** and **byte**.
- Writing in `view/`, `layout/` or `input/` → convert to **UTF-16** before calling Freya, and use `text()`, not `text_plain()`.
- Writing a display or copy path → `text_plain()`, where an atom shows up as its text.

Signs of a layer leak: `.chars()`, `.len()` on a `String`, or `encode_utf16` appearing **outside** `model/`.

## Appendix: where the numbers come from

Unicode assigns every character a number called a **code point**, written `U+XXXX`. Storage and measurement lengths follow from that number:

| Code point       | UTF-8  | UTF-16                     | Example                                  |
| ---------------- | ------ | -------------------------- | ---------------------------------------- |
| U+0000–U+007F    | 1 byte | 1 unit                     | `a` = U+0061, `Z` = U+005A               |
| U+0080–U+07FF    | 2 bytes | 1 unit                    | `à` = U+00E0, combining acute `◌́` = U+0301 |
| U+0800–U+FFFF    | 3 bytes | 1 unit                    | precomposed `ế` = U+1EBF, ZWJ = U+200D    |
| U+10000–U+10FFFF | 4 bytes | **2 units** (surrogate pair) | `👨` = U+1F468, `🇻` = U+1F1FB          |

A grapheme is not computed from byte length but from **joining rules** (UAX #29): a combining mark next to its base letter belongs to it, ZWJ joins several emoji into one shape, two regional indicators become one flag.

- decomposed `ế` = `e` (1 byte) + `◌̂` (2 bytes) + `◌́` (2 bytes) = **5 bytes**, 3 chars, 3 UTF-16 units, **1 grapheme**.
- `👨‍👩‍👧‍👦` = 4 emoji × (4 bytes, 2 units) + 3 ZWJ × (3 bytes, 1 unit) = **25 bytes**, 7 chars, 11 UTF-16 units, **1 grapheme**.
- `🇻🇳` = 2 regional indicators × (4 bytes, 2 units) = **8 bytes**, 2 chars, 4 UTF-16 units, **1 grapheme**.
- `a` = 1 byte, 1 char, 1 unit, 1 grapheme.

No need to count by hand: `"ế".len()` (bytes), `"ế".chars().count()` (chars), `"ế".encode_utf16().count()` (UTF-16), `"ế".graphemes(true).count()` (graphemes; needs `use unicode_segmentation::UnicodeSegmentation`).
