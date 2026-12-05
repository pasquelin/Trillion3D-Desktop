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
folded with it begins with a cut that orders everything before it; a tape that ends with a cut no
command follows has that cut carried to the next block of its queue. This costs nothing when no
queue waits.

A tape that writes a case of reading back is encoded once: pushed again after it was encoded, it
is skipped and said (`gpu.usage_mismatch`, "a tape that reads back, encoded again"), and the
order of the tapes of its queue stays that of the waits. A list of an image takes its tapes by
value, and one tape enters it once.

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
