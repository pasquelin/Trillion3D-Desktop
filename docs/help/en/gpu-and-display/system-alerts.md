# The alerts and the notifications of the system

The module `system_ui` asks a person a question, or tells something, in an alert of the system. The
system draws it, so it looks right, it follows the keyboard, and a screen reader reads it. A
notification speaks to a person who is in another program.

| System | Alerts | Notifications |
|--------|--------|---------------|
| macOS | served: a sheet attached to the window | served, for a program that runs from an application bundle |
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
t3dd call system_ui.notification.create --args '{"title":"The import is done","body":"42 files","action":"Show"}'
t3dd call system_ui.notification.wait --args '{"request":"1","timeout_ms":5000}'
t3dd call system_ui.notification.status --args '{}'
```

| Field | Meaning |
|-------|---------|
| `title` | what happened, in a few words; the one field you must give |
| `body` | the rest |
| `level` | `info` (the default), `warning`, `error`; macOS shows the three alike |
| `action` | the words of its button; absent, it has none. A press on the body is told too |
| `replaces` | the request of the notification this one takes the place of; it leaves the screen once the system took this one |

The system shows a notification, or refuses it. The engine never draws one in its place: say the words
in your line of state.

`create` answers at once: `system` and the number of the request, or `refused`, the `reason`, and the
`hint`, what to do. **The person has the last word.** At the first notification, macOS asks them whether
they allow this program; it asks once. If they refuse, the event `system_ui.notification.refused` says it.

`wait` answers `activated` (a person pressed it; `by_action` says if it was its button), `dismissed`,
`refused`, or `pending` when the delay passed. macOS does not say that a person ignored one: it stays in
`system_ui.notification.list` until you close it, or until newer ones push it out
(`system_ui.notification.kept`). The notifications leave the screen when the module stops.

`status` asks the person nothing. Its `authorization` is what they said when it was last read: `granted`,
`denied`, `not_asked`, or `unknown` before the first reading. Each call has it read again, and so does each call
of `system_ui.status`.

| Reason | Meaning | What to do |
|--------|---------|------------|
| `system_ui.notification.disabled` | switched off by `system_ui.notification.enabled` | switch it on |
| `system_ui.notification.no_bundle` | macOS: the program does not run from an application bundle, as in development | make the bundle and open the program from it, below |
| `system_ui.notification.denied` | macOS: the person refuses the notifications of this program, or macOS did for them | allow the program in the settings of the system, page Notifications |
| `system_ui.notification.failed` | macOS did not take this one | ask it again |
| `system_ui.unavailable` | the engine does not show them on this system yet | nothing yet |

### See them in development

macOS ends a bare program that calls its centre of notifications: the engine reads the bundle first, and
refuses. Put the editor in a small bundle, signed on your machine alone:

```
cargo xtask call dev.notification_bundle.create --args '{"release": true}'
```

Run the line its result gives in `open`: macOS refuses, without asking the person, the notifications of a
program started by its path inside the bundle. The bundle is in the target directory; nothing is installed.
`dev.notification_bundle.clear` removes it. The editor made again is a new program for macOS, which may
ask you again. Close the editor opened from the bundle before you make it again: else macOS brings the old
one back in front.

## Commands and events

| Command | Effect |
|---------|--------|
| `system_ui.alert.create`, `.wait`, `.destroy` | ask an alert, await its answer, close it with the button that loses nothing |
| `system_ui.alert.list` | the alerts that wait: words, buttons, roles, where they stand |
| `system_ui.notification.create`, `.wait`, `.destroy` | ask a notification, await what a person did, take it off the screen |
| `system_ui.notification.list` | the notifications that wait for a person |
| `system_ui.notification.status` | shown or refused, why, what to do, the bundle, what the person said |
| `system_ui.status` | `alert`: `system` or `absent`; `alerts_waiting`; `notification`: `system` or `refused`; `notifications_waiting` |

| Event | Its words |
|-------|-----------|
| `system_ui.alert.answered` | the request, the button from zero, then who answered: 0 a person, 1 a command, 2 the system |
| `system_ui.notification.refused` | why: 0 switched off, 1 not available, 2 no bundle, 3 the person refuses, 4 the system did not take it; then the request, 0 when it has none |
| `system_ui.notification.activated` | the request, then 1 for its button, 0 for its body |
| `system_ui.notification.dismissed` | the request, then who closed it: 0 a person, 1 a command, 2 the system |

| Code | Meaning | What to do |
|------|---------|------------|
| `system_ui.alert.invalid` | the request does not make an alert | the message names the rule |
| `system_ui.alert_destructive_default` | Enter would press the button that loses work | mark another button, or none |
| `system_ui.alert.unknown` | the request is answered, forgotten, or has no such button | read `system_ui.alert.list` |
| `system_ui.alert.person_only` | a person alone may choose this button | ask the person, or close the alert |
| `system_ui.busy` | too many alerts wait | answer or close one |
| `system_ui.notification.invalid` | the notification has no title a person can see, or its button no such words | the message says which |
| `system_ui.notification.unknown` | no notification of this request is kept | read `system_ui.notification.list` |
| `system_ui.unavailable` | the module was switched off since | switch it on |

## Settings

| Setting | Values | Default | Effect |
|---------|--------|---------|--------|
| `system_ui.os_dialog.queue` | 1 to 256 | 8 | the most alerts that wait for an answer |
| `system_ui.os_dialog.answers_kept` | 1 to 256 | 16 | the alerts whose answer is kept |
| `system_ui.os_dialog.wait_max_ms` | 0 to 60000 | 5000 | the longest wait of `system_ui.alert.wait` and `system_ui.notification.wait` |
| `system_ui.os_dialog.look_every_ms` | 10 to 1000 | 50 | how often an alert that cannot show yet is tried again; also the longest step of `system_ui.alert.wait`, which gives its thread back between two |
| `system_ui.notification.enabled` | true, false | true | whether the system may be asked to show a notification |
| `system_ui.notification.sound` | true, false | false | whether a notification plays the sound of the system |
| `system_ui.notification.while_in_front` | true, false | true | whether one shows on the screen while the program is in front too; off, it goes in silence to the centre of notifications |
| `system_ui.notification.kept` | 1 to 256 | 16 | the most notifications that wait for a person, the ones replaced left out; past it, the oldest goes. Also the most questions macOS holds before the person answers |

## Cost

Nothing at rest: no thread, no timer, no allocation. A turn of the main thread reads one flag for the
alerts, three for the notifications. The centre of the system is reached at the first need.

## The test that shows alerts

One test shows alerts over real windows and answers them. It never runs in the daily check. Leave the
mouse and the keyboard alone meanwhile. On a Mac with a screen:

```
T3DD_WINDOW_LOOP_TESTS=1 cargo test -p t3dd_system_ui --test window_alert
```

## For the developers of the engine

`crates/t3dd_system_ui/src/alert.rs` (the request, its checks, the answers), `src/asked.rs` and
`src/shell/sheet.rs` (the requests kept and the main thread, shared with the boxes of files),
`src/shell/alert/` (AppKit), `src/notification.rs` and `src/shell/notification/` (the notifications),
`crates/t3dd_metal_bridge/src/system_sheet.rs` (the alert attached to a window) and
`system_notification.rs` (the centre of notifications), `xtask/src/notification_bundle.rs`.
