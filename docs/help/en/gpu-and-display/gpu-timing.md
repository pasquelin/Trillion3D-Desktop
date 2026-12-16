# The time of the graphics card

A pass can time itself on the graphics card: `begin_timing(label)` and `end_timing()` around
its work, on its pass recorder, open and close a range of timing. The card writes its own clock
at both ends; once the batch of the pass has ended, never before, the module `gpu` reads the two
instants back, brings them to the monotonic clock of the engine, and keeps them. Nothing waits
for the card: a range whose batch has not ended is read at a later service point.

Each range carries the number of the image of the frame conductor it measured: the node that
submits an image notes that number with each of its submissions. The time of the card of an
image is the sum of its outer ranges on the main queue. That time goes into the load of the
frame (`gpu_ns` in `frame.status`): it is the time of the last image measured, a few images in
flight earlier, since nothing waits for the card. Work submitted outside an image (background
work) is timed too, with no image.

The command `gpu.timing.get` shows what is kept. Like every command, it is played from a
terminal, by MCP and by UTCP. Its arguments, all optional:

```json
{}
{"images": 4, "labels": ["render.main"]}
```

It answers the ranges grouped by image, oldest first (each with its label, its queue, its depth
inside other ranges, its beginning and its end on the engine's clock, in nanoseconds), the ranges
of work outside an image apart, the time of the card of the last image, and what the calibration
of the card's clock says: whether the realization calibrates it, how many times, the drift of
the card's clock from the period its API states, in parts per billion, and the deviation of the
last calibration. `images` keeps the last images only; `labels` keeps the ranges of those labels
only.

With a build of the engine instrumented for the profiler, every range kept also shows in the
profiler as a zone on a timeline of its queue (`gpu native queue N`), under its label.

## Settings

| Setting | Default | What it does |
|---------|---------|--------------|
| `gpu.timing.scopes` | `passes` | `off` records no range at all, so it costs nothing on the card; `passes` records the outer range of each pass; `labels` records nested ranges too. Read when a pass begins |
| `gpu.timing.calibration_ms` | 1 000 | how often the card's clock is calibrated on the engine's clock; between two calibrations, a time is brought by the period measured between the last two, which follows the drift |
| `gpu.timing.history_images` | by rule | how many images of ranges the history holds |
| `gpu.timing.ranges_per_image` | 32 | how many ranges the history keeps per image (1 to 1 024); the history holds images × ranges per image, 48 bytes each, made when the device opens. An image with more ranges pushes older ones out sooner |
| `gpu.readback.slots` | 64 | the timestamps a queue holds per image in flight, the ranges open at once on a queue, and the images whose submissions are remembered; past it, a range is dropped and counted |

## Not wired yet

- **Only the reference backend times its passes.** Its clock of the card is invented (the
  processor's clock, from an origin of its own, in ticks of a nanosecond and a half), so that a
  test proves the conversion. Metal, Vulkan and Direct3D 12 calibrate nothing yet:
  `gpu.timing.get` then says `calibration_carried: false` and keeps no range, and the profiler
  shows no zone of the card.
- **An image submitted while its queue is held** by another submission has no number on its
  ranges.
