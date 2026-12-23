# The tapes of an image and their waits

The passes of an image are recorded into command tapes, one per pass, each on a logical queue:
`main`, `compute`, `copy` or `background`. The tapes of an image are pushed in their order into
an `ImageTapes`, lent to the device before the image is encoded, and taken back after its
submission.

A machine does not always have a native queue per logical queue. Under Metal, the compute and
background queues are folded into the main one by default (`gpu.queue.compute`,
`gpu.queue.background`). The engine gives the same image either way.

## Two ways of waiting

A logical queue waits for another in one of two ways.

- **By value**, `ImageTapes::wait(on, point)`: the submission of `on` in this image waits until
  the card reaches `point`, a value **already submitted** on the queue of its role (a past image,
  a background submission). A value not submitted yet refuses the image
  (`gpu.wait_not_submitted`). A wait by value orders nothing of this image: it never takes part
  in the order of the tapes, nor in a cycle.
- **On this image**, `ImageTapes::wait_this_image(on, of)`: the submission of `on` in this image
  waits for the submission of `of` in this same image, whatever its value, which no caller knows
  before it. On separate native queues, `on` is submitted after the value `of` received; if the
  list of `of` waits behind a busy queue, the list of `on` waits behind it, and both leave
  together, without waiting for the next image. Folded on one native queue, the tapes of `of`
  come before those of `on` in its list.

`on == of` poses nothing: a queue keeps the order of its tapes. A queue `of` without a tape in
the image gives no wait.

## Folded queues

On a native queue that holds several logical queues, the tapes of each logical queue keep their
order, and the groups of logical queues follow the waits of this image; without a wait between
two of them, the order of their first tapes in the image. The native queues are submitted in the
order of the waits of this image too. The first tape of a logical queue that waits for another
folded with it begins with a cut that orders everything before it. This costs nothing when no
queue waits.

A tape that writes a case of reading back is encoded once: pushed again after it was encoded, it
is skipped and said (`gpu.usage_mismatch`, "a tape that reads back, encoded again"), and the
order of the tapes of its queue stays that of the waits. A list of an image takes its tapes by
value, and one tape enters it once.

## A cut owed

A cut that no command of its sort follows holds until the next command of that sort on the same
queue, in the next image or in a background batch. The sorts are the render passes, the compute
passes and the copies: a cut towards the stages of one sort is owed to that sort alone; a cut
towards the reading of indirect arguments is owed to the render and the compute passes. A
reading back, a copy and a fill serve the copies, whatever the pass they are recorded in; a
command that touches nothing (a copy, a reading or a fill of no byte or of no texel, a render
pass that clears nothing, a direct draw or dispatch of no element) and a range of timing serve
nothing, so the cut stays owed. The engine carries the cut owed from a block to the next, across
images and to background batches, and the batch that follows on the queue begins with it; a cut
too many is never wrong. A kept tape that a cut is owed to before it is encoded at that image
instead of resubmitted, counted by `encode.kept_reencoded` of `gpu.status`.

A background batch and an image, one of which takes its place in its queue between the start of the
call of the other and the other taking its place (an image takes its place when its submission
returns), are ordered by their caller alone: the cut one owes the other may then be missing; order
them by a wait, or call the one after the other has returned.

## A cycle is refused

Waits of this image that make a cycle (`main` waits for `copy`, and `copy` for `main`, directly
or through a third queue) would block on separate queues too: the image is refused on every
machine alike, never encoded, counted by `encode.wait_cycles` of `gpu.status`, and said once in
the journal (channel `gpu`) until an image passes.

One refusal depends on the machine: a cycle that only the folding of its queues makes, between
native queues, while the logical queues have none (for example `compute` folded into `main` and
`copy` apart, `compute` waiting for `copy` and `copy` for `main`). The image is refused the same
way, counted apart by `encode.folded_wait_cycles`, and said once in the journal. Waiting on the
other queue instead (`copy` waiting for `compute`) passes on every machine.

## A block a shader reads in place

`PassRecorder::upload` sends a block through the upload ring and gives its range. A copy names that
range. A shader reads the block in place, with no copy, by its **span**:

1. Call `upload_span(&range)` in a pass of the same region. It gives an `UploadSpan`: `index`, the
   case of a view in the resource table, and `offset`, in bytes, in that view.
2. Push both numbers to the shader with `push_data`.
3. In the shader, read the resource of the case `index`, `offset` bytes after its start.

No cut is needed: the processor writes before the submission, and the card only reads. A block written
again before the submission is read with its last value. Use a span for a small block, such as a
camera. Copy a large block to memory of the card when that memory is separate: a shader reads the ring
through the bus there.

| Refusal | When |
|---------|------|
| `gpu.not_resident_yet` | no service point wrote the views of the ring yet, just after the opening |
| `gpu.usage_mismatch` | the range is not one of the ring, or the pass has no region |
| `gpu.out_of_bounds` | the range is in another region than the one of the pass |

Nothing is recorded then. Give the error back from the code of the pass.

A pass without a region (`PassRegion::without`) never names a range of the ring, not even one that
another pass took: `finish` refuses its tape (`gpu.usage_mismatch`). The same holds for a pass of an
image on a queue other than the main one. Give it a buffer of the card.

A tape that took a span is never kept (`gpu.kept_tape_names_upload_ring`): its region holds other bytes
at the next image.

## Settings of the kept tapes

A tape kept from one image to the next gets a native form, made at a service point of the module,
off the image, and submitted again as it is. Until its form is made, the tape is encoded at each
image.

| Setting | Default | What it does |
|---------|---------|--------------|
| `gpu.kept.max_tapes` | 512 | the tapes kept from one image to the next (from 0 to 65,536); past it, a tape is encoded again at each image |
| `gpu.kept.residence_retry_max_points` | 64 | the most service points a form refused because its resources are not resident yet waits before it is tried again (from 1 to 65,536); the wait doubles at each refusal in a row, up to this |
| `gpu.kept.service_budget_us` | half the budget of a lot of service: about 1,041 µs at 120 steps per second | the time one service point takes, at most, to make the forms asked (from 1 to 1,000,000 µs); the others wait for the next one, and one form at least is made each time |

Each of the three takes effect when the module is reloaded.
