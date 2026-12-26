# Clipboard: four formats, one priority order

One copy writes several formats at once. One paste reads them in the priority order below; the first format that can be read and parsed wins:

1. **JSON**, the app's own schema.
2. **HTML**.
3. **Markdown**.
4. **Plain text**.

That order is a contract, not an implementation detail: it decides what counts as "the fullest" form when several sources are present.

> Status: JSON inside HTML, HTML and plain text exist, together with an HTML parser for the common tags. Markdown and a dedicated MIME slot do not exist yet.

## Freya's limits today

`freya_core::data_transfer::DataFormat` is a closed enum:

```rust
pub enum DataFormat {
    Files, Text, Html, Rtf, Image, Audio,
}
```

Each variant maps to a winit `TypeHint`, and `TypeHint` is a closed enum with exactly those six variants. There is no custom MIME, no `text/markdown`. Reading a format that is absent makes `Clipboard::get` return `Err(UnsupportedFormat)` immediately, with no timeout, so reading formats in sequence is cheap.

Consequence: today there are only **two text slots**, `text/html` and `text/plain`. JSON and Markdown have no slot of their own.

| | Today | When Freya opens custom MIME |
| --- | --- | --- |
| Copy writes | `text/html` = markup + JSON in an attribute; `text/plain` = plain text | adds a JSON slot and a `text/markdown` slot |
| Paste reads | JSON inside HTML, then HTML, then plain text | JSON, then HTML, then Markdown, then plain text |

When a dedicated MIME exists, `text/html` **is still written**, because it serves paste into Word, Notion and browsers. JSON moves to its own slot instead of replacing HTML.

## JSON is canonical, HTML is the envelope

The document format is JSON, used for three jobs: storing in the database, moving losslessly through the clipboard, and importing/exporting files. HTML is only a carrier:

```html
<div data-wysiwyg="{\"v\":1,\"blocks\":[...]}">
  <h1>...</h1>
  <p>...</p>
</div>
```

Dropping JSON from the HTML would make an internal paste lose a code block's `lang`, a checklist's checked state and the marks. That is why JSON sits inside the HTML from the start, not only once a MIME slot exists.

### Envelope shape

```json
{
  "v": 1,
  "blocks": [
    {
      "id": "3f8a1c",
      "kind": "code",
      "attrs": { "lang": "rust" },
      "content": [
        { "text": "fn main() {}", "marks": [] },
        { "text": "ngon", "marks": [{ "type": "bold" }] }
      ]
    }
  ]
}
```

Five conventions:

- `attrs` are **native**: `bool`, `number`, `string`, exactly the three shapes of `AttrValue`.
- `marks` is an array of objects with a `type`, so that later `link` can carry an `href` and `color` can carry a value.
- `content` is an array of items, with an `atom` branch reserved for inline nodes (mention, inline equation). The current version only writes and reads `text` items; on `atom` it rejects the whole envelope so the caller falls back to a lower format.
- `v` is the version. An unknown version is rejected, never guessed.
- `children` is an array of child blocks, with the same shape as one element of `blocks`. A block with no children drops the key, and on read a missing key means no children.

`id` is on the wire, but a paste must **create new ids**: copying and pasting inside the same document would reuse an id.

### Codec separate from the carrier

Four independent functions, none of which knows about the clipboard:

```rust
Document -> String              // json
&str     -> Result<Document>    // json
Document -> String              // html, markup + an attribute holding json
Document -> String              // plain text, a blank line between blocks
```

The carrier is only where the string goes. Today `TransferData::text(html).with(DataFormat::Html, ...)`; later a JSON slot is added. The codec is written once and lives for both the database and the clipboard.

## Block boundaries when reading plain text

Plain text has no structure, so the rule has to come from the text itself:

- a single `\n` is a **soft break inside the same block**;
- an empty line, i.e. `\n\n`, is a **new block**.

Symmetrically, copying joins blocks with `\n\n`. Joining with a single `\n` would make two paragraphs paste back as one block.

The only exception is a **verbatim** block, a block that stores source text such as code, math, mermaid, terminal output, YAML frontmatter or verse. For those kinds `\n\n` is data, not structure, so the whole text is inserted into the block as is, with no split. `BlockRule::is_verbatim` holds that property; it says nothing about how the block is drawn.

At the Markdown level the rule is not needed: a three-backtick fence is already a clear boundary, and the parser keeps the fenced content as one block.

## Markdown

Reading Markdown needs no MIME, because it is a way of interpreting a `text/plain` string; but writing Markdown to its own slot needs `text/markdown`. Therefore:

- **Today**: no guessing. Text with `# `, `- ` or `> ` pasted from another app becomes raw text. Guessing from content would turn an ordinary sentence starting with `- ` into a list.
- **Later**: read `text/markdown` before `text/plain` instead of guessing.

## Not done yet

- The JSON slot and `text/markdown` (waiting for Freya to open up `DataFormat`).
- A complete HTML parser: today it only reads `h1`-`h6`, `p`, `div`, `blockquote`, `aside`, `figure`, `figcaption`, `img`, `hr`, `nav`, `li`, `pre`, `br`, `strong`/`b`, `em`/`i`, `code`, `s`/`del`. Only `blockquote`, `aside` and `figure` nest: a block element opened inside one becomes a child block, while opening one inside another block element closes that element, so `<div><p>a</p></div>` still produces two blocks as before. An `img` inside a `figure` contributes its attributes to the figure and is not a child block.
- A Markdown parser and writer.
