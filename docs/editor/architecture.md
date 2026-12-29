# The six layers

| Layer      | May use                                      | Responsibility                                                        | Must not know                                         |
| ---------- | -------------------------------------------- | --------------------------------------------------------------------- | ----------------------------------------------------- |
| `model/`   | no layer (the bottom)                        | what text is, the block kinds and their attributes, and data invariants | no caret, no Freya                                    |
| `editing/` | `model`                                      | user intent: selection, preedit, schema of the block kinds, transaction and dirty normalization | must not import `layout`, `input`, `plugin` or `view` |
| `layout/`  | `editing`, `model`, Freya paragraph types    | measured paragraph geometry: line boxes, caret targets, hit testing   | must not import `input`, `plugin` or `view`           |
| `input/`   | `layout`, `editing`, `model`                 | turns input into commands: the key table, typed-character rule dispatch and pointer routing | must not import `plugin` or `view`                    |
| `plugin/`  | `input`, `editing`, `model`                  | the plugin contract: block and atom elements, schema rules, keys, text rules, overlays | must not import `view`                                |
| `view/`    | `plugin`, `layout`, `input`, `editing`, `model` | builds Freya elements and draws, keeps the ledger of measured paragraphs | does not edit the document, does not change units outside drawing |

Six rules, checked by `bun run check` (`scripts/check-source.ts`) rather than promised:

- `model` must not name `crate::editing`, `crate::layout`, `crate::input`, `crate::plugin` or `crate::view`.
- `editing` must not name `crate::layout`, `crate::input`, `crate::plugin` or `crate::view`.
- `layout` must not name `crate::input`, `crate::plugin` or `crate::view`, and must not call `.document()`: it only uses read methods of `Editor`.
- `input` must not name `crate::plugin` or `crate::view`, and must not call `.document()`: it uses read methods and session-state mutators of `Editor`, and opens a `Transaction` around each command that changes the document.
- `plugin` must not name `crate::view`.
- `view` must not name `Document`; it receives `Editor` from the app, reads data and updates session state through it, and opens a `Transaction` only for document edits.

The rules apply to production code only, not to `#[cfg(test)]` modules: `view` tests need to build a document to get fixtures.

The workspace is split by plugin: `crates/editor` holds the six layers and the `Plugin`, `BlockPlugin`, `AtomPlugin` traits; each plugin is a crate in `crates/plugins`; `crates/toolbar` is the button bar; `crates/app` wires the registry, initialises the theme and opens the window. A plugin only goes through the public API of `editor`, so a new block kind or atom kind touches no layer.

## Data and the mutable session: who owns what

| Layer | Owns | May do | Does not know |
| --- | --- | --- | --- |
| `Block` | id, the content of one block: inlines, kind, attrs | read functions and constructors | selection, schema, other blocks |
| `Document` | the block tree, order | read functions and constructors | selection, schema, focus |
| `Editor` | Document + selection + schema + preedit + focus requests | read functions, session-state mutators (`place_caret`, `select_all`, `scroll_to_block`, `set_preedit`, `set_dragging`, `refocus_at_selection`) and `transaction()` | layout, elements |
| `Transaction` | a borrow of one `Editor` plus the dirty blocks | commands that change `Document`; marks dirty blocks and normalizes them when dropped | layout, elements |

Three rules:

1. `Block` and `Document` have no public mutators. `Editor` changes only session state; every change to `Document` goes through `Transaction`. `Transaction`'s `Deref` gives read access to the borrowed `Editor`, and it normalizes the blocks marked dirty in `Drop`. The public surface of `model` is data types, read functions and constructors.
2. A document command that reads the selection carries the `_at_selection` suffix (`toggle_mark_at_selection`, `set_block_kind_at_selection`); a command that takes an explicit position has no suffix (`toggle_mark(block, range, mark)`, `set_block_attrs(block, attrs)`). An explicit command does not move the selection: it returns the position after the edit, and the caller calls `place_caret` if the caret should follow.
3. `layout` only calls read methods of `Editor`; `input`, `view` and plugins call read methods and session-state mutators of `Editor`, and open a `Transaction` only when they change the document. The checker blocks `.document()` in `layout` and `input`.

Three flows cross the six layers, drawn as sequence diagrams for readability.

## 1. One key press

```mermaid
sequenceDiagram
    autonumber
    actor User as User
    participant View as BlockView
    participant Ed as Editor
    participant Tx as Transaction
    participant Doc as Document and Block
    participant Skia as Freya / Skia

    User->>View: types a character
    View->>Ed: input::handle_key(&mut editor)
    Ed->>Ed: open transaction for a document command
    Ed-->>Tx: borrows the editor
    Tx->>Doc: insert_text at a grapheme offset
    Doc->>Doc: maps to bytes to insert, to chars to attach Marks
    Doc-->>Tx: the new offset after the insert
    Tx->>Tx: drop normalizes dirty blocks
    Tx-->>Ed: state changed, seq increased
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
    participant Tx as Transaction
    participant Layout as layout

    User->>View: presses the mouse inside a block
    View->>Layout: layout::caret_offset_in_paragraph(holder, x, y)
    Layout->>Skia: cursor_index_at_point(x, y)
    Skia-->>Layout: a UTF-16 offset
    Layout->>Text: utf16_to_grapheme
    Text-->>Layout: a grapheme offset
    Layout-->>View: a grapheme offset
    View->>Ed: write().place_caret(Point, extend)
    Ed->>Ed: clamped: clamps the index to len_graphemes
    Ed-->>View: the new selection, the preedit cleared
```

Every arrow carries exactly one unit, and only `view`, `layout` and `input` convert units: see [char-unit.md](char-unit.md). The three layers of operations inside those flows (primitive, command, routing): see [operations.md](operations.md).
