# Shared compute kernels: prefix sum, sort, compaction

The crate `t3dd_gpu_kernels` holds the compute kernels that several systems of the engine share:

- the **exclusive prefix sum** of 32-bit words, plain or split into segments;
- the **stable radix sort** of 32-bit keys, with or without a 32-bit value per key; equal keys
  keep their order;
- the **compaction of indirect draw arguments**: it keeps the records that draw something with a
  pipeline of the list, in their order, writes their count for an indirect draw with a count,
  and can write zeros in the slots past them;
- the **encoding of indirect draw arguments**: it writes each record as the draw of its own place,
  and zeros, which draw nothing, for a record that is not drawn. The processor then draws the same
  few places at each image, whatever they hold.

The kernels are written once in Slang (`crates/t3dd_gpu_kernels/shaders/kernels.slang`). The
crate is a library, not a module: it has no command, no setting and no state of its own. The
system that records a kernel gives its buffers and its counts. From a terminal, by MCP or by UTCP,
you reach the kernels through that system (see "Not wired yet").

## What the kernels guarantee

- **No kernel waits for another group of threads.** Each sum runs in three dispatches: one
  reduces each tile of 1024 items, one group sums the tiles, one dispatch writes the sums of each
  tile. A cut orders each dispatch after the one before. A sum of one tile (1024 items at most) runs
  in the last dispatch alone, without a cut. So the kernels are correct on every
  graphics card, also on the cards that give no guarantee of forward progress between groups.
- **Nothing is read back to the processor.** A count of items that the graphics card wrote is
  read by the kernels themselves. The dispatches cover the capacity, and the groups past the count
  do nothing.
- **Nothing is allocated when you record.** You make a plan once, with the buffers. Recording
  pushes a few blocks of data, dispatches and cuts into your pass of compute.
- **The sums wrap at 32 bits.** The sum of a segment restarts at zero at the first item of the
  segment.
- **The sort reads the low bits you ask** (1 to 32), 8 bits per pass. With an even count of
  passes the result is in the first buffer of each pair; with an odd count, in the second.

## Using the kernels from Rust

1. Check the device: `check_limits(&device.capabilities().profile().limits)`. It refuses a
   device that runs fewer than 256 threads in a group.
2. Ask the module `shader` for the recipe of each kernel you use, `Kernel::recipe`, with the recipes
   of your own system. Keep the pipelines of the prefix sum as a `ScanPipelines`; keep all of them, in
   the order of `Kernel::ALL`, as a `KernelPipelines` for a sort or a compaction. A caller that holds
   the sealed artifact makes them itself with `pipeline_desc`.
3. Make a plan once: `ScanPlan::new(capacity)`, `SortPlan::new(capacity, key_bits)` or
   `CompactPlan::new(capacity)`. The plan gives the words of each buffer to make.
4. Make the buffers, and a view of each one that shaders can write.
5. In a pass of compute, record the kernel: `record_scan`, `record_sort`, `record_compaction` or
   `record_encoding`. Order your writes of the sources before the call, and your reads of the
   results after it, with cuts.

```rust
use t3dd_gpu_kernels::{ItemCount, ScanBuffers, ScanPlan, record_scan};

let plan = ScanPlan::new(items)?;
// spine: a buffer of plan.spine_words() words.
let buffers = ScanBuffers { source, target, spine, heads: None };
record_scan(&mut pass, &scan_pipelines, &plan, &buffers, ItemCount::Capacity)?;
// After the scan, the word plan.total_word() of the spine holds the total of the items. It is the same
// word for every plan.
```

To read a count that the graphics card wrote, give
`ItemCount::Written { buffer, word }`: the case of its buffer and the rank of its word.

## The buffers

| Kernel | Buffers you make | Words |
|--------|------------------|-------|
| prefix sum | items, sums (the items again for a sum in place), spine, segment starts (optional) | capacity; capacity; `spine_words()`; capacity |
| sort | two buffers of keys, two of values (optional), table of counts, spine | capacity each; `table_words()`; `spine_words()` |
| compaction | records, draws, pipelines (optional), marks, spine, count | 5 × capacity; `draw_words()`; capacity; `marks_words()`; `spine_words()`; one word |
| encoding | records, draws | 5 × capacity; `draw_words()` |

A record of draw arguments has five words: the pipeline, then the vertices, the instances, the
first vertex and the first instance. A draw has the last four, the same in Metal, Vulkan and
Direct3D 12. The compaction and the encoding leave out a record whose pipeline is at or past the bound you give,
or that draws no vertex or no instance.

## Errors

| Code | Cause | What to do |
|------|-------|------------|
| `gpu_kernels.empty` | a capacity of zero items | give at least one item |
| `gpu_kernels.too_large` | the records of a compaction past what 32 bits count | split the records into several calls |
| `gpu_kernels.key_bits_out_of_range` | a sort of 0 bits or of more than 32 bits | give 1 to 32 bits |
| `gpu_kernels.group_too_small` | the device runs fewer than 256 threads in a group | the kernels do not run on this device |

The recording gives the errors of the layer: `gpu.pipeline_not_ready` while a pipeline of the
kernels is not made, `gpu.out_of_bounds` for a block of pushed data past `gpu.push_data_bytes`.

## Not wired yet

- Only the renderer records the kernels: the prefix sum to spread the meshlets over the groups of
  threads, and the encoding to write its draws. The effects and the lights will.
- The encoding of an indirect command buffer of Metal by a kernel is not written yet: it comes in
  a later lot, once the boundary of Metal clears the range the kernel writes. Slang does not give
  its type today.
- The sizes of a tile (256 threads, 4 items per thread, 8 bits per pass) are fixed in the
  artifact. They will become variants of the compilation.
