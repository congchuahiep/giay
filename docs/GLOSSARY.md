# Glossary

The concepts of the project.

## Editor

- **Caret** - The user's text cursor, used to move and to select text.

- **Selection** - The cursor's state, made of `anchor` and `focus`.
    - **`anchor` / `focus`** - `anchor` is where the drag started; `focus` is where the blinking cursor is.
    - **Highlight** - The cursor selects a region of text, so `focus` != `anchor`.
    - **Collapse** - The cursor sits at one position with no region selected (the opposite of a highlight), so `focus` == `anchor`.

- **Block selection** - A void block selected as a whole while its point lies in an expanded selection. It draws a fill over the block instead of per-character text highlights. Text blocks keep per-character highlights even when their whole text is selected.

- **Focus ring** - The outline around the void block holding `Selection.focus`, because a void block has no text caret to show where focus is. A collapsed caret on a void block draws only the focus ring; a void block inside an expanded selection but not holding `focus` draws only the selection fill.

- **Block** - A unit of the document, with kinds such as text, heading, code or image. A block that holds text holds a list of inlines.

- **Id** - `BlockId` is the UUID v7 created with the block and never changes during its life. It does not order blocks; the order is the position in the tree.

- **BlockType** - The name of a block kind, for example `paragraph`, `heading`, `list`. It is a string, not an enum, so adding a kind does not touch `model`; `Document` never compares kind names, `view` compares them to pick a style.

- **Container** - A kind whose `BlockRule::children` is `ChildrenRule::Any` or `ChildrenRule::Single(BlockType)`. Children live in `Block::children`, and the order on screen is the order in the tree. `Any` holds any number of child blocks and `Tab` can move sibling blocks into it; `Single` always holds exactly one child of the named kind in a fixed slot, which cannot be indented into or outdented. `Transaction` normalization moves children out after a block whose rule is `ChildrenRule::None` and adds a missing child for a `Single` slot.

- **Path** - A block's position in the tree: one child index per level, for example `[0, 0]` is the first child of the first root block. Two paths compare in document order, because a parent's path comes before its children's.

- **Attributes** - Per-block data defined by the block kind, stored in `BlockAttrs` with three value shapes: flag, number and string. A heading keeps `level`, a list keeps `ordered`. Keys belong to the kind, so a new kind adds keys without touching `model`.

- **Verbatim** - A kind that stores raw text: every character in the block is data, not structure. Code, math, mermaid, terminal output, YAML frontmatter and verse are verbatim. `BlockRule::is_verbatim` holds the property, so `Schema` answers "does this block accept inline atoms": a verbatim block does not, because an `@` there is just a character. The plain-text paste rule (see [editor/clipboard.md](editor/clipboard.md)) uses the same property to avoid splitting a verbatim block on an empty line.

- **Schema** - The rule table for each block kind: the child rule, whether Enter keeps the kind, whether the block is verbatim and whether it is void. It is data in `model`; `Editor` holds it, so `editing` never matches on kind names.

- **Block plugin** - The part of a block kind that lives outside `editor`: the element the block renders as (`BlockPlugin::render`, wrapping the paragraph the editor already attached the caret, the selection and the handlers to), the kind's `Schema` rule (`BlockPlugin::rule`) and its own keys (`BlockPlugin::on_key`). One crate per kind in `crates/plugins`; the `Registry` in the `plugin` layer holds the list and looks up by `BlockType`; a kind without a plugin is drawn as plain text.

- **Atom plugin** - The part of an inline atom kind that lives outside `editor`: the element the atom renders as (`AtomPlugin::render`) and the `AtomType` it accepts. An atom plugin is also a `Plugin`, so one plugin can provide an atom, handle keys and draw its own overlay (mention does all three).

- **Toolbar** - The `crates/toolbar` crate, the button bar above the block list. It knows concrete block kinds to place buttons; the `editor` layer knows no kind.

- **Key plugin** - The `KeyPlugin` trait in `input` that lets the plugin of the caret block handle keys before the default table; when the plugin returns `false`, the key falls through to the table. The trait lives in `input` because `input` may not import upper layers, while the `plugin` layer can implement it.

- **Inline** - An element of a block: either `Inline::Text` (a `Run`) or `Inline::Atom`. A block holds `Vec<Inline>` in display order.

- **Run** - A stretch of text in the model with its marks; a block is many runs, and two adjacent runs never share marks. In code, a run is `InlineText`.

- **Atom** - Inline content with no characters of its own: mention, inline equation, footnote. An atom takes exactly one grapheme offset; in `text` it is `U+FFFC`, in `text_plain` it is the text the reader sees. In code, an atom is `InlineAtom`.
    - **Span** - A stretch of text with a fixed style (weight, slant, colour, underline) that `paragraph()` draws. An `InlineText` turns into a `Span` through `run_span`.

    - **Mark** - Inline formatting for a run: **bold**, _italic_, <ins>underline</ins>, ...

- **Document** - The data structure that holds the blocks; the single source of data for one edit.

- **Preedit** - The string an IME is composing (when typing Telex, the IME hands draft text to the app); it lives only in `Editor::preedit` and **never** enters `Document`.

- **Editor** - The single source of truth for an editing session: the document, one selection, the preedit and the focus request flag. There is no per-block selection; each `BlockView` projects the one selection onto its own block. Its public API reads state and mutates session state (`place_caret`, `select_all`, `scroll_to_block`, `set_preedit`, `set_dragging`); document edits go through `Editor::transaction`.

- **Transaction** - A guarded mutable borrow of one `Editor` for document edits. It owns the set of dirty block ids, exposes the commands that change `Document` and normalizes the dirty parts of the tree in `Drop`. Opening a transaction is the only way to change the document.

- **Byte / char / grapheme / UTF-16 code unit** - Four ways to count a string; see [editor/char-unit.md](editor/char-unit.md).

- **Layer architecture** - `model` / `editing` / `layout` / `input` / `plugin` / `view` and the data flow between them; see [editor/architecture.md](editor/architecture.md).

- **Primitive** - A data-editing function with all its parameters, reading neither the selection nor the keys, mutating only its own argument and returning a meaningful result; for example `Transaction::split_block(block, at, kind, attrs) -> Option<BlockId>` and `Transaction::replace_range_with_atom(block, range, atom) -> Option<GraphemeOffset>`. Slate equivalent: no separate layer, because Slate's `Transforms` both reads the selection and edits the node.

- **Command** - A method that expresses a user intent; session-state commands live on `Editor`, document commands on `Transaction`. It reads `selection`/`preedit`, composes primitives and may change session state such as `preedit` or `focus_request`; for example `Transaction::toggle_mark_at_selection(mark)` or `Editor::place_caret(point, false)`. Slate equivalent: `Transforms`; ProseMirror equivalent: command.

- **Routing** - The key-to-command table in `handle_key`, with no logic; one arm calls exactly one command. ProseMirror equivalent: `keymap`.

- **Three layers of operations** - primitive / command / routing, and how to pick a layer when adding behaviour; see [editor/operations.md](editor/operations.md).

## Freya
