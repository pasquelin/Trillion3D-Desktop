# The time of the graphics card

A pass can time itself on the graphics card: `begin_timing(label)` and `end_timing()` around
its work, on its pass recorder, open and close a range of timing. The card writes its own clock
at both ends; once the batch of the pass has ended, never before, the module `gpu` reads the two
instants back, brings them to the monotonic clock of the engine, and keeps them. Nothing waits
for the card: a range whose batch has not ended is read at a later service point.

The command `gpu.timing.get` shows what is kept. Like every command, it is played from a
terminal, by MCP and by UTCP. Its arguments, all optional:

```json
{}
{"images": 4, "labels": ["render.main"]}
```

It answers the ranges grouped by the submission that ran them, oldest first (each with its
label, its depth inside other ranges, its beginning and its end on the engine's clock, in
nanoseconds), the time of the card of the last image (the outer ranges of the main queue of
one submission, summed: what the load of a frame reads as its time on the card), and what the
calibration of the card's clock says: whether the realization calibrates it, how many times,
the drift of the card's clock from the period its API states, in parts per billion, and the
deviation of the last calibration. `images` keeps the last images only; `labels` keeps the
ranges of those labels only.

## Settings

| Setting | Default | What it does |
|---------|---------|--------------|
| `gpu.timing.scopes` | `passes` | `off` drops every range; `passes` keeps the outer range of each pass; `labels` keeps nested ranges too |
| `gpu.timing.calibration_ms` | 1 000 | how often the card's clock is calibrated on the engine's clock; between two calibrations, a time is brought by the period measured between the last two, which follows the drift |
| `gpu.timing.history_images` | by rule | how many images of ranges the history holds |
| `gpu.readback.slots` | 64 | the timestamps a queue holds per image in flight, and the ranges open at once on a queue; past it, a range is dropped and counted |

## Not wired yet

- **Only the reference backend times its passes.** Its clock of the card is invented (the
  processor's clock, from an origin of its own, in ticks of a nanosecond and a half), so that a
  test proves the conversion. Metal, Vulkan and Direct3D 12 calibrate nothing yet:
  `gpu.timing.get` then says `calibration_carried: false` and keeps no range.
- **The profiler does not show the ranges yet**, and the load of a frame does not read the time
  of the card yet: the presentation will read it from the module.
- **A range is grouped by its submission, not by the number of the image** of the frame
  conductor.
- **`gpu.timing.scopes = off` still records the two commands** in the tape; only their reading
  is dropped.
