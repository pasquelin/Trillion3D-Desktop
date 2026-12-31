# Surfaces of presentation

A surface is what the engine shows its images on: a window, the images a headset's runtime
gives, or nothing at all (off screen). The module `gpu` makes and drives it; what is shown,
when and how fast is decided by the presentation of the engine. This page says what a surface
does, the two commands that read it, and what a capture writes.

## Not wired yet

- **The reference and Metal make a surface; Vulkan and Direct3D 12 come in a later
  version.** The reference runs on the processor, reads no window and shows nothing: its images
  stay in memory. Metal shows its images in a window (see "Under Metal" below).
- **Only the path `copy` is written.** The image is rendered into an output image of the
  engine, then copied into the image of the surface at the last moment. The paths `compose`
  (a final pass drawn into the image of the surface) and `direct` (the rendering into the
  image of the surface itself) are refused by their name, `gpu.path_blocked` naming
  `acquired_image_target`; under `gpu.surface.final_copy = auto`, the surface takes `copy`.
- **A display link under Metal only.** `display_link` is refused by `gpu.path_blocked` naming
  `display_link` elsewhere; the reference has one only on the display a test gives it.

## Under Metal

- A surface is made on a window, on the main thread (`gpu.not_main_thread` elsewhere); its
  layer sits in a view of its own under the views of the window. A surface off screen is refused
  by `gpu.surface.window_kind_unsupported` (a layer of Metal lives in a view), the images of a
  runtime by `gpu.wrong_device`.
- Its images are 8-bit BGRA (sRGB, Display P3) or 16-bit float RGBA (extended sRGB, extended
  linear sRGB, Display P3, PQ, HLG). The output copied into an image has the format and the size
  of the surface. Its modes are `fifo`, and `immediate` under macOS.
- **Present by the display link.** Made from the main thread, the link wakes the thread you give
  at every refresh of the screen; there, `link_update` then `acquire` give the image of that
  refresh without ever waiting, and `present` copies the output into it. A window that is covered,
  made small or behind a locked screen is refreshed rarely or not at all: the thread just sleeps.
  Without a link, `acquire` asks the layer for its next image and may wait up to a second when
  none is free; never call it on the main thread, which would freeze the window.
- The times of presentation and the times of the link are on the clock of the engine.

To see it: `cargo run -p p2-image-d-essai -- --backend metal --window 5000` shows the test pattern
in a window for five seconds and says, at the end, how many images were presented, the gaps
between them and the longest wait of an acquisition; `--minimize-at-ms <ms>` makes the window
small at that time and shows it again a second later (`--minimized-ms`); the link follows the
rate of the screen of the window, or `--fallback-rate-hz` (60 by default) when the screen gives
none. Every option of the example is in [Reading the graphics card back](gpu-readback.md).

## The life of a surface

1. **Made** from a target it keeps: a window cannot be dropped before its surface, the
   compiler refuses it. The surface takes a record of the table of the surfaces of its device
   (`gpu.surface.max` records); full, the making is refused by `gpu.table_full`.
2. **Acquire** an image, then **present** it with the output image of the engine and the
   number of the image: the present is a small submission of its own on the main queue of the
   device, after what the image left waiting there. On `copy`, the caller gives the last write
   of the output image (its layout, stages and accesses): the copy waits for it, and the output
   is given back in that layout. Its ticket carries the number of the
   image, the value of the main queue its submission signals, and what became of a time aimed
   at (`TargetTime::NotGiven`, `TargetTime::Kept`, or `TargetTime::Ignored`, when no way of the
   API carries it).
3. An image **let go** without a present is held by its surface and given back by the next
   acquisition, before any other: the images taken never grow from one missed present to the
   next.
4. **Recreate** the chain when the size changes: the images of the former chain, held or still
   in hand, are retired with it, never presented. A recreation keeps the number of images in
   service.
5. **Configure** it to change its format, colour space, range, opacity, mode or number of
   images. Under Metal and on the reference, the number of images in service is lowered or
   raised again within the number the surface was made with, without a recreation; past it,
   the configuration is refused (`gpu.invalid_description`): make the surface again. A
   configuration that changes nothing the chain fixes at its making keeps the chain and the
   images in hand.
6. **Dropped**, the surface gives its record back. A surface outlives its device without
   waiting: the device is lent to the calls that reach the card (`acquire`, `present`,
   `configure`, `recreate`), never kept by the surface.

Acquiring, waiting for a frame latency and presenting are refused on a thread that makes an
image (`gpu.wait_in_frame`, `gpu.background_in_frame`): a surface lives on the thread of
presentation. Acquiring and waiting for a frame latency are refused on the conductor's thread
too, whatever task it plays: no blocking wait is ever granted there.

The times of presentation are brought to the monotonic clock of the engine. Where the API gives
no time, the time of the submission is reported, said `estimated`, never the time aimed at.

## `gpu.surface.list`

Lists the surfaces alive: their handle (`surface:<rank>v<generation>`), the name given at the
making, `state`, the sort of target (`window`, `runtime`, `offscreen`), the kind of window
(`appkit`, `win32`, `no_window`, …), size, format, colour space, range, opacity, the path taken,
the images in service and the bound of the cases, the modes announced and the one in service,
the bound of the last acquisition (or that the layer of the API bounds it), the
output presented last, and the counts of the surface. Each entry reads whole; its counts may
come from two turns side by side.

Two of these counts follow the display link, under Metal; they stay at zero elsewhere:

- `link_deposits`: the updates the link deposited, those that replaced an update not taken
  included.
- `link_replaced`: the updates replaced by a newer one before an image was acquired for them.

The link gives a time, never an image: the image always comes from the layer of the window, so that
one can go on without an update.

## `gpu.surface.export`

Writes the last image a surface presented into a PNG file: the capture of an image. It reads
the output the surface presented last, copied after everything every queue submitted before:
if the next image already wrote that output, the file holds the last image written into the
output the surface presented. A surface given back or whose record was taken again, a surface
that presented nothing yet, or an output destroyed since, is refused by `gpu.stale_handle`. A
file present at the path is kept in the common store of copies and comes back by
`backup.restore`. An image larger than `gpu.read.max_bytes` is read by bands, from one copy the
card makes of it: a large window is never refused, and the file holds one image.

```
gpu.surface.export {"surface": "surface:0v1", "path": "project:capture.png"}
```

## Settings

- `gpu.surface.final_copy`: the path an output takes into the image of the surface.
- `gpu.surface.max`: the surfaces a device holds at once.
- `gpu.timing.history_ms` and `gpu.timing.history_images`: how far back the history of the
  times of presentation of a surface reaches, taken at its making and kept to its end: a new
  value runs at once for the surfaces made from then on.
- `gpu.metal.presented_times`: under Metal, whether the presented images are kept until their
  time; without effect elsewhere.

Their defaults, bounds and when they take effect are in the reference of the settings of the
registry: see [Settings](../settings/settings.md).
