# Checking the order of the work of the graphics card

The passes of an image declare what they read and write: each buffer and texture, the stages
that touch it, and whether they write it. Two checks use those declarations to find an
order the passes forget: a missing cut between a write and a later read, a texture in the
wrong layout, two resources of one heap used at once. Neither guesses a cut: they say what is
missing, so that you can add it to the pass.

## The check of the declared accesses

At each submission, before anything is sent to the card, the realization checks that every
access a pass declares comes after the last access of its resource: on the same queue, behind a
cut of the pass; on another queue, behind a wait on it. A list that breaks the order is
refused (`gpu.cut_missing`, naming the pass, the access and the last access), nothing sent, and
its image is refused.

It stays on in the game you ship. Turning it off is an exception the project chooses
(`gpu.validate.declared_accesses = false`): the opening of the device then says it in the
journal (`gpu.validate.declared_accesses_off`), and `gpu.status` shows
`declared_access_check: off`.

A command that names a buffer or a texture its pass did not declare is skipped and said
(`gpu.access_undeclared`). A copy from the upload ring needs no declaration of the ring: only its
destination is declared.

### When the place of the declarations is full (`gpu.table_full`)

The passes of a list share one place for the accesses they declare. Its size is
`gpu.tape.tapes_per_image` times `gpu.validate.declared_per_pass`. Past it, the answer is
`gpu.table_full`, with two values:

- the **capacity** is the whole place, in accesses;
- the **setting** is `gpu.validate.declared_per_pass`, the one to raise.

So the capacity is not the value of the setting. For example, with 8 accesses per pass and 512
tapes per image, the error says a capacity of 4 096 and names `gpu.validate.declared_per_pass`,
whose value is 8.

| The table the error names | What is full | What happens |
|---------------------------|--------------|--------------|
| `declared accesses of a pass` | one pass declares more live buffers and textures than the whole place | the pass is skipped, each of its commands counted |
| `declared entry of a list` | the passes of an image fill the place together | the submission refuses the image |

What to do: raise `gpu.validate.declared_per_pass`, or declare fewer resources in the passes. The
new value takes effect at the reload of the module. The place takes memory only while
`gpu.validate.declared_accesses` or `gpu.validate.tracking` is on.

The code `gpu.table_full` also names other tables and other settings: read the setting it gives.

## The strict verifier

The strict verifier replays every list as it leaves for its queue, in the real order of the
queues, against the most demanding model: the layout of each subresource of a texture, the
true logical queues even when they share one queue of the card, the aliases of a heap.
It is on by default while you develop (`gpu.validate.tracking`), off in the game you ship.

Turning it on takes effect at the next service point of the module, never in the middle of an
image: it judges from there, and a buffer or a texture made before is unknown to it, never
refused, even when it was on before and turned off a moment. Turning it off is immediate: it
judges nothing from the next list, and gives its memory back at the next service point. The
faults it found are kept either way: `gpu.validate.status` still says them.

What it **refuses** (the list is not sent, its batches are discarded, its image is refused):

| Code | When |
|------|------|
| `gpu.cut_missing` | an access follows the last access of its resource without the cut or the wait that orders it, where the realization does not check it itself |
| `gpu.layout_mismatch` | a cut moves a texture from a layout it does not have, where the API has no layouts to say it (Metal) |

What it only **reports** (the list goes, the fault is kept and said once in the journal):

| Code | When |
|------|------|
| `gpu.layout_mismatch` | the same, where the API keeps layouts and says it itself |
| `gpu.alias_still_live` | a resource of a heap is used while another that overlaps it took its memory after it, without a cut `Alias` |
| `gpu.read_before_written` | a resource is read before anything wrote it |
| `gpu.handoff_missing` | a resource written on one logical queue is used on another without a cut `Handoff` |
| `gpu.retired_still_declared` | a pass declares a resource already destroyed |

The other codes of these checks:

| Code | When |
|------|------|
| `gpu.access_undeclared` | a command names a resource its pass did not declare: the command is skipped |
| `gpu.access_records_full` | the records of the check of the declared accesses are full (`gpu.validate.access_memory_permille`): the creation of a resource is refused |

## Reading what the verifier found

`gpu.validate.status` says whether each check is on, what the verifier holds, and each fault it
kept, once per fingerprint (its code, its pass, its resource and the queue of the last access),
with how many times it was found:

```json
{}
{"from_start": true}
```

Without arguments, the faults found since the last `gpu.validate.clear`; with `from_start`,
every fault the ring kept since the opening. The answer also gives the cases of subresources
taken and reserved (`cases`, `capacity`), the textures followed whole because the cases ran out
(`coarse`), the faults found since the opening and since the mark (`found`, `since_mark`), and
the changes the verifier could not undo after a list that did not leave (`lost_undo`), and
whether the system refused the verifier its memory (`refused`): it then stays off, says so in
the journal, and tries again once `gpu.validate.tracking` is turned off and on again.

`gpu.validate.clear` marks the faults read: the next `gpu.validate.status` says only those found
after. It answers how many were under the mark. The ring keeps them: `from_start` still says
them.

Both answer `gpu.queue_busy` while a list holds the ring at that instant: ask again.

## The validation of the API

`gpu.validate.api` asks for the validation layer of the graphics API. Under Metal, it is chosen
before the process starts: launch it again with the variable `MTL_DEBUG_LAYER=1` in its
environment. Asked without it, the opening says so in the journal
(`gpu.validate.api_needs_relaunch`), and `gpu.status` shows `api_validation: needs_relaunch`;
with it, `on`. `MTL_SHADER_VALIDATION=1` checks the shaders as well, but it does not count as
the validation of the API.

## Settings that matter

| Setting | Default | What it does |
|---------|---------|--------------|
| `gpu.validate.declared_accesses` | `true` | the check of the declared accesses at each submission; takes effect at the reload of the module |
| `gpu.validate.tracking` | on while you develop, off in the game you ship | the strict verifier; turned on, at the next service point; turned off, at once, its memory given back at the next service point and its faults kept |
| `gpu.validate.max_subresources` | 262 144 | the cases of subresources the verifier reserves; past them, a texture is followed whole and counted in `coarse` |
| `gpu.validate.declared_per_pass` | 8 | the accesses per pass that size the declared entry of each list: `gpu.tape.tapes_per_image` times this, a place the passes of the list share, not a bound on one pass; full, the image is refused (`gpu.table_full`). While `gpu.validate.declared_accesses` is on, only a pass that declares more live buffers and textures than the whole place is skipped at its encoding, each command counted `gpu.table_full` |
| `gpu.validate.background_passes` | 64 | the passes a background submission declares at most; past them, it is refused (`gpu.table_full`) |
| `gpu.validate.error_ring` | 256 | the faults the verifier keeps; past them, the oldest is replaced |
| `gpu.validate.api` | `false` | the validation layer of the graphics API |

The reference of every setting, with its range and when it takes effect, is generated from the
registry: see [Settings](../settings/settings.md).
