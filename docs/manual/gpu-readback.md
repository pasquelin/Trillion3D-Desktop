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

- **Only the reference backend opens a device.** No realization of Metal, Vulkan or
  Direct3D 12 is in the module yet: `gpu.backend = auto` refuses by its name, and a binary
  built with the option `reference-backend` of the crate of the module opens the reference
  backend (`gpu.backend = reference`), which runs on the processor.
- **The example that writes the test image into a file is not there yet.** Until it is, a
  texture to read must be made by code that holds the device.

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

The copy is submitted behind everything already submitted on the main queue, so it reads what
the frames before it wrote.

## Writing a texture into a file

`gpu.texture.export` takes the texture, the path of the file, its format (`png`, the default)
and the level and layer to write:

```json
{"handle": "texture:3v2", "path": "project:captures/frame.png"}
{"handle": "texture:3v2", "path": "captures/level1.png", "mip": 1}
```

A path is `<root>:<path>`, or a path inside the project. The answer gives the path written,
the width and the height of the image, the bytes of the file and the hash of its content. A
file already at that path is kept in the common store of copies before it is replaced. A dry
run writes nothing: it says the path it would write.

The file holds eight bits for each of red, green, blue and alpha. A texture of `rgba8_unorm` is
written as it is, one of `bgra8_unorm` with red and blue swapped back; any other format is
refused (`gpu.invalid_description`) before anything is made. The texture needs the use
`copy_source`, as for a read.

## Settings that matter

| Setting | Default | What it does |
|---------|---------|--------------|
| `gpu.read.max_bytes` | 64 MiB | the most bytes one read takes (from 4 KiB to 4 GiB); a read past it is refused, never cut; it takes effect at once |
| `gpu.wait.max_ms` | 10 000 ms | the longest delay `gpu.queue.wait` takes; for a read or an export, the longest all its waits last together, counted from the start of its job: past it, it answers `gpu.wait_timed_out` |
| `gpu.readback.max_rings` | 64 | the rings of reading back a device holds at once; each read takes one for its time, and gives it back |
| `gpu.wait.max_waiters` | `job.max_running` + 1 | how many threads may sleep on a value of the card at once; past it, a wait is refused at once |

The reference of every setting, with its range and when it takes effect, is generated from the
registry: see [Settings](settings.md).
