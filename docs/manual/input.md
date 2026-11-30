# Input

The module `input` brings the keyboard, the mouse, the gamepads and the touch surfaces into
the engine. Every event is dated where it is received, written into a ring of its producer
without a wait, and read at the boundary of each step, in one order: by time, then by
producer, then in the order of its ring. Beside the rings, the board keeps for each device
what it holds now — its buttons held, the values of its axes, the sums of its motions — which
anything may read without consuming it.

## Choosing the module

The module is taken by a new project for the game, the editor and the tools; a dedicated
server never has it. A project that does not choose it ships without it: no ring, no
device, no command `input.*`. Chosen and switched off (`module.disable input`), it has made
nothing: no ring, no thread, nothing in the world, and its service points cost nothing.

The module `window` requires it: the window writes the events of the system into the ring
`input` offers it. A tool without a window still has the module: it injects input by
command and reads the gamepads.

## Reading the input from a terminal

| Command | What it answers |
|---------|-----------------|
| `input.status` | each producer: whether its ring exists, its free places, what it pushed and what did not fit, the source of its time, the times refused or raised, the events refused for their device or their element, the fingers past its places; the devices present, and those refused for want of a slot |
| `input.device.list` | every device, with its identifier, kind, name, path and state; `{"kind":"injected"}` keeps one kind |
| `input.device.get` | one device: what it is, and what it holds now |
| `input.state.get` | what one device, or every attached device, holds now |

A ring is said open while it exists: the ring of the window stays open while the module
`window` is switched off, and keeps what it holds, even though nothing writes in it.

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
- A text is cut into whole keystrokes: each piece counts as one event of the call.
- A call injects at most `input.inject.max_events` events. Every event is checked before any
  is written: a refusal names its reason (`input.unknown_device`, `input.unknown_code`,
  `input.missing_argument`, `input.kind_not_injectable`, `input.text_too_long`) and nothing
  of the call is injected.
- When the queue of the injection fills, the events that do not fit are refused, the answer
  says how many passed, and carries the warning `input.ring_full`: retry after the next
  step.
- Two callers that press and release the same key at once may write the board in the other
  order than the queue: the next boundary puts the board back in the order of the queue.
  An injection that finished is never undone.
- `at_ns` dates an event on the clock of the engine, to replay a recorded sequence; the
  queue never goes back in time: an event dated before the one injected before it takes
  that one's time.

## The focus of the process

When the process loses the focus, the keys and buttons held are released, the axes rest and
the fingers are cancelled, unless `input.focus_loss.release` is false. While the process has
not the focus, nothing pressed for another application reaches the game; `input.background
= keep` writes everything, for a tool or a game played with a gamepad beside another
application. Both settings take effect at the next service point.

## The settings that matter most

| Setting | When it takes effect | What it does |
|---------|----------------------|--------------|
| `input.devices.max` | when the module starts again | the slots for real devices; the injected devices have theirs beside them |
| `input.inject.devices` | when the module starts again | the injected devices the module opens |
| `input.inject.max_events` | the next service point | the events one call injects at most |
| `input.os_timestamp`, `input.timestamp.max_skew_ms` | the next service point | whether an event takes the time of the system, and how far it may be from its receipt |
| `input.read_retries` | the next service point | how many times a read of the axes tries again when it crosses a write |

The reference of every setting is generated from the registry of the settings: see
[Settings](settings.md).

## The kit of a console

On a console, the host gives the module the makers of the producers of its kit. Each runs
on a thread of its own, `t3dd-input-platform-<n>`, with a ring that lives with the module and
is lent to each life of its thread; `input.status` and `input.device.list` show the name the
kit gives its path.
