# The header of a window

The module `system_ui` lets the interface draw the header of a window, with its three buttons
(close, minimize, maximize) on it. Under macOS the system draws them and answers their clicks. Under
Linux the interface draws them, in the order and at the end the desktop chose, and the module answers
their clicks. Under Windows a setting chooses between the two.

| System | State |
|--------|-------|
| macOS | served, with the buttons of the system |
| Linux (X11, Wayland) | served, with buttons the interface draws; tried under X11 only, with a portal the test plays itself, on no real KDE or GNOME desktop: see [Under Linux](#under-linux) |
| Windows | served, with the buttons of Windows where the image lets them be seen, else with buttons the interface draws: see [Under Windows](#under-windows) |
| the others | not available yet: the module runs, `system_ui.status` says `available: false`, and `window.create` refuses `header: own` (`window.header_unavailable`) |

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
- **The parts.** Each zone is `drag`, `content` or `window_menu`, in pixels. A press on a
  `window_menu` zone opens the menu of the window under Linux and Windows; under macOS that press is
  yours. Where
  two zones cover each other, the last one wins; outside every zone is content. Publish a small
  `content` zone over each of your buttons that lies in a `drag` zone.
- **Deferred.** `publish` never waits. When it answers `Deferred`, publish again at the next image.
- **Switched off, then on.** The service and the writer given before serve no more: `set_row` answers
  `system_ui.unavailable`. Ask `system_ui(world)`, then the row and the writer again. Under Linux the
  windows open then take the frame of the system, so that the person can still move and close them;
  they lose it again when the module is on again. `window.get` still says `decorations: false`.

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

## Under Linux

`system_ui.status` says `buttons: interface`. Give the row and the zones as above, then draw what the
module says, at each event `system_ui.buttons.changed`:

```rust,ignore
if let Some(drawn) = ui.buttons(window).drawn {
    for one in drawn.buttons.iter().flatten() {
        // one.button, one.rect_pt; drawn.hovered, drawn.pressed, drawn.focused, drawn.restores
    }
    // keep drawn.group(HeaderSide::Left) and drawn.group(HeaderSide::Right) free
}
```

The component `t3dd_controls::widgets::WindowButton::draw` draws one, light or dark by its look.
`drawn.dark` says what the person prefers. Without a row, the window has no button. A window of a
fixed size has no maximise button, nor has one the project refuses it to (`window.allow_maximize`).

| Gesture | Effect |
|---------|--------|
| click on a button | it acts as the button of the mouse comes up over it; elsewhere, nothing |
| the maximise button in full screen | the window leaves the full screen |
| press on an edge or a corner, then move | the manager of the windows resizes the window; not when it is maximised, in full screen, or of a fixed size |
| press on a `drag` zone, then move | the manager of the windows moves the window |
| double click on a `drag` zone | what the desktop says, else the window is maximised |
| second button on a `drag` or `window_menu` zone | what the desktop says, else the menu of the window |
| middle button on a `drag` zone | what the desktop says, else nothing: the interface then receives it |
| a finger on a button, or on a `drag` zone | the button acts as the finger goes up over it; the window follows the finger, but under Wayland |

A list raised over the window puts its edges to rest: the press closes the list. A bubble of help does not.

**What the desktop says.** The module reads the portal of the settings
(`org.freedesktop.portal.Settings`) and follows its changes. `system_ui.desktop.get` says what it
read, and what is used. The key `button-placement` comes first, then the older `button-layout`. The
clicks come from `org.gnome.desktop.wm.preferences`: a desktop without that group keeps the defaults.
When no portal answers, the source is `refused`, its reason is said, and
`system_ui.buttons.fallback_layout` holds. A portal that comes later is read as soon as it comes.

**The menu of the window.** The desktop draws it. Under X11, the manager of the windows must list
`_GTK_SHOW_WINDOW_MENU`; otherwise the press does nothing, and `system_ui.status` says
`header_press_refusal: window.menu_unavailable`. The entries of that menu are the commands of the
window (`window.set`). A Wayland compositor without a menu says nothing: the press then does nothing.

`system_ui.header.get` says it before the press: `window_menu` is `system`, `absent`, or `unknown` under
Wayland, whose compositor does not say it.

**From right to left.** Call `ui.say_runs_right_to_left(true)` when your interface is written so: the two
ends of the buttons are swapped.

**Not served.** `lower` under Wayland, which has no such request. A finger pulls no edge. A window without a
frame has no shadow of its own.

## Under Windows

`system_ui.status` says `buttons: per_window`: each window says who draws its buttons. The setting
`system_ui.buttons.drawn_by` chooses, and applies at once to the windows open.

| `interface_because` of `system_ui.buttons.get` | Who draws, and why |
|------------------------------------------------|--------------------|
| `null`, with `rect_px` | Windows draws them, at the top right of the window |
| `chosen` | the interface: the setting says `interface` |
| `image_opaque` | the interface: the image of the window hides what is under it |
| `full_screen` | the interface: Windows draws no button in full screen |
| `system_refused` | the interface: Windows was asked and gives no place yet |

Windows draws its buttons **under** the image. What presents the image must be transparent there, and
say so:

```rust,ignore
ui.say_image_lets_through(window, true)?;   // the image has an alpha, premultiplied
// then leave buttons.rect_px() at alpha 0, at each image
```

No presenter of the engine does it yet: Vulkan shows opaque images. Until then the interface draws the
buttons of every window, as under [Linux](#under-linux): the same row, zones, gestures and settings.

- **The places of the screen.** Windows 11 offers its menu of places over the maximise button, its own
  or that of the interface.
- **The size.** Windows chooses the size of its buttons. The row says only how high the header is.
  In a window of a fixed size, its maximise button is inactive.
- **Around the header.** The window keeps the shadow and the round corners of the system, and has no
  title bar.
- **The menu.** A press on a `window_menu` zone opens the menu of the window under it, with the menus of
  the application (File, Edit…) at its top: this icon stands for the bar Windows does not give. The second
  button opens it at the pointer. `Alt` and `F10` open it once the program gave its menus
  ([The menus of the system](system-menus.md)). `Alt`+`Space` opens the menu of the window alone.

- **The hand of the person.** The time between two clicks and the width of the edges are those Windows says;
  `drawn.dark` too. Switch `system_ui.header.follow_system` off to use the settings below instead.
- **A finger.** It presses a button, and pulls the window by a `drag` zone.

**Not served.** Windows gives the signs of its buttons to no program: ours are drawn by the interface. The
readers of a screen do not see the buttons the interface draws.

## Settings

| Setting | Values | Default | Effect |
|---------|--------|---------|--------|
| `system_ui.buttons.follow_header` | yes, no | yes | off, the buttons stay where the system puts them |
| `system_ui.buttons.tolerance_pt` | 0.01 to 4 | 0.5 | how far from its place a button counts as placed |
| `system_ui.buttons.drawn_by` | `system`, `interface` | `system` | Windows: who draws the buttons of a window with your header |
| `system_ui.buttons.layout` | text | empty | Linux, Windows: the buttons, `left:right`, by the names `close`, `minimize`, `maximize`; empty follows the desktop, `:` shows none |
| `system_ui.buttons.fallback_layout` | text | `:minimize,maximize,close` | Linux, Windows: the same, where the desktop does not say |
| `system_ui.buttons.drawn_size_pt` | 12 to 64 | 24 | Linux, Windows: the side of a button; never above the height of the row |
| `system_ui.buttons.drawn_gap_pt` | 0 to 32 | 6 | Linux, Windows: the gap between two buttons |
| `system_ui.header.second_click` | as `double_click` | `system` | Linux, Windows: the second button on the header |
| `system_ui.header.middle_click` | as `double_click` | `system` | Linux, Windows: the middle button on the header |
| `system_ui.header.follow_system` | yes, no | yes | Windows: the time between two clicks and the width of the edges are those of the system |
| `system_ui.header.double_click_ms` | 100 to 2000 | 400 | Linux, Windows: the longest time between the two presses |
| `system_ui.header.double_click_distance_pt` | 0 to 32 | 5 | Linux, Windows: the farthest the pointer goes between them; a press held on a `drag` zone moves the window once the pointer goes further |
| `system_ui.header.resize_border_pt` | 1 to 32 | 6 | Linux, Windows: how far inside the window its edges resize it |
| `system_ui.header.resize_corner_pt` | 1 to 64 | 16 | Linux, Windows: how far from a corner the corner is taken |
| `system_ui.header.desktop_answer_ms` | 100 to 60000 | 5000 | Linux: how long the desktop has to answer; taken by the next start of the module |
| `system_ui.header.double_click` | `system`, `maximize`, `minimize`, `lower`, `window_menu`, `none` | `system` | the double click on a `drag` zone; under macOS, `lower` and `window_menu` do nothing |
| `system_ui.header.zones_max` | 4 to 256 | 32 | the most zones of a header; taken by the next writer |
| `system_ui.header.map_slots` | 2 to 8 | 3 | the maps reserved for a header; taken by the next writer |
| `system_ui.full_screen.hold_head` | yes, no | yes | off, the full screen of the system, its title bar and its buttons |
| `system_ui.full_screen.reserve_menu_band` | yes, no | yes | the band of the menu bar kept free where the system leaves none |
| `system_ui.full_screen.hover_signs` | yes, no | yes | the signs of close and zoom under the pointer |
| `system_ui.full_screen.band_fill` | `black`, `header` | `black` | what the interface paints the band with |
| `system_ui.full_screen.entry_answer_wait_ms` | 500 to 10000 | 1500 | how long an entry asked by a command waits before it is asked again |
| `system_ui.full_screen.entry_resend_span_ms` | 0 to 30000 | 6000 | how long it is asked again |
| `system_ui.full_screen.entry_taken_after_ms` | 50 to 2000 | 500 | how long the window keeps the full screen before the entry is taken for good |
| `system_ui.full_screen.exit_answer_wait_ms` | 100 to 5000 | 500 | how long an exit asked by a command waits before it is sent again |
| `system_ui.full_screen.exit_resend_span_ms` | 0 to 10000 | 2000 | how long it is sent again |
| `system_ui.full_screen.pointer_recalls` | 0 to 16 | 2 | the calls the pointer may make while the title bar of the system is not hidden |
| `system_ui.full_screen.settle_looks`, `system_ui.full_screen.settle_every_ms` | 1 to 255, 10 to 1000 | 15, 100 | how many times at most, and how often in milliseconds, the full screen is looked at while it settles; after an exclusive full screen, the buttons come back once all of them passed |

Under Linux and Windows, `follow_header`, `tolerance_pt` and `system_ui.full_screen.*` have no effect: the system
places no button there. Each applies at once, but for those that say when they are taken.

## Commands

```text
system_ui.status                                     # served or not, and what did not go
system_ui.buttons.get {"window":"0v1"}               # where the buttons are, the row asked
system_ui.buttons.set {"window":"0v1"}               # no row: back where the system puts them
system_ui.header.get {"window":"0v1"}                # the zones, the buttons, the band in full screen
system_ui.desktop.get                                # Linux: what the desktop chose, and what is used
```

`system_ui.buttons.set` answers the row before, which the same command gives back. No command writes
the zones: who draws the header is their one writer. The event `system_ui.buttons.changed` says that
the buttons of a window moved; under Linux and Windows, also that one came under the pointer, was pressed, or that
the focus changed. The event `system_ui.desktop.changed` says that the desktop chose otherwise.

macOS animates one full screen at a time. It refuses an entry that comes during another animation, or takes
no notice of it. An entry asked by a command (`window.set` with `mode: borderless`) is then asked again.
`system_ui.status` counts these in `full_screen_entries_ignored`, and in `full_screen_entries_given_up`
the entries the system never took: ask them again.
An entry never undoes an exit: a window the person or a command took out of the full screen stays out.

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
| `window.menu_unavailable` | the manager of the windows has no menu of a window | use `window.set`, or draw a menu of your own |

When the system refuses a row, `system_ui.buttons.get` says `unplaced`: the buttons are left to the
system until you ask a new row.

## Cost

Nothing at rest: no timer, no thread; under Linux, from the first window with your header, one thread
that sleeps until the desktop says a change. A move of the pointer and a publication allocate nothing
once warm. The loop of the windows wakes for the header only while a full screen settles, or an entry or an exit
waits for its answer.

## The test that opens a window

One test places the buttons of a real window, resizes it, and takes it to full screen and back. Then two
windows ask for the full screen at once, and each ends in it. GitHub runs this test under macOS at each
push of a lot that touches the windows. The daily check never does. On a Mac with a screen:

```
T3DD_WINDOW_LOOP_TESTS=1 cargo test -p t3dd_system_ui --test window_header
```

Under Linux, the same with a server of X11 without a screen, a manager of the windows, and a portal
the test plays. GitHub runs it at each push of a lot that touches the windows, with `xfwm4`, then
with `openbox`:

```
T3DD_WINDOW_LOOP_TESTS=1 dbus-run-session -- xvfb-run --auto-servernum \
    sh -c 'xfwm4 & cargo test -p t3dd_system_ui --test drawn_header'
```

Under Windows, the same over the buttons of the interface, then over those of Windows. GitHub runs it
too:

```
$env:T3DD_WINDOW_LOOP_TESTS = "1"; cargo test -p t3dd_system_ui --test caption_buttons
```

## For the developers of the engine

`crates/t3dd_system_ui` (the module; `src/drawn/`, the header whose buttons are drawn;
`src/desktop.rs`, the choices of the desktop), `crates/t3dd_platform/src/header.rs` (the contracts),
`src/drawn_buttons.rs` (the place of drawn buttons and the edges),
`crates/t3dd_metal_bridge/src/window_buttons.rs` and `full_screen_head.rs` (the calls of AppKit),
`crates/t3dd_win32_bridge/src/caption.rs` (the calls of Windows).
