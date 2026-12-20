# Saving a scene

A scene document lives in memory while you edit it; saving writes it back to its text file. A
save never stops a frame, never leaves a file cut in two, and never writes over the work of
another tool without asking. This page explains how a save goes, what a document laid out in
**shards** is, what happens when the file changed on the disk, how old blocks are brought up to
date, how a document is read again from the disk, and the settings that tune all of it.

The commands (`scene.save`, `scene.save_as`, `scene.reload`) are described with the scene
commands; this page describes what happens under them.

## How a save goes

1. **Nothing to do?** A document at the revision its file holds is not written: the save says
   so and touches no file.
2. **The snapshot.** The state of the document at the moment of the save is copied, page by
   page, into a copy of its own. The copy takes a small share of each step of the edit track
   (`scene.save.snapshot_budget_fraction` of its nominal step) and goes on at the next service
   points: a large document is copied over a few frames, never in one. You can keep editing
   meanwhile: a page an edit is about to change is copied first, so the copy is exactly the
   document at the moment you saved. A page holds `scene.save.snapshot_page_objects` objects.
3. **The writing, in the background.** A background job turns the copy into its canonical
   text, checks the files on the disk (see « A file changed by another tool ») and writes every
   file of the save in one batch.
4. **The end.** At the next boundary of the edit track, the document records what was saved:
   the revision, the file and its fingerprint. If you edited nothing since the save began, the
   document is clean; otherwise it keeps the changes you made meanwhile, to save next time.

A file is never cut: each file is first written beside its place, synced to the disk, then put
in place; the previous version goes to the store of kept copies of the project. A crash or a
power cut leaves the old version or the new one, never a mix.

A save writes through the storage of the engine only: the same save works on a disk, in memory
and in a browser.

## What a save refuses

- **A list too long for the text.** A component whose list holds more than
  `scene.inline_array.max_values` values is refused, naming the type and the field
  (`scene.heavy_inline_refused`). Heavy data — tiles, brush weights — belongs in a binary file
  named by an asset identity, not in the text you merge.
- **A path too long.** A file whose path a system the project may be opened on would refuse is
  refused before anything is copied, with the path (`scene.path_too_long`): a file name
  longer than 186 bytes, a folder name longer than 255 bytes, or a path longer than 955 bytes
  under its root. The systems allow 255 bytes a name and, the strictest, 1 024 bytes a path;
  the save keeps the room it needs while it writes — a temporary file beside the file, whose
  name adds 69 bytes, and the path of its kept copy. A project travels from one system to
  another, so the shortest limit holds everywhere. Save the document under a shorter path.
- **No file yet.** A document never saved and given no path is refused: save it under a path
  with `scene.save_as`.
- **A save already under way.** One save of a document runs at a time: another save of the
  same document is refused until the first ends (`scene.save_under_way`) — wait for its end:
  `scene.saved` when it is written, or the refusal it reports when it is not.

## A file changed by another tool

Before writing, the save reads each file it is about to replace and compares it with what was
read or written last. If another tool — a text editor, a version control tool — changed it in
the meantime, the save is refused with the general code of a conflict (`command.conflict`), and
nothing is written. You then choose:

- save with **overwrite**: your version is written, and the other version goes to the store of
  kept copies, so nothing is lost;
- save under **another path** (`scene.save_as`);
- **drop your changes** (`scene.changes.clear`), then read the file again (`scene.reload`).

A file that already holds exactly the bytes about to be written is no conflict, nor a file that
disappeared (the save writes it again).

## Save under another path

`scene.save_as` writes a copy of the document at another path. The copy gets an identity of its
own, and each of its objects a new identity, every reference between its objects following —
so the copy and the original can live side by side in one project, even included in each
other, without a clash. The original file is not touched.

By default the session goes on with the copy: the open document takes the new identities and
the new path. The switch happens at a boundary of the edit track and costs only what you
changed since the save began, whatever the size of the document. With `switch` off, the copy is
written and the session stays on the original file. If the document was replaced whole while
the copy was written, the copy is written but not followed: the session stays on its file,
and `scene.save_not_followed` says so — open the copy to work on it.

Names and comments are written as you wrote them: an identity quoted in a comment or a name is
not renewed.

## Documents in shards

A large document can be laid out in **shards**: a folder `<name>.scene/` holding the header
`scene.toml` and the objects in `objects/00.toml`, `objects/01.toml`… Each object goes to the
shard its identity chooses, so an object never moves between shards by itself, and two people
who change different objects rarely touch the same file.

A save writes **only the dirty shards** — those holding an object changed since the last save,
whose set of objects changed, or whose text outside any object changed (a block that cannot be
read, the comments that end the file) — and the header only when its own text changed. Whether a
shard is dirty is known without writing anything.

A block that cannot be read is reported and **kept as it was written**, in its own shard file. An
object written by hand in the wrong shard file is read all the same; the next save puts it in its
own shard and takes it out of the other.

If two unreadable blocks each leave a multi-line text open (`"""` or `'''` never closed), they
cannot share a file. Going back to one file, or to fewer shards, is then refused before anything
is written, and the error gives the place of both: close one of the texts, or keep the shards.

A new document laid out in shards takes `scene.file.default_shard_count` shards (a power of
two). A file a save writes that is larger than `scene.file.shard_warn_bytes` is written all the
same, with a warning: such a file reads and compares badly in a text editor and in version
control — lay the document out in shards, or in more shards. A good habit is one scene per area
of work (the town, the dungeon), rather than one huge scene.

## Old blocks: migrate `touched` or `all`

When the code of a component moves to a new version, an old document still reads: its old
blocks are brought up to date as they are read. `scene.save.migrate` chooses what a save writes
back:

| Value | What a save writes | For |
|-------|--------------------|-----|
| `touched` (default) | the objects you changed at the version of the code; an object you did not touch keeps its old blocks exactly as its file had them, comments included | small diffs and easy merges: a save rewrites only what the session touched |
| `all` | every block at the version of the code | bringing a whole document up to date at once |

A block whose update fails is kept as its file had it, with its comments, and listed: nothing
is lost. The check of canonical form (`scene.validate`) follows the same setting: under
`touched`, an old block nobody touched is canonical.

## Reading the document again from the disk

`scene.reload` reads the document again from its files and puts what it reads in place of the
open document:

- it is refused while the document has unsaved changes (`scene.unsaved_changes`): save them,
  or drop them first — nothing is lost by accident;
- it is refused while a save under another path that the session follows is under way
  (`scene.save_under_way`): the end of that save would put the copy over what was read; and a
  reload that ends while any save of the document runs is not applied. Wait for the end of the
  save — `scene.saved`, or its refusal —, then reload;
- when the files still hold what was read or written last, nothing happens, and your history
  stays;
- for a document in shards whose header is unchanged, each shard file is only compared first;
  the document is read again only when one of them changed. A changed header rereads the whole
  text;
- a file that is not UTF-8 text is refused, naming the file and the offset of its first wrong
  byte;
- if you edit the document while it is being read again, the reload gives up and keeps your
  edit.

With `backup`, `scene.reload` reads a **kept copy** instead (1 the most recent, see
`backup.list`): the copy becomes the open document, which differs from its file until you save
it. For a document in shards, the kept copies are taken by groups of shards, which the store of
copies does not name yet.

## The settings that matter

| Setting | Default | What it changes |
|---------|---------|-----------------|
| `scene.save.snapshot_budget_fraction` | 0.03 | the share of a step of the edit track the snapshot takes at the boundary (0.001 to 0.5) |
| `scene.save.snapshot_page_objects` | 4 096 objects | the objects of one page of the snapshot: the grain of the copy before a change |
| `scene.save.migrate` | `touched` | which old blocks a save writes at the version of the code |
| `scene.inline_array.max_values` | 4 096 values | the longest list a component writes in the text |
| `scene.file.default_shard_count` | 256 | the shards of a document laid out in shards, when none is given |
| `scene.file.shard_warn_bytes` | 8 MiB | the size past which a written file is said too large for a text tool |

The reference of every setting, with its bounds and where it may be set, is generated from
the engine's registry: see [Settings](../settings/settings.md).

Not available yet: the commands `scene.save`, `scene.save_as` and `scene.reload` are
registered with the scene module, by a later step; a save started today is driven by the code
of the engine.
