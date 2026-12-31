# Reading and writing the world: queries and changes

A query walks the entities of a world that have the components you name, and reads or
writes those components. The world remembers what changed, row by row or chunk by chunk, so
that what reads after a write only looks at what moved.

The engine's systems hold their queries for you (see [Systems](systems.md)). This page shows
the queries themselves, as a tool, a test or an exclusive step of your game uses them.

## A query

```rust
use t3dd_ecs::change::WorldVersion;
use t3dd_ecs::query::{QueryState, Without};

// Built once, out of a frame: the types are checked here.
let mut movers = QueryState::<(&mut Position, &Velocity), Without<Frozen>>::new(world.types())?;

// Run: the world's current version marks what is written.
world.query(&mut movers, WorldVersion(0))?.for_each_chunk(|run| {
    let (mut positions, velocities) = run.split();
    positions.write_tracked_with(velocities, |position, velocity| Position {
        x: position.x + velocity.x,
        ..*position
    });
})?;
```

The second argument of `world.query` is the version the filters by change compare with:
`RowsChanged` and `AnyRowsChanged` keep what changed after it. Give the version you last read
at (`world.version()` then); it cannot be after the current version of the world. A query
without such a filter ignores it: `WorldVersion(0)` is fine.

What a query names:

| You write | It means |
|-----------|----------|
| `&T` | read `T` |
| `&mut T` | write `T` |
| `Option<&T>` | read `T` where the entity has it, `None` elsewhere |
| `Switch<T>` | read the switch of `T`, a type declared `toggle`, and its marks; off where the entity lacks `T` ([Reading switches with the row](#reading-switches-with-the-row)) |
| `SwitchMut<T>` | read and set the switch of `T`; a write of `T` |
| a tuple of these, up to eight | all of them |

Its filter, the second type, keeps fewer rows:

| Filter | Keeps |
|--------|-------|
| `With<T>`, `Without<T>` | the entities that have, or do not have, `T` (a marker too); `T` is not read, and the query does not declare it, so it never keeps a system that writes `T` from running beside it |
| `RowsChanged<T>` | the rows whose `T` changed since the version you give the run |
| `AnyRowsChanged<(A, B)>` | the rows where one of the types changed; an archetype with none of them is not walked |
| `Enabled<T>` | the rows whose switch `T` is on: `T` declared with `ComponentDecl::toggled()` |
| a tuple of filters | the rows every filter keeps |

A query reads and writes the types stored in the columns of the archetypes. A keyed type (a
component kept by entity, outside the chunks) is read, never written: by handle as `&T`
(`get`), or row by row as `Option<&T>` (`for_each`), each row finding its value by its entity.
A query that reads it is never walked by runs (`for_each_chunk`), and one that reads it as
`&T` is not walked at all: both are refused with `ecs.query_refused`, naming the type. Write a
keyed type by deferred changes, or in an exclusive step. A link between entities or a marker
is filtered by `With` and `Without`. A query that writes a type cannot read it a second time:
it is refused when it is built, with `ecs.query_refused`. So is a query of more than 64 reads
or writes (a type named twice counts twice), or whose filter tests more than eight types it
does not read.

## Walks

| Walk | Gives |
|------|-------|
| `for_each_chunk`, `for_each_run` | the rows kept, by runs of consecutive rows: one run per chunk kept whole, one per stretch of consecutive rows switched on under `Enabled<T>` |
| `for_each` | each row kept, one at a time |
| `for_each_changed(since, …)` | each row where a type the query reads changed after `since`; for a query that reads a keyed type, the call is refused before any walk (`ecs.query_refused`): its changes are not in the marks of the chunks. Read as `Option<&T>`, the query is built all the same, and `for_each` walks it |
| `get(entity)` | the row of one entity, by its handle: it checks that the entity's archetype matches the query (every type it requires, none of the types its filter excludes (`Without<T>`), and a type of each test of its filter, so `AnyRowsChanged<(A, B)>` refuses an entity with neither), but it does not read the values the filter tests: a row switched off or unchanged is still given. It borrows nothing more for each call |
| `get_mut(entity, f)` | the row of one entity, given to `f` to read and write; what `f` writes is marked at the version of the run, like a row taken by `for_each`. The same checks as `get`, a keyed type read as `&T` found by the entity |
| `groups()` | the groups of the archetypes walked that group their rows by a key (declared with `ComponentDecl::with_group_key::<K>()`), each key once with its rows in all of them, in the order of the keys |
| `group(key)` | the rows of one group only |

The order is always the same for the same changes: archetypes in the order they were made,
then their rows in order. It never depends on the machine, the size of the chunks or the
number of threads.

## Writing without making everything "changed"

- **A tracked slice** (`write_tracked`, `write_tracked_with`), the default way to write a run:
  each row gets its new value, and only the rows whose value really changed are marked. A run
  written with its own values marks nothing. "Changed" compares the bits, not the values
  (`SameBits`): a NaN written back with its own bits marks nothing, `-0.0` written over `0.0`
  marks ([Comparing bit by bit](systems.md#comparing-bit-by-bit-samebits)).
- **A row** (`for_each`, `row_mut`): the row is marked only when you take it to write, and
  `set_if_changed` compares before it writes. Reading through it marks nothing.
- **The raw slice** (`write_all`): every row of the run is marked. Use it when you know every
  row changes, a counter raised everywhere, for instance.

A type is marked chunk by chunk unless it is marked row by row: a type of role `authored`
(`ComponentDecl::with_role(Role::Authored)`), or declared
`ComponentDecl::with_tracking(Tracking::Rows)`, or, with the network options built in, a
replicated or predicted type. A reader that filters by changes sees every row of a chunk that
changed when the type is marked by chunk.

A row created, or a component given to an entity, counts as changed at the version it was
made. A row moved by a change of structure keeps its mark. A switch flipped marks its row;
setting a switch to the state it has marks nothing. Through a row (`TrackedMut`),
`set_toggle(on)` sets the switch of a type declared `toggle` and says whether it changed, and
`toggle()` reads it; `set_toggle` on a type without a switch is refused when your code
compiles.

## Reading switches with the row

`Switch<T>` reads the switch of a type declared `toggle` with each row a query walks, beside
its other data; `SwitchMut<T>` reads it and sets it. One walk then reads several switches at
once, where a filter `Enabled<T>` would need a walk per switch.

```rust
use t3dd_ecs::change::WorldVersion;
use t3dd_ecs::query::{QueryState, Switch, SwitchMut};

let mut lamps = QueryState::<(&Position, Switch<Lamp>, SwitchMut<Jumped>)>::new(world.types())?;

world.query(&mut lamps, WorldVersion(0))?.for_each_run(|run| {
    let rows = run.len();
    let (positions, lamp, mut jumped) = run.split();
    // One read for the chunk: a chunk without a lamp on costs no test per row.
    if lamp.any_on() {
        for at in 0..rows {
            if lamp.is_on(at) {
                // … draw positions[at] …
            }
        }
    }
    // Read and cleared in the same walk.
    if jumped.any_on() {
        for at in 0..rows {
            jumped.set(at, false);
        }
    }
})?;
```

| Method | Says |
|--------|------|
| `present()` | whether the entity's archetype has `T` |
| `any_on()` | on a run: whether a row of its chunk is on, from one count; `false` means no row of the run is on |
| `any_marked_since(since)` | on a run: whether a row of its chunk is marked after `since`, from one mark; `false` means none of the run is |
| `is_on(at)`, `is_on()` | whether the switch of the row is on |
| `marked_since(at, since)`, `marked_since(since)` | whether the row of `T` is marked after `since`: its switch flipped, its value written, or the row arrived (for a marker, a flip or an arrival only); for a type marked by chunk, every row of a chunk that changed |
| `set(at, on)`, `set(on)` | with `SwitchMut`: sets the switch and says whether it changed |

On a run, `at` counts from the first row of the run, as the slices of the other types do; a
rank past the run reads as off and unmarked, and a `set` there does nothing. Row by row
(`for_each`), and by handle (`get`, `get_mut`), the methods take no rank. `since` is yours:
give the version you last read at, as for `RowsChanged`.

- **Optional**, like `Option<&T>`: an entity without `T` is walked all the same; its switch
  reads as off and never marked, and `set` writes nothing there. So the access does not
  require `T`: a query that names nothing else walks every entity the rest of the query keeps,
  with or without `T`. Name the type too, with `With<T>` or a type the query requires, to walk
  only the entities that have it.
- **One borrow**: the chunk of `T` only, and a filter on the same type (`Enabled<T>`,
  `RowsChanged<T>`, `AnyRowsChanged<(…, T)>`) reads that chunk too: it costs no second borrow.
- **Marks**: `set` marks the row only when the switch changes; setting a switch to the state it
  has marks nothing. The versions of the type go up once, at the end of the walk, as for
  `&mut T`.
- **Systems**: `Switch<T>` is a read of `T`, so it runs after any system that writes `T`,
  including one that flips its switch; `SwitchMut<T>` is a write of `T`. A query that sets the
  switch cannot also read or write `T`; one that only reads it can read `&T` beside it.
- **Refused when your code compiles**: either access of a type without a switch, and
  `SwitchMut<T>` of a type declared `replace_recorded`, which only changes through an
  application.

## Versions, steps and the boundary

Inside a step, each node marks what it writes at its own version, the base of the step plus
its rank. Between two steps, the boundary has a version of its own, the end of the step
before, which the next step never holds: what changes at once there (a command of the
boundary, a loader) is marked at it. A reader outside the game reads after the commands of the
boundary and keeps `world.version()` as the version it read at: the next read neither misses
nor repeats a change.

A world that never runs a step (a tool, a test) stays at version 0, and every change it makes
is marked at 0: a reader since 0 sees none of them, since a change is seen only after the
version it was made at. A tool that wants
to read its own changes moves the boundary on with a step of one node: `open_step`, then
`written_in`. `open_step` takes the time of the step (`StepTime`): the step of the track and
the anchor of its rate; with no track, give the next step at a fixed rate of your choice, for
instance `StepTime { tick: TickIndex(n), anchor: RateAnchor::at_birth(rate), variable_step: false }`
with `n` one more at each step.

A query raises the versions of the types it wrote at the end of each walk, so a second walk,
or another query of the same step, sees what the first wrote.

## Rows changed since a version

`world.changed_rows(key, since).for_each(…)` gives the entity and the value of each row of one
type changed after `since`, without allocating. When nothing of that type changed, it reads
nothing at all: not a chunk, not a row. Its report says how many chunks and rows it read.

## The structure log

Every entity created or destroyed, every component added or removed, every link made or undone
is written in the structure log, one record per change, with the version at which it was made.
`world.log_since(since, …)` reads the records made after a version. The log keeps the last
`ecs.log.retained_ticks` steps finished, or more when a reader asks with
`require_log_window` (65 536 steps at most), within `ecs.log.max_bytes`. That bound is not a
hard ceiling: a step that alone passes it is kept whole until it ends, and counted then in
`world.status` as `log_oversized_steps`. After it, its oldest records go first, only as many
as the bound asks, so that a reader of the boundary still reads its newest ones; it goes
whole when the next step opens. Out of a step, a change of more records than the bound
holds (a destruction that undoes a great many links) keeps only its newest ones. A reader
older than what is kept is told the versions it lost: a gap, counted in `world.status` as
`log_gaps`, never a silence.

A reader that only cares about what left the world — entities destroyed, components removed —
calls `world.removals_since(since, …)` (or the same call on a storage share): it is given those
records alone, never the creations, additions or links, with the same gap. When nothing left
after its version, the call returns at once without touching the log, so a step full of new
entities costs such a reader nothing.

`world.insert_all_now(entity, values)` gives an entity several components in one move: the
types it lacks are added (with the companion of each, when neither the entity nor `values` has
it), those it has are replaced, and a group key given another value changes its group. The row
goes straight to the archetype of all its types: no archetype is made on the way, and the same
insertion again makes none. The
types the entity holds keep their switch, and those it is not given keep their marks. A link,
the stable identity (given by `insert_now`) or a type given twice is refused, and nothing
changes.

`world.remove_all_now(entity, keys)` takes several components off an entity in one move: its
row goes once to the archetype without them, its group read there, and no archetype is made on
the way. The observers receive one `Remove` record per type, in the order of `keys`, in one
application. Every type is checked before anything moves, and a refusal changes nothing: a link
(undo it with `unrelate_now`), the stable identity or a component keyed by entity (take those
off with `remove_now`) is `ecs.wrong_type`, a type given twice `ecs.duplicate_component`, a type
the entity does not have `ecs.no_component`. With no key, nothing happens.

An observer of the structure (`StructureObserver`, registered by `world.add_structure_observer`)
whose `asks_moves` says yes is given, after each application, the entities that changed place
(`moved`): moved to another archetype or another group, or into the row an entity left. The
list is not made unique: an entity may come more than once, and one destroyed later in the
same application comes too. Read the place each holds now, and skip one that is not live. A
world where no observer asks writes nothing in it.

Before a large batch of creations, a loader calls `world.reserve_rows(…)`: it makes room for
the rows and for their records in the log, so the batch allocates nothing. A type named more than once
in `keys` is reserved once. For other changes
of structure (destructions, components removed), `world.reserve_log(records)` makes room in
the log alone. A reserve never makes room for more records than `ecs.log.max_bytes` holds,
and a refused allocation is `ecs.full`, never a crash.

## Observing without changing anything

A tool, an inspector or a debug view reads with its own version, through `changed_rows`,
`log_since`, or a query that only reads. It writes nothing: no mark, no version, nothing a
system reads. The game runs exactly the same with or without it.
