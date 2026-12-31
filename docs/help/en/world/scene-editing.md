# Editing a scene: edits, undo and gestures

A scene opened to be **edited** lives in the world of its **edit track**: that track is the
only one that writes it, at its boundary, without a lock. Every change made to the document —
by a person in the editor, by a terminal, by an AI agent — is an **edit**, one value that says
what changes, and every edit can be undone. This page explains what an edit does, how undo and
redo work, how a drag stays one step, how an object is moved inside an instance, and how a
document goes back to its file.

The commands that make these edits (`scene.object.*`, `scene.component.*`,
`scene.override.*`, …) are described with the scene commands; this page describes what happens
under them. Undo and redo are the commands of the history, `history.undo` and
`history.redo`, the same for every kind of document.

Not available yet: the scene commands themselves. Today the edits are made by the code of the
engine (`edit_in_track`, `EditedDocument`), which those commands will call.

## What an edit does

An edit is made in two times:

1. Its **plan**: what it would change — the objects, components and fields it touches, the
   objects it adds or removes with everything under them — without changing anything. A dry
   run shows this plan. The plan reads only the objects the edit names (and, for a new
   parent, the parents above it): a removal of an object with a million objects under it is
   counted without walking them.
2. Its **application**: the document changes, the step of undo is recorded, and the world of
   the edit track follows.

An edit is **all or nothing**. One that the plan refuses — an object or a component that does
not exist, a value out of the bounds of its field, a parent placed under the object it would
hold — changes nothing. One that fails midway gives back what it had already done. Only when
that giving back fails too does the answer say `scene.edit_half_done`: the document stays as
far as it got, the world follows it, and no step is recorded. It is never said as if nothing
had changed.

An edit that changes nothing — the same value bit for bit, the same name, the same place —
records no step. A value sent again at every image costs neither a step nor a walk of the
world.

What can be edited: a field of a component, a whole component (added, replaced, removed),
the name of an object, its parent and its place among its siblings, new objects and copies, a
removal of an object with what lies under it, an instance (its source and its variant), the
overrides of an instance, the inclusions and the scene settings of the document, the
identities of its objects, the values of the world brought back into the document, and the
coming back to the file.

## Undo and redo

The history is **per document**: one call makes at most one step on each document it
touches, and two calls make two steps. `history.undo {document}` undoes the last step;
`history.redo` does it again. A new edit drops what could still be redone; an `atomic` batch
that fails and is undone keeps it.

A step keeps only what the document was **before** it: a field keeps its old value, not a
copy of the object; a removal keeps everything it took away — components, blocks kept as they
were, unknown fields, comments, overrides, the subtree — so that the undo gives back the same
bytes. What the document was **after** a step is taken only when the step is undone, into
the redo stack of the document: nothing of the new value is copied while the step stays done.

The history is bounded in steps and in bytes (`history.max_steps`, `history.max_bytes`); past
them the oldest steps leave, and the answer of the command that caused it says so. When the
history drops a step that kept a removed subtree, the buffers of that subtree go back to the
document for its next removal.

The undo of a very large edit goes on over several steps of the engine, a slice at each. The calls
that name the document, or any document of the group being undone, wait until it ends, then run in
their order. A batch that waits holds every document its steps name, and a gesture that waits to
close holds the next edits of its caller; other calls on other documents do not wait. The calls that
wait take at most half of the queue of the track (`command.undo_wait_permille`, 500 thousandths by
default). Past it, a call that would wait is refused with `busy` and changes nothing: send it again
after the delay the error gives. The undo takes
at most `history.max_slices` slices (100 000 by default):
an undo that still goes on after them fails with `history.step_failed` and the document is free
again. The slices already done stay: the document is halfway through that undo, and no longer counts
as saved. Raise the setting and call `history.undo` again: it starts over and goes to its end. Then
`history.redo` brings back the document as it was before the undo. The same holds for a redo.

`history.undo {document, group}` undoes a batch or a gesture in every document it touched. When a
step fails there, or in an undo with `cascade`, the steps undone before it stay undone. The error
names each document already undone and how far; `history.changed` says the same documents, and the
one left halfway, each once. Call it again to undo what is left, or `history.redo` to put a step
back. A newer step on one of the documents refuses the group (`history.selective_undo_blocked`): undo
that step first.

Not available yet: the world of the edit track follows an undo or a redo at the next edit of
that document, not at once.

## Gestures: a drag is one step

A **gesture** groups the calls of a person's continuous action — a drag in the viewport, a
slider held — into one step. It is opened by `gesture.open {document}` and closed by
`gesture.close`, or by a command made for gestures through its argument `phase` (`begin`,
`update`, `end`).

Inside a gesture:

- writing again a field the step already holds keeps nothing more: the step keeps the first
  old value, and the last new value is the document's. A drag of ten seconds at 120 images per
  second stays a step of a few tens of bytes. The same holds for a component set again, as
  long as it takes nothing away, and for a move made again, as long as it is the last change
  of the gesture and renews no order key of a sibling; a move made after another change of the
  gesture (an object made, say) joins the step after it, so that undo and redo keep their
  order;
- writing a new field, renaming, and the structural changes — a component added or removed, a
  move, new objects or copies, a removal — **join the same step**. One undo gives back the
  whole gesture, one redo all of it;
- a value that goes on allocates no memory once the gesture has started, the update of the
  world included: a position, a rotation, a colour, and also a text or a list, which are
  written in place, as long as the new one fits the room of the old one. A longer text grows
  each copy that holds it once (the document, the world, and the buffer between them), then
  keeps that room. In the world, a component with a field the reflection skips, or with a
  list of items that have no starting value, is replaced by a new value instead, as before;
  in the document, a field whose value is written whole is written in place, and the document
  never keeps a skipped field.

## Blocks kept read only

A block of a component that the file holds at a version newer than the code, or at an older
version with no step of migration, is kept as it is and **read only**. Setting, adding or
removing that component of that object is refused with `scene.component_read_only`, which
says why: writing our value would leave two versions of one component on the object, and the
next save would lose, without a word, what a newer engine wrote.

Removing the whole object stays permitted, and can be undone: the plan of the removal — what
a dry run shows — names every such block that leaves with it, of the object and of every object
under it. A coming back to the file names those of every object that leaves the same way.

## Moving an object inside an instance: the `parent` override

An object of the composition of an instance can be placed under another object of the same
instance without detaching it. The override `[[object.override]]` with `target` (the chain of
the object moved, from the instance) and `parent` (the chain of its new parent, from the same
instance; empty: the instance itself, and the object becomes one of its roots) does it. The
object keeps its identity: the references and the overrides that name it follow it.

When the override cannot apply, it is kept, listed, and applies again as soon as it can:

| State | Why |
|-------|-----|
| applied | the object is under its new parent |
| orphaned, parent missing | no object of the resolution has that chain; the object stays under its parent of the source |
| orphaned, parent removed | a stronger override removes the new parent |
| orphaned, parent outside | the new parent is an object of the resolution, but not of the composition of this instance: an object of the host document (one it added under the instance among them), or an object of another instance |
| deferred | the new parent is loaded on demand: the object waits with it, never placed at the top |
| cycle | the new parent lies under the object; the override that closes the cycle is left out, always the same whatever the order of the file |

Among the overrides of several levels (composition, variant, instance) the strongest wins,
then, within a level, the order of the identities of their targets: never the order of the
file. An override left out is said by `scene.overrides_not_applied`. A detachment applies the
overrides that apply, and drops and announces the others.

Not available yet: keeping the place in the world when the parent changes (`keep_world`,
`scene.override.keep_world_default`), with the commands of the overrides.

## Coming back to the file

Coming back to the file makes the document what its file holds, in **one step** that can be
undone: the document and the file are compared record by record, over everything the writer
writes — comments, blocks kept, unknown fields, the order of the objects included — and only
what differs changes. An object the file does not hold leaves, with what lies under it; an
object of the file that differs or is missing comes whole. It is refused with
`scene.read_only` when one identity is held twice, in the document or in the file.

## Errors

| Code | Meaning |
|------|---------|
| `scene.object_not_found` | the object, or that occurrence of an identity held twice, is not in the document |
| `scene.component_not_found` | the object has no component of that type |
| `scene.component_read_only` | the object holds a block of that type kept read only |
| `scene.value_refused` | the value does not fit the field (its type, its bounds) |
| `scene.wrong_track` | the document is not edited in the world of this track |
| `scene.not_an_instance` | an override names an object that is no instance |
| `scene.composition_cycle` | the instance or the inclusion would contain its own document |
| `scene.identities_used_up` | the source of identities of the call has not enough left for the copies |
| `scene.step_lost` | a step of the history no longer matches the document |
| `scene.edit_half_done` | an edit refused midway could not be given back: the document stays as far as it got |
| `scene.read_only` | coming back to the file is refused: an identity is held twice, in the document or in the file |

## The settings that matter

| Setting | Default | What it changes |
|---------|---------|-----------------|
| `scene.edit.step_arena_block_bytes` | 65 536 bytes (4 096 to 67 108 864) | the grain at which the redo stack of a document reserves its room: it reserves this many bytes of entries when it first grows, then grows by as many; a step of a field weighs a few tens of bytes, so a document edited little reserves once |
| `scene.edit.projection_kept_rows` | 64 (1 to 1 048 576) | the copies of values, per type of component, the buffer between the document and its world keeps at the least after each update of the world: past twice what the last update used, or this, the copies go, so that a large edit (a coming back to the file, an import) gives its memory back at the next small one |
| `scene.edit.copy_kept_bytes` | 65 536 bytes (0 to 67 108 864) | the bytes of texts and lists the copy of a component kept for a write that cannot be made in place may keep from one write to the next: past them, the copy goes after the write, so that a large value written once gives its room back |

These settings are the project's, and apply at once: a document already open takes a new
value at its next edit. The reference of every setting, with its bounds and where it may be
set, is generated from the engine's registry: see [Settings](../settings/settings.md). The
editor shows them with the other settings of the scene.
