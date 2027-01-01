# ui_behaviours

Interaction behaviors for Freya components.

Instead of a finished component, `ui_behaviours` gives you the pieces that make up a control: a popup that opens, measures, and places itself; a listbox that tracks the highlighted item; a gridbox that tracks the highlighted cell in a two-dimensional grid; a selection that remembers the chosen value; a binding that reports value changes; and a scroll viewport that offsets its content on the mouse wheel and draws its own scrollbar. Combine only the pieces a component needs.

See `DECISIONS.md` for settled decisions and open work.

| Behavior | Piece |
| --- | --- |
| `use_popup` | Opens and closes a floating panel, measures its trigger, and places the panel inside a viewport. |
| `use_listbox` | Tracks the highlighted item and moves it with ArrowUp, ArrowDown, Home, End, PageUp and PageDown. Arrow keys wrap; Home/End move to the edges and PageUp/PageDown move by `with_page_size(rows)` without wrapping. `attach(element)` wires the keys to an element; `handle_key` handles one forwarded key. |
| `use_gridbox` | Tracks the highlighted cell in a grid with a given column count and moves it with the four arrow keys. Left and right wrap; up and down stay in the same column when the next row has no such cell. `attach(element)` wires the arrows to an element; `handle_key` handles one forwarded key. |
| `use_hover` | Tracks whether the pointer is over an attached element. `attach(element)` wires pointer enter and leave; `is_hovered()` reads the state. |
| `use_selection` | Chooses one value and remembers it over a binding. |
| `use_binding` | Holds a value and reports changes through a callback. |
| `use_scroll` | Clips a vertical viewport, scrolls its content with the mouse wheel or touchpad (tunable with `with_speed` and `with_touchpad_speed`), clamps the offset at both ends, consumes the wheel at those ends so outer viewports stay still, reveals an area with `scroll_to`, `scroll_by`, and `reveal`, and includes a styled vertical scrollbar with thumb drag, track presses, auto-hide in seconds (`with_auto_hide`), and overlay or fixed reserved gutter placement (`with_scrollbar_placement`). |
| `use_scroll_reveal` | Reveals an attached element when it becomes active, such as the highlighted row of a listbox. |
| `use_scroll_reveal_when` | Reveals an area computed by the component when a trigger key changes, waiting for layout when the area is not measured yet. |

The behaviors are `use_*` builders called from `render`. They keep state and decisions; the component builds the elements and attaches events, sizes, positions, and layers. Attaching behaviors to one element can be chained in element-first order with `AttachExt`: `rect().attach(hover).attach(listbox).attach(reveal)`. `Hover`, `Listbox`, `Gridbox`, `ScrollReveal` and `Popup` (as the trigger area) implement `AttachBehavior`; the older `behavior.attach(element)` methods remain available.

A popup starts closed with outside dismissal enabled, no backdrop, scroll lock or focus capture, and a 6-pixel gap with an 8-pixel bounds edge inset. `with_dismiss_outside(false)` keeps it open when a pointer press falls outside the trigger and panel without blocking the element behind it. `with_backdrop(color)` adds a blocking full-window backdrop in the given color whenever the popup is open, and `with_backdrop(None)` removes it; the panel helper mounts it automatically. The backdrop only blocks pointer presses and wheel events. `with_lock_scroll(true)` blocks wheel events from scrolling content behind an open popup without a backdrop; it defaults to false. A backdrop always blocks wheel events. `with_gap` sets the space to the trigger and `with_edge` keeps the panel away from the bounds edges. `with_anchor(area)` anchors the panel to an explicit window-space area, such as a caret rect, instead of a trigger element; the explicit anchor takes precedence over `trigger`. `with_align(PopupAlign::Start | Center | End)` chooses whether the panel lines up with the trigger's left edge, is centered under it, or lines up with its right edge; the default is `Start`, and the panel is still clamped inside the bounds with the edge inset.

A popup leaves keyboard focus where it is by default. `with_focus()` returns a copy whose panel is focusable and auto-focused on open, consumes key events, closes on Escape, and returns focus to the node focused before opening when closed. `with_return_focus(target)` replaces that return target. Child elements that auto-focus, such as an input, keep the focus inside the panel. Mention and icon picker style popups stay non-focusing when `with_focus()` is not set.

`Listbox::attach(element)` and `Gridbox::attach(element)` attach a key-down listener that moves the highlight and consumes handled keys. Existing key-down handlers on the element run first. Inside a focused popup panel, attaching the behavior to the panel gives keyboard navigation without a key handler on the component. When a popup does not take focus and a plugin receives keys before the editor handles them, `Listbox::handle_key(key, modifiers)` and `Gridbox::handle_key(key, modifiers)` perform the same navigation for one forwarded key. `Listbox::with_page_size(rows)` returns a copy whose PageUp and PageDown move by `rows` items.

`use_scroll` attaches to two elements: `scroll.viewport` to the clipping viewport and `scroll.content` to its content. The viewport records its area, scrolls on the wheel, and exposes its offset through `a11y_builder`; the content records its natural height and shifts by the current offset, so the pair works for a full page or a capped popup list. Native accessibility focus scrolling is not enabled, so components reveal targets explicitly with `scroll.reveal(area, options)` or through the reveal hooks. `RevealOptions` sets the padding kept clear of the viewport edges, the alignment of a target that fits (`RevealAlign::Nearest` moves the least distance, `RevealAlign::Start` puts the target top at the top padding and clamps at the scroll range), and an `Oversize` policy for a target taller than the usable viewport: `AlignEnd` keeps its bottom edge in view, while `KeepStart` keeps its top edge in view. `scroll_to` and `scroll_by` clamp to the scrollable range.

`use_scroll_reveal(scroll, active, options)` returns a handle with `attach(element)` for targets that are the element itself. `use_scroll_reveal_when(scroll, trigger, area, options)` evaluates `area` after layout for targets calculated by the caller, and the handle's `refresh()` re-evaluates it when a sized report arrives. Both share one pending state so a trigger that arrives before layout reveals once when the area becomes available. Repeated renders with the same trigger do not reveal again.

`Scroll::with_speed` multiplies every wheel delta; the default is `1`. Touchpad pixel deltas use an additional `0.5` speed by default because Freya's winit layer doubles pixel deltas, so touchpad scrolling matches raw pixels while mouse wheel steps stay unchanged. `Scroll::with_touchpad_speed` replaces that touchpad factor.

`use_scroll` builds a vertical scrollbar directly into `scroll.viewport`, so there is no separate scrollbar behavior or element assembly at the call site. The scrollbar follows Freya's scrollbar geometry: `3px` margin, `50px` minimum viewport and minimum thumb, proportional thumb length, and normalized offset. A primary press on the track places the thumb at the pointer position before dragging; dragging maps pointer movement through the scrollable range and thumb travel, and releasing anywhere in the window ends it. Hovering or dragging the scrollbar, moving the pointer over the viewport, turning the wheel, or changing the offset resets its idle timer. `Scroll::with_auto_hide(seconds)` sets the idle time; the default is `0.8` seconds and `0` or a negative value disables auto-hide, keeping the scrollbar visible while the content overflows. `Scroll::with_scrollbar_placement` chooses between `ScrollbarPlacement::Overlay`, which draws over the content by default, and `ScrollbarPlacement::Reserved`, which always reserves a fixed right gutter wide enough for the scrollbar even when the bar is hidden or the content fits. `Scroll::with_scrollbar_track(false)` hides the thin track line while keeping the thumb and drag target, and `Scroll::with_scrollbar_flush(true)` draws the scrollbar flush against the right edge instead of keeping its default inset. The default style uses the secondary text color of the current Freya theme when a theme context exists, with a neutral translucent fallback; styling is internal to the behavior rather than assembled by the caller.

## User Picker

A user picker is a trigger, a list of people, and a chosen person. Four behaviors cover it.

```rust
fn UserPicker(on_change: EventHandler<Option<Person>>) -> impl IntoElement {
    // The four pieces. Styling is omitted for brevity.
    let binding = use_binding(None::<Person>, move |value| on_change.call(value));
    let selection = use_selection(binding);
    let popup = use_popup().with_focus();
    let listbox = use_listbox(PEOPLE.len());

    // Arrows and Escape are handled by the focused popup and listbox.
    let on_confirm = {
        let selection = selection.clone();
        move |event: Event<KeyboardEventData>| {
            if event.key != Key::Named(NamedKey::Enter) || !event.modifiers.is_empty() {
                return;
            }
            let Some(person) = listbox.highlighted().and_then(|index| PEOPLE.get(index)) else {
                return;
            };
            event.prevent_default();
            selection.select(person.clone());
            popup.close();
        }
    };

    let bounds = Popup::window_bounds(*Platform::get().current_window().root_size.read());
    let selected = selection.value();
    let highlighted = listbox.highlighted();

    let trigger = popup
        .trigger(rect().on_press(move |_| {
            if popup.is_open() {
                popup.close();
            } else {
                popup.open();
            }
        }))
        .child(selected.as_ref().map_or("Pick a person", |person| person.name));

    rect().expanded().child(trigger).maybe_child(popup.panel(
        listbox.attach(
            rect()
                .on_key_down(on_confirm)
                .children(PEOPLE.iter().enumerate().map(|(index, person)| {
                    let on_item_press = {
                        let person = person.clone();
                        let selection = selection.clone();
                        move |_: Event<PressEventData>| {
                            selection.select(person.clone());
                            popup.close();
                        }
                    };

                    rect()
                        .on_press(on_item_press)
                        .background(if highlighted == Some(index) {
                            Color::from_rgb(232, 240, 254)
                        } else {
                            Color::TRANSPARENT
                        })
                        .child(person.name)
                        .maybe_child((selected.as_ref() == Some(person)).then_some("✓"))
                })),
        ),
        bounds,
    ))
}
```

`use_popup` decides whether the panel is open, where it goes, and where keyboard focus lives while it is open. `use_listbox` owns the arrow-key highlight and attaches it to the panel, `use_selection` stores the chosen person in the binding, and the binding reports the change to the parent. The trigger, panel, and items are ordinary Freya elements, so the component keeps full control of its look.
