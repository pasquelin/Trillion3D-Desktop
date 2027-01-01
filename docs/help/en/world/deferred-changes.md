# Changing the structure of the world: deferred changes, batches, resources and events

While the systems of a step run, none of them changes the structure of the world: no entity
is created or destroyed, no component is added or removed, no link is made in place. Each
system records what it wants in a **deferred writer**, and the world applies every record at
the next **point of application**, in an order that depends only on what was recorded. The
same records give the same world on one worker or sixty-four, with any cutting of the work,
any size of chunk and any order in which the tasks happen to run.

This page shows the deferred writer, the creation batches that load many entities under a
budget, the passage of entities from one world to another, and the resources, the random
draws and the events of a world.

## The deferred writer

A task of a system receives a `DeferredWriter` for the block it works on. Everything it
records waits in the lane of its worker; nothing is shared while the systems run. At each point
of application, every lane of a writer is brought to the room of its largest (its records, and
each queue of values its system writes), so that a worker that never wrote as much finds the
room it needs when the share of the blocks between the workers changes, and no task grows its
lane: the memory a writer holds is then about the count of workers times its largest lane,
given back when the world is trimmed.

The ordinary way for a system to record is its deferred parameter, given with the parameters
of systems: it takes the writer, the blocks and the passes of the system in hand, and the
system only records. The calls shown here are the low-level interface under it, the one a
tool or a test uses without a scheduler: `World::add_writer` gives a writer to a system,
`set_lanes` sets the count of lanes, `begin_writes` opens a round of blocks, and
`write_deferred` lends the writer of one block. Until the parameter comes, they are the way
to write.

```rust
share.write_deferred(writer, participant, block, &mut |deferred| {
    for (row, entity) in (0_u32..).zip(rows) {
        // Refused only on the writer lent to a system, which says its rows by its query.
        if deferred.at_row(row).is_err() {
            return;
        }
        deferred.insert(*entity, Burning { left: 3.0 });
        let spark = deferred.create(&mut Spark::at(position));
        deferred.relate(spark, *entity, PartOf);
    }
})?;
```

What a writer records:

| Call | It records |
|------|------------|
| `create(&mut bundle)` | an entity of those components; returns a `PendingEntity` |
| `create_n(&mut template, n)` | `n` entities, each a copy of the template, in one record (its components must be copyable) |
| `destroy(entity)` | a destruction, with the cascade its links ask for |
| `insert(target, value)` | a component given (or replaced); the target may be pending |
| `remove(entity, key)` | a component taken away |
| `set_ref(entity, key, field, pending)` | a field of an existing entity pointed at a pending one; a `field` that cannot lead to a reference to an entity in that type, or that is read only, is refused and counted |
| `relate(source, target, payload)` / `unrelate::<R>(source, target)` | a link made or undone |
| `destroy_matching(&FILTER)` | every entity a filter matches, destroyed |
| `insert_matching(&FILTER, value)` / `remove_matching(&FILTER, key)` | a component given to, or taken from, every entity of a filter; the value given is a copy, so its type is `Copy` |
| `regroup(entity, value)` | the row moved to the group of `value`, a new value of its group key |
| `send::<C>(args)` | a command of the track, run at the start of the next step |
| `emit(event)` | an event, ranged in the queue of the step |

The order of application is: the rank of the system in the step, then the rank of the block,
then the row of the block the task was at, then the order of the calls for that row. A task
may visit its rows in any order; the world sorts them. With the low-level interface above,
the caller says the row with `at_row`, since it is the one that walks the block.

### The row, said by the query

In a system, the row is never said by hand: `at_row` on the writer a system receives is
refused (`ecs.no_such_row`). When the system is cut into the blocks of its first query (a
query gives its blocks, and nothing makes it one task), that query says the row of its block
the task is at, and each record is keyed by it:

- `for_each`, `for_each_changed` and the `for_each` of a group say the row before each call;
- in a run (`for_each_chunk`, `for_each_run`), `view.rows()` gives each row with its entity and
  says it, from the front or from the back (`view.rows().rev()`); `rows.say(i)` says the row
  `i` of the run, counted by the view, and refuses a row past it.

A read by handle (`get`, `get_mut`) says no row: whether an entity is in the block of the
task depends on how the work is cut, so a row said by it would differ from one machine to the
next.

At the start of the body of each block, at the entry of each run, and at the end of each walk,
no row is said. A record made then is refused when it is written, in every build: a creation,
a write, a removal, an event or a command. It is counted in `world.status().deferred_refused`
and, apart, in `rows_unsaid`, with the first system that made one (`rows_unsaid_first`). A
record made after a `get` or a `get_mut`, out of a walk, is refused the same way on every
machine. So a system records inside the walk that gives its row:

```rust
#[system(module = "fire")]
fn spread(mut fires: Query<'_, &Fire>, deferred: &mut DeferredWriter<'_>) -> Result<(), EcsError> {
    fires.for_each_chunk(|view| {
        let rows = view.rows();
        for ((_, entity), fire) in rows.zip(view.split()) {
            if fire.left <= 0.0 {
                deferred.destroy(entity);
            }
        }
    })
}
```

The records of a row may aim at any entity (its parent, a neighbour): the key is the row the
task was at, not the target. A system that runs as one task over every block (it writes a
resource, reads an inbox, reads the rows added (`RowsAdded`), or writes with a second query)
keeps the order of its writing: it is the same on every machine, and nothing is refused. So
does a system without a query: it has one block on every machine.

A block belongs to one task in a round. `write_deferred` refuses a block outside the plan of
the round (`ecs.no_such_row`) or a block another task already holds (`ecs.busy`); the closure
is then not called and nothing is recorded.

### Pending entities

`create` returns a `PendingEntity`, not a handle: the handle is given when the creation is
applied. Within the same block, a pending entity can be the target of `insert`, `relate` or
`set_ref`; the world replaces it with the real handle, in a field typed as an `EntityHandle`
or as a raw handle alike. A pending entity used in another block is refused and counted.

The world finds the references of a value through a table made once, when the types are
frozen: for each type, the parts of it that can hold a reference. A part that cannot (a list
of numbers, a structure of numbers) is never looked at, whatever its length. A value whose
reference lies deeper than a path to a field can name (31 bytes of ranks: a field, an item
of a list or a variant and its field take one byte each, two past rank 127; an optional value
takes none), or whose walk would enter more values nested one in another than the bound
admits (31 × (1 + `ecs.deferred.reference_depth`), 527 at the default: the bound of the
stack of a walk), is refused whole and counted in `refused` and in
`world.status().values_refused`, its pending handle given back, with a `world.value_refused`
warning in the journal: no change by a path (`set_ref`, a save, the replication) could ever
name that reference. The count is one per record: a `create_n` whose model is refused
counts once in `refused` and once in `values_refused`, whatever its count of entities, every
pending handle of it given back. A change the check of the records refuses is refused by it
first, and counted once. A reference to an entity created in the same block whose creation is refused
afterwards keeps the handle given back: a stale handle, as that of an entity destroyed. A
type whose reference lies that deep by the shape of its types alone (a chain of 32 nested
structures, say) is refused when the types are frozen.

`map_entity_references(&mut value, &mut map)` rewrites every reference to an entity a value
holds, at any depth, by what `map` gives for it, for a value outside the world (a document, a
copy): it never enters a part of the value that holds no reference (a list of numbers costs
one look, whatever its length). Ask `types.may_hold_references(key)` first: a type that holds
none need not be walked at all. It refuses the value deeper than a path can name
(`ecs.reflect_path_too_long`), after rewriting the references it met before: when you must change
all or nothing, read every value first with `each_entity_reference` and fresh
`ReferenceJudgments`, which refuses exactly the same values.

### When changes are visible

Changes recorded during a step are applied by the nodes the world adds to the graph of the
step (`apply_nodes`): a node that plans every record, then one node per store of components
that moves its rows in parallel with the others, then a node that writes the structure log
and calls the observers. Every node after them sees the changes. Outside a scheduler (a
tool, a test, a system run alone), `World::write_queued_now` plays the same nodes on the
calling thread and returns what was done:

```rust
let report = world.write_queued_now()?;
println!("{} created, {} destroyed, {} refused", report.created, report.destroyed, report.refused);
```

A change that cannot apply (a change aimed at a destroyed entity other than its
destruction, a value refused, a link to an entity gone, the bound of the entities reached,
a creation that gives a type twice) is skipped and counted in `refused`, and in `world.status().deferred_refused`. An
application never leaves the world half changed: one that fails on its way (a store read
elsewhere) is ended by the next call, or when the step is abandoned. A call that ends in an
error has still applied what it could: `world.last_apply_report()` says what. It counts the
calls of `write_queued_now` alone, never an application the boundary or an abandoned step ended.
The changes of
the systems it did not reach are never refused: they wait for the next call, or, in a step
abandoned, their systems play them again ([When a system runs](systems.md#when-a-system-runs)).

An observer of structure may change the world while it is called. What it changes is not
observed again. If it gives the world new types (`world.rekey`), every observer learns the new
keys through `rekeyed`, and those called after it read the records at the new keys. An observer
that panics stops that one call: the report is already complete, and the world keeps its
observers. An observer that panics while it learns new keys stops no other from learning them.

A `set_ref` whose field the value does not have at the moment it is applied (an enumeration
in another variant, a list too short) writes nothing and is counted in `refused`; the
version of the type does not rise for it.

### Giving back the emptied chunks

The step `trim` of the service batch (S5) gives back the memory a world no longer needs.
`trim_nodes(world.id(), world.types())` makes its nodes: one per store of columns, run in
parallel with the others, each giving back the emptied chunks of its store past the reserve
it keeps (`ecs.chunk.spare_per_column`). They give back nothing until a trim is asked:
call `world.set_trim_requested(true)` before the batch that runs them, and
`world.set_trim_requested(false)` after it. Without the request, each node reads one flag
and plans no work; a request left up makes every later run look for chunks to give back.
Where memory never returns to the system, they give back nothing, asked or not. Once they
ran, `world.take_trimmed_by_nodes()` gives the total they gave back, in bytes, and sets it
back to zero; without the request, it gives 0. The loop of the engine raises the request
itself when it launches a batch of service that trims, and lets it down when that batch comes
back. To trim the rest of the world after these nodes, while the request is still up, call
`world.trim_after_store_nodes(scope, &mut report, &mut gone)`: it does not walk the stores of columns
again, and gives back what the nodes leave (the lists of the emptied slots, the pages of the
keyed stores and of the links, the index, the buffers). Without the request, where memory
never returns to the system, or when a reserve or a row changed since the nodes ran, it walks
the stores of columns itself, as `world.trim` does.
It reads what the nodes did, not the request alone: it leaves the stores of columns to them
only when each node ended its store in this batch. After a batch without them, or one that
failed, it walks each store itself, once. Call it right after the batch, under the same
request:

```rust
let mut trim = trim_nodes(world.id(), world.types());
graph.nodes.extend(trim.take_nodes());
// before the batch that runs them
world.set_trim_requested(true);
// after the batch ran to its end
let given_back = world.take_trimmed_by_nodes();
let mut report = TrimReport::new();
let mut gone = RoomToFree::default();
world.trim_after_store_nodes(TrimScope::All, &mut report, &mut gone)?;
world.set_trim_requested(false);
// on a thread no step waits for
drop(gone);
```

The nodes and this trim free no block: they leave in `gone` (`RoomToFree`) the room they give
up, and dropping it frees that room. Hand it to a background task, as the loop of the engine
does, so that no step waits for the system to take the memory back. It holds room only: a value
is dropped by the trim itself, never with `gone`. A list that keeps more than half of its block
is cut in place. If a batch failed before this trim, `world.take_released(&mut gone)` takes what
its nodes released. `world.trim` frees what it gives back before it returns.

Bound, these nodes leave the mode of authority free to change
(`world.set_authority_check`), but the world takes no new keys for its types
(`world.rekey`) until they are released.

## Operations on many entities

`destroy_matching`, `insert_matching` and `remove_matching` take a filter declared once, as a
static:

```rust
static EXPIRED: QueryFilter = QueryFilter::new(&[Expired::DECL], &[Protected::DECL]);

deferred.destroy_matching(&EXPIRED);
```

One record stands for every matching entity. The world unfolds it in the order a query walks
its rows, so the result is the same as the same operations entity by entity, and faster:

- a whole archetype destroyed is emptied at once, without moving a single row;
- a marker (a component without data) given to, or taken from, a whole archetype whose
  destination is empty relabels its columns without copying a row.

## Links

A link between two entities is a component declared as a relation. What happens to its
source when its target is destroyed is first said by its declaration, then set per type of
link by the setting `ecs.relation.on_target_destroyed.<key>`, whose default is the rule the
type declares (the key is the stable name of the type, each `.` made `_`, or the one it gives
with `setting_key`; the hierarchy has none). A change takes effect at the next boundary:

| Rule | When the target is destroyed |
|------|------------------------------|
| `Remove` | the link goes |
| `KeepDangling` | the link stays, pointing at nothing |
| `DestroySource` | the source is destroyed too; a cycle destroys each entity once |

An ordered link (`with_ordered_relation`) keeps the sources of a target sorted by a key of
order read in the payload: changing the key moves the source among its siblings.

When the types are frozen, three declarations of a link are refused, each with its reason
(`ecs.declaration_refused`), so that an order is never lost in silence: a link said ordered
without a key of order (`with_relation` with `ordered: true`), a key of order read in another
type than the component itself, and a key of order on a link that does not say it is
ordered.

## Creation batches

A loader fills a `CreationBatch` off the frame: sections of entities that share the same
components, each component in a detached column, and groups of rows that must arrive
together. The world applies it in an exclusive node, a few groups per step, never cutting a
group:

```rust
let mut batch = CreationBatch::new(world.types());
let section = batch.section(&[position_key, health_key])?;
for (x, life) in loaded {
    batch.column(section, position_key)?.push_reflected(&Position { x, y: 0.0 })?;
    batch.column(section, health_key)?.push_reflected(&Health(life))?;
}
batch.group(&[(section, 0, count)])?;

while !world.apply_creation_batch(&mut batch, BatchOrigin::World)?.done() {
    // next step
}
```

Where the batch comes from decides how it is cut:

| Origin | Cut | Settings |
|--------|-----|----------|
| `BatchOrigin::World` (a batch of the game) | by counts: rows and bytes per step, the smaller | `ecs.apply.world_batch_rows_per_step`, `ecs.apply.world_batch_bytes_per_step` |
| `BatchOrigin::Cell { cell, version }` (the content of a cell) | by counts, as above | the same |
| `BatchOrigin::Service { owner }` (a service such as the scene) | by the clock: a fraction of the step | `ecs.apply.batch_budget_fraction` |

A batch cut by counts is cut at the same steps on every machine. Its duration is still
watched: past its part of the step it is counted (`world.status().world_batch_over_budget`)
and logged, so that you can lower the bounds; the cut itself never changes. A group larger
than the bound is applied alone, whole, and counted (`oversized_groups`).

Rows of a batch may point at each other: `local_reference(section, row)` gives the handle to
write in a field, and `link(relation, source, target, payload)` makes a link between two
rows. Both name a row by its section and its row, whatever the order in which you fill the
sections, and are replaced by the real handles when the rows are created. A row whose stable
identity the world already holds is refused and counted, and so is a link to it
(`links_refused`).

The first application checks the whole batch before any row: a batch made for the types of
another world, columns of a section of unequal lengths, or a row that belongs to no group is
refused. From then on the batch takes nothing more: no section, value (`column`), count of
rows (`rows`), group, link, reference or handle given in advance (`use_reserved`) is added
(`ecs.busy`) until it is emptied (`batch.clear()`, below). Before it, a section of entities
without a component says its count of rows with `batch.rows(section, n)`. A row given a
handle in advance (`use_reserved`) that is no longer reserved is refused and counted
(`handles_refused`); so is a row holding a reference deeper than a path can name
(`values_refused`), its handle given back. A loading cancelled half way gives back the
handles it reserved with `world.cancel_creation_batch(&mut batch)`, or, for a large batch under a
budget, with `world.cancel_creation_batch_slice(&mut batch, slice)`, called until it says `done`:
each call gives back at most `slice` handles. A batch dropped after its
first application and before its end gives them back too, at the next step or the next batch. The
handles you gave to a batch that was never applied stay yours: give them back with
`world.cancel_reserved(&handles)`.

The observers of structure receive, for each application of a batch, its origin and the
range of its births (`AppliedFrom::Batch`); an ordinary point of application is
`AppliedFrom::StepPoint`.

### Reusing a batch every step

A game that creates entities every step (shots, sparks, debris) keeps one batch and empties
it with `batch.clear()` before filling it again. The batch keeps the room of its sections,
columns and lists: filled again with sections of the same components, and no more rows than
before, neither the batch nor the checks of its application allocate once the first steps
have made that room. The world keeps the room those checks need from one batch to the next,
and gives it back when it is trimmed. The storage of the entities created is another matter:
it grows when the world needs more room for them (more entities alive than ever before), and
stops growing once the count of entities settles.

```rust
let mut shots = CreationBatch::new(world.types());
// each step
shots.clear()?;
let section = shots.section(&[position_key, velocity_key])?;
for (position, velocity) in fired {
    shots.column(section, position_key)?.push_reflected(&position)?;
    shots.column(section, velocity_key)?.push_reflected(&velocity)?;
}
shots.group(&[(section, 0, count)])?;
world.apply_creation_batch(&mut shots, BatchOrigin::World)?;
```

After `clear` the batch is a new one of the same types: its sections are numbered from the
first again, and nothing of the earlier filling is created. `clear` returns the count of
rows it forgets without their entity ever begun: every row of a filling never applied, or
the rest of a batch cut before its end. Before emptying a batch whose rows must all be
created, check that its last application said `progress.done()`, or that
`batch.groups_left()` is zero.

A section of components the batch held before is taken back as it was; a section of other
components takes the place it had in the filling before, with the columns it held for those
components if it held them once. A filling that keeps its shape from one step to the next
therefore allocates nothing, even when one of its sections changes components; a new shape
(a section added) may allocate once, and the batch never keeps more sections than its
largest filling.

A batch still holding handles reserved for rows not applied (given with `use_reserved`, or
reserved by an application not finished) refuses to be emptied (`ecs.reserved`) and is left
as it was: give them back first with `world.cancel_creation_batch(&mut batch)`. Rows not
begun whose handles were never reserved are forgotten, and counted in what `clear` returns.
A batch applied whose links still wait refuses too (`ecs.busy`), so that no link is lost in
silence: any error at the making of a link leaves it waiting, and an error that lasts is
settled by cancelling the batch (`world.cancel_creation_batch`). A batch keeps the types it
was made for: once the world takes new keys (`World::rekey`), make a new batch.

The room a batch keeps for its next fillings stays until the batch is dropped, unless it is
trimmed. `batch.trim(scope, &mut report, &mut gone)` gives back what the batch keeps but does not use
now: the columns a section kept for components it held before, and the sections kept from
earlier fillings that the current filling does not use. It records the bytes given back in
the report under `ecs.storage`, as `world.trim` does. That room is buffers: it acts for a
scope that covers them (`TrimScope::Buffers`, `All` or `Allocator`) and gives nothing for
`Arenas` or `Pools`, so pass on the scope you are given. The current filling stays as it is,
and the batch is emptied, filled and applied as before; the next fillings make again the
room they need.

No command trims a batch by itself: a batch belongs to the code of your game, and has no
name or handle the engine could reach. Call `batch.trim` where the engine asks your code to
give memory back: in the step `trim` of your module, or in the `trim` hook of the resource that
holds the batch. The step `trim` of a module receives no `RoomToFree`: in that case, the module
makes its own `RoomToFree`, passes it to `batch.trim`, then drops it. The memory is then freed
in the lot of the service, not outside it (request 51 covers this point). The hook of the
resource is the way that frees outside the lot. Then `memory.trim`, and a trim set off by the pressure of memory, reach it:

```rust
struct Shots {
    batch: CreationBatch,
}

fn trim_shots(
    value: &mut dyn Any,
    scope: TrimScope,
    report: &mut TrimReport,
    gone: &mut RoomToFree,
) {
    if let Some(shots) = value.downcast_mut::<Shots>() {
        shots.batch.trim(scope, report, gone);
    }
}

impl Resource for Shots {
    const DECL: &'static ResourceDecl =
        &ResourceDecl::opaque::<Self>(&SHOTS_DESC).with_trim(trim_shots);
}
```

## Moving entities to another world

`World::extract` takes entities out of a world in the form a batch takes in, for another
world (another channel of a server, another zone):

```rust
let mut batch = CreationBatch::new(destination.types());
let report = source.extract(
    &ExtractSelection::entities(&[ship], &[part_of_key]),
    ExtractMode::Move,
    &mut batch,
)?;
while !destination.apply_creation_batch(&mut batch, BatchOrigin::World)?.done() {}
```

- The selection is a list of entities or a filter, closed by the links you name: here the
  ship leaves with every entity that is `PartOf` it.
- References and links inside the selection are kept; those to entities left behind become
  dangling, and are counted in `dangling_refs`. A value whose reference lies deeper than a
  path can name (one placed at once, never walked) refuses the passage with
  `ecs.reflect_path_too_long`, counted in `world.status().values_refused`, and the source is left
  as it was, in `Move` as in `Copy`: in `Move`, every value that may hold a reference is read
  before the first entity leaves.
- A component the destination does not know is left out and named in
  `batch.types_absent()`, never dropped in silence.
- `Move` moves the values out of the source world, without a copy, and takes with them the
  entities that would die with the selection (a link that destroys its source), counted in
  `closed_by_destroy_source`; the links from entities left behind are counted in
  `incoming_links_dropped`. `Copy` leaves the entities where they are.

## Resources

A resource is one value per type in a world: a clock, a score, a table of players. A module
inserts its resources when it starts; systems read and write them through the world or a
share of it.

```rust
world.insert_resource(Score { points: 0 })?;
world.resource_mut::<Score>()?.points += 10;
let points = world.resource::<Score>()?.points;
```

Each resource has a version: the version of the node that last wrote it. A borrow to write
that writes nothing raises nothing. A resource that changes at each step (a clock,
`changes_every_step`, declared with `ResourceDecl::of::<Clock>().every_step()`) is not taken
into account when the world asks whether a step wrote anything: a step where only the clock
moved lets the track sleep.

The world reads its settings as resources too: when a new version of the settings arrives,
the changed fields are written into their copies at the start of the step, without
allocation, and the systems that read them wake up.

### Random draws

`world.random()` (or `share.random()` in a task) gives the generator of the world. It has no
state: a draw is a function of the seed of the world and of three numbers you give, a key (an
entity's identity, say), the step and a rank:

```rust
let words = share.random().draw(entity_key, tick, 0);
```

The same seed gives the same draws on every machine, in any order, in a replay. Set the
seed with `world.set_world_seed(WorldSeed([low, high]))`.

## Events

An event is a value a system emits and other systems read later. It is emitted through the
deferred writer, so it keeps the order of the records:

```rust
EventOutbox::<Hit>::new(deferred).send(Hit { damage: 4 });
```

A reader, added out of a step, keeps a cursor and sees each event once:

```rust
let reader = world.add_event_reader::<Hit>("combat.damage")?;
// later
world.event_inbox::<Hit>(reader)?.for_each(|hit| total += hit.damage);
```

Events are kept for `ecs.events.retention_steps` steps (2: the step of the event and the
next). A reader that waits longer loses the older ones; `inbox.lost()` says how many, and so
does `world.status().events_lost`. A step abandoned, or a run alone that failed, does not
count toward these steps: the events stay for the next step, up to as many such steps in a
row ([When a system runs](systems.md#when-a-system-runs)).

A step that only emits events still counts as a step that wrote something (`written_in`):
its readers have something to read.

An event declared `#[event(presentation)]` is a fact of presentation (an effect starts, a sound
plays): a predicted system may emit it, and `EventDecl::presentation` says so to the module
that plays it. With the option `rollback`, `emit_from(source, value)` and
`EventOutbox::send_from(source, value)` give it a key that lets that module play it once across a
replay ([Going back in time](rewind.md#playing-an-effect-once)). It travels and is read as any other
event. A system that says what it touches (`touches(…)`) sends its events by `EventOutbox`,
never by its deferred writer: a world whose authority is elsewhere, and the scope `all` of the
going back, refuse the others.

## Commands sent by systems

A system may send a command of its track (`send::<C>(args)`): its arguments wait in the lane,
and the command runs on the world at the start of the next step, in the order of the records,
without being serialized.

A command of a round whose changes were not applied yet runs before them: an entity created
before it in the same task does not exist yet.

A command of scope `global` (a setting, a file) cannot be sent by a system: the build refuses
it.

## Worlds that do not own every entity

In a game over the network, a world may hold entities whose authority is another machine.
`world.set_authority_check(AuthorityCheck::Remote)` makes the world refuse every deferred
change aimed at such an entity, unless it is predicted here: one by one, in bulk, or by the
cascade of a link that destroys its source; each refusal is counted
(`world.status().authority_refused`) and logged. With `AuthorityCheck::Off`, the default,
nothing is checked and nothing is paid.

## Summing floats the same everywhere

`ReduceInOrder` sums floating-point values written by many tasks so that the result does not
depend on how the work was cut: the values are added by pairs, in a tree fixed by the rank of
each row in its group; each block computes its part of the tree, and the parts are joined in
the same tree, whatever the size of the chunks or the count of workers.

The blocks of one group must come in the order of their chunks. A plan may skip rows (a
filtered query): the tree treats them as empty and needs no room for them. A block planned in
the round must still write its node, even when none of its rows counts: `write_block` with an
empty slice, or `write_block_present`. `finish` refuses, with `ecs.no_such_row`:

- two blocks of the same chunk, or chunks out of order, since their place in the tree is
  unknown;
- a block of the round that no lot wrote;
- a pair of archetype and group that does not rise;
- a `finish` with no `begin` since the last one.
