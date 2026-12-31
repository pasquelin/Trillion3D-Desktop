# Drawing and compute under Metal

Under Metal, the engine encodes the passes of drawing and of compute that a tape records: the
render pass with its targets and its depth, the pose of a pipeline, the pushed data, the draw,
the indirect draw of one draw, and the dispatch, direct and indirect. This page says what each
one does under Metal, what it refuses, and what is not wired yet.

## Pipelines

A pipeline of render or of compute is made from the sealed artifacts of a verified package of
shaders. Under Metal 4 the compiler of Metal makes it; under Metal 3 the device does. The
permission of the indirect command buffers is asked at its making.

- **Never on a worker of the image.** The module `gpu` makes a pipeline on a worker of service.
  A making takes from about a millisecond to more than a hundred.
- **States of depth are shared.** A device makes at most 16 states of depth: one per comparison
  (eight) and per write (on or off). The first pipeline that asks one makes it; the next ones
  take it again. The device keeps them until it closes. They have a room of their own: they
  never take the place of a pipeline.
- **Refused before any call to Metal**, with `gpu.path_blocked` and the name of the capability:
  a fill by lines (`fill_by_lines`), a clamp of depth (`depth_clamp`), the coverage of alpha
  (`alpha_to_coverage`), constants of functions (`function_constants`), a pipeline of meshes
  (`mesh_pipeline`) or of tiles (`tile_pipeline`). A stencil is refused with
  `gpu.stencil_or_samples_unsupported`. A render pipeline without fixed formats of targets is
  refused with `gpu.invalid_description`.
- **A test of depth needs a format of depth.** On every graphics API, a pipeline that draws with a
  test of depth, on fixed targets without a format of depth, is refused when it is made, with
  `gpu.invalid_description`: no pass could pose it.
- **An integer target takes no blending.** On every graphics API, a pipeline that blends into a target
  of `r32_uint` is refused when it is made, with `gpu.invalid_description`.
- **Sealed artifacts only.** An artifact whose package the boundary did not verify is refused
  with `gpu.artifact_unsealed`. An artifact that needs what the device does not carry is refused
  with `gpu.artifact_needs_unsupported`.
- **A bound of pipelines per device.** The pipelines alive, from their making to their release,
  are counted alone. Past `gpu.objects.max_pipelines`, a making is refused with
  `gpu.table_full`, which names the setting. A pipeline given back makes room again.

## Render passes

A tape is one pass. A render pass opens at its first command: up to the colour targets of a
pass under Metal, and one target of depth. Each target is checked before the pass opens: the use
`RENDER_TARGET`, a colour format for a colour target and a depth format for a depth target, its
residency.

A render pass may be recorded in several tapes. Its tapes stay in one batch, and each one goes on
in the pass that the first one opened: a tape more costs no store and no load of the targets. Three
things end the pass between two tapes: a cut recorded between their draws, a cut that splits the
pass of the second tape, and different targets or stores. The next tape then opens the pass again,
which costs one store and one load of the targets.

A target of `r32_uint` holds one integer of 32 bits per texel, every bit kept: a number of an object or
of a triangle, for one. It is cleared to zero alone: the colour of a clear is given in floats, which
do not hold every integer. A clear to another colour skips the pass, counted with
`gpu.invalid_description` ("an integer target is cleared to zero alone"), on every graphics API and
on the reference.

When a render pipeline is posed, the viewport and the scissor cover the whole targets of the
pass, depths from 0 to 1. A pipeline is posed only in a pass of its sort: a render pipeline
outside a render pass ("a render pipeline outside a render pass"), or a pipeline of compute
outside a pass of compute ("a pipeline of compute outside a pass of compute"), is skipped and
counted with `gpu.usage_mismatch`, on every graphics API and on the reference. A draw with no
render pipeline posed in its render pass, or a draw outside a render pass, is skipped and counted
with `gpu.invalid_description` ("a draw without a render pipeline posed in its render pass"), on
every graphics API and on the reference, before the graphics API sees it.

A render pass holds draws alone. A copy, a fill or a read back recorded in a render pass is
skipped and counted with `gpu.usage_mismatch` ("a copy inside a render pass"), on every graphics
API and on the reference. A read back skipped this way reads as never written. Record the copies
in a pass of copies or of compute.

A cut recorded inside a render pass orders the draws of that pass, and the passes that follow. On a
card that renders by tiles, as every card Metal drives here, no draw of a pass can wait for the
fragments of another draw of the same pass. So the encoding writes the cut around the pass:

| Where the cut is recorded | What the encoding does | What it costs |
|---------------------------|------------------------|---------------|
| before the first draw | writes it before the pass: the clears and the loads wait too | nothing more |
| after a draw, and a draw follows | ends the pass, writes the cut, opens the pass again | one store and one load of the targets |
| after the last draw | writes it when the pass ends, for the passes that follow | nothing more |

When the pass opens again, its targets, its pipeline and its pushed data are those it had: the image
is the same. A cut between attachments alone (colour and depth on both sides) does not end the pass:
the draws reach each texel in their order. A draw of no vertex or no instance does not count as a
draw.

A render pass can be recorded in several tapes. A cut recorded after the last draw of a tape cannot
hold back the draws of the next tape: it is skipped and counted with `gpu.path_blocked`
(`cut_between_tapes_of_a_render_pass`), on every graphics API and on the reference. It still orders
the passes that follow. Record the cut in the next tape, before its draw.

To keep a pass fast, record its cuts before its first draw.

## Passes of compute

A pass of compute opens at the first command that needs one, in a tape recorded as a pass of
compute only: a dispatch, the pose of a pipeline of compute, or pushed data. It ends with its
tape. The cuts between drawing, compute and copies are encoded.

A copy, a fill or a read back in a tape of compute ends the pass of compute under Metal. The next
command of compute opens it again, with the pipeline and the pushed data the tape posed before:
the tape needs to pose nothing again.

## Pushed data

`PassRecorder::push_data` writes a small block of data for the next draws or dispatches. Under
Metal, the encoding takes a slice of the upload ring in the region of the tape, as every upload
does, writes the words there once, and poses the address of the slice. Nothing is copied again
on the processor.

The recording refuses the block at once in a pass of an image on a native queue other than the
main one, with `gpu.usage_mismatch` ("an upload of an image on a queue other than the main one"):
only the main queue reads the region of its image. Copy the data into a buffer on the main queue,
and read that buffer in the other pass.

The recording takes the block in any other pass. The encoding refuses it, and skips and counts
the command:

- on a device without an upload ring, with `gpu.usage_mismatch` ("a region of an upload ring not
  made");
- in a tape without a region of the upload ring (`PassRegion::without()`), with
  `gpu.usage_mismatch` ("an upload in a pass without a region");
- in a background region whose lease was given back before the encoding, with
  `gpu.usage_mismatch` ("an upload into a lease spent");
- in a region that is full, with `gpu.upload_full`. The refusal is counted to the region, as for
  any upload: the upload ring grows at the next service point. The render graph checks the room of
  every tape before an image leaves, so that no command of an image it draws is skipped for this.

The reference takes the slice in its own upload ring the same way, with the same refusals.

## Samplers

A sampler says how a shader reads a texture between its texels and past its edges.
`GpuDevice::create_sampler` makes one from a `SamplerDesc` and gives its owner a `SamplerId`.
`SamplerId::index()` is the number a shader reads the sampler by. Push that number, with the index
of the view of the texture:

```rust
let sampler = device.create_sampler(&SamplerDesc {
    magnify: SamplerFilter::Linear,
    minify: SamplerFilter::Linear,
    ..SamplerDesc::default()
})?;
let words = [view.index().0, sampler.index().0];
// Later, once nothing records it any more.
device.destroy(DeviceObject::Sampler(sampler))?;
```

| Field | Values | Default |
|-------|--------|---------|
| `magnify`, `minify`, `between_levels` | `Nearest`, `Linear` | `Nearest` |
| `address_u`, `address_v`, `address_w` | `Clamp`, `Repeat`, `Mirror` | `Clamp` |

- Make a sampler outside an image, once, and keep it. The making of a new description allocates.
- Two equal descriptions share one sampler: the second request returns the same `SamplerId`, and
  takes no place in the table and no memory.
- Call `destroy` once for each request. The sampler stays until the last of them. One `destroy` too
  many takes the sampler away from another owner.
- `destroy` may be called while the card still reads the sampler. After the last use, its index
  stays taken until the card is past every batch that may read it.
- A new description past `gpu.table.sampler_slots` is refused with `gpu.table_full`. The table never
  grows while the device is open. By default, it has as many places as the device allows, up to
  `gpu.table.sampler_slots_ceiling`.
- A shader that reads an index no sampler holds reads the neutral sampler: nearest, clamped.

## The indirect draw of one draw

`PassRecorder::draw_one_indirect(args)` draws once with four words that the graphics card reads
in `args`: the vertices of an instance, the instances, the first vertex, the first instance.
There is no count. The card can write these words earlier in the same batch, so a compute pass
can decide what is drawn. A draw of no vertex or of no instance draws nothing.

The same command exists on every graphics API, so it is not a capability. The encoding refuses,
in this order, and counts the draw as skipped:

| Fault | Code |
|-------|------|
| the range is outside its buffer | `gpu.out_of_bounds` |
| the buffer does not have the use `INDIRECT` | `gpu.usage_mismatch` |
| the offset is not a multiple of 4 bytes | `gpu.out_of_bounds` |
| the range holds fewer than 16 bytes | `gpu.out_of_bounds` |
| no render pipeline is posed in its render pass | `gpu.invalid_description` |
| the pass does not declare the buffer read | `gpu.access_undeclared` |

A dispatch whose group counts the card reads (`dispatch_indirect`) is checked the same way, with
12 bytes.

## The check of the declared accesses

When `gpu.validate.declared_accesses` is on, every command is tested against what its pass
declares. The encoding reads the declaration of a tape once, at its start, into a room reserved
when the device opens. The room holds the accesses of the declared entry of a list:
`gpu.tape.tapes_per_image` times `gpu.validate.declared_per_pass`. The passes of a list share
this place, so one pass may declare more than `gpu.validate.declared_per_pass`.

Only a pass that declares more live buffers and textures than the whole place is skipped. It is
recorded whole, then skipped at its encoding: each of its commands is counted `gpu.table_full`,
which names `gpu.validate.declared_per_pass`, and nothing of it runs. A buffer or texture
already released does not count. When the passes of a list fill the place together, the
submission refuses the image with `gpu.table_full`. The place and the skip are the same for
every graphics API and on the reference.

The boundary checks the targets and the arguments of a pass of drawing or of compute. It
receives the declaration just before the pass opens, so nothing of one tape applies to the next.
If it refuses the declaration, the command that opens the pass and every command after it in
the tape are skipped.

A read back skipped in any way reads as never written, when its case was free. If an earlier
read of the same case was given up while its copy still ran, the case is not free. The ticket
then waits for the end of its tape.

You can present a ticket as soon as you have it. While its tape lives and the card does not know
of the read, the ticket says "not yet" and comes back to you: present it again later. Once the
tape ended, it reads as never written. Metal and the reference do the same.

The realization checks the copies, the fills and the readings back itself, after their checks
of use. A resource used and not declared for that use skips the command with
`gpu.access_undeclared`, which names the resource.
See [Checking the order of the work of the graphics card](gpu-validation.md).

## Not wired yet

- **Ranges of timing.** The tapes carry them; under Metal they are passed and counted, and the
  image has no time of the card yet. See [The time of the graphics card](gpu-timing.md).
- **Indirect batches with a count** (`draw_indirect` of an `IndirectBatch`) and **draws of
  meshes**: under Metal they need an indirect command buffer or a pipeline of meshes, which a
  later lot encodes. They are skipped with `gpu.path_blocked`; without a render pipeline, they
  are refused first, as any draw.
- **Pipelines of meshes and of tiles, stencils, several samples**: refused as above.

## Testing with the sealed test shaders

The tests that draw read a package of test shaders, sealed by the tooling under the key of the
build. Without it, a conformance case that draws says it is unplayable, and a test of the
realization says `skipped:`.

1. Run `cargo xtask call dev.test_shaders.generate`. It needs `slangc`.
2. Export the two variables it prints: `T3DD_GPU_SHADER_TRUST_KEY` and `T3DD_TEST_SHADERS`.
3. Run the sealed tests of the realization, one at a time:
   `cargo test -p t3dd_gpu_metal --lib -- --ignored --test-threads=1 sealed_tests::`.
4. Run the test of the allocations of the drawing without debug assertions:
   `cargo test --profile bridge-alloc -p t3dd_gpu_metal --lib -- --ignored --test-threads=1 encoding_draws`.

`tools/check.sh` does all of this in its steps `sealed-draw` and `bridge-alloc`. A package named by
`T3DD_TEST_SHADERS` that cannot be read fails the tests: none passes without having run.

## Settings that matter

| Setting | What it does |
|---------|--------------|
| `gpu.objects.max_pipelines` | the pipelines a device holds at once; read when the device opens |
| `gpu.table.sampler_slots` | the different samplers a device holds at once; read when the device opens |
| `gpu.table.sampler_slots_ceiling` | the most places the table takes when `gpu.table.sampler_slots` is empty; read when the device opens |
| `gpu.validate.declared_accesses` | the check of the declared accesses; takes effect at the reload of the module |
| `gpu.validate.declared_per_pass` | the accesses per pass that size the declared entry of a list: `gpu.tape.tapes_per_image` times this is the place its passes share, and the room of each batch; only a pass past the whole place is skipped, each command counted `gpu.table_full` |

The reference of every setting, with its default, its range and when it takes effect, is
generated from the registry: see [Settings](../settings/settings.md).

## Code

- `crates/t3dd_gpu_metal/src/pipeline.rs`: the making of pipelines and the states of depth.
- `crates/t3dd_gpu_metal/src/encode_draw.rs`: the encoding of the passes of drawing and of
  compute.
- `crates/t3dd_gpu/src/tape/recorder.rs`: `draw_one_indirect` and `push_data`.
- `crates/t3dd_gpu_words/src/sampler.rs`: `SamplerDesc`; `crates/t3dd_metal_bridge/src/sampler.rs`:
  the samplers of Metal.
- `crates/t3dd_gpu/src/conformance/indirect.rs`: the conformance case
  `one_indirect_draw_reads_its_arguments`.
- `crates/t3dd_gpu/src/conformance/package.rs`: the reading of the package of the sealed test
  shaders.
- `crates/t3dd_gpu/src/conformance/sealed.rs`: the pipelines these shaders describe.
- `crates/t3dd_gpu_metal/src/tests/draw.rs` and `src/tests/sealed_tests.rs`: the tests of the
  drawing and of the compute.
