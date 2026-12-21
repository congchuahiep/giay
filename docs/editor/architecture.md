# The six layers

| Layer      | May use                                      | Responsibility                                                        | Must not know                                         |
| ---------- | -------------------------------------------- | --------------------------------------------------------------------- | ----------------------------------------------------- |
| `model/`   | no layer (the bottom)                        | what text is, the block kinds and their attributes, and data invariants | no caret, no Freya                                    |
| `editing/` | `model`                                      | user intent: selection, preedit, schema of the block kinds            | must not import `layout`, `input`, `plugin` or `view` |
| `layout/`  | `editing`, `model`, Freya paragraph types    | measured paragraph geometry: line boxes, caret targets, hit testing   | must not import `input`, `plugin` or `view`           |
| `input/`   | `layout`, `editing`, `model`                 | turns input into commands: the key table and pointer routing          | must not import `plugin` or `view`                    |
| `plugin/`  | `input`, `editing`, `model`                  | the plugin contract: block and atom elements, schema rules, keys, overlays | must not import `view`                              |
| `view/`    | `plugin`, `layout`, `input`, `editing`, `model` | builds Freya elements and draws, keeps the ledger of measured paragraphs | does not edit the document, does not change units outside drawing |

Six rules, checked by `bun run check` (`scripts/check-source.ts`) rather than promised:

- `model` must not name `crate::editing`, `crate::layout`, `crate::input`, `crate::plugin` or `crate::view`.
- `editing` must not name `crate::layout`, `crate::input`, `crate::plugin` or `crate::view`.
- `layout` must not name `crate::input`, `crate::plugin` or `crate::view`, and must not call `.document()`: it only uses methods of `Editor`.
- `input` must not name `crate::plugin` or `crate::view`, and must not call `.document()`: it only uses methods of `Editor`.
- `plugin` must not name `crate::view`.
- `view` must not name `Document`; it receives `Editor` from the app, reads data through it and edits nothing.

The rules apply to production code only, not to `#[cfg(test)]` modules: `view` tests need to build a document to get fixtures.

The workspace is split by plugin: `crates/editor` holds the six layers and the `Plugin`, `BlockPlugin`, `AtomPlugin` traits; each plugin is a crate in `crates/plugins`; `crates/toolbar` is the button bar; `crates/app` wires the registry, initialises the theme and opens the window. A plugin only goes through the public API of `editor`, so a new block kind or atom kind touches no layer.

## Three data layers: who owns what

| Layer | Owns | May do | Does not know |
| --- | --- | --- | --- |
| `Block` | id, the content of one block: inlines, kind, attrs | read functions and constructors | selection, schema, other blocks |
| `Document` | the block tree, order | read functions and constructors | selection, schema, focus |
| `Editor` | Document + selection + schema + preedit + focus | commands, both selection-based and explicit-target; holds every edit algorithm | layout, elements |

Three rules:

1. `Block` and `Document` have no mutators. Their fields are `pub(crate)`, so only code in the crate can touch them, and only `Editor` does. The public surface of `model` is data types, read functions and constructors.
2. A command that reads the selection carries the `_at_selection` suffix (`toggle_mark_at_selection`, `set_block_kind_at_selection`); a command that takes an explicit position has no suffix (`toggle_mark(block, range, mark)`, `set_block_attrs(block, attrs)`). An explicit command does not move the selection: it returns the position after the edit, and the caller calls `place_caret` if the caret should follow.
3. `layout` and `input` only call `Editor` (the checker blocks `.document()`). `view` and plugins only read, so reading through `.document()` is allowed.

Three flows cross the six layers, drawn as sequence diagrams for readability.

## 1. One key press

```mermaid
sequenceDiagram
    autonumber
    actor User as User
    participant Ed as Editor
    participant Doc as Document and Block
    participant View as BlockView
    participant Skia as Freya / Skia

    User->>Ed: types a character
    Ed->>Ed: place_caret clamps the offset to graphemes
    Ed->>Doc: insert_text at a grapheme offset
    Doc->>Doc: maps to bytes to insert, to chars to attach Marks
    Doc-->>Ed: the new offset after the insert
    Ed-->>View: state changed, seq increased
    View->>View: grapheme_to_utf16 for the caret and the highlight
    View->>Skia: paragraph() with UTF-16 offsets
    Skia-->>User: a new frame
```

## 2. One frame is drawn

```mermaid
sequenceDiagram
    autonumber
    participant Root as Editor
    participant View as BlockView
    participant Ed as Editor
    participant Doc as Document and Block
    participant Text as model/text.rs
    participant Skia as Freya / Skia

    Root->>View: one BlockView per block
    View->>Ed: read(), takes its own block
    Ed-->>View: caret_offset_in, selection_range_in, preedit_in
    View->>Doc: text and inlines
    Doc-->>View: text and the Inline of each item
    View->>Text: grapheme_to_utf16
    Text-->>View: UTF-16 offsets
    View->>Skia: paragraph() with the holder
    Skia-->>View: the measured SkParagraph, stored in the holder
    View-->>Root: the element
```

## 3. One click

```mermaid
sequenceDiagram
    autonumber
    actor User as User
    participant View as BlockView
    participant Skia as Freya / Skia
    participant Text as model/text.rs
    participant Ed as Editor
    participant Layout as layout

    User->>View: presses the mouse inside a block
    View->>Layout: layout::hit_test(holder, x, y)
    Layout->>Skia: cursor_index_at_point(x, y)
    Skia-->>Layout: a UTF-16 offset
    Layout->>Text: utf16_to_grapheme
    Text-->>Layout: a grapheme offset
    Layout-->>View: a grapheme offset
    View->>Ed: write() then place_caret(Point, extend)
    Ed->>Ed: clamped: clamps the index to len_graphemes
    Ed-->>View: the new selection, the preedit cleared
```

Every arrow carries exactly one unit, and only `view`, `layout` and `input` convert units: see [char-unit.md](char-unit.md). The three layers of operations inside those flows (primitive, command, routing): see [operations.md](operations.md).
