# The boxes of files of the system

The module `system_ui` asks a person for files to open, a file to save to, or a folder, in the box of the
system. The person finds there their own places, their tags and their last folders. The engine never
draws a box of files.

| System | Boxes of files |
|--------|----------------|
| macOS | served: a sheet attached to the window |
| Windows | served: a box over the window, which takes no click meanwhile |
| Linux | served: the box of the desktop, asked of its portal; without a portal, the box of the program `zenity`. Tried under X11 and under Wayland, with a portal and a `zenity` the test plays itself, on no real KDE or GNOME desktop |
| The others | not available yet: nothing opens, and the answer says `blocked` |

A new project does not take the module; it requires `window`. The editor opens the same boxes for itself:
one box at a time, the next one waits. `system_ui.status` says `boxes_held` while the editor shows its own,
or is about to.

**You know the path? Ask no box.** Give the path to the command that opens or saves. A box is for a choice
only a person can make.

## Ask for a file

```text
t3dd call system_ui.file_dialog.create --args '{}'
t3dd call system_ui.file_dialog.wait --args '{"request":"1","timeout_ms":5000}'
```

No field is needed: the first line asks for one file to open. The usual cases:

```text
{"kind":"open","many":true,"title":"Choose images","filters":[{"name":"Images","extensions":["png","jpg"]}]}
{"kind":"save","title":"Save the level","name":"Forest.t3dd","start_dir":"/Projects/Forest"}
{"kind":"folder","title":"Choose the folder of the project"}
```

| Field | Meaning |
|-------|---------|
| `kind` | `open` (the default), `save`, or `folder` |
| `many` | several files may be chosen; with `open` alone |
| `title` | what the choice is for, in a few words: the message of the box under macOS, its title bar under Windows and Linux |
| `filters` | the files that may be chosen: each has a `name` and its `extensions`, without the point; none for every file. Without a name, Linux and Windows show the extensions. macOS greys the other files and shows no name. It reads an extension as a kind of file: `jpg` lets `jpeg` through too. Linux and Windows list the names, and the person takes one at a time |
| `start_dir` | the folder shown first, by its whole path; absent, the last one the person used. When it is not there: that one too under macOS and Windows, the choice of the desktop under Linux. Under Windows, a folder of a computer that does not answer delays the box, until the system stops looking for it |
| `name` | the name written first; with `save` alone. A name written without an end takes the one of the filter under macOS and Windows; Linux leaves it as it is written |
| `parent` | the window the box is attached to; absent, the window in use, else that of the last alert that waits, else of the last box of files, else the first one a person sees |

`create` answers at once: the number of the request, and `path`.

- `system`: the system shows the box.
  Under Linux the portal may still refuse it: `wait` then says `cancelled`, with its `reason`.
- `blocked`: there is no box to show here. There is no request, and `reason` says why:
  `system_ui.unavailable`, the engine shows none on this system yet;
  `system_ui.file_dialog.no_desktop_box`, this desktop of Linux has no portal and no `zenity`. Install
  one, then ask twice: the box refused makes the engine look again, and the next one shows.

`wait` answers one of three states.

| `state` | Meaning |
|---------|---------|
| `answered` | `paths` holds the whole paths chosen |
| `cancelled` | nothing was chosen; `origin` says who closed the box: `person`, `command` or `system`; under Linux, `reason` says why the desktop showed or kept no box |
| `pending` | the delay passed: ask again |

Boxes of one window show one after the other, and after an alert of the same window. A box holds nothing:
the images, the simulation and the main thread go on.

## Under Linux

The engine asks the portal of the desktop (`xdg-desktop-portal`), which shows the box of GNOME, of KDE or
of another. It asks `zenity` when the portal shows none. The box is attached to the window, under X11 as
under Wayland; under Wayland, that of `zenity` stands alone.

`way` says what a box was asked of last: `portal` or `zenity`. `system_ui.file_dialog.list` gives it for
a box that waits, `system_ui.file_dialog.wait` for one that ended too. `system_ui.status` says that of the
last box in `file_dialog_way`.

The engine looks as the module starts, and again after each box refused, whether the desktop has a portal
or `zenity`; it starts none of them. `system_ui.status` says `blocked` in `file_dialog` when there is
neither, and why in `file_dialog_reason`.

| `reason` | Meaning | What to do |
|----------|---------|------------|
| `system_ui.file_dialog.no_desktop_box` | no portal, and no `zenity` | install `xdg-desktop-portal` with its part for the desktop, or `zenity` |
| `system_ui.file_dialog.portal_silent` | the portal did not answer in time | raise `system_ui.os_dialog.portal_answer_ms`, or restart the portal |
| `system_ui.file_dialog.portal_refused` | the portal refused the box, is too old to choose a folder, or gave a file that has no path | install `zenity`, or update the portal |
| `system_ui.file_dialog.portal_ended` | the portal ended the box without a word of the person, or stopped | ask again |
| `system_ui.file_dialog.zenity_failed` | `zenity` failed | run `zenity --file-selection` in a terminal: it says why |
| `system_ui.file_dialog.path_not_text` | the person chose a file whose name is not a text; the box is `answered`, and `paths` leaves it out | rename the file, or read the answer from Rust |
| `system_ui.file_dialog.not_started` | the engine has no thread left for the box | raise `task.max_dedicated_threads` |

## What the box does not do

- **It reads and writes no file.** It gives paths; the command that follows opens or saves.
- **No command chooses in it.** A program or an AI asks a box, reads it by `system_ui.file_dialog.list`,
  awaits it, or closes it by `system_ui.file_dialog.destroy`. Paths come from a person alone.
- **A name taken**: the system itself asks the person before a file that exists is chosen to save to.
  Closing the box by a command closes that question too.

A box whose window closes, whose module is switched off, or that the system takes away itself, is
cancelled and says `system`. Some desktops do not tell the cross of the box from their own refusal: that
box says `system` too.

## From Rust

```rust,ignore
let Some(ui) = system_ui(world) else { return };        // the module is absent or off
let request = ui.open_file_dialog(FileDialogRequest {   // refused where the system shows none
    title: "Choose an image".to_owned(),
    ..FileDialogRequest::default()
})?;
if let Some(FileDialogState::Answered(answer)) = ui.file_dialog(request) {  // at each turn
    open(&answer.paths);                                // empty when nothing was chosen
}
```

An answer wakes the loop: read it at each turn, and wait for nothing.

## Commands and events

| Command | Effect |
|---------|--------|
| `system_ui.file_dialog.create`, `.wait`, `.destroy` | ask a box, await its answer, close it with nothing chosen |
| `system_ui.file_dialog.list` | the boxes that wait: what they ask, the first folder (`start_dir`) and the first name (`name`) included, and where they stand: `asked`, it waits for its turn; `open`, the system has the box. A first folder on a computer that does not answer can keep it off the screen for a while. Under Linux, their `way` too |
| `system_ui.status` | `file_dialog`: `system` or `blocked`, with `file_dialog_reason`; `file_dialog_way` under Linux; `file_dialogs_waiting` |

| Event | Its words |
|-------|-----------|
| `system_ui.file_dialog.answered` | the request, then the number of paths |
| `system_ui.file_dialog.cancelled` | the request, then who closed the box: 0 a person, 1 a command, 2 the system |

| Code | Meaning | What to do |
|------|---------|------------|
| `system_ui.file_dialog.invalid` | the request does not make a box of files | the message names the rule |
| `system_ui.file_dialog.unknown` | no box of this request is kept | read `system_ui.file_dialog.list` |
| `system_ui.busy` | too many boxes wait | answer or close one |
| `system_ui.unavailable` | the engine does not show them on this system yet, or the module was switched off | give the path to the command that follows, or switch the module on |

## Settings

The boxes of files follow the four settings `system_ui.os_dialog.*` of
[the alerts](system-alerts.md#settings): how many wait, how many answers are kept, the longest wait, and
how often a box that cannot show yet is tried again. The bounds count the alerts and the boxes of files
apart.

Under Windows, `system_ui.os_dialog_class` is the class of the thread that holds a box, and
`system_ui.os_dialog.stack_bytes` its stack, as for an alert.

Two more serve Linux; the next box takes them.

| Setting | Values | Default | Effect |
|---------|--------|---------|--------|
| `system_ui.os_dialog.linux_file_box` | `auto`, `portal`, `zenity` | `auto` | what shows the box: the portal, then `zenity`; or one of them alone |
| `system_ui.os_dialog.portal_answer_ms` | 100 to 60000 | 5000 | how long the portal has to answer before it shows the box; the person then has all their time; also for each question about a notification |

## Cost

Nothing at rest: no thread, no timer, no allocation. A turn of the main thread reads one flag. Under
Windows, a box shown has its thread, which ends with it: the system holds the thread that shows a box, and
never the one of the windows.

Under Linux, a short thread looks at the desktop as the module starts and after each box refused, then
ends. A box open has one thread, asleep until the answer; the boxes of the portal share one more, which
reads the bus.

## The test that shows boxes

One test shows boxes over a real window and closes them. It never runs in the daily check. Leave the
mouse and the keyboard alone meanwhile. On a Mac or a Windows with a screen:

```
T3DD_WINDOW_LOOP_TESTS=1 cargo test -p t3dd_system_ui --test window_file_dialog
```

Under Linux, without a screen; the test plays the portal and `zenity`:

```
T3DD_WINDOW_LOOP_TESTS=1 dbus-run-session -- xvfb-run --auto-servernum \
    sh -c 'xfwm4 & cargo test -p t3dd_system_ui --test desktop_file_dialog'
```

## For the developers of the engine

`crates/t3dd_system_ui/src/file_dialog.rs` (the request, its checks, the answers), `src/asked.rs` (the
requests kept, shared with the alerts), `src/shell/sheet.rs` (one box at a time over a window),
`src/shell/win32.rs` (the thread of a box of Windows, shared with the alerts), `src/shell/file_dialog/`
(AppKit, Windows; `desktop/` for Linux), `crates/t3dd_metal_bridge/src/system_sheet.rs` (the box attached
to a window), `crates/t3dd_win32_bridge/src/system_file_box.rs` (the box of Windows) and `box_thread.rs`
(what closes it).
