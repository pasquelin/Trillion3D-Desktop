# Merging two versions of a scene

Two people change the same scene, each on their own branch. The engine merges the two versions
**by object, component and field**, from the version both started from. Two people who changed two
fields of the same object have no conflict. This page explains what a merge keeps, what it lists
as a conflict, and how a conflict is settled.

## What a merge gives

| What changed since the common version | Result |
|---------------------------------------|--------|
| nothing, or one side only | that side |
| both sides, to the same value | that value |
| both sides, to two values | **ours**, and a conflict is listed |
| an object removed on one side, untouched on the other | removed |
| an object removed on one side, changed on the other | the changed object stays, and a conflict is listed |
| an object moved on one side, changed on the other | both changes |
| an object removed on one side, while the other put a child under it or a new reference to it | the object comes back, and a conflict is listed |
| two moves that would put an object under itself | our parent stays, and a conflict is listed |
| an override that removes a component or an object on one side, an override under it changed on the other | both stay in the file, and a conflict is listed: the change has no effect until you settle it |
| a component at two versions, changed on both sides | ours, and a conflict is listed; `scene.merge` with `migrate` merges its fields |

When the merge is not sure, it lists a conflict. It never chooses in silence.

The result is always a scene you can open. It holds no marker such as `<<<<<<<`. Each conflict is
a table `[[merge_conflict]]` at the end of the file. It says where the conflict lies and what each
version held. The opening of the document says `scene.conflicts_present`.

## Merge documents

`scene.merge` takes three paths: `base`, `ours` and `theirs`. For a document in shards, give the
path of its `scene.toml`: the shards are read with it.

- Without `out`, nothing is written: the answer lists the conflicts.
- With `out`, the result is written there. The previous version stays in the store of kept copies.
- With `migrate`, every block is first brought to the version of the code.

If another program changes a file of `out` during the merge, the merge is refused
(`command.conflict`) and writes nothing. A merge with more conflicts than
`scene.merge.max_conflicts` is refused (`scene.merge_too_many_conflicts`).

## Settle a conflict

1. Open the document, then call `scene.conflict.list`. Each conflict has an identifier.
2. Call `scene.conflict.set` with this identifier and `pick`: `base`, `ours` or `theirs`. To put
   another value, give `value` instead, in the text of the file.
3. Save the document.

One undo brings back both the value and the conflict. A choice that cannot be put in the document
is refused (`scene.conflict_not_applicable`), and the document does not change. For example, an
object with children cannot be removed: move the children first. If the object of a conflict is no
longer in the document, the conflict goes and nothing is put.

## With git

Git merges the files of a document one by one. So a merge by git lists `layout_changed` when one
side changed the count of shards: merge the whole documents with `scene.merge` instead. A file
that the engine cannot read, or a version cut to nothing, goes to the text merge of git.

Not available yet: the scene module registers these commands in a later step. The tool that git
calls, `t3dd merge-driver`, also comes in a later step. An open document cannot be one of the three
versions yet: save it first.
