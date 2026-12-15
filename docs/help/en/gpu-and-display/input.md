# Input

The module `input` brings the keyboard, the mouse, the gamepads and the touch surfaces into
the engine. Every event is dated where it is received, written into a ring of its producer
without a wait, and read at the boundary of each step, in one order: by time, then by
producer, then in the order of its ring. Beside the rings, the board keeps for each device
what it holds now — its buttons held, the values of its axes, the sums of its motions — which
anything may read without consuming it.

## Not wired yet

The module is written; some of what this page describes waits for other parts of the engine.

- **Nobody reads the input while the game runs.** The rings are read at the boundary of a
  step only once the frame calls the input there. Until then, the game receives no key, and
  the board of an injected device is not put back in the order of the queue.
- **The injection queue fills, then stops taking events.** Nothing empties it yet: after
  `input.ring_records` injections, each call answers that nothing passed, with the warning
  `input.ring_full`. Restarting the module empties it. The same reading of the rings at the
  boundary of a step wires it.
- **The events wait for the same reading.** `input.device.added`, `input.device.removed` and
  `input.ring_overflowed` are sent from the boundary of a step (see [Events](#events)), which
  nothing runs yet: until then none is sent. `input.status` gives the overflows of each
  producer, and `input.device.list` the devices.
- **There is no window yet.** The keyboard, the mouse and the touches of the window system
  arrive with the module `window`, and so does the loss of the focus of the process: until
  then, only the injected input exists, and the process keeps the focus.
- **No gamepad is read yet.** The producers of the gamepads, and the raw input of the system,
  come later: until then, a gamepad plugged in is not seen; its buttons and axes can be played
  on an injected device.

## Choosing the module

The module is taken by a new project for the game, the editor and the tools; a dedicated
server never has it. A project that does not choose it ships without it: no ring, no
device, no command `input.*`. Chosen and switched off (`module.disable input`), it has made
nothing: no ring, no thread, nothing in the world, and its service points cost nothing.

The module `window` requires it: the window writes the events of the system into the ring
`input` offers it. That ring is made only when the module `window` is present, switched on or
not: a tool without a window still has the module, but neither the ring of the window
(`input.ring_records` records) nor its places of fingers; `input.status` says that ring
closed. Such a tool injects input by command, and will read the gamepads once their
producers come.

## Reading the input from a terminal

| Command | What it answers |
|---------|-----------------|
| `input.status` | each producer: whether its ring exists, its free places, what it pushed and what did not fit, the source of its time, the times refused or raised, the events refused for their device or their element, the fingers past its places; and, for the injection queue, whether it is open, its free places, the injections accepted, those a full queue did not take, and the times raised, its time source being `command`; the devices present, and those refused for want of a slot |
| `input.device.list` | every device, with its identifier, kind, name, path (`window_events`, `raw_input`, `gilrs`, `xinput`, `game_input`, `game_controller`, `injection`, or the name a console's kit gives its path) and state; `{"kind":"injected"}` keeps one kind |
| `input.device.get` | one device: what it is, and what it holds now |
| `input.state.get` | what one device, or every attached device, holds now |

A ring is said open while it exists: the ring of the window, made when the module `window` is
present, stays open while that module is switched off, and keeps what it holds, even though
nothing writes in it.

## Events

A client that subscribes to the topics of the module (`event.subscribe`, or a resource of
the MCP server, see [Following the engine from an AI agent](../commands-and-automation/mcp.md)) is told when a device
comes and goes, and when a ring overflows, without reading the lists again. Each event
carries six numbers.

| Topic | When | Its numbers |
|-------|------|-------------|
| `input.device.added` | the boundary of a step hands the attach of a device over, or says it itself when the attach did not fit a full ring; always before the detach of the device | its slot and its generation (its identifier in `input.device.list` is `<slot>v<generation>`), its producer, the instant of its attach, then 1 when its attach did not fit a full ring and the boundary said it itself, at its own instant, 0 otherwise; then 0 |
| `input.device.removed` | the boundary confirms the detach of a device: its slot is free | its slot and its generation, its producer, the instant of its detach, then 1 when its detach did not fit a full ring and the boundary gave it back itself, at its own instant, 0 otherwise; then 0 |
| `input.ring_overflowed` | records of a producer did not fit its ring, at most once per producer and per `input.report_interval_ms` | the producer, the records that did not fit since its last event, all those since the module started, the instant the module told it, 0, 0 |

A producer is a number: 0 the window, 1 GameController, 2 the gamepads, 3 the raw input,
5 onwards the producers of a console's kit. An instant is in nanoseconds on the clock of the
engine. An injected device is opened with the module and never detached: no event says it.
The injection queue never enters `input.ring_overflowed`: a full queue refuses its caller,
who reads it in the answer (`input.ring_full`), and `input.status` counts what it did not
take.

A client always sees the attach of a device before its detach. A client that subscribes
after a device came is not told that attach: it reads `input.device.list` first, then
follows the events. It may then be told the detach of a device the list showed it, never of
a device that neither the list nor an event showed it.

A ring that overflows loses no button: the boundary puts the held buttons right. The event
says how much was lost, and the boundary asks the module to say it only when it sees an
overflow: a module whose rings never overflow does nothing for it. A ring that overflows
again within `input.report_interval_ms` after the event of its producer is said at the end
of that interval, with all that did not fit meanwhile: the module asks to be served again at
that instant (its due of service, which `module.status` shows in `dues`), and at most a
service lot later the event comes. A changed interval counts from the next service of the
module; an end already given stays. While nobody subscribes,
the event of a device costs two atomic reads, and only when a device comes or goes.

## Injecting input

`input.event.simulate` plays input as a player would: each event takes the path of a real
one, the same boundary and the same order. The module opens `input.inject.devices` injected
devices, `injected-0` onwards, each its own source: two agents that play two local players
inject into two devices. An event names its device by the identifier `input.device.list`
gives, or goes to the first.

```
t3dd call input.event.simulate --args '{"events":[{"kind":"key","code":4,"value":[1.0,0.0]}]}'
t3dd call input.event.simulate --args '{"events":[{"kind":"touch","code":0,"value":[120.0,80.0],"phase":"start","pressure":0.5}]}'
t3dd call input.event.simulate --args '{"events":[{"kind":"text","code":0,"value":[0.0,0.0],"text":"hello"}]}'
```

- A key or a button is pressed when the first value is not zero; an axis takes the first
  value; a motion and a wheel take both; a touch takes its position, its phase and, when
  given, its pressure, `code` being the place of its finger.
- An axis takes a value from −1 to 1, a motion or a wheel at most `input.inject.max_motion`
  per event; past that, the call is refused `input.value_out_of_range`. A touch takes any
  finite position, even outside the window.
- A text is cut into whole keystrokes: each piece counts as one event of the call. An empty
  text is no keystroke: it is refused `input.missing_argument`.
- A call injects at most `input.inject.max_events` events, a text counting one per piece: a
  call of more events is refused `command.limit_exceeded`, and so is a call whose pieces add
  up to more. A single text of more pieces than that is refused `input.text_too_long`.
- Every event is checked before any is written, in the order of the call: the first refusal
  met names its reason (`input.unknown_device`, `input.unknown_code`,
  `input.missing_argument`, `input.kind_not_injectable`, `input.text_too_long`,
  `input.time_out_of_range`, `input.value_out_of_range`, `command.limit_exceeded`) and
  nothing of the call is injected.
- When the queue of the injection fills, the event that does not fit and those after it are
  not injected: the answer says those that passed and carries the warning `input.ring_full`,
  or answers unchanged, with the same warning, when none passed. Retry after the next step.
- Two callers that press and release the same key at once may write the board in the other
  order than the queue: the next boundary puts the board back in the order of the queue.
  An injection that finished is never undone.
- `at_ns` dates an event on the clock of the engine, to replay a recorded sequence, within
  `input.inject.time_window_ms` of the moment the call is accepted, before or after; farther,
  the call is refused `input.time_out_of_range`, whose message gives that moment. An event
  dated ahead holds back the injections after it until its time, and the queue never goes
  back in time: an event dated before the one injected before it takes that one's time.

## The focus of the process

When the process loses the focus, the keys and buttons held are released, the axes rest and
the fingers are cancelled, unless `input.focus_loss.release` is false. While the process has
not the focus, nothing pressed for another application reaches the game; `input.background
= keep` writes everything, for a tool or a game played with a gamepad beside another
application. `input.focus_loss.release` takes effect at the next loss of the focus.
`input.background` takes effect at the next service point for the gamepads and the producers
of a console's kit, and at the next change of the focus for the window and the raw input.

## The settings that matter most

| Setting | When it takes effect | What it does |
|---------|----------------------|--------------|
| `input.devices.max` | when the module starts again | the slots for real devices; the injected devices have theirs beside them |
| `input.inject.devices` | when the module starts again | the injected devices the module opens |
| `input.inject.max_events` | the next service point | the events one call injects at most |
| `input.inject.time_window_ms`, `input.inject.max_motion` | the next service point | how far from its call an injected event may be dated, and how far a motion or a wheel of one event may move |
| `input.os_timestamp`, `input.timestamp.max_skew_ms` | the next service point | whether an event takes the time of the system, and how far it may be from its receipt |
| `input.read_retries` | the next service point | how many times a read of the axes tries again when it crosses a write |
| `input.report_interval_ms` | the next service point | the least time between two events `input.ring_overflowed` of one producer |

The reference of every setting is generated from the registry of the settings: see
[Settings](../settings/settings.md).

## The kit of a console

On a console, the host gives the module the makers of the producers of its kit. Each runs
on a thread of its own, `t3dd-input-platform-<n>`, with a ring that lives with the module and
is lent to each life of its thread; `input.status` and `input.device.list` show the name the
kit gives its path.
