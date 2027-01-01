# The alerts and the notifications of the system

The module `system_ui` asks a person a question, or tells something, in an alert of the system. The
system draws it, so it looks right, it follows the keyboard, and a screen reader reads it. A
notification speaks to a person who is in another program.

| System | Alerts | Notifications |
|--------|--------|---------------|
| macOS | served: a sheet attached to the window | served, for a program that runs from an application bundle |
| Windows | served: a message box over the window; an alert for a person alone is `absent` | served |
| Linux | `absent`: the interface shows its own dialog, for the same request; `system` once the person chose the program `zenity` ([below](#an-alert-under-linux)) | served: those of the desktop |
| the others | `absent`, as under Linux | not available yet: refused |

A new project does not take the module; it requires `window`. The editor asks its own questions with the
same alerts. One box shows at a time: yours waits while the editor asks, then opens by itself. One of
yours on the screen stays, and the editor asks before your next one.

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
| `buttons` | four at most (three under Windows, where an alert of four is absent); each has `words`, a `role` and `enter` |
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
- `absent`: this system shows none, or not this one. The interface shows its own dialog and answers the
  same request.

`wait` answers `answered`, the number of the button from zero, and who answered: `person`, `command` or
`system`. It answers `pending` when the delay passed: ask again.

Alerts of one window show one after the other. An alert holds nothing: the images, the simulation and
the main thread go on.

### Under Windows

The buttons have the words of Windows, in the language of the person. Your words come under the message,
numbered in the order of the buttons.

| Buttons you give | Buttons of Windows |
|------------------|--------------------|
| none, or one | OK |
| two | OK, Cancel |
| three | Yes, No, Cancel |

Your `cancel` button is always Cancel, the last one. The others keep their order. The number `wait` gives
is the one of your request. Ask a question that Yes and No answer.

Long words are cut there, and end with `…`: the box does not scroll, and its buttons would leave the screen.
The title and the message keep 20 lines and 1200 signs together, the words of a button 80 signs on one line.
Three settings change these numbers, for the next alert: `system_ui.os_dialog.text_lines_most`,
`.text_signs_most` and `.button_signs_most`. A sign is what a person sees as one, an emoji or an accented
letter comprised, and `…` counts. `system_ui.alert.list` gives the words whole.

An alert `person_only` answers `absent`: the words of Windows say too little for it.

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

### An alert under Linux

The desktops of Linux have no alert: yours is shown (`absent`). A person may choose the program `zenity`
instead, by `system_ui.os_dialog.linux_alert`. The button Enter presses, Escape and the window closed then
answer as elsewhere. Where the program is not installed, or shows nothing, the alert becomes `absent`: show
yours. An alert `person_only` is never given to it: any program of that name could answer for the person.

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
| `level` | `info` (the default), `warning`, `error`; the system shows the three alike |
| `action` | the words of its button; absent, it has none. A press on the body is told too |
| `replaces` | the request of the notification this one takes the place of; it leaves the screen once the system took this one |

The system shows a notification, or refuses it. The engine never draws one in its place: say the words
in your line of state.

`create` answers at once: `system` and the number of the request, or `refused`, the `reason`, and the
`hint`, what to do. **The person has the last word.** At the first notification, macOS asks them whether
they allow this program; it asks once. If they refuse, the event `system_ui.notification.refused` says it. Windows and Linux ask nothing: they follow what the
person chose in their settings.

`wait` answers `activated` (a person pressed it; `by_action` says if it was its button), `dismissed`,
`refused`, or `pending` when the delay passed. Its `origin` says who ended it. macOS and Windows do not say that a person ignored one: it stays in
`system_ui.notification.list` until you close it, or until newer ones push it out
(`system_ui.notification.kept`). macOS does not always say that a person closed one either: it then stays
`pending`, and never becomes `dismissed`. Do not wait for that answer without an end. The notifications leave the screen when the module stops.

`status` asks the person nothing. Its `authorization` is what they said when it was last read: `granted`,
`denied`, `not_asked`, or `unknown` before the first reading. Each call has it read again, and so does each call
of `system_ui.status`. `asking` means that macOS asks the person now and waits for their answer: they refused
nothing. Tell them to answer the question of macOS. Linux does not say what the person chose: `unknown`,
or `denied` once its portal refused one for them.

| Reason | Meaning | What to do |
|--------|---------|------------|
| `system_ui.notification.disabled` | switched off by `system_ui.notification.enabled` | switch it on |
| `system_ui.notification.no_bundle` | macOS: the program does not run from an application bundle, as in development | make the bundle and open the program from it, below |
| `system_ui.notification.denied` | the person refuses the notifications of this program, or the system did for them | allow the program in the settings of the system, page Notifications |
| `system_ui.notification.failed` | the system did not take this one; under Windows and Linux, `system_ui.app_id` may hold another sign than letters, digits, dots, dashes and low lines | ask it again |
| `system_ui.notification.no_service` | Linux: nothing on the desktop shows notifications, or the program runs without a session of a desktop | start the notifications of the desktop, or install a program that shows them, such as dunst or mako; then ask it again |
| `system_ui.notification.silent` | Linux: the desktop did not answer in time | ask it again; on a slow machine, raise `system_ui.os_dialog.portal_answer_ms` |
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

### The identity of a program under Windows

Windows shows the notifications of a program it knows. At the first one, the engine writes the program in
the registry of the person: `HKEY_CURRENT_USER\Software\Classes\AppUserModelId\<identity>`, with its name.
It asks for no right. A reading of `status` writes nothing. `system_ui.app_id` and `system_ui.app_name` give the identity and the name. Left empty,
they are those the program gives itself (`SystemUiModule::known_as`), else made of the name of its file, with a fingerprint
when that name holds another sign than letters, digits, dots, dashes and low lines. The
entry stays after the program ends.

To take the name away, call `system_ui.notification.clear` while the program runs. It takes its
notifications away too, and removes the entry when nothing else is in it. Without the program, run this in
PowerShell. `system_ui.notification.status` gives the identity, as `bundle`:

```
Remove-Item 'HKCU:\Software\Classes\AppUserModelId\<identity>'
```

The next notification of the program writes it again.

Long words are cut, and end with `…`: Windows takes 5 KiB for a notification, and shows a few lines.

A click is told while the program runs. A notification whose time passed waits in the centre of Windows.

### Under Linux

The service of notifications of the desktop shows them: that of GNOME, KDE Plasma, Xfce, or a program such as
dunst or mako. In a sandbox (Flatpak, Snap), the portal of the desktop comes first, then the service.
`system_ui.notification.linux_way` chooses one alone. `way` says which one was asked, in `wait`, `list` and
`status`: `service` or `portal`. Out of a sandbox, keep `portal` for a trial: it does not know your program, and may
take a notification it never shows.

| What happens | What `wait` answers |
|--------------|---------------------|
| the person presses the body or the button | `activated`, `person` |
| the person closes it | `dismissed`, `person`; the portal does not say it: the notification stays `pending` |
| its time passes, and the desktop does not keep it | `dismissed`, `system` |
| the desktop, or its service, stops | `dismissed`, `system` |
| nothing shows notifications, or nothing answers | `refused`, with `no_service` or `silent` |

- The first `status` may still say `system`: the desktop is being looked at. Call once more.
- `system_ui.app_id` is told to the desktop with each notification. Give it the name of your file `.desktop`, without its
  end: the desktop then shows your icon, and the choices of the person for your program.
- A desktop that shows no button still shows the notification.
- With `while_in_front` off, a notification asked while the program is in front has a low urgency and no sound. GNOME
  puts it in its list alone. Another desktop may still show it.
- A service that answers too late may still show a notification said `silent`. The portal is asked to take it away.
- A change of `system_ui.os_dialog.portal_answer_ms` serves the next notification once the desktop shows none of your
  program.

## Commands and events

| Command | Effect |
|---------|--------|
| `system_ui.alert.create`, `.wait`, `.destroy` | ask an alert, await its answer, close it with the button that loses nothing |
| `system_ui.alert.list` | the alerts that wait: words, buttons, roles, where they stand |
| `system_ui.notification.create`, `.wait`, `.destroy` | ask a notification, await what a person did, take it off the screen |
| `system_ui.notification.list` | the notifications that wait for a person; `over`: the last ones that ended, and whether a person touched each (`by_person`) |
| `system_ui.notification.clear` | Windows: takes the notifications away, then the name of the program out of the registry; answers the identity and the name taken off. The next notification registers it again. Refused elsewhere: under macOS, `cargo xtask call dev.notification_bundle.clear` removes the local bundle |
| `system_ui.notification.status` | shown or refused, why, what to do, `bundle` (macOS: the identity of the bundle; Windows and Linux: the identity of the program), what the person said, `way` under Linux |
| `system_ui.status` | `alert`: `system` or `absent`; `alerts_waiting`; `boxes_held`: the program shows a box of its own, or is about to, and the next ones of the module wait; `notification`: `system` or `refused`; `notifications_waiting` |

| Event | Its words |
|-------|-----------|
| `system_ui.alert.answered` | the request, the button from zero, then who answered: 0 a person, 1 a command, 2 the system |
| `system_ui.notification.refused` | why: 0 switched off, 1 not available, 2 no bundle, 3 the person refuses, 4 the system did not take it, 5 nothing on the desktop shows them, 6 the desktop did not answer; then the request, 0 when it has none |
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
| `system_ui.os_dialog.linux_alert` | `absent`, `zenity` | `absent` | Linux: what shows the alerts; taken by the next one |
| `system_ui.os_dialog.text_lines_most` | 5 to 100 | 20 | Windows, and `zenity` under Linux: the most lines of the title and the message of an alert, together; the end is left out, and `…` says it |
| `system_ui.os_dialog.text_signs_most` | 100 to 10000 | 1200 | Windows, and `zenity` under Linux: the most signs of the title and the message of an alert, together, `…` comprised |
| `system_ui.os_dialog.button_signs_most` | 10 to 200 | 80 | Windows: the most signs of the words of a button, on one line, `…` comprised |
| `system_ui.os_dialog.stack_bytes` | 1048576 to 67108864 | 1048576 | Windows: the stack of the thread of an alert or of a box of files, where what other programs add to the boxes of the system runs |
| `system_ui.notification.enabled` | true, false | true | whether the system may be asked to show a notification |
| `system_ui.notification.sound` | true, false | false | whether a notification plays the sound of the system |
| `system_ui.notification.while_in_front` | true, false | true | whether one shows on the screen while the program is in front too; off, it goes in silence to the centre of notifications |
| `system_ui.notification.kept` | 1 to 256 | 16 | the most notifications that wait for a person, the ones replaced left out; past it, the oldest goes |
| `system_ui.notification.stop_wait_ms` | 0 to 5000 | 500 | the longest the end of the module, or of the program, waits for Windows, or for the desktop of Linux, to take the last notifications away; past it, they may stay in the centre |
| `system_ui.notification.linux_way` | `auto`, `service`, `portal` | `auto` | what shows the notifications under Linux; taken by the next one |
| `system_ui.os_dialog.portal_answer_ms` | 100 to 60000 | 5000 | Linux: how long the desktop has to answer each question about a notification; also for the boxes of files |
| `system_ui.app_id` | 0 to 128 letters, digits, `.`, `-`, `_` | empty | the identity of the program for Windows and for the desktop of Linux |
| `system_ui.app_name` | 0 to 128 bytes | empty | the name of the program on its notifications and in the bar of its alerts, under Windows; on its notifications, under Linux |
| `system_ui.os_dialog_class` | `critical`, `prompt`, `standard`, `economy`, `idle` | `prompt` | the class of the threads that show a box of the system or hand it a notification, under Windows: a person waits for them; that of the thread of the notifications, under Linux |

The last three are read when the module starts.

## Cost

Nothing at rest: no thread, no timer, no allocation. A turn of the main thread reads one flag for the
alerts, three for the notifications. The centre of the system is reached at the first need.

Under Windows, each alert shown has its thread, which ends with it: the box of Windows holds the thread that
opens it. Under Windows and Linux, the first notification, or the first reading of what the person chose, makes
one more, which sleeps until the module stops. Under Linux, it holds one connection to the desktop.

## The tests that show alerts and notifications

One test shows alerts over real windows and answers them. It never runs in the daily check. Leave the
mouse and the keyboard alone meanwhile. On a Mac or a Windows with a screen:

```
T3DD_WINDOW_LOOP_TESTS=1 cargo test -p t3dd_system_ui --test window_alert
```

`window_notification` shows three notifications under Windows, reads them back in its centre, and takes them away.
Under Linux, `desktop_notification` plays the desktop itself, on a bus of its own; its first lines say how to run it.

## For the developers of the engine

`crates/t3dd_system_ui/src/alert.rs` (the request, its checks, the answers), `src/asked.rs` and
`src/shell/sheet.rs` (the requests kept and the main thread, shared with the boxes of files),
`src/shell/alert/` (AppKit and Windows), `src/notification.rs` and `src/shell/notification/` (the notifications: `center.rs` for
macOS, `asker.rs` for the thread of Windows and Linux, `win32.rs`, `desktop.rs` for Linux), `src/bus.rs` (the bus of
Linux, shared with the boxes of files),
`crates/t3dd_metal_bridge/src/system_sheet.rs` (the alert attached to a window) and
`system_notification.rs` (the centre of notifications), `crates/t3dd_win32_bridge/src/system_alert.rs` (the
message box of Windows), `xtask/src/notification_bundle.rs`.
