# Going back in a track

A track that keeps its last steps can go back to one of them and play on from there: a game you
rewind while you test it, a client that corrects what it predicted. A track that keeps none pays
nothing for it.

This needs the option `rollback` of the crate `t3dd_frame`. The example `p1-simulation` takes it
with its option `multiplayer-test`. Without it, none of this code is in your build.

## First use

```text
t3dd call frame.resim.enable
t3dd call frame.rollback.restore --args '{"tick":"120"}'
t3dd call frame.rollback.replay
t3dd call frame.resim.run --args '{"from_tick":"120"}'
t3dd call frame.resim.status
t3dd call frame.resim.disable
```

| Command | What it does |
|---------|--------------|
| `frame.resim.enable` | the track keeps its last steps from now on: its role becomes `predicting`. It answers with the count of steps kept (`window`) and the oldest step it can go back to (`floor`). Asked again with the same values, it answers `unchanged`; with others, it starts to keep its steps anew |
| `frame.resim.disable` | the track keeps no step any more, and its memory is given back. It is again what it was before |
| `frame.rollback.restore` | the track goes back to the end of the step `tick`. The next step it plays is the one after |
| `frame.rollback.replay` | the track takes up again what its last going back left: it goes back to the same step, then plays the game actions it had left, up to where it was. What it played since is left in turn: ask again, and the two change places |
| `frame.resim.run` | the track goes back to the end of the step `from_tick`, then plays every step since again, at once. It ends where it was. This is how you check that a game is deterministic: with nothing changed, its world is the same |
| `frame.resim.status` | reads the steps kept (`window`, `floor`, `newest`), the times steps were played again (`bursts`), how many of them left in several parts (`spread`), and what the last one took |

Each call is about the track it is sent to, as `frame.pause` is. Each plays at the head of the next
step of that track, and answers there: a paused track answers at once. `frame.resim.run` and
`frame.rollback.replay` answer once the steps are played.

To rewind a game from its very first step, start it with `--set frame.rewind.from_start=true`:
`frame.rollback.restore` is then enough. Give it a longer window if you need one, with
`--set ecs.rollback.window_ticks=600`.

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

## Steps played again

Only the systems `predicted` play a step again. It opens at the instant it was first played at, and
reads the game actions the track kept for it. Nobody outside sees it: no answer, no event, no image
but that of the last step. One event, `frame.resimulated`, says they were played.

The steps leave before any other work of the track. When they would take more than
`frame.resim.budget_permille` of a step of time (500: half a step), they leave in several parts, and
the images go on meanwhile. The engine learns what a step costs as it plays: the first time, they
leave together.

A system reads in a step played again what it read at first, with these limits:

- the commands and the events sent at the very step gone back to are not read again at the next;
- an entity made by a command a system sent takes a new lasting identity;
- a command of control a system sends, such as `frame.pause`, does nothing in a step played again.

When a step fails as it is played again, the track pauses there, and the call says why.

`frame.rollback.replay` needs `frame.rollback.keep_abandoned` (on by default), read when the track
starts to keep its steps. It keeps one branch, the last one left, as long as the step gone back to is
kept.

The answer of `frame.rollback.restore` says in `way_back` what undoes it: `frame.rollback.replay`, or
nothing when the setting is off. `frame.resim.run` and `frame.resim.disable` cannot be undone.

## Effects played once

A sound or a burst of particles goes out of the step that sends it. Played again, a step must not send
it twice. Declare the effect as an event of presentation, and send it with a key that is the same each
time the step is played:

```rust
#[derive(Clone, Copy, Debug, Default, Reflect, Event)]
#[reflect(name = "game.shot")]
#[event(presentation)]
struct Shot { power: f32 }

#[system(module = "game", predicted)]
fn fire(mut shots: EffectOutbox<'_, '_, Shot>) {
    shots.emit(7, Shot { power: 1.0 });
}
```

The module that plays the effects calls `EffectBook::follow::<Shot>(world)` once. Its system, which
runs at each step and is not `predicted`, then calls `EffectBook::read` with the step, its inbox and a
function. The function hears `Play` once per effect, and `Cancel` for one that a correction took away:
fade it out. In a track that predicts, an effect is heard one step after its own.

| Setting | Default | What it does |
|---------|---------|--------------|
| `frame.effects.late_max_ms` | 100 | an effect a correction makes appear later than this is dropped |
| `frame.effects.max_per_step` | 4096 | the effects of a step at most; the rest are dropped |
| `frame.effects.ledger_capacity` | `auto` | the keys kept: by default, those of every step of the window |
| `frame.effects.cancel_fade_ms` | 10 | how long a cancelled sound fades |

`frame.resim.status` counts the effects dropped (`effects_dropped`).

## Rules

- A track of a group never goes back alone: end the group first.
- The steps are played again only while every game action since is kept. A change of players, or a full
  journal, ends that for the steps before it (`ecs.rollback_too_old`). Once the track went back past
  such a step, it plays again from the step gone back to, never from an older one.
- A track goes back only to a step it keeps. It never goes back past a load of the scene, or past an
  edit made while it plays.
- In the scope `all`, each system that writes a type `predicted` must be declared `predicted`, and a
  system `predicted` writes only such types. `frame.resim.enable` refuses a track that breaks this
  rule and names the system. Declare the system, or use the scope `marked`.
- A system `predicted` that makes or destroys entities, or that holds the whole world (`exclusive`), says which
  types it gives and takes: `touches(…)` and `destroys_with(…)`, empty when it does neither.
- Tracks that predict share `ecs.rollback.max_bytes` in equal parts. A track that reaches its part
  gives its oldest steps back first.

## Following events

| Topic | When | Words |
|-------|------|-------|
| `frame.rewound` | a track went back | `{track, tick}`: the step whose end it is at now |
| `frame.resimulated` | a track played steps again | `{track, from, to, steps}`: the step gone back to, the last one played again, how many |
| `frame.track.role_changed` | a track predicts, or is again what it was | `{track, role, authority}` |

## Errors

| Code | What to do |
|------|------------|
| `frame.no_rollback_window` | the track keeps no step: call `frame.resim.enable` first |
| `frame.rollback_no_branch` | nothing was left behind: call `frame.rollback.restore` first, with `frame.rollback.keep_abandoned` on |
| `frame.rollback_branch_expired` | the step gone back to is kept no more: what was left is gone. Ask sooner, or keep more steps |
| `frame.resim_in_group` | the track is of a group: end the group first |
| `frame.resim_nothing_to_track` | no component of its world is `predicted`: declare those of the simulation |
| `frame.resim_unpredicted_writer` | a system breaks the rule of the scope `all`: the message names it |
| `ecs.rollback_too_old` | the track keeps that step no more: the message gives the oldest one |
| `ecs.rollback_before_load` | a load was applied after that step: go back to a later one |
| `frame.control_in_progress` | another call pauses, steps or moves the track: call again after the delay given |
