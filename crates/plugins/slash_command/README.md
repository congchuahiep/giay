# slash_command

A slash-command plugin for the editor. The plugin opens a menu at the caret when the current block contains a `/query`, filters the registered items by title with case-insensitive fuzzy matching, and runs the chosen item's action.

## Concepts

| Concept | Role |
| --- | --- |
| `SlashCommand` | A `Plugin` stored in the editor `Registry` alongside `Mention`, `Code` and the block plugins. It owns the registered items, draws `SlashMenu` through `Plugin::overlay`, and handles the menu keys. |
| `SlashItem` | One command registered in `SlashCommand`: its `title`, `description`, optional `shortcut` shown beside the title, `icon: Element` and `action: SlashAction`. |
| `SlashAction` | What the item does: `CreateBlock { kind, attrs }` creates a block or turns the current default empty block into it, and `Run(fn(&mut Editor))` runs an app or plugin action. |
| `SlashMenu` | The overlay component that lists the matching `SlashItem` values at the caret while `SlashCommand` is open. |

## Registration

`SlashCommand` is a plugin, so registration happens through its builder and the normal editor `Registry`:

```rust
let slash = SlashCommand::new()
    .with_item(SlashItem::create_block(
        "Text",
        "Plain text block",
        icon,
        block_paragraph::KIND,
        BlockAttrs::default(),
    ))
    .with_item(SlashItem::action(
        "Duplicate",
        "Duplicate the current block",
        icon,
        duplicate_block,
    ));

let registry = Registry::new(vec![Box::new(TextBlock), Box::new(slash)]);
```

The application builds the items and their `SvgViewer` icons. The plugin owns the menu behaviour and does not depend on any icon crate.
