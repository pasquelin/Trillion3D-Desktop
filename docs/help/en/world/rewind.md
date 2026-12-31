# Going back in time

A world that predicts keeps a photo of each step it plays, so that it can go back to an
earlier step and play the steps again: a client that corrects what it predicted, a game you
rewind while you test it. A world that does not predict — a solo game, a server, the world that
holds the authority — keeps nothing and pays nothing.

This needs the option `rollback` of the crate `t3dd_ecs`. No network module turns it on yet:
a build asks for it itself, as the example `p1-simulation` does with its option
`multiplayer-test`. Without it, none of this code is in your build.

## Turning it on

The window, the count of steps a world keeps, is the setting `ecs.rollback.window_ticks` of its
track. Left to `auto`, it is 0: the world keeps nothing. `World::set_rollback_scope` opens the
window from the world as it is, at the steps the setting says: that state is the first floor.

Coming with the replay of a track (not there yet): a track that turns predicting
(`frame.resim.enable`) will write the window for itself, ⌈`command.play.max_lead_ms` ×
`frame.sim.rate_hz` ÷ 1 000⌉ steps (30 steps at 120 steps per second for 250 ms), then call
`World::set_rollback_scope`. Until then, set the window and call it yourself.

A going back asked of a world whose window is 0 is refused (`ecs.rollback_off`): set
`ecs.rollback.window_ticks` above 0 for its track, then call `World::set_rollback_scope` to
open the window.

## What is followed

The scope says which entities a going back gives back:

| Scope | Followed | Who uses it |
|-------|----------|-------------|
| `all` | every entity that carries a component declared `predicted`, and every entity a `predicted` system made while the window is open, whatever its components | a world whose authority is local: rewinding a game |
| `marked` | the entities whose switch `Predicted` is on | a client: its character, what it holds or touches |

Of a followed entity, the going back gives back:

- the values of its components declared `predicted` (`#[component(predicted)]`, a `Copy` type);
- its structure: an entity born after the step is taken away for good (its handle never names
  anything again); an entity destroyed after it comes back **with its handle**, with all its
  components, its stable identity back in its index; a component added is taken off, a
  component removed comes back;
- its links whose type is declared `predicted` (`#[component(predicted, relation(…))]`, a `Copy`
  type): a link made is undone, one undone comes back with its value and in its place among the
  others, a value replaced comes back; a link counts as followed when one of its two ends is. An
  entity brought back finds its links of every type again, `predicted` or not, with each end
  that is still in the world;
- the resources declared `predicted` (the seed of the world, the players, the cursor of a
  family);
- in the scope `marked`, its switch `Predicted`: an entity marked at a step and taken back to an
  older one loses the mark, since its state before was not followed; it is counted in
  `unmarked_before_floor` only when the going back reaches older than the step before the one
  it was marked at. An entity unmarked at a step stays followed until that step passes under
  the floor, so a going back before it puts it back exactly, mark included;
- the switch of each row (`toggle`), with its value, and with an entity brought back.

A component that is not `predicted` is never given back by a value: it holds what the authority
says, or what is local to the machine (the rendering, the interface). A row given back counts as
a write: the propagation of the placements, the publication and the replication see it.

## The floor

The floor is the oldest step a world can still go back to. It rises:

| Why | `floor_reason` | Asking for an older step |
|-----|----------------|--------------------------|
| the window: steps older than it are given back | `window` | `ecs.rollback_too_old`, with the floor |
| the part of the bound of the memory of this world (`ecs.rollback.max_bytes`): its oldest steps are given back | `memory` | `ecs.rollback_too_old`, with the floor |
| a batch of a service, such as a load of the scene or an edit of a running game, applied at that step | `service_batch` | `ecs.rollback_before_load`, with the step and the service |
| something left the world whole at that step: a followed entity moved into another world, a link not `predicted` whose type destroys its source with its target made on a followed entity (a going back that undid the birth of the target takes the target alone, never its sources) | `left_whole` | `ecs.rollback_before_load`, with the step, the module `ecs` named |

Any other link that is not `predicted`, made or undone between entities that stay, is kept as it
is by a going back, and raises no floor.

A batch the game makes itself (`BatchOrigin::World`) and the content of a cell of an open world
(`BatchOrigin::Cell`) never raise the floor: a going back takes them away, and playing the steps
again makes them again. A game edited while it runs never goes back before its last edit.

Playing the entry of a cell again needs its content again, the same. Give the world what says
whether the service of the cells still has it (`World::set_cell_content`): a going back past the
entry of a cell that was unloaded since, or whose content is of another version now, is refused
before anything changes, `ecs.rollback_cell_unavailable`, with the cell named. Load that cell
again, or go back to a step after its entry. Without it, the world supposes that every cell can
be given again.

## The graveyard

While the window is open, every value a followed entity leaves the world with goes to a
graveyard first, whatever the path: a change your systems defer, a destruction made at once in
an exclusive node (`destroy_now`, `remove_now`), a command of the terminal (`entity.destroy`).
The index of a destroyed entity is held there until its step passes under the floor: no other
entity takes it meanwhile, so the entity can come back with its own handle. An entity that is
not followed gives its index back at once.

The graveyard is a sink of removed rows on every store: the window does not open while a sink
of your own is plugged on a store (`ecs.rollback_sink_taken`); unplug it first. A reload of the
types of the world waits for the window to close (`ecs.rekey_refused`): set
`ecs.rollback.window_ticks` to 0 and call `set_rollback_scope` again to close it, reload, then
open it again. A sink plugged or unplugged while the window is open is refused
(`ecs.rollback_sink_window_open`): close the window first the same way.

The nodes of the photo are built for one scope (`capture_nodes`): run on a world that follows
another one, they refuse (`ecs.rollback_scope_changed`); build the graph again after
`set_rollback_scope` changes the scope.

## What a system does outside its declaration

A going back is right only if each system does what it says. In the scope `all`, and in every
world whose authority is elsewhere, the world checks each change of structure a system records
against its declaration:

| Refused | Said by |
|---------|---------|
| a component created, added or removed that the system does not name | `touches(…)` |
| an event sent by the deferred writer of a system that says `touches(…)`: send it by `EventOutbox` | `touches(…)` |
| the destruction of an entity that carries a component the system does not name, or is the source of a link it does not name, by a cascade too | `destroys_with(…)` |
| a batch of the world (`BatchOrigin::World`) an exclusive system applies, that holds a component it does not name: refused whole, `ecs.batch_outside_touches` | `touches(…)` |

A change refused is left out, counted in `authority_refused` (`world.status`) and written in the
journal with the system and the component. The components the engine sets itself (the stable
identity, the placement in the world, the links and the depth of the hierarchy) need no name in
`destroys_with(…)`; nor do those of the network, except for a system `cosmetic` or `derived`,
which never destroys an entity of the simulation. An effect attached to a parent is not one: when
an entity carries a component a `cosmetic` or `derived` system names in `destroys_with(…)`, its
`Placement` and its `ParentLink` need no name. A thing of the simulation attached under the effect
holds it: the destruction is refused, since it would take the link of that thing. The other entities
under the effect are detached, not destroyed. After a going back past its destruction, the effect
is there again, attached, and the system destroys it again at the next step it plays. What an exclusive system changes at once
(`create_now`, `insert_now`, `destroy_now`) is not checked. A world that keeps its own authority and no window
checks nothing and pays nothing.

## Playing an effect once

A step played again sends its events of presentation again. Each has a key that is the same both
times: the source, the type of the event, the step, and its rank among the events of that source
and type in the step. Say the source by its stable identity, and read the key:

```rust,ignore
bursts.send_from(identity.0, Burst { power: 3.0 }); // in the predicted system
bursts.for_each_keyed(|key, burst| {                // in the system that plays it
    if played.insert(key) { play(burst); }
})?;
```

`DeferredWriter::emit_from` does the same by the deferred writer. An event sent without a source
has a key too, ranked among those of its type sent without a source in the step: a single event
that vanishes moves the ranks of all of them, so say the source when you can. An event a command
adds between two steps (`world.event.add`) is of the step that opens next. An event that is
not `#[event(presentation)]` has no key: `for_each_keyed` refuses it (`ecs.wrong_type`).

## The order of the siblings

The order in which the children of a parent were attached is not a simulated state. A going
back gives each child its parent back, and the table of the hierarchy is built again from that;
the siblings may come back in another order, while the place of every entity in the world is
the same to the bit. Neither the fingerprints nor the photo read that order. If your game needs
an order of its own (the weapon held first), keep it in a component of its own, declared
`predicted`.

A system that writes the placements must be declared `predicted`: a system that is not,
writing a type `predicted`, would write what no going back gives back and no replay plays
again. The engine applies that rule in the scope `all`: `set_rollback_scope` refuses to open it
while a graph the world is prepared for breaks the rule, and `prepare_systems` refuses such a
graph while it is open. The error, `ecs.rollback_scope_refused`, names the system and the type;
nothing changes. `check_rollback_all_scope` gives the same answer for systems you built yourself.

## From a terminal

| Command | What it says |
|---------|--------------|
| `world.rollback.status` | the window, the scope, the floor and why it is there, the newest step photographed, the bytes the photos hold and the part of the bound this world holds to, the goings back made, how deep and how long the last one was, the steps the bound of the memory gave back, the entities unmarked by a going back |

The topic `world.rolled_back {from, to, changes}` says each going back: the step it left, the
step it went back to, and the changes it made.

## Settings

| Setting | What it does |
|---------|--------------|
| `ecs.rollback.window_ticks` | the steps a world that predicts keeps, per track; `auto` is 0, a predicting track writes its own |
| `ecs.rollback.max_bytes` | the bytes the photos of every predicting world of the process hold, shared in equal parts between them; by default a share of the memory allowed to the process between a floor and a cap (64 MiB for 16 GiB allowed) |
| `ecs.rollback.memory_fraction` | that share: 1/256 |
| `ecs.rollback.block_copy_margin` | the bias between the two forms of the photo of a block (below): 1 takes the one expected the cheaper, 0.25 keeps blocks whole sooner, 4 later; it never changes what a going back gives |
| `ecs.rollback.derived_floor_bytes`, `ecs.rollback.derived_cap_bytes` | the floor and the cap of that rule: 1 MiB and 1 GiB |

## What it costs

A step where no followed row changed costs one read per type `predicted`. Otherwise the photo
walks only the rows marked as written in the step, one node per type in parallel at the end of
the step, and keeps their old values; the end of a step also looks once at the graveyard of each
store. The bytes kept are counted as they change, never summed again: the bound of the memory
costs nothing to check. The values of an entity the going back does not follow (a local effect
born and dead in a step) leave the graveyard at the end of the change that took them. Going back
costs what the steps it undoes changed. An event of presentation costs one read of a table for
its rank; the other events pay nothing. Once the first steps have made room, neither the photo,
nor the changes followed, nor a going back allocates.

When most of the rows of a block changed, keeping every row of the block in one straight loop
costs less than finding each changed row by its mark. The photo chooses block by block, by the
costs of the two forms timed on your machine: `calibrate_photo` times them out of a frame, with
the rows and the rounds of `ecs.spatial.calibration_*`, and `World::set_photo_costs` gives them to
a world. Without them, the rows are kept one by one. The conductor does not call them yet: call
them yourself until it does. A block kept whole takes more room in the bound of the memory; a
type `replace_recorded` always keeps its rows one by one.

Going back in a track — the clock, the actions played again, the effects — is described on the
page of the frame.
