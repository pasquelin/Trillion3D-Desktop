# Arenas, frame buffers and pools

The crate `t3dd_alloc` gives each kind of data the memory that fits its lifetime. Nothing in
it frees memory as a side effect: each owner gives back what it holds when it is asked to
trim, on a command or under the system's memory pressure.

| Lifetime of the data | Where it lives | Type |
|----------------------|----------------|------|
| One task | the arena of the worker that runs the task | `WorkerArena`, `TaskScratch` |
| One frame in flight, from one stage to the next | a buffer whose capacity is kept | `FrameBuffer`, `RetainedVec` |
| An object of the game | a pool under a generational handle | `Pool` |
| A large block of plain values | straight from the system | `DirectBuffer` |
| What is loaded and lasts | the global heap (see [the allocator](allocator.md)) | |

The rule that goes with it: **a frame in steady state allocates nothing from the global heap.**
The tests check it with a counting allocator (see "Counting allocations").

## Memory tags

A tag is a counter for one owner: `ecs.tables`, `render.frame`, `memory.arenas`. A module
declares its tags before anything runs, with `declare_account`. There are 65 536 possible tags.
When all are declared, `declare_account` fails with `memory.accounts_full`.

The tags count **blocks**, not single allocations. A counter moves only when an arena takes or
gives back a chunk, a pool grows or gives back a block, a frame buffer changes capacity, or a
direct buffer is taken or given back. An allocation inside an arena, an insertion into a pool
that has room, and a push under the high-water mark touch no counter. So the hot path does no
counting at all.

List the tags from a terminal or an agent:

```
memory.tag.list {}
memory.tag.list {"module": "ecs"}
```

The result is `tags`, in the order they were declared. Each entry has `name`,
`reserved_bytes`, `high_water_bytes` and `blocks`. `module` keeps the tags whose name starts
with that module's name and a dot.

## Task arenas

`WorkerArena` is the memory of one worker for the data of its tasks. The worker lends it to a
task (`lend()`), and resets it as a whole at the end of the stage (`end_stage`).

- The task receives a `TaskScratch`. `alloc`, `alloc_slice_fill_copy`, `vec` and
  `vec_with_capacity` give memory that lives until the end of the task.
- The compiler refuses a reference that outlives the task: keeping it does not compile.
- After warm-up a reset keeps the largest chunk, so a task asks nothing more of the global
  allocator, whatever the size of its data.
- Nothing takes a lock, and no allocation does an atomic operation: the arena belongs to one
  worker.
- Data that goes from one task to another goes into a `FrameBuffer` owned by its producer,
  never into an arena.

## Frame buffers

`FrameBuffer<T>` holds the data of a frame in flight. Its capacity is kept.

- `recycle()` empties it and keeps the capacity. It is the one way to empty it.
- `release_capacity(keep)` gives capacity back; the owner calls it at its trim step.
- `push`, `len`, `is_empty`, `capacity`, `account`.
- `RetainedVec` is the same idea for the long-lived containers of an owner.

## Pools

`Pool<T>` holds the objects of a game under generational handles (`RawHandle`, see
[foundation types](../engine-core/foundation-types.md)). A handle stays valid until its object
is removed, whatever is inserted or removed meanwhile. Objects never move.

Two layouts, chosen per pool:

| Layout | How it works | Overflow |
|--------|--------------|----------|
| `blocks` (default) | a table of fixed-size blocks that only grows. Growing allocates one block and moves no object. A block that is entirely free can be given back; the generations of its slots are kept apart (4 bytes a slot) so no stale handle becomes valid again. | `grow_and_report` or `refuse` |
| `flat` | one array whose capacity is fixed at creation. One access fewer on each read. No growth. | `refuse` only |

- `insert(value)` does not allocate while a block has room. Otherwise, under `grow_and_report`,
  it allocates one block (or takes a given-back one) and counts it. A full pool refuses with
  `memory.pool_full` and hands the value back.
- `get`, `get_mut`, `remove`, `iter`, `len`, `is_empty`, `capacity_slots`.
- `release_free_blocks()` gives back blocks that are entirely free.
- `stats()` gives `PoolStats`: layout, overflow, `capacity_slots`, `live`, `blocks_held`,
  `blocks_given_back`, `max_blocks`, `growths`, `retired_slots` and `slot_bytes`.
- A slot whose generation would pass `u32::MAX` is retired, never wrapped.

`PoolLimits::for_type::<T>(&PoolSizing)` builds the limits from the settings: blocks of a power
of two of slots that fill `block_bytes`, enough blocks for `initial_slots`, a ceiling of
`max_bytes`. A `max_bytes` under the bytes of the initial blocks is refused, never raised.

## Direct buffers

`DirectBuffer<T>` holds plain values (`bytemuck::Pod`) in memory taken straight from the system
and given back to it at once. It does not rely on the inner working of the global allocator.

- Under `memory.block.direct_min_bytes`, or when that setting is empty, the same buffer lives in
  a `Vec`. The user never sees the difference. `is_direct()` tells which.
- `as_slice`, `as_mut_slice`, `len`, `release()`, `huge_page_advice()`.
- A block that cannot be taken, or has no typed view, is `memory.direct_buffer_failed`.
- Huge pages are asked with `memory.huge_pages`. Where the system offers none to a program, the
  answer is `memory.huge_pages_unavailable`.

## Memory pressure

The engine reads the memory pressure of the system with a service task. The level is `normal`,
`warning` (the system asks programs to give back what they can) or `critical` (the system is
about to stop programs).

| System | Where the level comes from |
|--------|----------------------------|
| Apple systems | the kernel's own level |
| Linux, Android | the kernel's stall shares |
| Windows; Linux without stall shares | the memory available on the machine, against two thresholds |
| Linux in a container whose memory is limited | the memory free in the control group, against the same thresholds |

The interval of the reading grows while nothing changes: from `memory.pressure.poll_interval_ms`
by `memory.pressure.idle_backoff_factor` up to `memory.pressure.idle_poll_max_ms`. A reading
that cannot be made assumes `normal`, and says why.

Under Linux, the limit, the counts and the stall shares of a control group are read only when the
group is proven to be that of the process: its folder lists the process, or a mount the kernel
lists names the folder. Without proof, no limit is read: `memory.status` says why, and the journal
says it once at the start, for the memory (`memory.allowed_bytes`) and for the processor time
(`cpu.quota`). While the engine runs, the journal says it again only when a limit known before is
known no more, or when its cause changes.

A limit file that is there and cannot be read, or the folder of a group that is gone, leaves the
limit unknown for that reading; it is never taken for "no limit". A kernel without control groups
puts no limit, and the journal says nothing. The limits of the groups above still bound the process.

| System | Limit of the memory of the process | What the journal says |
|--------|------------------------------------|-----------------------|
| Linux, Android | read in the control groups | a warning when a reading fails |
| macOS | none: the physical memory | nothing |
| Windows, iOS, iPadOS, tvOS, visionOS, the web | no safe reading exists: the physical memory is taken, or `memory.unread_total_bytes` when it is not read either | an information, once, at the start |

Under Windows, a job object may also limit the processor time of the process. The engine cannot
read that limit either: it counts every processor, and the same information says so.

```
memory.pressure.get {}
```

returns `level` (the simulated level if there is one, else the one read), `read` and
`simulated` (empty when there is no simulation).

To try a level in development, simulate it:

```
memory.pressure.simulate {"level": "critical"}
memory.pressure.simulate {"level": "none"}
```

It is `setting.fact.simulate` on the fact `memory.pressure`: one simulated value, seen by the trims,
the modules and the settings. `none` gives the reading of the machine back. The answer gives the
`level` in force and the `previous` simulated level, or `none`. The event `memory.pressure.changed`
tells each change of the level in force.

## Trimming

A trim asks each owner to give back what it holds: modules at their `trim` step, each arena
at the next stage or rest of its worker. What owners give back returns to the global allocator. That the allocator
gives it on to the system is not certain, so there is a *release nudge*, behind
`memory.release.on`. Where memory never returns to the system, or `memory.release.on` is
`never`, the nudge is refused with `memory.release_unavailable`.

Under pressure, the conductor sets off a trim as `memory.trim.on_pressure` says, with the scope
`memory.trim.scope_on_pressure`. A pressure that lasts sets off one trim; a pressure that rises to
`critical` sets off another. A pressure that comes and goes sets off at most one trim per
`memory.arena.high_water_window_s`, so that the images do not make the same memory again and again.

To ask a trim yourself:

```
memory.trim {}
memory.trim {"scope": "pools"}
```

| `scope` | What it gives back |
|---------|--------------------|
| `arenas` | the arenas of the workers |
| `pools` | the pools and the empty chunks of the world |
| `buffers` | the buffers kept for reuse, the free frame slots included |
| `all` (default) | the three above |
| `allocator` | the three above, then what the global allocator keeps |

The command is a job: it answers when the trim is done, and no frame waits for it. The answer gives
the bytes given back by each owner (`owners`), their sum (`total_bytes`), and the memory of the
process before and after, when it can be read. `parts` says what became of each part: `done`;
`asked`, since each worker trims its arena later, at its next stage or rest; `without_object`, in a
host without a world; `refused` or `not_run`, for the nudge of the allocator. The event
`memory.trimmed` tells each trim, asked or set off by the pressure. A dry run frees nothing.

## Reading the state

```
memory.status {}
memory.info {}
```

`memory.status` gives `resident_bytes`, `tagged_bytes` (held under the tags), `untagged_bytes`
(resident memory no tag explains), the `facts` of the machine, and
`footprint_unavailable` (the reason the footprint is not read, when it is not).
Each fact is `memory.page_bytes`, `memory.cache_line_bytes`, `memory.total_bytes` or
`memory.allowed_bytes`, with how it was known: `read`, `fallback` (and why) or `given`. A cache
line larger than the alignment compiled for the target is reported in `cache_line_warning`
(`memory.cache_line_larger`): the engine stays correct, but false sharing may come back.

`memory.info` gives the allocator: `allocator`, `version`, `stats_json` and
`readings_unavailable` (see [the allocator](allocator.md)). Both commands are read-only and
answer at once. They answer `unavailable` when the facts are not there or the chosen allocator
has no build on this target.

```
memory.arena.list {}
memory.pool.list {"tag": "render.meshes"}
```

`memory.arena.list` gives, for each worker, the `capacity_bytes` of its arena, its
`high_water_bytes` and its `resets`. `memory.pool.list` gives each living pool: its `tag`, its
capacity, its blocks, its `live` values, its growths and its retired slots. `live` is the count of
the last time the owner of the pool published it. Without `tag`, every pool is listed.

## Settings

A change is read at the next step, unless the last column says otherwise. A value that is *derived* has a rule: it follows the machine or the other settings named, until you set it.

| Setting | Default | Bounds | Takes effect |
|---------|---------|--------|--------------|
| `memory.arena.initial_bytes` | derived: `memory.arena.initial_pages` pages | 4 KiB to 1 GiB | reload of the arenas |
| `memory.arena.initial_pages` | 4 | 1 to 4096 | reload of the arenas |
| `memory.arena.retention` | `keep` | `keep`, `high_water` | next step |
| `memory.arena.high_water_window_s` | 10 | 0.1 to 3600 s | next step |
| `memory.pool.default_overflow` | `grow_and_report` | `refuse`, `grow_and_report` | next step |
| `memory.pool.layout` | `blocks` | `blocks`, `flat` (`flat` needs `refuse`) | reload of the pools |
| `memory.pool.default_block_bytes` | derived: `memory.pool.default_block_pages` pages | 4 KiB to 16 MiB | reload of the pools |
| `memory.pool.default_block_pages` | 4 | 1 to 4096 | reload of the pools |
| `memory.pool.min_slots_per_block` | 16 | 1 to 65 536 | reload of the pools |
| `memory.pool.max_bytes` | derived from `memory.budget_bytes` | 1 byte to 2^48 | next step |
| `memory.trim.on_pressure` | `warning` | `never`, `warning`, `critical` | next step |
| `memory.trim.scope_on_pressure` | `all` | `arenas`, `pools`, `buffers`, `all` | next step |
| `memory.release.on` | `never` | `never`, `trim`, `trim_and_rest` | next step |
| `memory.release.nudge_bytes` | 64 MiB | 1 MiB to 1 GiB | next step |
| `memory.release.nudge_delay_ms` | derived: purge delay plus margin | 0 to 60 000 ms | next step |
| `memory.release.nudge_delay_margin_ms` | 100 | 0 to 60 000 ms | next step |
| `memory.allocator.purge_delay_ms` | 1000 | 0 to 60 000 ms | restart of the program |
| `memory.pressure.poll_interval_ms` | 1000 | 0 (reading off), 50 to 60 000 | next step |
| `memory.pressure.idle_poll_max_ms` | 10 000 | 50 to 600 000 | next step |
| `memory.pressure.idle_backoff_factor` | 2 | 1 to 16 | next step |
| `memory.pressure.psi_warning_percent` | 7 | 0.1 to 100 (Linux) | next step |
| `memory.pressure.psi_critical_percent` | 70 | 0.1 to 100 (Linux) | next step |
| `memory.pressure.available_warning_bytes` | derived: a share of the allowed memory, capped | 0 to 2^48 | next step |
| `memory.pressure.available_critical_bytes` | derived, the same way | 0 to 2^48 | next step |
| `memory.pressure.available_warning_fraction` | 1/8 | 1/1024 to 1/2 | next step |
| `memory.pressure.available_warning_cap_bytes` | 1000 MiB | 16 MiB to 64 GiB | next step |
| `memory.pressure.available_critical_fraction` | 1/20 | 1/4096 to 1/2 | next step |
| `memory.pressure.available_critical_cap_bytes` | 400 MiB | 4 MiB to 64 GiB | next step |
| `memory.block.direct_min_bytes` | derived: `memory.block.direct_min_pages` pages, at least the floor | 4 KiB to 1 GiB, or empty for never | reload of the direct buffers |
| `memory.block.direct_min_pages` | 128 | 1 to 65 536 | reload of the direct buffers |
| `memory.block.direct_min_floor_bytes` | 2 MiB | 4 KiB to 1 GiB | reload of the direct buffers |
| `memory.budget_bytes` | derived: the smaller of the allowed memory and the cap of the device class | 64 MiB to 2^48 | next step |
| `memory.budget.class_cap_bytes` | derived from `device.class` (see below) | 64 MiB to 2^48, or empty for no cap | next step |
| `memory.prefault` | derived from the system (`arenas_and_pools` everywhere for now) | `off`, `arenas`, `arenas_and_pools` | reload of the arenas |
| `memory.huge_pages` | `off` | `off`, `on` | restart of the program |
| `memory.unread_total_bytes` | 2 GiB | 64 MiB to 2^48 | restart of the program |
| `memory.allocator` | `auto` | `auto`, `mimalloc`, `mimalloc_v2`, `system` | next build |

The default cap of the memory budget by class of device: no cap on a desktop, a laptop or a
console (the allowed memory); 2 GiB on a handheld, 1 GiB on a tablet, 768 MiB on a phone,
512 MiB in a browser; never more than the allowed memory.

`memory.budget_bytes`, `memory.budget.class_cap_bytes`, `memory.pressure.available_warning_bytes`,
`memory.pressure.available_critical_bytes` and `history.max_total_bytes` are at most the allowed memory (`memory.allowed_bytes`). A write past
it is refused; a value of a file past it is brought to it (see
[Limits of the device](../settings/settings.md#limits-of-the-device)).

A pressure threshold that is out of range, or a combination that makes no sense, is refused
when it is written, with the settings it names and the reason. The critical share and ceiling
may be at most those of the warning. A flat pool with `memory.pool.default_overflow` other than
`refuse` is refused with `memory.pool_layout_needs_refuse`.

The page size, the cache line, the total memory and the allowed memory (`memory.page_bytes`,
`memory.cache_line_bytes`, `memory.total_bytes`, `memory.allowed_bytes`) are facts read when the
host starts, not settings. The rules above read them.

## Error codes

| Code | When |
|------|------|
| `memory.pool_full` | a pool may not grow, or reached its ceiling of blocks |
| `memory.pool_layout_needs_refuse` | a flat pool asked with the overflow `grow_and_report` |
| `memory.pool_limits_invalid` | no block, a ceiling under the start, a block size that is not a power of two, or more slots than a handle can name |
| `memory.release_unavailable` | giving memory back to the system is not available: `memory.release.on` is `never`, or memory never returns here |
| `memory.huge_pages_unavailable` | huge pages asked where the system offers none to a program |
| `memory.allocator_readings_unavailable` | mimalloc runs and its version and statistics are not read on this target |
| `memory.cache_line_larger` | the cache line read is larger than the alignment compiled for the target |
| `memory.accounts_full` | every one of the 65 536 memory tags is declared |
| `memory.direct_buffer_failed` | a large block could not be taken from the system, or has no typed view |
| `memory.setting_out_of_range` | a memory setting given out of its range by code that does not go through the registry |

## Counting allocations

For tests only, behind the build option `counting`, `t3dd_alloc` provides an allocator that
counts every allocation of the process. A test declares it once with
`t3dd_alloc::install_counting_allocator!()` and opens an `AllocationWindow`. The window then
reports the bytes allocated inside it. The blocking test of a frame in steady state asserts
zero.

## Guarantees and limits

- No lock and no atomic operation on an allocation in an arena.
- No allocation in a frame in steady state: tested.
- An insertion into a pool with room, and a push under the high-water mark, allocate nothing and
  count nothing.
- A handle of a pool never becomes valid again after its object is removed.

## Code

`crates/t3dd_alloc/src/`: `arena.rs`, `frame_buffer.rs`, `pool/`, `direct/`, `account.rs`,
`pressure.rs`, `trim.rs`, `machine/`, `status.rs`, `counting.rs`, `codes.rs`, `settings.rs`,
`rules.rs`.
Settings declarations and the commands `memory.*`: `crates/t3dd_engine/src/settings/memory.rs`
and `crates/t3dd_engine/src/engine_commands/mod.rs`.
