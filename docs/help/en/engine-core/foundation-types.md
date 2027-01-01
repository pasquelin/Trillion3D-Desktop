# Foundation types

The crate `t3dd_base` holds the small types every other crate of the engine shares: handles,
stable ids, time, rates, error codes, names, and the shapes of modules and hosts. It depends
on no other crate of the engine, so it is the shortest to rebuild.

Three rules hold for all of it:

- **One text for one value.** Every type that has a text form writes it into a buffer you
  give, and reads it back strictly. `017` is not `17`. A text that is not the canonical one is
  refused with `base.text_invalid`.
- **No hidden cost.** Writing and reading a text form never allocates. Errors are small
  copyable values that never allocate.
- **Exact time.** Time is whole nanoseconds and indices. It is never added up in floating
  point, so a replay at a fixed step gives the same instants every time.

## Handles

A `RawHandle` points to a slot of a table. It is an index and a generation, eight bytes in all
(and `Option<RawHandle>` is eight bytes too: the generation is never zero).

When a slot is freed and used again, its generation goes up. A handle that was kept from the
earlier occupant no longer matches, so it can never reach the new one by mistake. The owner of
the slots retires a slot whose generation would pass `u32::MAX`, instead of wrapping it.

| Form | Example |
|------|---------|
| Text: `<index>v<generation>`, in decimal | `17v3` |
| One word of 64 bits (`to_word`, `from_word`): generation in the high half, index in the low half | `0x0000_0003_0000_0011` |

`RawHandle::parse("17v0")` is refused: the generation must be above zero. The longest text is
`RAW_HANDLE_TEXT_BYTES` (21 bytes).

The macro `define_handle!` declares a typed handle over a `RawHandle`. Each handle type is a
plain type of its own, so no public interface is generic over what it points to:

```rust
t3dd_base::define_handle! { pub struct SoundHandle; }
let handle = SoundHandle::parse("17v3")?;
assert_eq!(handle.raw().index(), 17);
assert_eq!(handle.to_string(), "17v3");
```

## Stable ids

A handle lives as long as the program runs. A **stable id** names an object of a document, and
it survives saving and loading.

| Type | What it is | Text form |
|------|------------|-----------|
| `StableId` | 64 bits of session seed, then 64 bits of rank. Unique without coordination between machines, never reused. | 16 hexadecimal digits, a dash, 16 digits: `3f2a9c0d81e4b7a2-0000000000000017` |
| `SessionSeed` | The seed of one session. A drawn seed always has its highest bit at 0. | 16 lowercase hexadecimal digits |
| `IdSource` | Hands out `StableId`s from a seed and a counter. | |
| `SessionCounter` | A counter with one owner (numbers of invocations, numbers of records). | |
| `AssetId` | The identity of an asset, 128 random bits. Moving or renaming the asset breaks no link. | 32 lowercase hexadecimal digits |
| `PlayerId` | A player, 32 bits. A number is never reused in a world. `PlayerId::WORLD` is a command sent by a system; `PlayerId::FIRST_LOCAL` is the player of a solo game. | |
| `DisplayKey` | A display, by the identity the system gives it. Compared for equality only. | |

How `IdSource` works:

- It is a plain value. It is not shared, and it is not `Clone`, because two copies would hand
  out the same ids.
- `next()` gives the next `StableId`.
- Two parallel creators each take a disjoint range with `split(count)`, in an order the
  caller fixes, never by the clock. So the same inputs give the same ids.
- `state()` gives the seed and the next rank, to save it. `IdSource::new(seed, next)` restores it.
- A seed with its highest bit set is the seed of derived ids. It is refused with
  `base.session_seed_not_drawn`.

Making a `StableId` is never done in a frame. Running objects use handles.

## Time

| Type | What it is |
|------|------------|
| `Nanos` | An instant: nanoseconds since the monotonic clock started. `saturating_since` and `saturating_add` never wrap. |
| `NanoDuration` | A duration in nanoseconds. `from_millis`, `from_micros` and `from_duration` hold at `u64::MAX` (more than 584 years). |
| `FrameIndex` | The index of an image produced for an output. |
| `TickIndex` | The index of a step of a track. |
| `TrackId` | The number of a track. The frame loop hands the numbers out. |
| `MonotonicClock` | The one clock of every instant that is compared across threads. |
| `ThreadStopwatch` | The stopwatch of one thread. |

**`MonotonicClock`** reads the monotonic clock of the system. A reading taken on a thread
after another thread published its own is never lower. It starts no thread and calibrates
nothing. `MonotonicClock::start()` takes the origin; `now()` gives the time since it.

**`ThreadStopwatch`** measures a duration on one thread at the cost of one counter read. It
gives durations only, never an instant, and it cannot be sent to or shared with another thread:
the compiler refuses it. The counter must be calibrated once per process, which takes up to
200 ms: `ThreadStopwatch::calibrate()`. The engine does it in a task of service, after its start.
Until that task ends, a stopwatch reads the clock of the system. A stopwatch keeps the clock it
started with, so the end of the calibration never falsifies a duration. Without a service worker
the counter is not calibrated, and the stopwatches keep the clock of the system.

In the browser (`wasm32-unknown-unknown`) the monotonic clock reads the clock of the page. Each
thread of the browser has its own origin, so instants from two threads are not comparable there
until a web export gives them one origin.

### Rates and rational time

A `Rate` is a rational number of images or steps per second: `24000/1001`, `120/1`.

- It is always stored reduced, so equal rates have the same form.
- Zero is refused (`base.rate_zero`).
- A rate above `Rate::WHOLE_MAX` (10⁹) has a period under one nanosecond. It is refused
  (`base.rate_period_under_ns`), so two images never share an instant.
- Text: `120` when the denominator is 1, otherwise `24000/1001`. `48/2` reads as `24`.
- A decimal such as `29.97` is refused with `base.rate_decimal`, and the error gives the
  exact fraction as a hint (`30000/1001`). The engine never guesses a fraction.

`Rate::instant_ns(index)` gives the instant of image `index`, computed from the index and never
by a sum, so it does not drift. `Rate::index_at_ns(ns)` gives the image that contains an instant.
The two agree: none is lost or doubled.

`AtomicRate` keeps one rate in one atomic word: one thread writes, others read without a lock.

`RationalTime` is a count at a rate. `rescale(to, rounding)` moves it to another rate, with
`Rounding::Floor`, `Rounding::Nearest` or `Rounding::Ceil`.

### Time code

A `Timecode` is hours, minutes, seconds and images, with or without dropped frame numbers.

- The format needs a rate that gives a whole count of images per second, and at most 65 535
  of them (`base.timecode_rate_invalid`).
- Dropped frame numbers exist only at `30000/1001` and `60000/1001`
  (`base.timecode_drop_frame_invalid`).
- A field out of range is `base.timecode_out_of_range`. A number that the drop-frame rule skips
  is `base.timecode_skipped`.
- Text: `HH:MM:SS:FF`, with `;` before the images when numbers are dropped.

### Dates

`UtcTime` is the date of the world for audits and files: nanoseconds since the Unix epoch, in
universal time. Text: RFC 3339 with nine digits of fraction and `Z`, for example
`2026-12-08T09:30:00.000000000Z`. It covers the years 1677 to 2262. It does not order or
measure anything in the engine, and it is never read in a frame.

`WallTime` is a wall-clock reading taken at the same instant as the monotonic clock.
`TimeScale` is `utc` or `tai`. `WallSource` is `system`, `ptp`, `timecode` or `given`.

## Error codes

An error code is a stable name, `domain.reason`: lowercase segments of letters, digits and
underscores, joined by dots, at least two. A code never changes meaning, and a retired code is
never reused.

`BaseError` is the error type of this crate. It is small, copyable, and never allocates. Its
`code()` gives the code. The codes of the domain `base`:

| Code | When |
|------|------|
| `base.text_invalid` | a text form could not be read; the message says which form was expected |
| `base.rate_zero` | a rate of zero images per second, or a zero denominator |
| `base.rate_decimal` | a rate written as a decimal; the exact fraction is given as a hint |
| `base.rate_period_under_ns` | a rate whose period is under one nanosecond |
| `base.timecode_rate_invalid` | a time code at a rate that gives no whole count of images per second, or more than 65 535 |
| `base.timecode_drop_frame_invalid` | dropped frame numbers asked at a rate other than 30000/1001 and 60000/1001 |
| `base.timecode_out_of_range` | a time code field out of range, or a count of days past 32 bits |
| `base.timecode_skipped` | a time code that names a frame number the drop-frame rule skips |
| `base.name_key_invalid` | a short name outside `[a-z][a-z0-9_]*` or longer than 31 bytes; never truncated |
| `base.extension_api_range_empty` | a range of extension interface versions that holds no version |
| `base.extension_api_out_of_range` | an extension interface version outside the range an extension accepts |
| `base.field_path_full` | a step that does not fit in a field path; refused, never cut in silence |
| `base.session_seed_not_drawn` | a session seed whose highest bit is set |

Other crates declare their own codes with the macros `error_code!` (one code) and
`error_codes!` (a list, each code with its description, which tools turn into tables).

In an event, which carries words and no text, `CodeList::number_of` gives the number of a code:
its rank in its list plus one, 0 for a code of another list. Add a new code at the end of its
list, so that no number moves.

## Lines for the person who launched the program

| Macro | Writes a line on |
|-------|------------------|
| `say!` | the standard output |
| `say_error!` | the stream of errors |

They take what `println!` takes. A line that cannot be written (a pipe whose reader left) is lost
and the program goes on, where `println!` and `eprintln!` panic.

A program that draws holds its stream of errors, and its standard output by `hold_output`, each with a
thread of its own, so that a slow or stopped reader holds neither an image nor the end of the program:

```rust
if let Some((held, writer)) = t3dd_base::hold_errors() {
    std::thread::spawn(move || writer.run());
    // ... the program runs ...
    held.close(std::time::Duration::from_secs(1));
}
```

256 lines wait at most; past them, a line is lost, and the stream then says how many were. `close`
waits for the lines to be written, no longer than the time given, and a second even when that
time is less. A panic waits a second at most before its message. Call `settle_lines(most)` before
a `std::process::exit` that skips `close`.

## Names

The engine writes a name as lowercase segments joined by dots: `memory.pool_full`,
`scene.diff.window`.

| Rule | Value |
|------|-------|
| A segment | `[a-z][a-z0-9_]*` |
| Fewest segments of a dotted name | 2 (`DOTTED_NAME_MIN_SEGMENTS`) |
| Longest dotted name | 64 bytes (`NAME_MAX_BYTES`) |
| Longest short name (`NameKey`) | 31 bytes (`NAME_KEY_MAX_BYTES`), never truncated |

`name_distance` gives the edit distance between a typed name and a known one, bounded by a
limit. The commands use it to suggest the name you meant.

`ColorSpace`, `Chromaticity`, `TransferCurve` and `PhotometricUnit` name the color spaces and
the units of light that the types of the engine declare.

## Modules and hosts

These types describe the modules of a project without any behaviour, so the crates of the
commands and of the settings can use them without depending on the module contract.

- `ModuleName`: the name of a module, as in the directory and the descriptors (`scene`, `link`).
- `HostKind`: what a program is built for: `game`, `editor`, `tool` or `server`. A `server`
  always runs headless. `HostSet` is a set of them (the `hosts` of a module).
- `HostProfile`: how the program is launched: `development`, `shipped_game` or `headless`.
  Headless means without a window, not without a graphics card.
- `ShippedOutput`: which output of a game build this is: development, test or production.
- `KnownModule`: one entry of the directory of every module the engine knows. A command of a
  module that is not in the program answers "module absent", not "unknown command".

## Build settings

`BuildSetting` is the one reading of a numeric setting given by a variable of the build. The
variable is named `T3DD_` followed by the setting key in capitals, each dot an underscore. It
is read at compile time. The default is used when the variable is not set. The variable may
also be `least` or `most`, which stand for the lowest and highest value the setting admits.

A bad key, a default outside its bounds, a text that is not a whole number in canonical
decimal, or a value outside the bounds stops the build. The message names the key, the variable
and the bounds. A value is never brought back into the bounds in silence.

## Units

`t3dd_base` holds the constants every crate counts in, written once: `NS_PER_US`, `NS_PER_MS`,
`NS_PER_SECOND`, `MS_PER_SECOND`, `US_PER_SECOND`, `PERMILLE` (1 000), `KIB`, `MIB` and `GIB`.
`processing_units_seen()` gives the processing units the process may use, or nothing where the
system cannot tell.

## Guarantees and limits

- Text forms are stable from one version to the next.
- Nothing here draws random numbers or starts a thread. Nothing allocates, except an error
  message built off the frame and a line said to the person.
- Encoded command arguments (`EncodedArgs`, up to 12 values: `ENCODED_ARGS_SLOTS`) copy their
  values, texts included. They hold no reference, and they turn into words and back without
  `unsafe`.
- Making a `StableId` or an `AssetId`, and reading `UtcTime` or `WallTime`, are not done in a
  frame.

## Code

`crates/t3dd_base/src/`: `handle.rs`, `id.rs`, `time.rs`, `rate.rs`, `timecode.rs`, `wall.rs`,
`error.rs`, `label.rs`, `module.rs`, `build_setting.rs`, `units.rs`, `args.rs`, `message.rs`,
`said.rs`.
