# Going back in a track

A track that keeps its last steps can go back to one of them and play on from there: a game you
rewind while you test it, a client that corrects what it predicted. A track that keeps none pays
nothing for it.

This needs the option `rollback` of the crate `t3dd_frame`. The example `p1-simulation` takes it
with its option `multiplayer-test`. Without it, none of this code is in your build.

## First use

```text
t3dd call frame.resim.enable
t3dd call frame.rollback.restore --args '{"tick":120}'
t3dd call frame.resim.disable
```

| Command | What it does |
|---------|--------------|
| `frame.resim.enable` | the track keeps its last steps from now on: its role becomes `predicting`. It answers with the count of steps kept (`window`) and the oldest step it can go back to (`floor`). Asked again with the same values, it answers `unchanged`; with others, it starts to keep its steps anew |
| `frame.resim.disable` | the track keeps no step any more, and its memory is given back. It is again what it was before |
| `frame.rollback.restore` | the track goes back to the end of the step `tick`. The next step it plays is the one after |

Each call is about the track it is sent to, as `frame.pause` is. Each plays at the head of the next
step of that track, and answers there: a paused track answers at once.

`frame.resim.enable` takes two arguments, both optional:

- `scope`: `all` (by default) follows every entity that holds a component `predicted`. `marked`
  follows the entities marked `Predicted` alone.
- `window_ms`: how far back the track can go, in milliseconds. Without it, the count of steps is
  `ecs.rollback.window_ticks`. Left to `auto`, that setting gives the steps of
  `command.play.max_lead_ms`: 30 steps at 120 steps per second.

## What comes back

- The world, as [Going back in time](../world/rewind.md) says: the values `predicted`, the entities
  born or destroyed since, the resources `predicted`.
- The clock of the track: its next step, and the instant of the game at that step.
- The journal of the game actions: the actions applied after the step leave it. An action dated at a
  later step, not applied yet, still waits for its step.
- The families of systems `predicted`: each member keeps its turn.

What does not come back:

- a component or a resource not `predicted`;
- a setting changed since;
- a command a system sent at the step gone back to, that waited for the next one;
- a game action that reached the track at the very boundary where it goes back: send it again.

The first image after it shows each entity at its new place at once, never sliding there. A paused
track stays paused at its new step.

## Rules

- A track of a group never goes back alone: end the group first.
- A track goes back only to a step it keeps. It never goes back past a load of the scene, or past an
  edit made while it plays.
- In the scope `all`, each system that writes a type `predicted` must be declared `predicted`, and a
  system `predicted` writes only such types. `frame.resim.enable` refuses a track that breaks this
  rule and names the system. Declare the system, or use the scope `marked`.
- Tracks that predict share `ecs.rollback.max_bytes` in equal parts. A track that reaches its part
  gives its oldest steps back first.

## Following events

| Topic | When | Words |
|-------|------|-------|
| `frame.rewound` | a track went back | `{track, tick}`: the step whose end it is at now |
| `frame.track.role_changed` | a track predicts, or is again what it was | `{track, role, authority}` |

## Errors

| Code | What to do |
|------|------------|
| `frame.no_rollback_window` | the track keeps no step: call `frame.resim.enable` first |
| `frame.resim_in_group` | the track is of a group: end the group first |
| `frame.resim_nothing_to_track` | no component of its world is `predicted`: declare those of the simulation |
| `frame.resim_unpredicted_writer` | a system breaks the rule of the scope `all`: the message names it |
| `ecs.rollback_too_old` | the track keeps that step no more: the message gives the oldest one |
| `ecs.rollback_before_load` | a load was applied after that step: go back to a later one |
| `frame.control_in_progress` | another call pauses, steps or moves the track: call again after the delay given |
