# The alerts and the notifications of the system

The module `system_ui` asks a person a question, or tells something, in an alert of the system. The
system draws it, so it looks right, it follows the keyboard, and a screen reader reads it. A
notification speaks to a person who is in another program.

| System | Alerts | Notifications |
|--------|--------|---------------|
| macOS | served: a sheet attached to the window | not shown yet: each is refused, and the reason is said |
| Windows, Linux and the others | not available yet: the interface shows its own dialog, for the same request | not available yet: refused |

A new project does not take the module; it requires `window`. The editor does not use these alerts yet:
it asks its own.

## Ask a question

```text
t3dd call system_ui.alert.create --args '{"level":"warning","title":"Delete the level?",
  "message":"It cannot be undone.","buttons":[
  {"words":"Delete","role":"destructive"},
  {"words":"Cancel","role":"cancel"}]}'
t3dd call system_ui.alert.wait --args '{"request":"1","timeout_ms":5000}'
```

To tell something, give the title alone: the system adds its own button (OK, in the language of the
person).

| Field | Meaning |
|-------|---------|
| `title` | the question, or what happened, in a few words; the one field you must give |
| `message` | the rest |
| `level` | `info` (the default), `warning`, `error` |
| `buttons` | three at most; each has `words`, a `role` and `enter` |
| `parent` | the window the alert is attached to; absent, the window in use, else that of the last alert that waits, else of the last box of files, else the first one a person sees |
| `person_only` | a person alone may answer |

| Role | Meaning |
|------|---------|
| `action` | the default: it acts, and loses nothing |
| `cancel` | it gives up, and loses nothing. From two buttons on, one is `cancel`. Escape presses it, unless Enter does |
| `destructive` | it loses work |

**Enter never loses work.** Mark with `enter` the button Enter presses. A `destructive` one is refused.
With none marked, Enter presses `cancel` when a button loses work or when the alert is `person_only`,
else the first button. A button of macOS has one key: when Enter presses `cancel`, or the one button of
the system, Escape does nothing.

`create` answers at once: the number of the request, and `path`.

- `system`: the system shows the alert.
- `absent`: this system shows none. The interface shows its own dialog and answers the same request.

`wait` answers `answered`, the number of the button from zero, and who answered: `person`, `command` or
`system`. It answers `pending` when the delay passed: ask again.

Alerts of one window show one after the other. An alert holds nothing: the images, the simulation and
the main thread go on.

## Who may answer

**No command presses a button.** A program or an AI asks an alert, reads it by `system_ui.alert.list`,
awaits it, or closes it by `system_ui.alert.destroy`. A closed alert answers the button that loses
nothing, and says `command`. An agreement that needs a person takes the origin `person` alone.

For a `person_only` alert:

- the dialog of the interface takes a button from the event of a person alone; a simulated event is
  refused by `system_ui.alert.person_only`;
- the alert waits for the release of the mouse, so that a press begun before it chooses nothing.

An alert whose window closes, or whose module is switched off, answers the button that loses nothing
and says `system`.

## From Rust

```rust,ignore
let Some(ui) = system_ui(world) else { return };        // the module is absent or off
let request = ui.open_alert(alert)?;
match ui.alert(request) {                               // at each turn: an answer wakes the loop
    Some(AlertState::Answered(answer)) => run(answer.button, answer.origin),
    Some(AlertState::Absent) => show_our_dialog(request),
    _ => {}                                             // it waits: the images go on
}
```

An alert `Absent` is yours to show. Answer it by `ui.answer_absent_alert(request, button, origin)`, with
the origin of the event that pressed the button. When its window closes, close your dialog and call
`ui.close_alert(request)`: the system does not do it for you.

## Notifications

```text
t3dd call system_ui.notification.create --args '{"title":"The import is done","body":"42 files"}'
t3dd call system_ui.notification.status --args '{}'
```

The system shows a notification, or refuses it. The engine never draws one in its place: say the words
in your line of state. **Today each one is refused**: the part that hands them to the system is not
written.

| Reason | Meaning | What to do |
|--------|---------|------------|
| `system_ui.notification.disabled` | switched off by `system_ui.notification.enabled` | switch it on |
| `system_ui.notification.no_bundle` | macOS: the program does not run from an application bundle, as in development | nothing yet |
| `system_ui.unavailable` | the engine does not show them on this system yet | nothing yet |

## Commands and events

| Command | Effect |
|---------|--------|
| `system_ui.alert.create`, `.wait`, `.destroy` | ask an alert, await its answer, close it with the button that loses nothing |
| `system_ui.alert.list` | the alerts that wait: words, buttons, roles, where they stand |
| `system_ui.notification.create`, `.status` | ask a notification; read why none is shown |
| `system_ui.status` | `alert`: `system` or `absent`; `alerts_waiting` |

| Event | Its words |
|-------|-----------|
| `system_ui.alert.answered` | the request, the button from zero, then who answered: 0 a person, 1 a command, 2 the system |
| `system_ui.notification.refused` | 0 switched off, 1 not available, 2 no bundle |

| Code | Meaning | What to do |
|------|---------|------------|
| `system_ui.alert.invalid` | the request does not make an alert | the message names the rule |
| `system_ui.alert_destructive_default` | Enter would press the button that loses work | mark another button, or none |
| `system_ui.alert.unknown` | the request is answered, forgotten, or has no such button | read `system_ui.alert.list` |
| `system_ui.alert.person_only` | a person alone may choose this button | ask the person, or close the alert |
| `system_ui.busy` | too many alerts wait | answer or close one |
| `system_ui.notification.invalid` | the notification has no title | give one |
| `system_ui.unavailable` | the module was switched off since | switch it on |

## Settings

| Setting | Values | Default | Effect |
|---------|--------|---------|--------|
| `system_ui.os_dialog.queue` | 1 to 256 | 8 | the most alerts that wait for an answer |
| `system_ui.os_dialog.answers_kept` | 1 to 256 | 16 | the alerts whose answer is kept |
| `system_ui.os_dialog.wait_max_ms` | 0 to 60000 | 5000 | the longest wait of `system_ui.alert.wait` |
| `system_ui.os_dialog.look_every_ms` | 10 to 1000 | 50 | how often an alert that cannot show yet is tried again; also the longest step of `system_ui.alert.wait`, which gives its thread back between two |
| `system_ui.notification.enabled` | true, false | true | whether the system may be asked to show a notification |

## Cost

Nothing at rest: no thread, no timer, no allocation. A turn of the main thread reads one flag.

## The test that shows alerts

One test shows alerts over real windows and answers them. It never runs in the daily check. Leave the
mouse and the keyboard alone meanwhile. On a Mac with a screen:

```
T3DD_WINDOW_LOOP_TESTS=1 cargo test -p t3dd_system_ui --test window_alert
```

## For the developers of the engine

`crates/t3dd_system_ui/src/alert.rs` (the request, its checks, the answers), `src/asked.rs` and
`src/shell/sheet.rs` (the requests kept and the main thread, shared with the boxes of files),
`src/shell/alert/` (AppKit), `src/notification.rs`, `crates/t3dd_metal_bridge/src/system_sheet.rs` (the
alert attached to a window).
