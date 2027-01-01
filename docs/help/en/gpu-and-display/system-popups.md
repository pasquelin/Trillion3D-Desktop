# Lists, bubbles and choosers over a window

The module `system_ui` raises a small window over a window of yours: a list, a chooser of colours, a
bubble. It may go past the edges of its window, and it stays whole on the screen. The interface draws in it.

| System | Surfaces over a window |
|--------|------------------------|
| macOS, Windows, Linux under X11 | served |
| Linux under Wayland | not served: `system_ui.popup.create` answers `system_ui.unavailable`. Your interface has to draw the list inside the window, which the list never goes past; the engine draws none for you yet |
| the others | not available yet: `system_ui.unavailable`; set the value by its field or its command |

Read `popup` in `system_ui.status` to know which one you have: `system`, `inside_window` or `blocked`.

A new project does not take the module; it requires `window`. The editor does not use these surfaces yet:
it opens its own, and refuses those of a program: one raised over a window of the editor closes at once, with
the cause 8.

## Raise a list

```text
t3dd call system_ui.popup.create --args '{"owner":"0v1","anchor_px":[40,80,120,24],"size_px":[240,320]}'
```

This raises a surface of 240 by 320 pixels under the button at 40, 80. The answer gives its number, `id`,
and its `placement`.

| Field | Meaning |
|-------|---------|
| `owner` | the window it is raised over, or the window of another surface: a list opened by a list |
| `anchor_px` | what it is raised beside: left, top, width, height, in pixels from the top left corner of the inside of the owner |
| `size_px` | its width and height, in pixels of the owner |
| `side` | `below` (the default), `above`, `right` or `left` of the anchor |
| `align` | the edges it shares with the anchor along that side: `start` (the default), `centre` or `end` |
| `may_flip` | it goes to the other side when it has no room; yes by default |
| `may_slide` | it is moved to stay whole on its screen; yes by default |
| `passes_pointer` | the pointer goes through it: a bubble |
| `stays_open` | it stays when the person works elsewhere: a chooser of colours |

| `placement` | Meaning |
|-------------|---------|
| `window` | the window to draw in |
| `rect_px` | left, top, width, height on the desktop, in the pixels of its screen |
| `side` | the side it is on |
| `display`, `scale` | its screen, and the scale to draw at: not always the one of the owner |

The surface keeps clear of the menu bar and of the Dock, or of the taskbar. It opens without the keyboard:
the keys go to its owner. Under macOS a press in it takes the keyboard, and the module gives it back at once;
under Windows and X11 it never takes it.

## What closes it

| Cause | Number in the event | With `stays_open` |
|-------|---------------------|-------------------|
| Escape: the bubbles, and the last other surface raised | 0 | closes |
| a press elsewhere in a window of the program | 1 | stays |
| another program in use | 2 | stays |
| its owner moved, changed size, was minimised or closed | 3 | closes |
| another window of the program in use | 3 | stays |
| the wheel turned elsewhere | 4 | stays |
| an alert, a box of files or a menu of the right click of the system | 5 | closes |
| `system_ui.popup.destroy`, `close_popup`, or the module switched off | 6 | closes |
| it had closed already, and its window gave back its images | 7 | |
| its window went away | 8 | closes |

Under X11 the program is in use while one of its windows has the keyboard. A press or the wheel outside of
its windows is not told: the surface closes as the keyboard leaves. One that `stays_open` goes under the
program the person works in, and comes back with its owner. Two limits while the person is elsewhere: it
may go behind its own window, and it may stay visible on another virtual desktop.

A press on a title bar the system draws closes nothing by itself: the surface closes once the window moves.

The surface under the pointer stays open when the wheel turns, even if the system gives the wheel to the
window that has the keyboard.

A surface closes with the one it is raised over. The key Escape and the press still reach the interface:
a press on the button of an open list closes the list first.

A bubble of help the system draws is another thing: [the bubbles of help of the system](system-tooltips.md).

## From Rust

```rust,ignore
let Some(ui) = system_ui(world) else { return };              // the module is absent or off
if ui.popup_inside_window() { return draw_inside(owner) }     // Wayland
let list = RaisedWindowRequest::new(owner, button_px, [240, 320]);
let (id, placed) = ui.open_popup(list)?;                      // from any thread, placed at once
draw_in(placed.window, placed.scale);
ui.close_popup(id)?;
```

`ui.set_popup(id, anchor, size)` places it again. `ui.popup(id)` says where it is, and nothing once it
closed: read it at each turn, or follow the event.

## Commands and events

| Command | Effect |
|---------|--------|
| `system_ui.popup.create`, `.set`, `.destroy` | raise a surface, place it again, close it |
| `system_ui.popup.list` | the surfaces raised, and the hidden windows kept: their size, and whether they hold their images |
| `system_ui.status` | `popup`: `system`, `inside_window` or `blocked`; the surfaces; the windows, the bytes and the threads of the pool (`popup_pool_threads`, zero after `keep_ms`); and `popups_created_beyond_pool` |

| Event | Its words |
|-------|-----------|
| `system_ui.popup.opened`, `.moved` | the number, then the slot and the generation of the window |
| `system_ui.popup.closed` | the same, then the cause |
| `system_ui.app_activation_changed` | 1 when a window of the program takes the focus, 0 when the program is no more in use |
| `system_ui.os_box_opened` | a box or a menu of the system was asked: 0 an alert, 1 a box of files, 2 a menu of the right click, or the menu of the application opened over a window (Windows) |

| Code | Meaning | What to do |
|------|---------|------------|
| `system_ui.popup.invalid` | the anchor or the size is not one | give four finite numbers, and a size above zero |
| `system_ui.popup.owner_not_shown` | the owner is hidden, minimised, or not on the screen yet | show it, or retry |
| `system_ui.popup.unknown` | no surface of this number is raised | read `system_ui.popup.list` |
| `system_ui.unavailable` | Wayland puts no window over another where it is asked; or the engine raises none on this system yet; or the module was switched off | under Wayland, draw the list inside its window, which it never goes past; on a system not served yet, set the value by its field or its command; else switch the module on |
| `window.table_full` | every place of `window.max` is taken | close a window, or raise `window.max` |

The fact `platform.appearance.scrollbars` says when the system shows its bars of scrolling: `always` or
`while_scrolling`. It is read as the module starts, and each time the person comes back to the program. It is
absent on the systems not served, and before Windows 10 version 1903. Under Linux, the desktop says it by its
portal (`org.gnome.desktop.interface`, `overlay-scrolling`), and says each change; it is absent where the
desktop has no such key.

## Settings

| Setting | Default | Meaning |
|---------|---------|---------|
| `system_ui.popup.pool` | 3 | the windows kept; one more raised at the same time makes its own, which goes as it closes |
| `system_ui.popup.keep_ms` | 30000 | how long a hidden window keeps its images |
| `system_ui.popup.pool_bytes` | 0 | the most bytes the images of the hidden windows take; 0 for half of the largest screen for each window kept |
| `system_ui.popup.prewarm` | false | make the windows before the first surface |
| `system_ui.popup.close_on_outside_wheel` | true | the wheel turned elsewhere closes the surfaces |
| `system_ui.popup.focus_settle_ms` | 100 | how long the program is without the focus before the surfaces close |

Each is taken at once, `pool` comprised.

## Cost

No window before the first surface, unless `prewarm` is on. Then the pool: hidden windows, which wake
nothing. A surface raised from the pool makes no window and allocates nothing. The windows the pool lacks are
asked once each time a surface is raised, a window of the program is shown or closes, or a setting changes. One
that is refused is not asked again before that. The loop of the windows wakes once, after `keep_ms`,
to take back the images of a hidden window.

## The test that raises surfaces

One test raises surfaces over a real window and closes them. It never runs in the daily check. Leave the
mouse and the keyboard alone meanwhile: under Windows and X11 it moves the pointer. Under Wayland it looks at
the refusal alone. On a machine with a screen:

```
T3DD_WINDOW_LOOP_TESTS=1 cargo test -p t3dd_system_ui --test window_popup
```

## For the developers of the engine

`crates/t3dd_platform/src/raised.rs` (`place_raised`, the one function that places a surface),
`crates/t3dd_system_ui/src/popup.rs` (the surfaces and the pool), `src/shell/popup/` (what closes them, and
what AppKit, Windows and X11 say of the screens), `crates/t3dd_platform/src/winit_backend/free_unix.rs` (the
window of a surface under X11: tied to its owner, stacked and placed), `crates/t3dd_win32_bridge/src/raised_window.rs` (the window of a
surface under Windows).
