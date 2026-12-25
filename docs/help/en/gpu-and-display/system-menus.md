# The menus of the system

The module `system_ui` shows two menus of the system: the bar of menus of the application, and the
menu of the right click. One table of rows makes both. The system draws them, so they look right, they
follow the keyboard, and a screen reader reads them.

| System | State |
|--------|-------|
| macOS | served |
| Windows | the menu of the right click is served: `system_ui.status` says `context_menu: system`. The bar is not available yet (`app_menu: absent`): the interface shows its own |
| Linux and the others | not available yet: the interface shows its own menus. `system_ui.status` says `app_menu: absent` and `context_menu: absent`. Linux has no menu of the right click of its own: the interface of the engine will draw it |

A new project does not take the module: add it with `t3dd project.module.add`
([Modules](../engine-core/modules.md)). It requires `window`. The editor does not use these menus yet:
it writes its own bar.

## The table

A table lists a menu before the rows that hang from it, and the rows in the order they show.

| Field | Meaning |
|-------|---------|
| `id` | the number of the row, given to no other row of the table; a separator and a heading need none |
| `under` | the number of the menu it hangs from; absent at the top |
| `kind` | `action` (the default), `tick`, `separator`, `heading`, `menu`; at the top of the bar, `window_menu` and `help_menu` too |
| `words` | what it says, already in the language of the person |
| `on` | whether a `tick` is ticked |
| `greyed` | shown, never chosen, with what hangs from it |
| `keys` | its shortcut: `Shift+Meta+KeyS` names the place of the key (on macOS, its letter), `Meta+s` the sign it types. Under Windows, give `Ctrl+KeyS`: `Meta` has no sign in its menus |

From Rust, an action also takes a picture (`MenuPicture`): a square of pixels, four bytes each. A picture that is
not full is refused. A command cannot give one: `system_ui.app_menu.get` does not say it.

## The bar of the application

```text
t3dd call system_ui.app_menu.set --args '{"rows":[
  {"id":1,"kind":"menu","words":"My game"},
  {"id":2,"under":1,"words":"About"},
  {"id":3,"kind":"menu","words":"File"},
  {"id":4,"under":3,"words":"Save","keys":"Meta+KeyS"},
  {"id":5,"kind":"window_menu","words":"Window"}]}'
```

- The top of the bar holds menus alone. The first one is the menu of the application: the system shows
  it under the name of the application.
- In a `window_menu` the system lists the windows; in a `help_menu` it puts its search.
- Give the whole table at each change. The same rows in the same order, under the same menus, with the same
  shortcuts, the same words of the headings and pictures on the same rows, are written in place;
  another table makes the bar again.
- The tick shown is always the one of your table: the system changes none by itself.
- No row (`{}`) gives back the bar that was there before. If another owner put its bar since, that one
  stays.

## The menu of the right click

```text
t3dd call system_ui.context_menu.create --args '{"window":"0v1","left_px":80,"top_px":60,"rows":[{"id":1,"words":"Copy"}]}'
t3dd call system_ui.context_menu.wait --args '{"request":"1","timeout_ms":5000}'
```

- The place is in pixels from the top left corner of the window. With `width_px` and `height_px`, the menu
  opens under that rectangle: a button, a field. Without them, it opens at the point. The menu stays on the screen.
- One menu at a time: a new one closes the one before. `system_ui.context_menu.list` says the one that
  waits: its request, its window, its rows, and whether it is open.
- It closes the lists and bubbles raised over the windows ([system-popups.md](system-popups.md)). Asked
  over one of them, it opens at the same place of the screen, over the window under it.
- Asked over a window that is not made yet, the menu waits for it. Over a window closed since, it is
  `dismissed`.
- An alert or a box of files of the system closes it: the menu is `dismissed`, and the box shows.
- `create` answers `path: system` and the number of the request, a text (`"1"`). Where the system has no such menu, it
  answers `path: absent` and the reason: show your own.
- `wait` answers `chosen` and the row, `dismissed`, or `pending` when the delay passed: ask again. It holds
  no thread between two looks, `system_ui.os_dialog.look_every_ms` apart.

**Open it at the release of the button.** The menu of the system takes every event of the mouse while
it is open. Opened at the press, it swallows the release: your interface would think that the button is
still down.

The menu holds the main thread while it is open. The images, the simulation and the sound go on. What
asks the main thread waits: a new size, a new title, the bar. `system_ui.status` counts that time
(`context_menu_held_ms`). Under Windows, the motions of the mouse made in the
menu never reach the game.

From Rust, at your point of service:

```rust,ignore
let Some(ui) = system_ui(world) else { return };        // the module is absent or off
let request = ui.open_context_menu(window, anchor_px, rows)?;
while let Some(choice) = ui.next_menu_choice() {        // at each turn: the bar and the menus
    run(choice.from, choice.row);                       // choice.origin: a person, or a command
}
```

`next_menu_choice` gives each choice once, in order, to one reader. A menu closed without a choice gives
none: `ui.context_menu(request)` says `Dismissed`.

## Commands and events

| Command | Effect |
|---------|--------|
| `system_ui.app_menu.set`, `.get` | show rows in the bar; read them, and whether the system shows them. `set` answers the rows before |
| `system_ui.context_menu.create`, `.wait`, `.destroy` | open a menu, await its answer, close it without a choice |
| `system_ui.menu.simulate` | choose a row as a person does: `row`, and `request` for a menu of the right click. A greyed row is refused |
| `system_ui.context_menu.list` | the menu of the right click that waits, if any: its request, its window, whether it is open, its rows |
| `system_ui.status` | the way of each menu, `system` or `absent`; the time menus held the main thread (`context_menu_held_ms`); the choices nobody read in time (`menu_choices_lost`) |

| Event | Its words |
|-------|-----------|
| `system_ui.app_menu.chosen` | the row, then who chose it: 0 a person, 1 a command |
| `system_ui.context_menu.chosen` | the request, the row, then who chose it |
| `system_ui.context_menu.dismissed` | the request |

| Code | Meaning | What to do |
|------|---------|------------|
| `system_ui.unavailable` | this system is not served yet, or the module was switched off since | show your own menu |
| `system_ui.menu.rows_invalid` | the rows do not make a menu | the message names the row and the rule |
| `system_ui.menu.unknown` | the request is closed or forgotten, or the row is not one to choose now | read the rows, or open a menu again |

## Settings

| Setting | Values | Default | Effect |
|---------|--------|---------|--------|
| `system_ui.menu.rows_max` | 16 to 8192 | 1024 | the most rows of a menu |
| `system_ui.menu.answers_kept` | 1 to 256 | 16 | the menus of the right click whose answer is kept |
| `system_ui.menu.choices_max` | 8 to 1024 | 64 | the choices that wait for the interface; past it, the oldest goes, and `system_ui.status` counts it (`menu_choices_lost`). Taken at the next start of the module |
| `system_ui.menu.wait_max_ms` | 0 to 60000 | 5000 | the longest wait of `system_ui.context_menu.wait` |

## Limits

- **One reader of the clicks a process.** The library of the menus tells every click to one place. In a
  program that sets its own (`muda::MenuEvent::set_event_handler`), as the editor does, the clicks of
  these menus go there, not here: no event comes, and the menu where a person chose a row stays
  `pending`, and the list says it open. The next menu, an alert, a box of files or
  `system_ui.context_menu.destroy` then says it `dismissed`, though a row was chosen.
  In the bar, the system changes the tick of the row chosen, and nothing puts back the one of your
  table. `system_ui.menu.simulate` works all the same.
- Under Windows a shortcut is only shown in the menu of the right click: it chooses nothing by itself. A
  heading is a greyed row. The left button of the mouse chooses a row, the right one does not. The menu
  always opens to the right of its point, even if the person set the other side in Windows.
- A program that draws on the main thread shows no image while the menu is open. Under Windows, an image it
  asks meanwhile is lost: ask it again once the menu is closed.
- On macOS `Meta+KeyA` is the shortcut of the letter `a`, wherever the keyboard has it: the system knows
  no place of a key.
- `app_menu_shown` does not see a bar that another owner puts over yours. Give a table again to show it.
- The bar of menus does not close the lists and bubbles when a person opens one of its menus: the module
  does not hear it. The menu of the right click closes them.
- A shortcut is one the system can show. A key it has no sign for shows none; the row is chosen all the
  same.

## Cost

Almost nothing at rest: no thread, no timer, no allocation, no wake. A turn of the main thread compares
two pointers and, while a menu of yours lives, looks at the queue of the clicks, which is empty.

## The test that opens a menu

Two tests open a menu over a real window and close it. The second one runs a game that presents its
images, on the graphics card where it meets the floor of the engine, and measures that they go on while the menu is open. They never run in the
daily check; the check of a branch `lot/windows-…` runs them when it touches the windows. Leave the mouse
and the keyboard alone meanwhile: under Windows the first one presses two keys itself. On a Mac or a
Windows machine with a screen:

```
T3DD_WINDOW_LOOP_TESTS=1 cargo test -p t3dd_system_ui --test context_menu
T3DD_WINDOW_LOOP_TESTS=1 cargo test -p p2-fenetre --test menu_keeps_presenting
```

## For the developers of the engine

`crates/t3dd_system_ui/src/menu.rs` (the table and its checks), `src/shell/menu/` (the main thread, the
menus made of the table, AppKit and Windows). The menu at a point of a window:
`crates/t3dd_metal_bridge/src/system_menu.rs` (macOS), `crates/t3dd_win32_bridge/src/system_menu.rs`
(Windows).
