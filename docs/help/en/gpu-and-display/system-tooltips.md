# The bubbles of help of the system

A bubble of help is a short text over a control, shown while the pointer rests on it. The module
`system_ui` asks the system to draw it.

| System | Who draws the bubbles (`path` of `system_ui.tooltip.list`) |
|--------|------------------------------------------------------------|
| macOS | `system` |
| Windows | `blocked`: it has some, the engine does not ask them yet; your interface draws its own |
| Linux and the others | `interface`: the system has none, your interface draws its own |

Where the answer is not `system`, `system_ui.tooltip.set` refuses with `system_ui.unavailable`, and
its message says which of the two reasons. To draw a bubble yourself, raise a surface with `passes_pointer`: [lists and bubbles over a
window](system-popups.md).

## Ask one

```text
t3dd call system_ui.tooltip.set --args '{"window":"0v1","rect_px":[40,80,120,24],"text":"Save the level"}'
```

| Field | Meaning |
|-------|---------|
| `window` | the window, as `window.list` writes it |
| `rect_px` | the part of the window it belongs to: left, top, width, height, in pixels from the top left corner of the inside of the window |
| `text` | what it says, already in the language of the person |

The system chooses its place, its look and its delay: about a second and a half on macOS. No setting of the
engine changes them.

A window has one bubble at most. Asking another replaces the one before. Other words for the same part
change where they show.

## What takes it back

| Cause | It comes back |
|-------|---------------|
| the pointer leaves its part | as the pointer comes back |
| a press, the wheel or a key | once the pointer has left the part, then comes back |
| `system_ui.tooltip.clear`, or `clear_tip` | no |
| its window closes, or the module stops | no |

## From Rust

```rust,ignore
let Some(ui) = system_ui(world) else { return };              // the module is absent or off
if ui.tips_available() {
    ui.set_tip(window, button_px, "Save the level")?;         // from any thread, at each turn if you like
}
ui.clear_tip(window);
```

The same bubble asked again does nothing. With no bubble asked, the module asks nothing of the system.

## Commands

| Command | Effect |
|---------|--------|
| `system_ui.tooltip.set` | asks the bubble of a part of a window; `had` says whether the window had one |
| `system_ui.tooltip.clear` | takes it back at once |
| `system_ui.tooltip.list` | who draws the bubbles, and each one asked: window, part, text, `state` |
| `system_ui.status` | `tooltip`, who draws them; `tooltips`, how many are asked |

| `state` | Meaning |
|---------|---------|
| `waiting` | the pointer is elsewhere |
| `given` | the system has it, and shows it after its delay |
| `put_away` | put away by a press, the wheel or a key |
| `refused` | the system did not take it: the window is none of its own |

| Error | Cause |
|-------|-------|
| `system_ui.tooltip.invalid` | the part is empty or no rectangle; the text is empty or longer than 4096 bytes |
| `system_ui.unavailable` | the engine asks no bubble of this system, or the module is off |

## In the editor

`editor.tooltip.host` chooses who draws the bubbles: `system`, the default on macOS, or `own`, the default
elsewhere. Choose `own` to set the delay (`controls.look.tooltip_delay_ms`) and to have the look of the
editor. The bubble of the readout has curves: the editor always draws it.

With `system` on macOS, the editor still draws its own where the system would show none:

- while the module `system_ui` is off;
- over a window the module `window` does not hold;
- in a run nobody attends, which never comes to the front (`--seconds`, `--snapshot`, the self-test).
