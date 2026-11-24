# Reading and writing the world: queries and changes

A query walks the entities of a world that have the components you name, and reads or
writes those components. The world remembers what changed, row by row or chunk by chunk, so
that what reads after a write only looks at what moved.

The engine's systems hold their queries for you. This page shows the queries themselves, as
a tool, a test or an exclusive step of your game uses them.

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

What a query names:

| You write | It means |
|-----------|----------|
| `&T` | read `T` |
| `&mut T` | write `T` |
| `Option<&T>` | read `T` where the entity has it, `None` elsewhere |
| a tuple of these, up to eight | all of them |

Its filter, the second type, keeps fewer rows:

| Filter | Keeps |
|--------|-------|
| `With<T>`, `Without<T>` | the entities that have, or do not have, `T` (a marker too) |
| `RowsChanged<T>` | the rows whose `T` changed since the version you give the run |
| `AnyRowsChanged<(A, B)>` | the rows where one of the types changed |
| `Enabled<T>` | the rows whose switch `T` is on (`T` declared `toggle`) |
| a tuple of filters | the rows every filter keeps |

A query reads and writes the types stored in the columns of the archetypes. A keyed type, a
link between entities or a marker is filtered by `With` and `Without`. A query that writes a
type cannot read it a second time: it is refused when it is built, with `ecs.query_refused`.

## Walks

| Walk | Gives |
|------|-------|
| `for_each_chunk`, `for_each_run` | the rows kept, by runs of consecutive rows: one run per chunk kept whole, one per stretch of consecutive rows switched on under `Enabled<T>` |
| `for_each` | each row kept, one at a time |
| `for_each_changed(since, …)` | each row where a type the query reads changed after `since` |
| `get(entity)` | the row of one entity, by its handle |
| `groups()`, `group(key)` | the groups of an archetype grouped by a key (`group_key`), in the order of their keys, and the rows of one group only |

The order is always the same for the same changes: archetypes in the order they were made,
then their rows in order. It never depends on the machine, the size of the chunks or the
number of threads.

## Writing without making everything "changed"

- **A tracked slice** (`write_tracked`, `write_tracked_with`), the default way to write a run:
  each row gets its new value, and only the rows whose value really changed are marked. A run
  written with its own values marks nothing.
- **A row** (`for_each`, `row_mut`): the row is marked only when you take it to write, and
  `set_if_changed` compares before it writes. Reading through it marks nothing.
- **The raw slice** (`write_all`): every row of the run is marked. Use it when you know every
  row changes, a counter raised everywhere, for instance.

A type is marked chunk by chunk unless it is marked row by row: a type of role `authored`, or
declared `tracking = rows`, or, with the network options built in, a replicated or predicted
type. A reader that filters by changes sees every row of a chunk that changed when the type is
marked by chunk.

A row created, or a component given to an entity, counts as changed at the version it was
made. A switch flipped marks its row; setting a switch to the state it has marks nothing.

## Rows changed since a version

`world.changed_rows(key, since).for_each(…)` gives the entity and the value of each row of one
type changed after `since`, without allocating. When nothing of that type changed, it reads
nothing at all: not a chunk, not a row. Its report says how many chunks and rows it read.

## The structure log

Every entity created or destroyed, every component added or removed, every link made or undone
is written in the structure log, one record per change, with the version at which it was made.
`world.log_since(since, …)` reads the records made after a version. The log keeps the steps of
`ecs.log.retained_ticks` (or more, when a reader asks with `require_log_window`), and at most
`ecs.log.max_bytes`. A reader older than what is kept is told the versions it lost: a gap,
counted in `world.status` as `log_gaps`, never a silence. Before a large batch of changes, a
loader makes room with `world.reserve_log(records)`.

## Observing without changing anything

A tool, an inspector or a debug view reads with its own version, through `changed_rows`,
`log_since`, or a query that only reads. It writes nothing: no mark, no version, nothing a
system reads. The game runs exactly the same with or without it.
