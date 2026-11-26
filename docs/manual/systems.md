# Systems

A system is a Rust function that the engine runs at each step of a world. You annotate it
with `#[system]`, and you name what it needs as its parameters: the components it reads and
writes, the resources, the events, a writer of deferred changes. The engine reads those needs
when the system is built, runs systems that do not touch the same data at the same time on
every core, and runs a system only when something it reads has changed.

## Declaring the types

Components, resources and events are plain Rust types that derive a declaration. They also
derive `Reflect`, which gives them a stable name.

```rust
use t3dd_ecs::{Component, Event, Resource, ResourceSet, component_set};
use t3dd_reflect::Reflect;

#[derive(Clone, Copy, Default, Reflect, Component)]
#[reflect(name = "flock.position")]
struct Position {
    x: f32,
    y: f32,
}

#[derive(Clone, Copy, Default, Reflect, Component)]
#[reflect(name = "flock.speed")]
struct Speed {
    x: f32,
    y: f32,
}

#[derive(Clone, Copy, Default, Reflect, Resource)]
#[reflect(name = "flock.tally")]
struct Tally {
    runs: u64,
}

#[derive(Clone, Copy, Default, Reflect, Event)]
#[reflect(name = "flock.wrapped")]
struct Wrapped {
    x: f32,
}

// The components of the module, given to the world when it is made.
static FLOCK: t3dd_ecs::ComponentSet = component_set!(flock: Position, Speed);

// Its resources and its events.
static FLOCK_RESOURCES: ResourceSet = ResourceSet {
    module: "flock",
    resources: &[<Tally as Resource>::DECL],
    events: &[<Wrapped as Event>::DECL],
};
```

`#[component(…)]` tunes a component; every key is optional:

| Key | Effect |
|-----|--------|
| `storage = "dense"` (default) or `"keyed"` | in the chunks of the archetypes, or kept by entity outside them (a type few entities have) |
| `tracking = "rows"` or `"chunks"` (default) | what a change marks: the row, or the whole chunk |
| `toggle` | the type is a switch, on or off per entity, filtered by `Enabled<T>` |
| `role = "authored"`, `"runtime"` (default) or `"derived"` | an authored type is what a scene saves; it must be `Clone` |
| `replicated` | the type is sent over the network, with the network options built in |
| `no_same_bits` | you write the `SameBits` comparison yourself |

An authored or replicated type is always marked row by row: `tracking = "chunks"` on one is
refused when your code compiles.

`#[resource(changes_every_step)]` declares a resource that changes at every step (a clock, the
time of the step): a system that reads it runs at every step.

### Comparing bit by bit: `SameBits`

When a system writes a run of values with a tracked slice, only the rows whose value really
changed are marked, so the systems that read them run only when needed. "Changed" compares
the bits of the values: a NaN written back with its own bits marks nothing, and `-0.0` written
over `0.0` marks the row. `#[derive(Component)]` writes this comparison for you, field by
field. A field of a type of your own needs it too: derive it with `#[derive(SameBits)]`, on a
structure or an enumeration, with type parameters or not (`MinMax<T>` compares when `T`
does). A field that has none is refused when your code compiles, with a message that names it.

## Writing a system

```rust
use t3dd_ecs::{EcsError, Query, ResourceWrite, system};

#[system(module = "flock")]
fn advance(
    mut movers: Query<'_, (&mut Position, &Speed)>,
    mut tally: ResourceWrite<'_, Tally>,
) -> Result<(), EcsError> {
    let mut runs = 0;
    movers.for_each_chunk(|view| {
        let (mut positions, speeds) = view.split();
        positions.write_tracked_with(speeds, |position, speed| Position {
            x: position.x + speed.x,
            y: position.y + speed.y,
        });
        runs += 1;
    })?;
    tally.runs += runs;
    Ok(())
}
```

Beside the function, the attribute makes a `static` named after it in capitals (`ADVANCE`):
its declaration, what you give to the engine. The function itself stays as you wrote it. It
returns nothing, or a `Result<(), EcsError>`.

The parameters a system can take:

| Parameter | What it gives |
|-----------|---------------|
| `Query<'_, D, F>` | the rows of the entities that have the components `D`, kept by the filter `F` (see [Queries](queries.md)) |
| `ResourceRead<'_, T>`, `ResourceWrite<'_, T>` | a resource, read or written |
| `EventInbox<'_, E>` | the events `E` sent since the system last read them, each seen once |
| `EventOutbox<'_, '_, E>` | sends events `E`; they arrive at the end of the step. It takes the system's deferred writer: a system that sends events of two types, or that also changes the structure, takes one `&mut DeferredWriter<'_>` and calls `emit` for each event instead |
| `&mut DeferredWriter<'_>` | creates and destroys entities, adds and removes components, sends events; the changes are applied at the end of the step, always in the same order |
| `Random<'_>` | random draws that give the same results at every run of the same world |
| `WakeAt<'_>` | asks to run again at a later step of the world (`wake.after(4)`), even when nothing changed; the steps of systems run alone are not steps of the world |
| `RowsAdded<'_, T>` | the entities that received `T` since the system last ran (created with it, or given it) and still have it, each once, in the order they received it; `for_each` returns the versions it could not read when the log of the structure lost records: walk your rows again then |

A type alias works as a parameter (`type Movers<'w> = Query<'w, (&'w mut Position, &'w Speed)>;`),
and so does a function that receives a query (`fn push(movers: &mut Query<'_, …>)`). Several
parameters can be grouped in a structure that derives `SystemNeeds`, then used as one:

```rust
#[derive(t3dd_ecs::SystemNeeds)]
struct Steering<'w> {
    movers: Query<'w, (&'w mut Position, &'w Speed)>,
    tally: ResourceWrite<'w, Tally>,
}
```

A grouping that holds a deferred writer or an outbox takes two lifetimes, the task's first and
the world's second:

```rust
#[derive(t3dd_ecs::SystemNeeds)]
struct Spawning<'w, 'x> {
    places: Query<'w, &'w Position>,
    writer: &'w mut DeferredWriter<'x>,
}
```

A parameter that is none of these is refused when your code compiles; so is a query of a type
that is not a component. A system is a plain function: `async`, `extern` and a qualifier of
safety are refused, and so are parameters of type and of lifetime (its lifetimes are elided).
A `#[cfg(…)]` on the function takes its declaration away with it.

### The attributes of `#[system]`

| Key | Effect |
|-----|--------|
| `module = "flock"` (required) | the module that owns the system |
| `name = "flock.advance"` | its stable name, which starts with the module and a dot (refused otherwise); by default the module, a dot, then the function's name |
| `after = "…"`, `before = "…"` | runs after or before another system, named by its stable name, or after or before a set of systems, named by its one segment (`[a-z][a-z0-9_]*`) |
| `phase = "…"` | the phase of the frame it runs in |
| `always` | runs at every step, whatever changed |
| `exclusive` | takes `&mut World` as its only parameter and runs alone: nothing else runs at the same time |

### When a system runs

Before running a system, the engine checks whether it has anything to do, with one read per
type, resource or event it reads. It is the system's **activation**, which comes from what it
declares:

| Activation | When it runs | Comes from |
|------------|--------------|------------|
| on change (default) | something it reads changed since its last run | a system with none of the below |
| every step | at every step | it reads a resource declared `changes_every_step` |
| at a deadline | at the step it asked for with `WakeAt`, or earlier if something it reads changed | it takes a `WakeAt` |
| always | at every step | it is declared `always` |

A system runs at least once, the first time.

A run that fails does not count. When a system run alone returns an error, its deferred
changes are dropped and it takes back what it had before: the version it compares with, its
last run, its deadline, the cursor of each inbox. When a step is abandoned, every system that
ran in it after the last point of application already applied in the step does the same, not
only the one that failed; the deadlines and the inboxes are given back at once, so a graph
built again before the next step reads the same events. A system that ran before that point
keeps its run: its deferred changes are applied and its events sent, and it never makes them
twice. A point of application that stops on its way (a store or a queue held elsewhere)
ends at the first system it did not reach; the node of the point fails, so its step is
abandoned. The systems it did not reach are taken back with those after the point, and play
their changes again at the next step: none of their changes is refused or lost. The system
it stopped in keeps what was applied of it; the rest of its changes are refused and counted
(`deferred_refused`), and it is not played again.
Run again, each system taken back sees the same changes and the same events, and makes its
deferred changes again, even if nothing else moved. The events a system lost are never given
back: its inbox comes back no further than the oldest event still kept, so a loss is counted
once and the total never goes down. An inbox never comes back past where it is: a system that
fails before it reads its inbox keeps the events it lost to count, and counts them when it
runs again. A step abandoned, or a run alone that failed, does
not use up the time events are kept: an event sent the step before is still read at the next
step. Past `ecs.events.retention_steps` such steps in a row, the queues turn all the same and
the oldest events are lost, and counted: a queue never grows without a bound, even when a
system fails at every step. What a system wrote directly before the error (a component through
a query) stays written: a `+=` on a row already written is made again.

### Running on every core

The engine splits the rows of a system's first query into blocks, and runs the blocks on as
many cores as are free. You write the function once; it receives only its share of the rows.
Two systems run at the same time when neither writes what the other reads or writes. A system
that writes a resource, reads an inbox, takes `RowsAdded`, or has a second query that writes,
runs as one task over all its rows, since that parameter cannot be shared between tasks. A
second query that only reads stays shared, but each task walks it whole: keep the query you
walk by rows first. A system that writes deferred changes is called once per block, so the
order the changes are applied in never depends on the number of cores.

`RowsAdded<'_, T>` wakes the system when `T` is added, but reads no value of `T`: the same
system may write `T` (`Query<'_, &mut T>`), to set up the rows that just arrived.

The result of a step is the same on one core or on many, and the same as when each system runs
alone, one after the other, in the order of the graph.

### What is refused

| Code | When |
|------|------|
| `ecs.access_contradiction` | a system names the same data twice with a write among them (a query that writes `Position` and one that reads it), or takes two deferred writers (two `EventOutbox`, or an `EventOutbox` and a `&mut DeferredWriter`), or two `EventInbox` of one type of event (they would share one reader). Refused when the system is built, with the system and the type named |
| `task.access_conflict` | at run time, a system finds the data it declared held by another one: a mistake in a declaration, never a wait. The message names the system and the type |
| `ecs.bind_wrong_value` | a graph of systems bound to another world than the one it was made for, or to a world not prepared for it; a system built for another world added to a graph; a built system already prepared for one graph, prepared again for another; a rank of a `TestWorld` that another system holds |
| `ecs.stale` | a node of a graph whose world was prepared again without it: its reader of events, or its writer of deferred changes, was removed or given to another |

## Trying a system: `TestWorld`

`TestWorld` makes a world of the types you give, and runs one system alone, on the calling
thread, then applies its deferred changes:

```rust
use t3dd_ecs::{EcsRules, ReflectedValues, TestWorld};

fn advance_counts_its_chunks(rules: &EcsRules) -> Result<(), EcsError> {
    let mut world = TestWorld::new(&[&FLOCK], &[&FLOCK_RESOURCES], rules)?;
    world.insert_resource(Tally::default())?;
    world.create_now(&mut ReflectedValues(&[
        (Position::DECL, &Position { x: 1.0, y: 0.0 }),
        (Speed::DECL, &Speed { x: 2.0, y: 0.0 }),
    ]))?;
    world.run(&ADVANCE)?;
    assert_eq!(world.resource::<Tally>()?.runs, 1);
    Ok(())
}
```

The second argument lists the resources and events of your modules (each module's
`ResourceSet`), the third the rules of the world (`EcsRules`, made from what the engine read of
the machine). A resource the systems use is inserted before they run. A test world keeps each
system it ran, as the game does: a second run compares with the first, an inbox goes on from
where it stopped, `RowsAdded` reads only what was added since.
`world.run_alone_at(&ADVANCE, rank)` places the system at a rank of your choice, so that
several systems record their deferred changes in the order of a graph; it does not apply them
(`world.write_queued_now()` does). A step played this way is exactly what the engine plays, so
a test of a system alone tells you what the system does in the game.
Each run alone that succeeds is a step for the events: it ages them as a step of the world
does, and an event waits for as many as the world keeps queues; one that fails does not. It is
not a step for `WakeAt`, whose deadlines count only the steps of the world.

`world.run_system_alone(&ADVANCE)` runs a system on any world, without applying its deferred
changes, but builds it afresh at each call: every run is its first, though an inbox goes on
with the reader of its rank. It adds its own node to the graph of the systems run alone and
removes nobody's, so it can be mixed with a test world's runs. Two systems that record
changes at the same rank share its writer: the second is refused with `ecs.busy` until the
first's changes are applied, so give them two ranks (`run_system_alone_at`). A run that fails
drops its own deferred changes, never those of another.

## How the engine wires systems

You do not do this yourself in a game: the engine does it when it builds the graph of a step.
A tool that builds its own graph follows the same order:

1. **Build** each system for its place in the graph: `SYSTEM.build_for(&SystemSetup::new(world_id, types, rank))`.
   Its accesses, its activation and its node come out of it.
2. **Gather** the built systems in a `GraphSystems`, and **prepare** the world with
   `world.prepare_systems(slot, &systems)`: the world registers a writer of deferred changes
   for each system that records them, a reader of events for each inbox, and what each system
   writes, kept per graph (`GraphSlot`), so that several graphs of one world each keep their
   own; two graphs never share a writer. A preparation replaces the previous one of the same
   graph: an inbox at the same rank goes on with the reader it had, from where it stopped, and
   the writers and readers the graph no longer names are removed, so a graph compiled again and
   again leaves none behind (an old node that still reads through a removed reader gets
   `ecs.stale`). Everything is checked before anything changes: a preparation refused leaves
   the world as it was. It is refused during a step (`ecs.step_open`) or while a binding is
   open (`ecs.binding_open`). The two last slots, `GraphSlot::ALONE` and `GraphSlot::TESTS`, are the
   engine's own.
3. **Bind** the compiled graph to `world.storage_binding()`: each system takes its share of
   the world's storage, given back when the graph is released.
