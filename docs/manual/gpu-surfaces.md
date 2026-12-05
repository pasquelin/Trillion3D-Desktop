# Surfaces of presentation

A surface is what the engine shows its images on: a window, the images a headset's runtime
gives, or nothing at all (off screen). The module `gpu` makes and drives it; what is shown,
when and how fast is decided by the presentation of the engine. This page says what a surface
does, the two commands that read it, and what a capture writes.

## Not wired yet

- **Only the reference backend makes a surface.** It runs on the processor, reads no window
  and shows nothing: its images stay in memory. Metal, Vulkan and Direct3D 12 come in a later
  version.
- **Only the path `copy` is written.** The image is rendered into an output image of the
  engine, then copied into the image of the surface at the last moment. The paths `compose`
  (a final pass drawn into the image of the surface) and `direct` (the rendering into the
  image of the surface itself) are refused by their name, `gpu.path_blocked` naming
  `acquired_image_target`; under `gpu.surface.final_copy = auto`, the surface takes `copy`.
- **No display link.** `display_link` is refused by `gpu.path_blocked` naming `display_link`
  outside Metal, and the reference has none.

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
presentation.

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

## `gpu.surface.export`

Writes the last image a surface presented into a PNG file: the capture of an image. It reads
the output the surface presented last, copied after everything every queue submitted before:
if the next image already wrote that output, the file holds the last image written into the
output the surface presented. A surface given back or whose record was taken again, a surface
that presented nothing yet, or an output destroyed since, is refused by `gpu.stale_handle`. A
file present at the path is kept in the common store of copies and comes back by
`backup.restore`.

```
gpu.surface.export {"surface": "surface:0v1", "path": "project:capture.png"}
```

## Settings

- `gpu.surface.final_copy`: the path an output takes into the image of the surface.
- `gpu.surface.max`: the surfaces a device holds at once.
- `gpu.timing.history_ms` and `gpu.timing.history_images`: how far back the history of the
  times of presentation of a surface reaches, taken at its making.
- `gpu.metal.presented_times`: under Metal, whether the presented images are kept until their
  time; without effect elsewhere.

Their defaults, bounds and when they take effect are in the reference of the settings of the
registry: see [Settings](settings.md).
