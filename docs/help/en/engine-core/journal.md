# The journal

The journal is the engine's log: what the engine says of itself. It is written without
allocation and without contention between threads, so you can write to it from a frame.

## Writing a record

Use the macro `journal!`, from any thread:

```rust
t3dd_journal::journal!(info, "doc", "loaded {} files in {} ms", 3_u32, 1.5_f64);
t3dd_journal::journal!(warn, "doc", subject = entity, tick = tick, "target lost");
```

- The **level** is `trace`, `debug`, `info`, `warn` (or `warning`) or `error`.
- The **channel** is a text known at compile time (`"doc"`, `"scene"`). A module declares its
  channels; each has its own level.
- The text takes `{}` marks, and each mark takes the next value. Write `{{` and `}}` for a brace.
  A mark with a name (`{count}`) or a format (`{:?}`) does not compile. A lone brace does not
  compile. A count of marks that differs from the count of values does not compile.
- **About an object:** `subject = handle` (a `RawHandle`, or a typed handle made by
  `define_handle!`) and `tick = tick` (a `TickIndex`) tie the record to an object and a step.
  Readers can filter on them. The two take two of the twelve places for values.
- Up to twelve values go in a record. Each goes through `EncodeArg`; texts are copied.

### What it costs

| Case | Cost |
|------|------|
| The level of the channel drops the record | two relaxed loads and a branch. The values are **not even evaluated.** |
| The record is kept | it reads the monotonic clock, encodes its values into a fixed record of 128 bytes (`RECORD_BYTES`), and lands in the ring of the writing thread. No lock, no allocation, no cache line shared with another writer. |
| Formatting | done when the record is read, never when it is written. |

A thread gets its ring when the scheduler registers it, or at its first record for any other
thread.

## Levels

| Level | Meaning |
|-------|---------|
| `trace` | the detail of a computation, for whoever follows it step by step |
| `debug` | what helps a developer understand a behaviour |
| `info` | what happened: a module started, a file was read |
| `warning` | something is off, the engine goes on |
| `error` | something failed |

A channel keeps the records of its level and above. The default level of every channel is
`info` in a development host or a host without a window, and `warning` in a shipped game.

## Rings, history and gaps

Each thread has a ring of fixed size. A service task drains the rings into the **history**,
merged by instant. Each record in the history gets a number. Any thread can read after a number
without a lock.

When a ring was full, it lost its new records and counted them. The history then holds a **gap**
that says how many records were lost, of which levels, on which thread. A gap is never silent.

While the program plays, the loop looks at the rings at the end of each of its cycles, and asks
for one drain when a ring holds a record. So `journal.read` gives a record of the play without
waiting for a rest: what the graphics card skipped, for example. No other drain is asked for while
that one waits, or while any drain works. With `task.service_workers = 0`, the thread of the loop runs the drain
itself, between two images. It never writes the file of the journal: when `journal.file` is set,
the loop makes one thread, `journal-file`, that sleeps until a drain wakes it, then writes. A slow
disk delays that thread, never an image. When the history turns before the thread has written a
record, the file says how many records are missing.
When the loop is idle, the first record written into an empty ring wakes it, once.

The history takes its memory once, when the program starts: about 8.5 MiB for the default of
`journal.history_records`. The memory follows this setting: a game that needs less history can lower
it.

## Reading the journal

From a terminal, MCP or UTCP:

```
journal.read {"level": "warn", "limit": 20}
journal.read {"after": 1200, "channel": "scene"}
journal.read {"subject": 17179869188}
journal.read {"tick": 12}
journal.channel.list {}
journal.clear {}
```

### `journal.read`

| Argument | Meaning |
|----------|---------|
| `after` | read after this number. When absent, read from the mark of reading. |
| `level` | the least level kept: `trace`, `debug`, `info`, `warn` or `error`. All levels when absent. |
| `channel` | keep one channel |
| `limit` | the most records and gaps given. When absent, all the history holds. |
| `subject` | keep one handle, given by its raw bits: its index in the low half, its generation in the high half |
| `tick` | keep the records written at this step |

`subject` and `tick` cannot be given together. A handle needs a generation above zero. A level
that is not one of the five is refused. Both refusals are `invalid_arguments`.

The result has `lines` (oldest first; each has `sequence`, `gap` and the formatted `text`),
`last` (the number to read after next time) and `missed` (records overwritten before they were
read). Gaps are kept whatever their channel or subject.

### `journal.channel.list`

Gives every channel with its `name`, its `level` in force and the `module` that declares it.

### `journal.clear`

Moves the mark of reading to the newest record. **Nothing is erased.** A `journal.read` without
`after` then starts from this mark; a read after a number still finds what the history holds,
and the numbers go on. The command has a plan that tells which record the mark moves to.

## Settings

| Setting | Default | Bounds | Takes effect |
|---------|---------|--------|--------------|
| `journal.level.<channel>` | `info` (development, headless), `warning` (shipped game) | `trace`, `debug`, `info`, `warning`, `error` | next step |
| `journal.file` | empty (no file) | text | next step; admin writer |
| `journal.thread_ring_records` | 1024 | 64 to 1 048 576 | reload of the journal rings |
| `journal.other_thread_ring_records` | 256 | 16 to 1 048 576 | reload of the journal rings |
| `journal.min_ring_records` | 64 | 16 to 1 048 576 | reload of the journal rings |
| `journal.rings_max_bytes` | derived: `journal.rings_memory_fraction` of the allowed memory, between the floor and the cap below | 256 KiB to 4 GiB | next step |
| `journal.rings_memory_fraction` | 1/1024 | 1/65 536 to 1/16 | next step |
| `journal.rings_derived_floor_bytes` | 1 MiB | 256 KiB to 4 GiB | next step |
| `journal.rings_derived_cap_bytes` | 256 MiB | 256 KiB to 4 GiB | next step |
| `journal.history_records` | 65 536 | 1024 to 4 194 304 | restart of the program |

The cap of the rule must be at least its floor. The smallest ring (`min_ring_records`) must be
at most the ring of a worker (`thread_ring_records`). When the rings together would pass
`journal.rings_max_bytes`, a new ring is cut down, never below `min_ring_records`. The empty rings
of ended threads do not count, and are given back when they would pass the budget with the new ring.
While a drain is at work they cannot be given back: past a whole budget of them, they count again, so
the rings hold at most about twice the budget.
A new thread never waits for a drain at work.

A ring cut down does not stay so. The first drain that finds room in the budget for all the records
it misses adds them. Its thread uses them when the first part of its ring is full.

There is one setting `journal.level.<channel>` for every declared channel. The list of channels
is fixed once, at the start (`freeze_channels`); a level set for a channel that was never
declared is `journal.channel_unknown`.

## Error codes

| Code | When |
|------|------|
| `journal.clock_already_set` | the journal already has its clock: given once, or started by a first record. The origin of the records already written stays. |
| `journal.idle_waker_already_set` | the waker of the idle loop is held already by the host that runs; one host runs at a time in a process |
| `journal.observer_already_set` | the journal already has the observer of its records; it is given once |
| `journal.thread_without_ring` | the thread cannot hold a ring: it is ending, its local storage is gone |
| `journal.channels_already_frozen` | the channels were frozen already: their list is given once |
| `journal.channel_declared_twice` | two declarations name the same channel |
| `journal.channel_unknown` | no channel of that name was declared, or the channels are not frozen yet |

## Guarantees and limits

- Writing a kept record allocates nothing and takes no lock.
- A dropped record evaluates none of its values.
- Records of different threads keep their order across threads in the history: the instant is
  one read of the engine's monotonic clock.
- A full ring loses new records, and says so in a gap. It never blocks the writer.
- The mark of reading is global to the process. `journal.clear` moves it for every reader that
  reads without `after`.
- `journal.clear` erases nothing.
- Reading the history allocates (it builds text): it is for a command, never for a frame.

## Code

`crates/t3dd_journal/src/`: `writer.rs` and `writer/`, `record.rs`, `entry.rs`, `channels.rs`,
`level.rs`, `read.rs`, `service.rs`, `file.rs`, `settings.rs`, `rules.rs`, `error.rs`.
The thread of the file:
`crates/t3dd_engine/src/run/journal_file.rs`.
Settings declarations: `crates/t3dd_engine/src/settings/foundation.rs`. Commands:
`crates/t3dd_engine/src/engine_commands/mod.rs`.
