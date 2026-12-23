# Driving the world from a terminal

The world of a running game — its entities, their components, their links and their
hierarchy — answers commands from a terminal, from an AI agent through MCP, and through UTCP.
These commands act on the **living world** of a track: what a game does while it runs, or
what a test sets up. They never touch a scene document: to change a document, with a step of
undo, use the `scene.*` commands.

Every command here belongs to a track (the main track when none is named). A command that
writes applies at the boundary of the next step, before the systems run; a command that reads
sees the world as that boundary left it, and several reads run at once.

## Where these commands live

The commands of the world are offered by a host that runs the frame loop: a game, the editor,
a server, any program started with its tracks. Only such a host lends worlds, through its
tracks, so only its catalogue lists `entity.*`, `component.*` and `world.*`. A host without a
track — a tool that only serves commands, a program that only declares its modules — does not
list them at all: `command.list` never offers a command that could only answer
`command.unavailable`.

## Naming an entity

An entity is named by its handle, `<index>v<generation>` (`17v3`), as every command writes
it, or by its stable identity, `<16 hex>-<16 hex>`. A handle whose entity was destroyed
answers `command.stale_reference`: it never names another entity. A path in a document
(`/Level/Door`) is resolved by the scene, not here.

A type is named by its stable name (`spatial.placement`, `game.health`) or by a former name
it declares. `component.list` lists them.

## Reading the world

| Command | What it answers |
|---------|-----------------|
| `entity.list` | the entities that hold the types of `with` and none of `without`, a page of at most `limit`, and how many in all; `changed_since` keeps those a row of a type of `with` of which changed after that version; `enabled` keeps those whose switch of that type is on |
| `entity.search` | the entity that holds a stable identity, or the entities an author gave a readable name |
| `entity.relation.list` | the pairs of an entity, as a source (`side: "source"`, its targets) or as a target (`side: "target"`, its sources), type by type; the hierarchy reads as the link `spatial.parent`, the child its source |
| `component.list` | the declared types: module, storage, how their changes are marked, role, switch, replication, prediction, link, version |
| `component.describe` | one type as its reflection describes it: its fields, their kinds, ranges, lengths and units |
| `world.archetype.list` | the archetypes: their types, rows, chunks, rows per chunk, the bytes their chunks hold and the bytes left empty, the type that groups their rows |
| `world.resource.list` | the declared resources and the version at which each last changed |
| `world.change.list` | the records of the structure log after a version: creations, destructions, components added, removed or replaced, links made and undone |
| `world.get_fingerprint` | the fingerprint of the world, `layout` or `content`, whole or type by type |
| `world.hierarchy.status` | the trees of the world, their nodes, the deepest depth, and what the propagation of the placement did since the world was made: its runs and the form each took, the rows it computed and wrote, the passes by depths it planned, the links to a parent refused ([Placing things](placement.md)) |

A list is paged: give `limit`, then the `next` of a page as the `cursor` of the next one.
Without `limit` (or with 0), a page holds `command.list_limit` entries; never more than
`command.list_limit_max`. A page is read in the world of its step: between two pages the
entities may have changed.

```sh
t3dd call entity.list '{"with":["game.health"],"without":["game.frozen"],"limit":100}'
t3dd call entity.relation.list '{"entity":"4v1","side":"target","limit":50}'
t3dd call world.change.list '{"after":"1200","kinds":["create","destroy"],"limit":100}'
```

`world.change.list` pages by a place in the log: the `next` of a page, a version and a rank
among the records of that version, is the `cursor` of the next call. Many records may share
one version; the cursor never loses one between two pages, and a page never reads the pages
before it again. A record of a link (`relate`, `unrelate`) is always followed by its
`link_target`, which names the target: a filter on `kinds` keeps it with its link, and a page
never ends between the two; `kinds: ["link_target"]` keeps the targets alone.

When `world.change.list` answers `gap_start` and `gap_end`, the log no longer keeps the
records of those versions: read the world again (`entity.list`) rather than trust the records
alone.

### The two fingerprints

- `layout` covers every entity in the order of its index, its generation and its archetype:
  the same script played twice gives the same fingerprint on any machine, whatever its number
  of cores. It is what a replay compares.
- `content` covers the entities that have a stable identity and their authored components:
  two builds of the same game give the same fingerprint for the same content.

With `by_component`, each type gets its own fingerprint, in the order of the stable names;
`components` restricts them, and
`keys: "identity"` orders the rows by stable identity, so
that two machines whose handles differ compare equal.

A type the engine rebuilds from others and that no machine compares is left out of every
fingerprint: `spatial.hierarchy_links`, which holds the order of the siblings and the number of
a node in the table of the hierarchy, neither of which is a simulated state. Named in
`components`, it gets no fingerprint and is not counted, without an error (a name the world
does not know is still refused).

A name of `components` the world does not know is refused, with `by_component` or not.

## Changing the world

| Command | What it does | What puts it back |
|---------|--------------|-------------------|
| `entity.destroy` | destroys entities with their links, the deepest first, each before its parent; with `recursive`, their whole trees; otherwise their children are detached and keep their place in the world; the result counts the entities destroyed (those a link destroys with its target included) and detached and lists a page of each (`more` when the lists are shorter than the counts) | nothing: a destroyed entity does not come back with its handle; change the scene document to keep a step of undo |
| `entity.set_parent` | gives an entity a parent at `position` among its children (the last when absent), or none; with `keep_global`, it keeps its place in the world | the same command with `parent_before` and `position_before` from its result |
| `entity.relation.add` | links a source to a target; for a type of one target, the pair to the old target is replaced | `entity.relation.remove`, then `entity.relation.add` with `replaced_target` from its result |
| `entity.relation.remove` | undoes a pair | `entity.relation.add` with the same arguments |
| `component.enable` / `component.disable` | turns the switch of a component on or off; the row does not move | each other |
| `world.random.set` | sets the seed of the world, 128 bits in hexadecimal, which every draw of the world follows | the same command with `seed_before` from its result |
| `world.types.reload` | freezes the declared types again and gives the world their new keys, as a reload of the code of the game does: each type keeps its rows, its chunks and its marks; no entity moves; declarations that hold, type by type, the very declarations of the world change nothing (`rekeyed: false`); any change, a name or a range included, gives new keys; a type renamed takes its new name; a type declared otherwise at the same shape is refused | nothing to put back: the world is the same, under new keys |

Every one of them takes `dry_run`: the answer is then the plan of what the call would do, and
nothing changes; the plan refuses what the call would refuse, and never holds the world from
another read. A call checks everything it can refuse before it writes anything.

```sh
t3dd call entity.set_parent '{"entity":"17v3","parent":"4v1","position":0,"keep_global":true}'
t3dd call entity.destroy '{"entities":["4v1"],"recursive":true}' --dry-run
t3dd call world.random.set '{"seed":"2a"}'
```

### Giving a parent at a place

The children of a parent keep the order they were attached in. `position` puts the child at
that rank among them: `0` makes it the first. Given its own parent and its own rank, the call
writes nothing and says so (`changed: false`).

With `keep_global`, the child keeps its place in the world: its placement local to the new
parent is computed again. The places in the world are read from the chains of placements, so
that a parent just made, whose place in the world the next step computes, holds the child where
it is too. A parent scaled unevenly and turned can shear its child, which a
placement cannot hold: the nearest rotation and scale are then taken, and the result says
`sheared: true`. A parent scaled to nothing cannot hold a child in place: the call is refused.

See [the placement and the hierarchy](placement.md) for how a placement in the world follows
the placements of its parents.

### Reloading the types

`world.types.reload` is refused while a graph of systems is bound to the world, while a step
is open, while a part of its storage is lent to a node, or while a deferred change waits: the
world is then exactly as it was. A host that reloads the code of a game releases its graphs
first, then calls it, then builds its graphs again.

What a reload freezes again comes from the host. At its start, a host with tracks lists the
types of the world once — those of the foundation, of the step and of what it shows, then the
components and the resources of every module of the program, switched on or not, in the order
the modules start — and freezes that list once, before any thread of the engine runs. It
publishes both with the registry of the commands: the main world is made with that very
freeze, and `world.types.reload` compares the world to it. A reload of the same declarations
answers `rekeyed: false` at once, every type kept at its key; its dry run reads the world
against the freeze published, without freezing anything during a frame. A type a module
declares outside its domain refuses the start, the module named.

## A game action that writes the world

A command declared `play = input` — what a player does — reaches the world through
`t3dd_ecs::commands::PlayWorld`:

```rust
#[command(name = "demo.heal.set", play = input, rate = 30 per second, alloc_free,
          example(args = r#"{"entity": "0v1", "health": 10}"#))]
pub fn heal(args: HealArgs, ctx: &mut PlayCtx<'_>) -> Result<NoResult, CommandError> {
    PlayWorld::of(ctx)?.insert(args.entity, Health(args.health))?;
    Ok(NoResult::default())
}
```

On a machine that does not hold the authority of the world (the mode `remote` of the setting
`ecs.authority.check`), a value written on an entity another machine owns, and that this
machine does not predict, is refused: `insert` answers `false`, the world keeps the value of
the authority, and the refusal is counted (`authority_refused`) and written to the journal.
On its own entities, on the entities it predicts, and on a machine that holds the authority,
every value is written.

## The shape of a value

Some arguments hold a value whose type another argument names: the value of a component, of
a resource or of an event. Write such a value as plain JSON, an object most of the time, never
as a text that holds JSON:

```
t3dd call component.add '{"entity": "17v3", "type": "game.health", "value": {"current": 80}}'
```

The answer gives a value back the same way. A field left out keeps the starting value of its
type; `null` leaves the whole value out. A number of 64 bits without a narrow range is written
as a decimal text (`"18446744073709551615"`), in a value as everywhere else, so that no client
rounds it.

A value is read once its type is known. A refusal names the field inside the value after the
place of the value in the arguments: `"field": "/components/2/value/speed"`. One value takes at
most `command.value_max_bytes` bytes of JSON (1 MiB by default, from 1 KiB to 64 MiB); a
heavier datum is an asset. The same holds for the arguments that `command.batch` and
`command.call` carry: write them as an object (`"args": {"value": 3}`); `null` or no `args`
gives no argument.

## Moving between worlds

A command that moves entities from the world of one track to the world of another
(`entity.move`) needs both worlds at once. It is a global command: the main track accepts it,
in its order, and the service of the main track plays it, once both worlds are lent to it.

- At its acceptance, each track it names must be open, and the two must differ.
- When a world is not lent yet, the call waits at the head of the global commands, never
  refused for that. The global calls after it keep their order behind it.
- A track closed while the call waits ends it with `command.not_found`.
- Its dry run reads both worlds and changes nothing.

## When a command is refused

| Code | Why |
|------|-----|
| `command.stale_reference` | the entity no longer exists |
| `ecs.unknown_type` | no type of this world has this name |
| `ecs.query_refused` | a filter names a type whose values do not live in the archetypes (keyed by entity, or a link) |
| `ecs.not_toggle` | the type has no switch |
| `ecs.not_relation` | the type is not a link between entities; the hierarchy (`spatial.parent`) is changed by `entity.set_parent` |
| `ecs.not_copyable` | the type of link has no starting value for the payload of a pair |
| `ecs.parent_refused` | the parent is not alive, is the entity itself, one of its descendants, or makes a tree too deep |
| `command.busy` | a part of the world is in use by a node of the step: call again |
| `ecs.rekey_refused`, `ecs.binding_open`, `ecs.step_open` | the types cannot take new keys now |
| `command.invalid_arguments` | a value is longer than `command.value_max_bytes`, a field inside it is refused, `args` is not an object, or a move names the same track twice |
| `command.not_found` | a track a move names is not open, or closed while the move waited |

The reference of every command, its arguments and its result is generated from the registry
of the commands (`command.describe`).
