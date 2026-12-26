# The boxes of files of the system

The module `system_ui` asks a person for files to open, a file to save to, or a folder, in the box of the
system. The person finds there their own places, their tags and their last folders. The engine never
draws a box of files.

| System | Boxes of files |
|--------|----------------|
| macOS | served: a sheet attached to the window |
| Windows | served: a box over the window, which takes no click meanwhile |
| Linux and the others | not available yet: nothing opens, and the answer says `blocked` |

A new project does not take the module; it requires `window`. The editor does not use these boxes yet: it
opens its own.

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
| `title` | what the choice is for, in a few words: the message of the box under macOS, its title bar under Windows |
| `filters` | the files that may be chosen: each has a `name` and its `extensions`, without the point; none for every file. macOS greys the other files and shows no name. It reads an extension as a kind of file: `jpg` lets `jpeg` through too. Windows lists the names, and the person takes one filter at a time |
| `start_dir` | the folder shown first, by its whole path; absent or not there, the last one the person used. Under Windows, a folder of a computer that does not answer delays the box, until the system stops looking for it |
| `name` | the name written first; with `save` alone. A name written without an end takes the one of the filter |
| `parent` | the window the box is attached to; absent, the window in use, else that of the last alert that waits, else of the last box of files, else the first one a person sees |

`create` answers at once: the number of the request, and `path`.

- `system`: the system shows the box.
- `blocked`: the engine shows none on this system yet. There is no request, and `reason` says why.

`wait` answers one of three states.

| `state` | Meaning |
|---------|---------|
| `answered` | `paths` holds the whole paths chosen |
| `cancelled` | nothing was chosen; `origin` says who closed the box: `person`, `command` or `system` |
| `pending` | the delay passed: ask again |

Boxes of one window show one after the other, and after an alert of the same window. A box holds nothing:
the images, the simulation and the main thread go on.

## What the box does not do

- **It reads and writes no file.** It gives paths; the command that follows opens or saves.
- **No command chooses in it.** A program or an AI asks a box, reads it by `system_ui.file_dialog.list`,
  awaits it, or closes it by `system_ui.file_dialog.destroy`. Paths come from a person alone.
- **A name taken**: the system itself asks the person before a file that exists is chosen to save to.
  Closing the box by a command closes that question too.

A box whose window closes, whose module is switched off, or that the system takes away itself, is
cancelled and says `system`.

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
| `system_ui.file_dialog.list` | the boxes that wait: what they ask, the first folder (`start_dir`) and the first name (`name`) included, and where they stand: `asked`, it waits for its turn; `open`, the system has the box. A first folder on a computer that does not answer can keep it off the screen for a while |
| `system_ui.status` | `file_dialog`: `system` or `blocked`; `file_dialogs_waiting` |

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
apart. Under Windows, `system_ui.os_dialog_class` is the class of the thread that holds a box, and
`system_ui.os_dialog.stack_bytes` its stack, as for an alert.

## Cost

Nothing at rest: no thread, no timer, no allocation. A turn of the main thread reads one flag. Under
Windows, a box shown has its thread, which ends with it: the system holds the thread that shows a box, and
never the one of the windows.

## The test that shows boxes

One test shows boxes over a real window and closes them. It never runs in the daily check. Leave the
mouse and the keyboard alone meanwhile. On a Mac or a Windows with a screen:

```
T3DD_WINDOW_LOOP_TESTS=1 cargo test -p t3dd_system_ui --test window_file_dialog
```

## For the developers of the engine

`crates/t3dd_system_ui/src/file_dialog.rs` (the request, its checks, the answers), `src/asked.rs` (the
requests kept, shared with the alerts), `src/shell/sheet.rs` (one box at a time over a window),
`src/shell/win32.rs` (the thread of a box of Windows, shared with the alerts), `src/shell/file_dialog/`
(AppKit, Windows), `crates/t3dd_metal_bridge/src/system_sheet.rs` (the box attached to a window),
`crates/t3dd_win32_bridge/src/system_file_box.rs` (the box of Windows) and `box_thread.rs` (what closes
it).
