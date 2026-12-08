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

- **A window shows no image yet.** The surface a window is drawn into belongs to the module
  `present`, which comes later: until then a window is empty.
- **No game starts the module yet.** A game takes the module through its generated list of
  modules; the examples that open a window come with the presentation.
- **Some settings come with their first reader.** `window.notice_capacity`,
  `window.display.poll_ms`, `window.surface_release_warn_ms` and `window.display.config_retries`
  are declared by the parts of the engine that read them (the presentation, the boundary of
  Windows).
- **The displays say what winit gives.** Each display gives its position, size, scale and
  nominal refresh rate; its variable refresh range and its high dynamic range are read by the
  boundaries of the systems, later. A refresh rate the system does not give is left empty, never
  assumed.
- **`window.set` cannot be undone yet.** Its answer gives the values it changed.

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

## From a terminal

```
t3dd call window.create --args '{"title":"main","size_px":[1280,720]}'
t3dd call window.list
t3dd call window.set --args '{"id":"0v1","cursor":"locked"}'
t3dd call window.set --args '{"id":"0v1","mode":"borderless"}'
t3dd call window.destroy --args '{"id":"0v1"}'
t3dd call window.display.list
t3dd call window.status
```

- `window.create` answers the identifier of the window at once; the loop creates it at its next
  turn and sends `window.created`. A window the system refuses frees its slot, and its
  identifier is then refused (`window.stale_handle`).
- `window.set` changes the title, the size, the position, the mode (`windowed`, `borderless`,
  `exclusive`), the cursor (`visible`, `hidden`, `confined`, `locked`), the method of input, the
  frame, and shows, hides, minimises, maximises, brings to the front, or asks the attention of
  the player. The system may adjust or refuse a change: `window.get` says what it did.
- `window.destroy` answers the window as it was, from which `window.create` makes an equal one.
- A full queue answers `window.busy`: retry after the next turn of the loop.

## The focus and the keys

The loop keeps which window has the focus. While no window of the process has it, no press, no
motion, no wheel, no touch and no text reaches the game; a release always does. When a window
loses the focus, every key and button it held is released for the game, so nothing stays held
when the player comes back. The keys some systems write by themselves when the focus moves are
never written: a key held for another application never reaches the game.

## Closing

When the player closes a window, the event `window.close_requested` is sent. With
`window.close_policy = stop` (the default of a game), the engine stops in order: the windows close
through the loop, then the loop leaves. With `notify` (the default of the editor), nothing else
happens: the host decides.

## Cost

At rest the loop sleeps in the system: no timer, no wake, no read of the clock. A request wakes it
once per batch. An event of the input allocates nothing and takes no lock. The displays are read
again only at an event of a window that may change them, or at `window.display.reread`.

## Settings that matter

| Setting | What it does |
|---------|--------------|
| `window.max` | the windows the table holds (taken when the module starts again) |
| `window.request_capacity` | the requests waiting for the next turn of the loop |
| `window.pump_class` | the class of the main thread, posed when the loop attaches it |
| `window.initial_mode`, `window.initial_size_permille`, `window.ime_default` | what a new window takes when its command does not say |
| `window.close_policy` | what closing a window does: `stop` or `notify` |
| `window.display.max`, `window.display.read_retries` | the displays listed, and the reads of the lists without a lock |

## The tests that open a window

Two tests of the loop need the real loop of the system on the main thread, and open a window:
the turns asked of the loop, and the loop left without a window once the module is switched off.
They never run in the daily check nor in the CI, whose machines have no screen: without the
variable `T3DD_WINDOW_LOOP_TESTS` set to `1`, their program says "skipped" and succeeds. On a
machine with a screen:

```
T3DD_WINDOW_LOOP_TESTS=1 cargo test -p t3dd_platform --features conformance --test winit_wait
```

They take about fifteen seconds; the window closes at their end.

## Events

`window.created`, `window.destroyed`, `window.resized`, `window.moved`, `window.focus_changed`,
`window.occlusion_changed`, `window.visibility_changed`, `window.mode_changed`,
`window.close_requested`, `window.display.added`, `window.display.removed`,
`window.display.changed`. The facts `display.count`, `display.max_refresh_hz`, `display.any_hdr`
and `display.any_variable_refresh` follow the displays.
