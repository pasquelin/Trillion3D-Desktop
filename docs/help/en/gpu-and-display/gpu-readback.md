# Reading the graphics card back

Three commands of the module `gpu` bring what the graphics card holds back to the processor:
`gpu.queue.wait` waits until the card has reached a point of its work, `gpu.resource.read`
gives the bytes of a buffer or of a texture, and `gpu.texture.export` writes a texture into a
PNG file. Like every command, they are played from a terminal, by MCP and by UTCP.

None of them ever stops a frame. Each is a background job: the call answers `pending` at once
with the number of its job, the job runs on a worker of service of the scheduler, never on a
thread that makes an image, and its answer comes when it ends. Follow it with `job.wait` or
`job.status`.

## Not wired yet

- **Metal opens a device with a graphics card of Apple at the floor; nothing else does yet.**
  On macOS, iOS, tvOS and visionOS, the module holds the realization of Metal, and
  `gpu.backend = auto` takes it: the three commands above wait for, read and export what the
  graphics card itself holds. A Mac with an Intel processor is under the floor: its card is
  refused by name (`gpu.family.apple7`), the journal says why in its line "below the floor", and
  `gpu.backend = auto` finds no realization. Vulkan and Direct3D 12 are not in the module yet:
  on the other systems, `gpu.backend = auto` refuses by its name. A binary built with the option
  `reference-backend` of the crate of the module can still open the reference backend
  (`gpu.backend = reference`), which runs on the processor.
- **Under Metal, a read of a texture of depth is not carried yet.** A read of a texture of
  depth (`depth32_float`) is skipped as a path blocked (`gpu.path_blocked`, naming
  `depth_texture_read`), counted with the commands skipped, and nothing else in the frame
  changes: `gpu.resource.read` then answers `gpu.stale_handle`, saying its copy was skipped at
  its encoding. A fault of the read (its region, its use, its format, its rows) is still said
  first, by its own code. The reference backend reads it.

## The test pattern, written to a file

The example `p2-image-d-essai` makes the first image of the engine and writes it to a PNG
file, without a window, on the reference backend, or on Metal with `--backend metal`. Under
Metal it can also show the image in a window instead of writing it (`--window <ms>`): see
[Surfaces of presentation](gpu-surfaces.md). From the root of the repository:

```
cargo run -p p2-image-d-essai -- --project <folder>
```

The example starts the engine as any game without a window does: the facade starts the module
`gpu` and a module of the example, which draws the image once the device is open, writes it by
`gpu.texture.export`, then stops the engine by `engine.stop`. That module is named
`test_pattern`: the journal and `module.list` show it under that name, after `gpu`. Like any
game, the engine reads the folders of the person who launches it: their file of player settings
and their journal. It writes
`<folder>/captures/test-pattern.png` and prints the answer of `gpu.texture.export` on the
standard output, as any client of the command reads it. The folder is made if it is missing. Without `--project`, it writes
into the folder `p2-image-d-essai-capture-<your name on the system>` of the temporary folder of
the system, never into the repository. Your name is read from the environment (`USER`, then
`USERNAME`); when neither gives a name made only of letters, digits, `-`, `_` and `.`, the folder
is `p2-image-d-essai-capture`. Each launch writes over the same folder, so nothing piles up, and
two people sharing the temporary folder never write into the same one. Its options:

| Option | Default | What it changes |
|--------|---------|-----------------|
| `--project <dir>` | `p2-image-d-essai-capture-<your name on the system>` in the temporary folder of the system | the folder of the project the file is written in |
| `--file <path>` | `captures/test-pattern.png` | the path of the file, inside the project |
| `--size <w>x<h>` | the defaults of `test_pattern.headless_width` and `test_pattern.headless_height`, `256x256` | the size of the image, in texels; a side past what a texture of the device takes, or an image past what a background region of the upload ring holds, is refused before anything is made |
| `--wait-ms <ms>` | the default of `test_pattern.wait_ms`, `5000` | how long each wait for the card may last, at most the default of `gpu.wait.max_ms` (a longer one is refused before any work) |
| `--lease-attempts <n>` | `8` | how many times the example asks again for a background region of the upload ring when every one is busy, a service point of the device between two; at least 1 |
| `--look-pause-ms <ms>` | the default of `test_pattern.look_pause_ms`, `1` | the sleep between two looks of a wait of the example (an answer, a service point); at least 1 |
| `--prepare-warn-ms <ms>` | the default of `engine.module_prepare_warn_ms`, `100` | past this, the preparation of a module is said slow in the journal; given to the engine as that setting; from 1 to 60000, the bounds of that setting (a value outside them is refused by name, before the engine starts) |
| `--backend <name>` | `reference` | the backend the module opens its device on, given to the engine as `gpu.backend`: `reference`, on the processor, or `metal`, on the graphics card, under the systems of Apple |
| `--window <ms>` | none: the file is written | under Metal only, shows the test pattern in a window for that long instead of writing it; the image takes the size of the window, `--size` its size in pixels |
| `--minimize-at-ms <ms>` | none: never made small | with `--window`, makes the window small at that time after it is first shown, then shows it again |
| `--minimized-ms <ms>` | `1000` | with `--minimize-at-ms`, how long the window stays small |
| `--fallback-rate-hz <hz>` | `60` | with `--window`, the rate asked of the display link when the screen of the window gives none; at least 1 |

`--help` lists them. The image shows:

- a gradient: red grows from left to right, green from top to bottom;
- a checker of squares of 8 texels that turns blue on and off over the whole image: where it
  is off, the corners are black (top left), red (top right), green (bottom left) and yellow
  (bottom right); where it is on, blue, magenta, cyan and white;
- a black square in the middle, half the width and half the height of the image.

Each part comes from a different path of the card: the gradient and the checker are sent from
the processor and copied into a texture, the black square is cleared by a render pass and
copied into the middle, and the file is read back and written by `gpu.texture.export`, called
through the registry of commands like any other call. An image that matches this description
means the three paths work.

When the module `gpu` opens no device within `--wait-ms` (no adapter it can open), the example
says `the module gpu opened no device within the wait`, stops the engine and ends with a failure.

With `--window`, when the engine is stopped from outside (`engine.stop` from a terminal or by
MCP) while the window may still show the image, the example waits at most `--wait-ms` more for
the window to stop showing it; past that, it says `the window still showed the test pattern
<wait> after the stop`, and the texture is left to close with the device.

## Waiting for the card

`gpu.queue.wait` takes a logical queue, as `gpu.queue.list` names it (`main`, `copy`, …), a
value of that queue, and a delay in milliseconds:

```json
{"queue": "main", "timeout_ms": 1000}
{"queue": "main", "value": 42, "timeout_ms": 50}
```

Without `value`, it waits for the last value submitted on the native queue under the logical
one. The job sleeps until the card reaches the value, or until the delay passes, and answers:

| Field | What it says |
|-------|--------------|
| `reached` | whether the card reached the value before the delay passed |
| `value` | the value waited for |
| `completed` | the value the card had reached on that queue at the end of the wait |

The delay passing is an answer (`reached: false`), not a failure. A value that was never
submitted is refused (`gpu.wait_not_submitted`), and so is a delay longer than
`gpu.wait.max_ms` (`gpu.out_of_bounds`).

## Reading a buffer or a texture

`gpu.resource.read` takes a handle, as `gpu.resource.list` writes it (`buffer:0v1`,
`texture:3v2`), and, at most one of them, a range of a buffer or a region of a texture:

```json
{"handle": "buffer:0v1"}
{"handle": "buffer:0v1", "range": {"offset": 256, "bytes": 64}}
{"handle": "texture:3v2", "region": {"mip": 0, "layer": 0, "x": 0, "y": 0, "width": 4, "height": 4}}
{"handle": "texture:3v2", "limit_bytes": 65536}
```

Without a range, the whole buffer; without a region, the whole first level of the first layer
of the texture. The answer holds the bytes (`bytes`) and the bytes of one row (`row_bytes`): a
texture comes row after row, with no space between the rows, in its own format; a buffer is
one row.

The read is checked before anything is made on the card, and refused by its code:

| Refusal | When |
|---------|------|
| `gpu.usage_mismatch` | the resource was made without the use `copy_source` (the text names it), or a range is given for a texture, or a region for a buffer |
| `gpu.out_of_bounds` | the range or the region goes outside the resource, or the read would take more than `limit_bytes` or `gpu.read.max_bytes` |
| `gpu.stale_handle` | the handle names no resource held now |

The copy is submitted behind everything already submitted on the main queue, and after the last
value submitted on each other queue that the card has not reached yet: it reads what every queue
submitted before it; a batch of a frame still waiting behind a submission in progress on another
queue may not be read.

## Writing a texture into a file

`gpu.texture.export` takes the texture, the path of the file, its format (`png`, the default),
the level and layer to write, and `region`, the texels to write; without it, the whole level:

```json
{"handle": "texture:3v2", "path": "project:captures/frame.png"}
{"handle": "texture:3v2", "path": "captures/level1.png", "mip": 1}
{"handle": "texture:3v2", "path": "captures/view.png", "region": {"width": 1280, "height": 720}}
```

The texture of a view is larger than its image, which covers its top left corner
(`render_graph.extent.headroom_permille`): `region` writes the image alone, at the `drawn_px` that
`render.view.get` says. A region outside the level is refused (`gpu.out_of_bounds`).

A path is `<root>:<path>`, or a path inside the project. The answer gives the path written,
the width and the height of the image, the bytes of the file and the hash of its content. A
file already at that path is kept in the common store of copies before it is replaced. A dry
run writes nothing: it says the path it would write.

The file holds eight bits for each of red, green, blue and alpha. A texture of `rgba8_unorm` is
written as it is, one of `bgra8_unorm` with red and blue swapped back. Any other format but
`rgba16_float` is refused (`gpu.invalid_description`) before anything is made. The texture needs the
use `copy_source`, as for a read.

A texture of `rgba16_float` holds linear light. Each channel is bounded between 0 and 1, then the
colour is encoded by the function of sRGB; the alpha stays linear. The answer says in `clamped` how
many texels were bounded: what the file lost. No tone mapping is applied. The image as the screen shows
it is the one `gpu.surface.export` writes; its answer has `clamped` too.

## Settings that matter

| Setting | Default | What it does |
|---------|---------|--------------|
| `gpu.read.max_bytes` | 64 MiB | the most bytes one read takes (from 4 KiB to 4 GiB); a read past it is refused, never cut, but the last image of a surface (`gpu.surface.export`, `editor.capture`) comes back whole, by bands of rows of that many bytes at most; it takes effect at once |
| `gpu.wait.max_ms` | 10 000 ms | the longest delay `gpu.queue.wait` takes; for a read or an export, the longest all its waits last together, counted from the start of its job: past it, it answers `gpu.wait_timed_out` |
| `gpu.readback.max_rings` | 64 | the rings of reading back a device holds at once; each read takes one for its time, and gives it back |
| `gpu.wait.max_waiters` | `job.max_running` + 1 | how many threads may sleep at once on a value of the card, and, counted apart, how many may wait for a service point of the module; past it, a wait of that sort is refused at once (`gpu.table_full`) |

The reference of every setting, with its range and when it takes effect, is generated from the
registry: see [Settings](../settings/settings.md).
