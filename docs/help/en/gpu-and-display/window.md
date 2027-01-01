# Windows

The module `window` opens the windows of the system and runs the loop of its events. That loop
runs on the main thread of the process, the only thread that speaks to the window system: the
engine's conductor then runs on a thread of its own. Every other thread — a command, an agent,
the editor — asks for a window, a change or a destruction through a queue; the loop applies the
requests at its next turn, between two events. Each event of the system is dated where it is
received and written into the ring of the window that the module `input` offers, so a key, a
click or a motion reaches the game by the same path as any other input.

## Not wired yet

The module is written; some of what this page describes waits for other parts of the engine.

- **A window shows the images of the module `present`** ([Presentation](present.md)): its
  surface is gone before the window closes, always. Under the systems of Apple the surface is
  made, resized and destroyed on the main thread; elsewhere its thread of presentation does it,
  and a window asked to close stays « closing » (`releasing`) without blocking the loop until its
  surface is gone, then closes. When the system takes the surfaces back (Android in the
  background), the event `window.surface_revoked` says it for each window, and
  `window.surface_restored` when it gives them back.
- **No game starts the module yet.** A game takes the module through its generated list of
  modules; the examples that open a window come with the presentation.
- **`window.display.config_retries` comes with its reader**, the boundary of Windows.
  `window.notice_capacity` sizes the ring of the notices of each window a thread of presentation
  reads; `window.display.poll_ms` is how often an output that presents reads the displays again;
  `window.surface_release_warn_ms` is the wait for a surface past which
  `window.surface_release_slow` is said, as an event and as a warning of the journal channel
  `window`: a fault to fix, never a closing cut short.
- **The displays say what winit gives.** Each display gives its position, size, scale and
  nominal refresh rate; its variable refresh range and its high dynamic range are read by the
  boundaries of the systems and by the presentation, later. A refresh rate the system does not
  give is left empty, never assumed, and so are the facts `display.any_hdr` and
  `display.any_variable_refresh` until something reads them.
- **The safe area is not read yet**: `window.get` says it is absent, and why. The state of the
  surface of each window (`none`, `creating`, `presenting`, `releasing`, `revoked`) and its
  holders are listed.
- **`window.set` undoes itself.** Its answer gives what it asked and the values before (`before`):
  give these back to `window.set`. `window.get` says what was done, and what was refused.

## Choosing the module

A new project takes the module for the game and the editor; a dedicated server and the tools
never have it. It requires `input`. Chosen and switched off at the start, it makes nothing: no
loop, no window, and the conductor keeps the main thread. Chosen and on at the start (in a
profile with a window), the facade gives it the main thread.

The main thread does not change hands while the engine runs. A module `window` switched on later,
in an engine whose conductor kept the main thread, is blocked by its name:
`module.blocked { capability: "window.main_thread" }`. Switch it on at the start, then start
again. Under tvOS and visionOS, where the library of windows has no path yet, it is blocked by its
name too (`window.system`).

A module that had the main thread keeps its loop for the life of the engine. Switched off
(`module.disable window`), it closes its windows and its loop waits without a window; switched on
again (`module.enable window`), or started again by a setting that reloads it, it hands its new
table and settings to that same loop, which takes them at its next turn. A start that does not
end (the module switched off again before it ran) gives its table back to the loop at once: the
next start takes it again. A setting changed between a start and the turn where the loop takes
it is kept.

If the loop leaves on a fault, or cannot start, every command that would make or change a window
answers `window.loop_failed`, and `window.status` says `loop_failed`: start the engine again.

**Without a display** (a session with no screen connected, or the last one unplugged), no window
can be made: `window.create` answers `window.no_display`, and `window.status` says
`no_display`. The module stays on, and takes windows again by itself as soon as a display is
back. Started again meanwhile (switched off and on, or reloaded by a setting), it is blocked by
its name, `module.blocked { capability: "window.display" }`, and switches on by itself when a
display appears.

## From a terminal

```
t3dd call window.create --args '{"title":"main","size_px":[1280,720]}'
t3dd call window.list --args '{"limit":8}'
t3dd call window.set --args '{"id":"0v1","cursor":"locked"}'
t3dd call window.set --args '{"id":"0v1","cursor_icon":"pointer"}'
t3dd call window.set --args '{"id":"0v1","mode":"borderless"}'
t3dd call window.set --args '{"id":"0v1","place":"on_display","place_display":1,"place_px":[40,40]}'
t3dd call window.set --args '{"id":"0v1","least_size_px":[640,360]}'
t3dd call window.destroy --args '{"id":"0v1"}'
t3dd call window.display.list
t3dd call window.status
```

- `window.create` takes `header`: `system` by default, or `own` for a header the interface draws
  ([The header of a window](window-header.md)); `window.list` says it.
- `window.create` answers the identifier of the window at once; the loop creates it at its next
  turn and sends `window.created`. A window the system refuses frees its slot, and its
  identifier is then refused (`window.stale_handle`). The event `window.create_refused` says it at once,
  and `window.get` of that identifier says why: the code and the reason of the system, or what was
  missing (a display, the window it was to be over). A title is at most
  `window.title_max_bytes` bytes; a longer one is refused.
- `window.set` changes the title, the size, the position, the mode (`windowed`, `borderless`,
  `exclusive`, on the display named by `display`), the cursor (`visible`, `hidden`, `confined`,
  `locked`), the shape of the cursor (`cursor_icon`: `default`, `pointer`, `text`, `crosshair`,
  `move`, `grab`, `grabbing`, `wait`, `progress`, `not-allowed`, `help`, `ew-resize`,
  `ns-resize`, `nesw-resize`, `nwse-resize`, `col-resize`, `row-resize`), the method of input, the frame, and shows, hides,
  minimises, maximises, brings to the front, or asks the attention of the player.
  `place` moves the window too, its corner `place_px` counted from the `desktop`, from a display
  (`on_display`, named by `place_display`) or from the window it is over (`in_parent`), or in the
  middle of that window (`centred_on_parent`, without `place_px`); never with `position_px`.
  `least_size_px` is the least size a person can give it (`[0,0]` for no limit). `composition_area`
  (x, y, width, height) says where the text being composed is: the list of the method of input opens
  beside it. `document_edited` marks its document as not saved, which macOS shows in the button that
  closes the window. `window.get` says the last three back. A call changes
  at least one of them; without one it is refused (`command.invalid_arguments`). Every change of
  one call is checked before any is sent, then all go to the loop together and are applied at the
  same turn; the answer says how many (`asked`), the values asked (`asked_values`) and those of
  before (`before`), field by field (none of before for a window not created yet). The answer comes
  before the loop serves the request. Then the system, or the program that holds the window, may
  adjust a change or refuse it. Read `window.get`: while `waiting` is true, a request waits; once it
  is false, the fields say what was done, and `refused` lists each change refused, with its `code`
  and its reason (`message`). A refusal stays in the list until the same change is taken. The event
  `window.change_refused` says at once how many changes of a request were refused. A cursor mode the
  system refused leaves the mode in force. The system never gives
  the focus to a window hidden or minimised: such a `focus` is refused (`window.focus_refused`)
  unless the same call shows the window or gives it back. While an earlier creation or change of
  the window still waits for the loop, the focus is asked of the system, which decides.
- A display named that `window.display.list` does not have is refused
  (`window.unknown_display`; before the loop has read the displays once, the loop judges it), and so is an exclusive mode on a display without a video mode of
  its own size (`window.system_refused`): a window never says a mode it does not have.
- `window.list` gives the windows from `cursor` (the slot its previous answer gives in
  `next_cursor`, absent when no slot further held a window; a window may go in between, and a
  next page be empty), at most `limit` of them (1 to 256). A window the loop is writing as the
  list reads it is never left out: the page ends before it and `next_cursor` is its slot. A
  `next_cursor` equal to the `cursor` asked (an empty page) means "retry after the next turn of
  the loop", never the end of the list; `window.status` counts such a window among the windows.
  A window being destroyed as the list reads it is not counted. Each window
  says the display its mode names (`display`) and the display the system gives it (`on_display`). A window being destroyed is no
  longer listed nor read.
- `window.list` says `own_surface` for a window its program draws in by a surface of its own: the
  engine presents nothing there. It says `own_close` for a window its program alone closes, as the
  main window, a menu or a tooltip of the editor: `window.destroy` is refused for it (`window.program_closes`).
- `window.destroy` answers the window as it was, from which `window.create` makes one equal in
  what it takes: its title, size, mode and display, frame and input of text. Its position, whether
  it was shown, minimised or maximised, and its cursor are given too, for `window.set` to apply
  after.
- An identifier that does not read as one, or a display named for the mode `windowed`, is a bad
  argument.
- `window.display.reread` asks the loop to read the displays at its next turn; its answer gives
  the reads finished so far (the one asked comes after them, though not always as the next: the
  loop may read the displays in between) and what the last one found added, removed and changed; the events of the
  displays say what the read asked finds.
- `window.status` says, beside the counts, the class the loop posed on the main thread
  (`window.pump_class`) and the class read back from the system (`not_readable` where nothing
  reads it).
- A full queue answers `window.busy`, and so does a read that crossed the writes of the loop:
  retry after the next turn of the loop.

## The cursor

The cursor is always the system's. `locked` holds it in place: where the system cannot lock it,
it is confined, hidden and put back at the centre after each move. `confined` keeps it inside the
window: where the system cannot confine it (macOS), the engine puts it back on the inner edge after
each move out, and, when the system says it left the window without telling the moves outside, at
the last place it was seen inside. The engine holds the cursor only while the window has the
focus; when the window takes the focus again, the cursor comes back inside.

A window is maximised when the system says so, whether a command, the person or the manager of the
windows did it: `window.get` follows (`maximized`). A window that fills the screen keeps the state it
had.

A window is minimised when the system says so; where the system does not say it, a window of no
size is taken as minimised, and a window that takes the focus is minimised no more. A window that
comes back in sight is not minimised, even while the system still says so. Wayland hides no window: one asked hidden stays on the screen, is said shown and goes on drawing. `window.get`
says a window `occluded` when the system says it out of sight, when it is minimised, or when it is
not shown. While a menu of the system is open, no window is said covered: the system tells it only once
the menu closes, and each window goes on drawing until then. The windows of the editor itself wait for
the menu to close, for the editor draws them on the thread the menu holds; one that came in sight meanwhile
draws at that very turn.
macOS says every window covered for an instant as it is shown: `window.sight_settle_ms` (1000) is how
long the engine waits before it believes it, the window drawing meanwhile. The editor follows the
same rule and the same setting for its own windows: opened behind a locked screen, it stops drawing
until its window comes in sight.
A window already covered by another, then minimised, is said minimised too, under macOS and X11.

Some managers of windows of Linux do nothing of a window asked minimised, and say nothing: the engine asks
the system for its state `window.sight_settle_ms` after it asked, and a window left in sight draws again.

The buttons of the mouse past the five the library names (left, right, middle, back, forward) are
numbered from 5, in the order the system gives them, on every system.

## The focus and the keys

The loop keeps which window has the focus. While no window of the process has it, no press, no
motion, no wheel, no touch and no text reaches the game; a release always does. When a window
loses the focus, every key and button it held is released for the game, so nothing stays held
when the player comes back. The keys some systems write by themselves when the focus moves are
never written: a key held for another application never reaches the game. The characters of
control a system puts in a text (a backspace, a return) are not text: the keys say them.

The wheel is written in lines. A scroll the system gives in pixels (a touchpad, a precise wheel)
is turned into lines by `window.scroll.pixels_per_line`, a count of pixels at the scale of one:
on a display at the scale of two, a line is twice as many pixels of the system.

## Closing

When the player closes a window, the event `window.close_requested` is sent. With
`window.close_policy = stop` (the default of a game), the engine stops in order: the windows close
through the loop, then the loop leaves. With `notify` (the default of the editor), nothing else
happens: the host decides.

## Cost

At rest the loop sleeps in the system: no timer, no wake, no read of the clock. A request wakes it
once per batch. An event of the input allocates nothing and takes no lock. The displays are read
again only when a window changes display (its centre against the list kept, no call to the
system), when its scale changes, when it shows again after being hidden, on a notice of the system
where there is one, and at `window.display.reread`; a move or a resize within one display, or out
of every display, reads nothing. A read that finds the same list writes nothing; one that finds
a change (a display plugged in or out, a cadence, a scale, a place, a size, or the high range,
the headroom now comprised, which follows the brightness) raises the version of the list, which a
reader on another thread compares in one load to the one it kept, and tells each module that shows
images, so that it reads the list again then, never at rest; a change of the headroom now alone
raises the version without telling the modules. Each thread that presents compares
the version at each of its turns and reads the high range of its display again when it moved. A
value of the high range the system gives as not a number is the same value from one read to the
next, never a change.
While a start waits for a display, or a module on finds none, the loop reads them at each of its
passages that the system gives, and never wakes itself for it. A display keeps its identity as long as the system gives it one
(macOS, X11, Wayland): two displays of the same model stay two; elsewhere (Windows, Android,
iOS) its name says it, by a hash that stays the same from one version of the engine to the
next.

## Settings that matter

| Setting | What it does |
|---------|--------------|
| `window.max` | the windows the table holds (taken when the module starts again) |
| `window.request_capacity` | the requests waiting for the next turn of the loop |
| `window.title_max_bytes` | the bytes of the title of a window (taken when the module starts again) |
| `window.pump_class` | the class of the main thread, posed when the loop attaches it |
| `window.initial_mode`, `window.initial_size_permille`, `window.ime_default`, `window.decorations_default` | what a new window takes when its command does not say |
| `window.close_policy` | what closing a window does: `stop` or `notify` |
| `window.allow_close`, `window.allow_minimize`, `window.allow_maximize`, `window.allow_resize` | what the person may do to the windows of the project, by the frame of the system as by a header of yours; all on by default. A command still does it. Under Linux, the frame of the system keeps its buttons: the one that closes does nothing, those that minimise and maximise still act. A window with a parent is left alone |
| `window.scroll.pixels_per_line` | the pixels of a line of the wheel at the scale of one, for a scroll the system gives in pixels |
| `window.menus_follow_desktop` | under X11, whether the menus and the tooltips over a window left on another virtual desktop are hidden with it (on by default); switch it off where the manager shows several desktops at once |
| `window.focus_settle_ms` | how long the menus and palettes over a window stay on top once the engine has lost the focus (100 ms by default, 0 to 1000): a system takes the focus from a window some time before it gives it to the next one; at 0 they may blink |
| `window.display.max`, `window.display.read_retries` | the displays listed, and the reads of the lists without a lock |

## The tests that open a window

Two checks of the loop need the real loop of the system on the main thread, and open a window:
the turns asked of the loop, and the loop left without a window once the module is switched off.
They run as one test, `winit_wait`, in one program, since the loop of the system is made once per
process. It never runs in the daily check nor in the CI, whose machines have no screen: without
the variable `T3DD_WINDOW_LOOP_TESTS` set to `1`, the program says `winit_wait` "ignored", with
the reason, and succeeds. On a machine with a screen:

```
T3DD_WINDOW_LOOP_TESTS=1 cargo test -p t3dd_platform --features conformance --test winit_wait
```

It takes about fifteen seconds; the window closes at its end. The counts of passages of the loop
it reads go to the error output.

The program takes the arguments of the standard test harness: `--list` lists the test without
running it, one or more filters, `--skip` (which needs its filter), `--exact`, `--ignored`,
`--include-ignored`, `--nocapture` or `--no-capture`, `--quiet`, `--format pretty`, `terse` or
`json`. `--format junit` is refused. An argument it does not know is refused by its name, and the
program ends with the code 2; a failed test ends it with the code 101.

A test skipped says "ignored", followed by its reason. The programs of tests that open a window,
this one and those of the presentation and of the graphics device, give these reasons:

| Reason | When |
|--------|------|
| `it opens a window: set T3DD_WINDOW_LOOP_TESTS=1 on a machine with a screen` | the variable does not ask the test |
| ``it runs only where `debug_assertions` holds`` | the program is built without the debug assertions (where the test is for the systems of Apple too, the reason names them: ``it runs only where `all(debug_assertions, target_os = "macos")` holds``) |
| `no adapter of this machine meets the floor` | no graphics adapter of the machine meets the floor of the engine |
| `the system sees no screen` | the system sees no screen |
| `no loop of windows here` | no loop of windows can be made on the machine; the error of the system goes to the error output |

## For an interface of the engine

A game reads the input. An interface written with the engine, such as the editor, registers a line of
the events (`WindowClient::serve_events`), called on the main thread:

- **A key** gives its place on the keyboard and its meaning under the layout of the keyboard. A text
  field reads the text instead: dead keys and methods of input compose there. It opens the method of
  input while it has the focus; without it, macOS composes no dead key.
- **The sign of each key** (`PlatformEvent::KeySigns`) is what a menu writes for a key read by its
  place: `Z` for `KeyW` on a French keyboard. macOS gives every sign at the start, and again when the
  person chooses another layout. Under Windows and Linux, the loop learns a sign at the first press of
  its key; a key that types another sign than before tells that the layout changed, and the loop
  forgets the others.
- **The pointer** gives its position in pixels of the window, from the top left corner of its inner
  area. It goes past the edges while a button is held. A locked cursor gives none.
- **A child window** names its parent and its role: a palette, a menu or a tooltip. It stays over its
  parent while the application has the focus, and closes before it. Under macOS and X11, it goes under the
  other windows when the application loses the focus. Hide it yourself there when you minimise its
  parent; Windows hides it. Under X11, where the manager of the windows sees no menu nor tooltip, the
  engine puts one over its window again when the manager changes the order of its windows, and hides it
  while its window is on another virtual desktop. A palette that is not resizable has a single button, the one that closes it.

Wayland, Android and iOS put no menu nor tooltip over a window where it is asked. The creation is
refused there with `window.child_unavailable`: draw the menu inside the window.

## Events

`window.created`, `window.destroyed`, `window.resized`, `window.moved`, `window.focus_changed`,
`window.occlusion_changed`, `window.visibility_changed`, `window.mode_changed`,
`window.close_requested`, `window.change_refused`, `window.create_refused`, `window.display_changed` (the display the system gives a window
changed), `window.display.added`, `window.display.removed`, `window.display.changed`. The facts `display.count`, `display.max_refresh_hz`, `display.any_hdr`
and `display.any_variable_refresh` follow the displays, published at their first read and at
each change.
