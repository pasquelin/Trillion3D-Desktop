# Loading a scene into a world

A scene document is the text an author writes and saves. A **world** is what simulates: its
entities and their components. Loading a scene makes the objects of the document into
entities of a world — the **projection** — without ever stopping a frame. This page explains
how a scene arrives in a world, what you see while it arrives, how to tune it, and what to
expect on a server without a window.

The commands that open and close a scene (`scene.open`, `scene.close`, `scene.projection.*`)
are described with the scene commands; this page describes what happens under them.

## What an object becomes

Each object of the document becomes one entity, which receives:

- every component of the object that the project knows, with the values the document gives
  (the overrides of its instances applied);
- its **identity** (`StableIdentity`), the same on every machine and in every world: the
  identity the network, the saves and the links between scenes use;
- its **name** (`Name`), when the object has one;
- a link to its **parent** (`spatial.parent`), when it has one.

A reference from one object to another becomes a reference to the entity of the other
object. A reference to an object the world does not hold (one that is not loaded yet, or one
missing from the document) becomes a reference to nothing.

Nothing else is written: what the world computes from these components (the placement in the
world, the links of the hierarchy) is computed by the world. The metadata of an object
(`[object.meta]`) stays in the document; it is never a component.

Changing an entity while the game runs never changes the document. To bring a change of the
world back into the document, use the scene command made for it.

## How a scene arrives

Loading never runs inside a frame:

1. The text of the file is read by a task of the service workers.
2. **Background jobs** read the document in slices of `scene.load.chunk_bytes`, several at
   once, one object at a time, and give way to the frame as soon as the scheduler asks. The
   slices are put together in the order of the file, so the document is the same whatever
   the number of jobs. An object larger than `scene.load.large_block_bytes` cannot give way
   while it is read: only the service workers read it. A last job resolves the instances of
   the document and plans its entities: which components each carries, in groups.
3. At its **service point**, the track that receives the scene reserves the handles of the
   entities, a slice at a time, within the budget of its service work.
4. A second background job fills the entities' values, with their real handles. It starts
   with the first slice of handles and follows the reservation one slice behind.
5. At its next service points, the track creates the entities **group by group**: an object
   with everything under it, never cut in two, parents first.

Steps 3 and 5 are the only ones that touch the world, and each stops as soon as its budget —
a share of the track's step, `ecs.apply.batch_budget_fraction` — is spent. A group is small
(one object and what lies under it), so a service point never goes past its budget by more
than one group.

The same scene gives the same world every time: the same entities, in the same order, with
one worker or sixty-four.

## What you see while it arrives

`scene.load.reveal` chooses, per track:

| Value | What the world shows | For |
|-------|----------------------|-----|
| `progressive` (default) | the groups appear at each service point, each one whole, parents first | an open world, a scene loaded while the game plays |
| `at_once` | nothing, then everything in one service point, past its budget | a loading screen, on a **paused** track only |

`at_once` asked for a track that plays is shown group by group instead, and the warning
`scene.reveal_downgraded` says so. Only the track being loaded waits during an `at_once`
service point; the other tracks go on. An **animated loading screen** therefore lives in
another track (or in the interface), never in the track being loaded.

`scene.load.resume` chooses when a track made for a scene starts to play: `at_end` (default),
at the service point that creates the last group — a world never simulates with half of its
objects —, or `never`, and you resume it yourself. A track made to edit a scene never plays.

## When something cannot be read

When the document is opened to be **edited**, it always opens: a block that cannot be read is
kept as it is and listed, so that you can repair it.

When the document is loaded to be **played**, `scene.load.on_error` decides: `fail` (default)
applies nothing — a game never starts on a world half read — and `continue` loads what reads
and lists the rest. At most `scene.load.max_reported_errors` errors are listed in detail; the
others are counted.

The list covers the document and every document it includes: each entry names the document
it lies in — the scene itself, or an included document by its place among them, with its
identity when it could be read. A loading refused gives the same list.

## Memory

Before a loading reads anything, its peak is estimated from the size of its text: the reading
itself (`scene.load.read_peak_ratio` times the text), then two copies of the values while
they are applied. The loading starts only if that peak holds in
`scene.load.memory_margin_fraction` of the memory the process may still take; otherwise it is
refused at once with `scene.memory_insufficient`, before anything is allocated.

Not available yet: the commands that load a scene do not read the memory that remains, so a
loading started today is not checked against it.

## Objects loaded on demand

An object written `load = "deferred"` is not loaded with its scene, nor anything under it, and
the sources of a deferred instance are not even opened. `scene.projection.add` loads such
objects into the world of the document when you ask, with everything under them;
`scene.projection.remove` takes them back out, and they are again left out until you ask for
them. This is how very large models stay workable: only the part you look at is in the world.

Not available yet: the commands `scene.projection.add` and `scene.projection.remove`, and the
reading of a scene's files in the background.

## Unloading

Unloading a scene destroys its entities, and only them, a slice at a time within the budget
of the service point: the scene knows its entities, so nothing walks the world. Cancelling a
loading under way takes back out what it had already created, and gives back what it had
reserved: the world returns to what it was. A document opened to be edited and cancelled is
not open.

## A file renamed while the project is open

A scene names another one by its identity; the path it also writes is only a hint. A file
renamed or moved during a session is still found: the identity is checked in the text that is
opened, and when the file at the known path is another document, or is gone, the files of the
project are looked through for the right one. The links keep working, and no scene has to be
saved again.

## The cells of a world

`project_cell` turns the cooked content of a cell, with its saved changes, into a batch of
entities. The same content and the same changes always give the same batch, on any machine and
with any number of threads: that is what lets a rewind make a cell again. Changes saved against
another content of the cell are kept and never applied: the cell comes as it is cooked, and the
journal says `scene.cell_delta_base_changed`.

## For a program that hosts the engine

- **The scene node.** The node that applies scenes is given to the engine when it is built:
  `EngineBuilder::service_node(Arc::new(SceneNode::new(…)))`. The engine lays it in the service
  work of every track and asks for that work only while a scene waits.
- **What was applied, and when.** `record_slices(world, passages)` keeps, for each passage of
  the node that did something, the step it followed and what it did: handles, groups, entities
  destroyed, works ended. The number of groups per step depends on the speed of the machine;
  their order does not.

## On a server without a window

A server has no image nor sound: the components of those modules are, for it, components of
modules that are absent. The document keeps them; the world never holds them. On a host that
does not take a module, its blocks are **counted** (`skipped_for_host`) without a warning. A
module the host should take and that is missing is still reported with
`scene.module_missing`.

The server and its clients give the same objects the same identities, whatever modules each
of them has: a client and a server agree on every object without exchanging anything.

## The settings that matter

| Setting | Default | What it changes |
|---------|---------|-----------------|
| `scene.load.reveal` | `progressive` | what a track shows while a scene arrives (per track) |
| `scene.load.resume` | `at_end` | when a track made for a scene starts to play (per track) |
| `scene.load.on_error` | `fail` | whether a game loads a damaged scene |
| `scene.load.chunk_bytes` | 1 MiB | the slice of text one job reads |
| `scene.load.large_block_bytes` | 64 KiB | the size past which an object is read by the service workers only |
| `scene.load.reserve_chunk` | 4 096 entities | the slice of handles reserved between two looks at the clock |
| `scene.load.memory_margin_fraction` | 0.5 | the share of the memory left a loading may take at its peak |
| `scene.load.read_peak_ratio` | 1.04 | what reading a text weighs at its peak, in times its size |
| `scene.load.max_reported_errors` | 1 000 | the errors listed in detail |
| `scene.play.stable_ids` | `keep` | whether the entities of a scene loaded to be played carry their identity |

The reference of every setting, with its bounds and where it may be set, is generated from
the engine's registry: see [Settings](../settings/settings.md).
