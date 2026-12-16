# The time of the graphics card

A pass can time itself on the graphics card: `begin_timing(label)` and `end_timing()` around
its work, on its pass recorder, open and close a range of timing. The card writes its own clock
at both ends; once the batch of the pass has ended, never before, the module `gpu` reads the two
instants back, brings them to the monotonic clock of the engine, and keeps them. Nothing waits
for the card: a range whose batch has not ended is read at a later service point.

Each range carries the image of the frame conductor it measured: its output for the whole life
of its stage (the place of the stage and the generation of that place) and the number the
conductor gave it, noted with each submission of the image (also when the submission waited
behind another and left later). The time of the card of an image is the sum of its outer ranges
on the main queue. That time goes into the load of the frame (`gpu_ns` in `frame.status`): it
is the time of the last image of the same output measured, a few images in flight earlier,
since nothing waits for the card. Two outputs on one device each get their own, and a stage
that takes the place of a removed one inherits nothing from it. Work submitted outside an
image (background work) is timed too, with no image.

The command `gpu.timing.get` shows what is kept. Like every command, it is played from a
terminal, by MCP and by UTCP. Its arguments, all optional:

```json
{}
{"images": 4, "labels": ["render.main"]}
```

It reads the history once and answers the ranges grouped by image, oldest first (each image with
its output and the generation of its place; each range with its label, its queue, its depth
inside other ranges, its beginning and its end on the engine's clock, in nanoseconds), the ranges
of work outside an image apart, the time of the card of the last image, and what the calibration
of the card's clock says: whether the realization calibrates it, how many times, how many
samples were refused as too wide, how many times the stated period was taken back, the drift of
the card's clock from the period its API states, in parts per billion, and the deviation of the
last calibration; then the ranges kept and dropped, the timestamps the realization lost, and
the images the history holds. Without `images`, every image the history holds is answered;
`images` keeps the last images only (at most the images the history holds, and never more than
1 198 372, the most a history of 64 MiB holds at one range per image; as many ranges of work
outside an image as those images hold); `labels` keeps the ranges of those labels only: a label
no name has matches nothing, and is refused only when longer than `name.max_bytes`.

With a build of the engine instrumented for the profiler, every range kept also shows in the
profiler as a zone on a timeline of its queue (`gpu native queue N`), under its label.

A timestamp the realization cannot keep is lost with the rest of its submission, and counted:
a lost end never closes an outer range.

## Settings

| Setting | Default | What it does |
|---------|---------|--------------|
| `gpu.timing.scopes` | `passes` | `off` records no range at all, so it costs nothing on the card; `passes` records the outer range of each pass; `labels` records nested ranges too. Read when a pass begins |
| `gpu.timing.calibration_ms` | 1 000 | how often the card's clock is calibrated on the engine's clock; between two calibrations, a time is brought by the period measured between the last two, which follows the drift. No calibration while `scopes` is `off`; one at once when it comes back |
| `gpu.timing.calibration_max_deviation_ns` | 100 000 | the widest sample of the two clocks a calibration takes (1 µs to 10 ms); a wider one is taken again, then the calibration before is kept and the next try waits `calibration_ms` |
| `gpu.timing.calibration_tries` | 2 | the samples a calibration takes at most to find one narrow enough (1 to 8) |
| `gpu.timing.drift_tolerance_ppm` | 1 000 | the drift, in parts per million, past which the measured period is not believed and the period the API states is taken back (10 to 100 000) |
| `gpu.timing.range_history_bytes` | 1 MiB | the size of the history of ranges, made when the device opens (64 KiB to 64 MiB), 56 bytes a range |
| `gpu.timing.ranges_per_image` | 32 | how many ranges an image counts in the history (1 to 1 024): the images the history holds are its ranges divided by this. An image with more ranges pushes older ones out sooner |
| `gpu.timing.outputs` | 8 | how many outputs keep the time of their own last image apart (1 to 64); past it, the output timed least recently gives its place |
| `gpu.readback.slots` | 64 | the timestamps a queue holds per image in flight, the ranges open at once on a queue, and the images whose submissions are remembered; past it, a range is dropped and counted |

## Not wired yet

- **Only the reference backend times its passes.** Its clock of the card is invented (the
  processor's clock, from an origin of its own, in ticks of a nanosecond and a half), so that a
  test proves the conversion. Metal, Vulkan and Direct3D 12 calibrate nothing yet:
  `gpu.timing.get` then says `calibration_carried: false` and keeps no range, and the profiler
  shows no zone of the card.
