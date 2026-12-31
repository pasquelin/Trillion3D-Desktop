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
since nothing waits for the card; empty until the first image of that output is measured, and
while `gpu.timing.scopes` is `off`. Two outputs on one device each get their own, and a stage
that takes the place of a removed one inherits nothing from it. Work submitted outside an
image (background work) is timed too, with no image.

The command `gpu.timing.get` shows what is kept. Like every command, it is played from a
terminal, by MCP and by UTCP. Its arguments, all optional:

```json
{}
{"images": 4, "labels": ["render.main"]}
{"limit": 200, "before": 5000}
```

It reads the history once and answers the ranges grouped by image, oldest first (each image with
its output and the generation of its place; each range with its label, its queue, its depth
inside other ranges, its beginning and its end on the engine's clock, in nanoseconds, and whether
the card timed it, `timed`, else why it did not, `untimed`), the ranges
of work outside an image apart, the time of the card of the last image, and what the calibration
of the card's clock says: whether the realization calibrates it, how many times, how many
samples were refused as too wide, how many times the stated period was taken back, the drift of
the card's clock from the period its API states, in parts per billion, and the deviation of the
last calibration; then the ranges kept and dropped, the timestamps the realization lost, the
images the history holds, and whether its ceiling cut it (`history_capped`, and `history_cuts`,
how many sizes it cut). Without `images`, every image the history holds is answered; `images`
keeps the last images only (at most `gpu.timing.history_images`; as many ranges of work outside
an image as those images hold); `labels` keeps the ranges of those labels only: a label
no name has matches nothing, and is refused only when longer than `name.max_bytes`.

With several windows open, `output` keeps the images of one of them only: the number of its stage, the
field `stage` that `present.status` gives for its window. No range outside an image is then answered.

An `images` above the value of `gpu.timing.history_images` that runs now (the one
`setting.get` shows) is refused with `command.invalid_arguments`, whose message names that
value; an `images` the history cannot hold because its ceiling cut it is not refused: the
answer holds what the history holds, and `history_capped` says so.

The answer is a page, like the other lists: at most `limit` ranges, the images' and the ones
outside an image together (`command.list_limit` when `limit` is absent or 0, at most
`command.list_limit_max`), the newest. Each range carries its number in the history
(`sequence`). When the ranges asked are more than the page holds, `next_before` gives the number
of the oldest range answered: call again with `before` set to it to read the older ones, and so
on until `next_before` is 0. An image cut at the edge of a page says `complete: false`: its other
ranges are on the next page, and its `gpu_ns` still counts every range read. An image without a
range that counts in its time (an outer range of the main queue, timed by the card) has a null
`gpu_ns`, never 0. A resize of the
history (a new rate of the displays, another `range_history_bytes`) numbers its ranges anew: a
reading across it starts again from the newest. Asking fewer `images` or naming `labels` also
makes the answer shorter.

Two counts say what could not be followed:

- `marks_lost`: the marks of images that could not be noted, so that their ranges carry no
  image and count in no image's time. Each writer of marks has a ring of its own, so this stays
  0 unless a writer breaks that rule; a value above 0 is a fault to report.
- `outputs_replaced`: how many times an output's place in the table of the last time of each
  output (`gpu.timing.outputs` places) was taken by another output while the first still lived,
  the table being full: that first output then gets no `gpu_ns` until its next image is
  measured. A place left by a stage that ended is taken without being counted. A value that
  grows says to raise `gpu.timing.outputs`.

With a build of the engine instrumented for the profiler, every range kept also shows in the
profiler as a zone on a timeline of its queue (`gpu native queue N`), under its label.

Under Metal, the card writes its clock between two encoders, never inside one. A range that
holds the first draw of a render pass therefore measures the whole pass. A range that ends before
that draw is empty. The card does not time a range that opens after a draw and ends in the same
encoder: its line says `timed: false`, its `gpu_ns` is null, and `untimed` gives the reason,
`inside_render_pass`.

A render pass recorded in several tapes is one pass of the card
([Drawing](gpu-drawing.md#render-passes)). The range of its first tape therefore measures the whole
pass, and the ranges of the next tapes say `inside_render_pass`. The time of the pass stays right.

To time each effect drawn in the same render pass, turn on `gpu.timing.split_passes`. The engine then
cuts the pass between two draws when a range begins or ends between them, in one tape or from one tape
to the next. A range nested in the range
of the pass counts only with `gpu.timing.scopes` at `labels`. Each cut stores the targets
of the pass and loads them again, so the image costs more: use this setting for a measure, then turn it
off. It adds nothing to a pass that has one range, nor on a card that times whole commits alone.

A cut can split a render pass into several encoders. A range that ends before the cut then measures
only the part of the pass before it.

A card may give no time between two passes. The engine then times each commit whole. It does so for a
card under Metal 3 that does not sample its clock between two passes, for a card whose timestamps all
read zero, and when `gpu.path.force.timing` is `command_buffer`. The range `gpu.commit` then carries
the time of a commit, and the image's time is right. A submission whose commits did not all give their
times has none: its ranges are counted lost. The ranges of the passes say `timed: false`, with the reason
`whole_submission`. The journal says once that the card gives no time of its passes; nothing says it when you force the path.

A timestamp the realization cannot keep is lost with the rest of its submission, and counted:
a lost end never closes an outer range.

The history reaches `gpu.timing.history_ms` back (two seconds) whatever the rate of the images:
it holds `gpu.timing.history_images` images of `gpu.timing.ranges_per_image` ranges, 56 bytes a
range. With no display read, the rate counted is the ceiling of the rate of the images,
`frame.history.image_rate_ceiling_hz`: no set declares that setting yet, so the rate counted is
1 000 images a second until the crate `frame` declares it. When the rate of the displays
changes, `history_images` follows it at once, and the change asks a service point of the
module, which resizes the history off the frame, its newest ranges kept, even when the engine
has nothing else to do.
`gpu.timing.range_history_bytes` is only a ceiling of safety: when it cuts the history, the
history reaches less far back, and both `gpu.timing.get` and `gpu.status` (`timing`: its places,
the images it holds, `capped`, `cuts`) say so.

In the profiler, each zone carries its label as a name given at run time: the profiler's client
copies the name at each zone, a small allocation made only in the build instrumented for the
profiler, never in a shipped game.

## Settings

| Setting | Default | What it does |
|---------|---------|--------------|
| `gpu.timing.scopes` | `passes` | `off` records no range at all, so it costs nothing on the card; `passes` records the outer range of each pass; `labels` records nested ranges too. Read when a pass begins |
| `gpu.timing.split_passes` | off | cuts each render pass between the draws of two ranges, so that each effect of the pass gets its own time; the image costs more while it is on. Read when a pass begins; a frame graph records its kept passes again at its next image |
| `gpu.timing.calibration_ms` | 1 000 | how often the card's clock is calibrated on the engine's clock; between two calibrations, a time is brought by the period measured between the last two, which follows the drift. No calibration while `scopes` is `off`; one at once when it comes back |
| `gpu.timing.calibration_max_deviation_ns` | 100 000 | the widest sample of the two clocks a calibration takes (1 µs to 10 ms); a wider one is taken again, then the calibration before is kept and the next try waits `calibration_ms` |
| `gpu.timing.calibration_tries` | 2 | the samples a calibration takes at most to find one narrow enough (1 to 8) |
| `gpu.timing.drift_tolerance_ppm` | 1 000 | the drift, in parts per million, past which the measured period is not believed and the period the API states is taken back (10 to 100 000) |
| `gpu.timing.history_ms` | 2 000 | how far back the histories of times reach, whatever the rate of the images: the times of presentation, and the ranges of the card through `history_images` |
| `gpu.timing.history_images` | derived | `history_ms` times the highest rate of the displays read, divided by 1 000; with no display read, 1 000 images a second (the ceiling of the rate of the images, `frame.history.image_rate_ceiling_hz`, once the crate `frame` declares it): the images the history of ranges holds, and the most `images` of `gpu.timing.get`. A new value runs at once: the history of ranges is resized at the service point it asks, and each surface made from then on takes it as the size of its history of presentation times and keeps it to its end; a surface made before keeps its own |
| `gpu.timing.ranges_per_image` | 32 | how many ranges an image counts in the history (1 to 1 024), read when the device opens: the history holds `history_images` times this many ranges. An image with more ranges pushes older ones out sooner |
| `gpu.timing.range_history_bytes` | 8 MiB | the ceiling of safety of the history of ranges (64 KiB to 64 MiB), 56 bytes a range; never its size. A size it cuts is counted and said |
| `gpu.timing.outputs` | 8 | how many outputs keep the time of their own last image apart (1 to 64); past it, the output timed least recently gives its place. Takes effect when the module reloads: the places are made when the device opens |
| `gpu.readback.slots` | 64 | the timestamps a queue holds per image in flight, the ranges open at once on a queue, and the images whose submissions are remembered; past it, a range is dropped and counted. Takes effect when the module reloads: its rings are made when the device opens |

## Not wired yet

- **Only Metal and the reference backend time their passes.** The reference's clock of the card
  is invented (the processor's clock, from an origin of its own, in ticks of a nanosecond and a
  half), so that a test proves the conversion. Vulkan and Direct3D 12 calibrate nothing yet:
  `gpu.timing.get` then says `calibration_carried: false`
  and `gives_no_time: true`, and keeps no range; the journal says once that the card gives no time of
  its passes, and the profiler shows no zone of the card.
