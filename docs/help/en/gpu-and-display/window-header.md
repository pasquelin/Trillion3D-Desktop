# The header of a window

The module `system_ui` lets the interface draw the header of a window, with the three buttons of the
system (close, minimize, zoom) on it. The system draws its own buttons and answers their clicks, so
they look right in light and dark mode, in a window without the focus, and to a screen reader.

| System | State |
|--------|-------|
| macOS | served |
| Windows, Linux and the others | not available yet: the module runs, `system_ui.status` says `available: false`, and `window.create` refuses `header: own` (`window.header_unavailable`) |

A new project does not take the module: a window keeps the title bar of the system. The module
also shows [the menus of the system](system-menus.md). It requires `window`. The editor takes it for its own window: its settings are on the page General of
the window of settings.

## A window with your header

```text
t3dd call window.create --args '{"title":"main","header":"own"}'
t3dd call system_ui.buttons.set --args '{"window":"0v1","top_pt":8,"height_pt":28,"left_pt":14}'
```

The content of the window then goes up to its top. A header of ours has no frame of the system:
`header: own` with `decorations: true` is refused (`window.header_conflict`).

From Rust, at your point of service:

```rust,ignore
let Some(ui) = system_ui(world) else { return };       // the module is absent or off
ui.set_row(window, Some(SystemButtonsRow { top_pt, height_pt, left_pt }))?;
let mut parts = ui.part_writer(window)?;               // keep it as long as you draw the header
let outcome = parts.publish(&zones);                   // at each layout that changes the header
let buttons = ui.buttons(window);                      // keep buttons.rect_px() free
```

- **The row.** The buttons are centred in it. `left_pt` counts from the side the title starts at: the
  right side in a language written from right to left. Without a row, the buttons stay where the
  system puts them.
- **The parts.** Each zone is `drag` or `content`, in pixels. Where two zones cover each other, the
  last one wins; outside every zone is content. Publish a small `content` zone over each of your
  buttons that lies in a `drag` zone.
- **Deferred.** `publish` never waits. When it answers `Deferred`, publish again at the next image.
- **Switched off, then on.** The service and the writer given before serve no more: `set_row` answers
  `system_ui.unavailable`. Ask `system_ui(world)`, then the row and the writer again.

A program whose interface draws outside of the world, as the editor does, takes the service by the
module it declares: `SystemUiModule::new(given)` calls `given` with the service at each start of the
module. `SystemUi::serves` says when the module was switched off since.

## What the person gets

| Gesture | Effect |
|---------|--------|
| press on a `drag` zone, then move | the system moves the window, with its spaces and its edges |
| double click on a `drag` zone | what the person chose in the settings of the system: fill or zoom maximises, minimize, or nothing |
| full screen | the header stays whole, with three buttons of the system on its row and the band of the menu bar free above it |
| pointer over the buttons in full screen | close and zoom show their signs |

A press the header takes goes neither to the game nor to the interface. In full screen, a press on a
`drag` zone does nothing.

## Settings

| Setting | Values | Default | Effect |
|---------|--------|---------|--------|
| `system_ui.buttons.follow_header` | yes, no | yes | off, the buttons stay where the system puts them |
| `system_ui.buttons.tolerance_pt` | 0.01 to 4 | 0.5 | how far from its place a button counts as placed |
| `system_ui.header.double_click` | `system`, `maximize`, `minimize`, `none` | `system` | the double click on a `drag` zone |
| `system_ui.header.zones_max` | 4 to 256 | 32 | the most zones of a header; taken by the next writer |
| `system_ui.header.map_slots` | 2 to 8 | 3 | the maps reserved for a header; taken by the next writer |
| `system_ui.full_screen.hold_head` | yes, no | yes | off, the full screen of the system, its title bar and its buttons |
| `system_ui.full_screen.reserve_menu_band` | yes, no | yes | the band of the menu bar kept free where the system leaves none |
| `system_ui.full_screen.hover_signs` | yes, no | yes | the signs of close and zoom under the pointer |
| `system_ui.full_screen.band_fill` | `black`, `header` | `black` | what the interface paints the band with |
| `system_ui.full_screen.exit_answer_wait_ms` | 100 to 5000 | 500 | how long an exit asked by a command waits before it is sent again |
| `system_ui.full_screen.exit_resend_span_ms` | 0 to 10000 | 2000 | how long it is sent again |
| `system_ui.full_screen.pointer_recalls` | 0 to 16 | 2 | the calls the pointer may make while the title bar of the system is not hidden |
| `system_ui.full_screen.settle_looks`, `system_ui.full_screen.settle_every_ms` | 1 to 255, 10 to 1000 | 15, 100 | how many times at most, and how often in milliseconds, the full screen is looked at while it settles; after an exclusive full screen, the buttons come back once all of them passed |

Each applies at once, but for the two that name the next writer.

## Commands

```text
system_ui.status                                     # served or not, and what did not go
system_ui.buttons.get {"window":"0v1"}               # where the buttons are, the row asked
system_ui.buttons.set {"window":"0v1"}               # no row: back where the system puts them
system_ui.header.get {"window":"0v1"}                # the zones, the buttons, the band in full screen
```

`system_ui.buttons.set` answers the row before, which the same command gives back. No command writes
the zones: who draws the header is their one writer. The event `system_ui.buttons.changed` says that
the buttons of a window moved.

An exit from the full screen asked by a command (`window.set` with `mode: windowed`) may come while
the system still enters it. It is then kept, sent, and sent again while the system takes no notice of
it. `system_ui.status` lists it under `full_screen_exits_asked`. At the end, either
the buttons are back on their row (`system_ui.buttons.changed`), or
`system_ui.full_screen.exit_given_up` says that the system never took it: ask the exit again.

| Code | Meaning | What to do |
|------|---------|------------|
| `window.header_needs_system_ui` | the module is off or absent | switch `system_ui` on |
| `window.header_unavailable`, `system_ui.unavailable` | this system is not served yet, or the module was switched off since | use `header: system` |
| `window.header_conflict` | a frame of the system and a header of ours | give one of the two |
| `system_ui.buttons.header_not_own` | the header of the window is the system's | create the window with `header: own` |
| `system_ui.buttons.row_invalid` | a number is missing, below zero or not finite | give the three numbers, or none |

When the system refuses a row, `system_ui.buttons.get` says `unplaced`: the buttons are left to the
system until you ask a new row.

## Cost

Nothing at rest: no thread, no timer. A move of the pointer and a publication allocate nothing once
warm. The loop of the windows wakes for the header only while a full screen settles or an exit waits
for its answer.

## The test that opens a window

One test places the buttons of a real window, resizes it, takes it to full screen and back, then
closes it. It never runs in the daily check. On a Mac with a screen:

```
T3DD_WINDOW_LOOP_TESTS=1 cargo test -p t3dd_system_ui --test window_header
```

## For the developers of the engine

`crates/t3dd_system_ui` (the module; `src/sole.rs`, the header of a program with its own loop),
`crates/t3dd_platform/src/header.rs` (the contracts),
`crates/t3dd_metal_bridge/src/window_buttons.rs` and `full_screen_head.rs` (the calls of AppKit).
