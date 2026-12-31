# The settings host

`p1-settings-host` is a program without a window that starts the engine's foundation and serves
its settings to an MCP client — an agent, an editor, a script — on its standard input and
output. It is a host of the kind `tool` with the launch profile `headless`: never a game, it
runs no simulation and opens no window. Every setting the host inscribes can be listed,
described, read and written through it, with the same rules as anywhere else (bounds, sources,
who may write, when a value takes effect): those of the registry of settings (`setting.*`), of
the scheduler (`task.*`), of the engine core (`memory.*`, `journal.*`, `name.*`, `math.*`,
`profiling.*`, `reflect.*`, the commands — `command.*`, `job.*`, `persist.*`, `history.*`… — and
`engine.*`), of the world (`ecs.*`) and of the conductor (`frame.*`).

Not served by this host yet: `scene.*`, `project.*`, `utcp.*` and `ecs.spatial.*`, nor
`frame.idle`, `frame.reload` and `frame.family.quota_weight`.

## Launching it

```sh
cargo build -p p1-settings-host
target/debug/p1-settings-host --project path/to/project
```

`cargo run -p p1-settings-host -- …` works too, from a folder of the workspace only: give a
client the path of the built program, which runs from any folder.

The program reads requests on its standard input, one JSON-RPC message per line, and writes
one answer per line on its standard output. **The standard output holds MCP messages only.**
Everything else the program says — a file it could not read, a refused start — goes to the
standard error. When the input ends, the program answers the calls still on their way, writes
the player's settings that wait, stops and returns.

An MCP client launches it as a server over standard input and output (`stdio` transport). For
instance, in a client that takes a command and its arguments:

```json
{
  "command": "/path/to/workspace/target/debug/p1-settings-host",
  "args": ["--project", "/path/to/project", "--grant", "control"]
}
```

## Its arguments

| Argument | Effect |
|----------|--------|
| `--project <folder>` | the folder of the project, whose `settings/` holds its files; by default, the working folder. A relative path is made absolute on the working folder, by its text: `--project .` is the working folder, and the project is named by that folder; `engine.project_dir` then says that absolute path. Something that is not a folder there is refused as such. The folder comes from the command line only (`--project`, or `--set engine.project_dir=…`), read before any file: a line of `engine.project_dir` in a file of `--settings-file` is refused by its name (`setting.source_not_allowed`), as any source a setting does not admit |
| `--set <name>=<value>` | a value of the session, the strongest source; repeated for several settings |
| `--settings-file <path>` | a file of settings read into the session, TOML or JSON by its extension; a path inside the working folder — relative (`trial.toml`, `./trial.toml`), or absolute, compared to the working folder by its text once both are made absolute (a link is not followed: write it as the system gives the working folder) — or a logical path such as `project:settings/trial.toml`. A path outside is refused, the working folder it was compared to named |
| `--fact <name>=<value>` | a fact of the machine given instead of the one read (a folder, a count of cores, the low power mode…); it wins over every reading, those of the start and those the engine makes while it runs (a rereading of the topology, the facts the scheduler gives back); levels of cores given are never read again from the machine. A fact the engine refuses stops the start (`engine.fact_invalid`): levels of cores the topology refuses, two levels given under one name, a class of device it does not know |
| `--grant <scopes>` | the classes of effect granted to the agent's connection without confirmation (`control`, `persist`…, separated by commas), and `admin`; never `approve`. Each `--grant` adds its scopes |

Any other argument is refused, by name: nothing is ignored in silence. Each form also accepts
`--flag=value`.

Writing `mcp.grants` or `mcp.confirm_classes`, like any setting marked admin (see the manual of
the settings), needs the scope `admin`: without it, the write waits for a person who confirms it
at the moment. This host has no person to confirm: such a write is never applied. To change
these settings, launch the host with `--grant admin`, or write the player's file by hand.

## What it reads at the start

In this order, the strongest last:

1. the defaults of every setting, with the facts of the machine read once: memory, cores and
   their levels, power, the four folders of the user, the resolution of the clock;
2. `settings/project.toml` of the project, then `settings/platforms/<name>.toml` and
   `settings/profiles/<name>.toml`, in the order of their names;
3. the player's file: for a host that is not a shipped game, one file per project, named by the
   folder of the project, under the folder `setting.dev_user_dir` gives in the user's
   configuration folder (`setting.describe setting.dev_user_dir` shows its rule). This setting
   comes from the session alone: written in a file of `--settings-file`, or with `--set`, it
   moves the player's file; written in a file of the project, it is refused. Its place is
   computed once the files of the project and of the session are read, as the registry holds
   them. Empty — a system that gives no configuration folder, or an author who writes it empty
   — there is no player's file: nothing is read or written, and the journal says so. The
   project is known by the name of its folder for now: two projects whose folders bear the same
   name share this file;
4. the files of `--settings-file`, ranked by their path, the last winning, then the values of
   `--set`: the session, the strongest source, which wins over the player's file;
5. after the registry is frozen, the file of given facts `setting.facts_override` names, when
   it names one (the same kind of path as `--settings-file`): one fact per line,
   `name=value`; an empty line, and a line that starts with `#`, are left out. A refusal
   names its line. It is read with the limits `setting.file_max_bytes` and
   `setting.file_max_depth` resolved; the user's configuration folder
   (`os.user_config_dir`) is given with `--fact` only, since the player's file is placed
   before this file is read.

Every file is read through the storage of the host, by a logical path: `project:` for the
folder of the project, `user:` for the user's configuration folder, `local:` for the working
folder of the program. A path outside these folders is refused.

A file that cannot be read, or a value out of its bounds, is said on the standard error and in
the journal, and left out; with `--set setting.strict_files=true`, the start stops instead,
says the file, the line, the column and the admitted range, and the program returns a failure.
The editor always stops on a file of the project refused whole (`engine.file_refused`).
A start refused writes nothing on the standard output. One host runs at a time in a program: a
second start while one runs is refused first, before anything is read or touched
(`engine.host_already_running`, naming the kind and profile of the host that runs); once that
host has stopped, another starts, and the journal wakes the loop of the new one. The first host
of a program draws the seed of the tables whose keys come from outside; tables of that kind made
before it (by a tool or a test that runs before the start) keep a seed of their own, and that
first host says how many, once per program, in the journal (`engine.hash_seed_late`, a warning:
the start goes on). A player's
file that is no file of settings at all (past `setting.file_max_bytes` as the project, the
session and the command line set it, or not UTF-8) is also set aside when the host starts, unless
`setting.strict_files` stops the start first: renamed next to itself, its name followed by
`setting.unreadable_user_file_suffix` and the date (`settings.json.unreadable.2026-11-29`;
a second one set aside the same day takes a counter after the date, `.1`, then `.2`), never
read again and never removed; the new name is said on the standard error and in the journal. A
player's file that is text but no JSON stays in place at the start, and is set aside the same way
before the first write over it.

## An exchange

What a client sends (`>`) and what the program answers (`<`), shortened. First the session:

```text
> {"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"me","version":"1"}}}
< {"jsonrpc":"2.0","id":1,"result":{"protocolVersion":"2025-11-25","capabilities":{"tools":{"listChanged":true}},"serverInfo":{"name":"t3dd",…},"instructions":"Start with session.info, …"}}
> {"jsonrpc":"2.0","method":"notifications/initialized"}
```

The tools the server lists are the core of the surface (`command.search`, `command.describe`,
`command.call`, `job.wait`…); every command of the engine is reached through them, or called by
its name. List the settings, one page:

```text
> {"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"setting.list","arguments":{"prefix":"name."}}}
< {"jsonrpc":"2.0","id":2,"result":{"structuredContent":{"format":"t3dd.result.v1","status":"done","result":{"rows":[{"name":"name.intern_shards","kind":"u32",…},{"name":"name.max_bytes","kind":"u32",…}],…}}}}
```

Read one:

```text
> {"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"setting.get","arguments":{"names":["name.max_bytes"]}}}
< {"jsonrpc":"2.0","id":3,"result":{"structuredContent":{"status":"unchanged","result":{"states":[{"name":"name.max_bytes","value":"«untrusted:…»","position":"«untrusted:default»",…}]},…}}}
```

Write one. Without a grant, a write waits for a person to confirm it:

```text
> {"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"setting.set","arguments":{"name":"name.max_bytes","value":"200"}}}
< {"jsonrpc":"2.0","id":4,"result":{"structuredContent":{"status":"failed","error":{"code":"command.needs_confirmation","message":"setting.set waits for a person to confirm it",…}}}}
```

Launched with `--grant control`, the same write is done, and read back with its source:

```text
< {"jsonrpc":"2.0","id":4,"result":{"structuredContent":{"status":"done","result":{"state":{"name":"name.max_bytes","value":"«untrusted:200»","position":"«untrusted:session»",…},"version":"1",…}}}}
```

Texts the engine does not vouch for are marked `«untrusted:…»`: a value comes from a file or
a person, never from the engine itself.

## When a value takes effect

| Settings | In this host |
|----------|--------------|
| the settings of `memory.*`, `journal.*`, `name.*`, of the commands and `setting.*` that take effect at once (`setting.describe` says it of each) | at the lot of the loop that applies the write: the call wakes the loop, which runs that lot at once; `name.max_bytes` holds for the names interned after it |
| `engine.service_only.lot_budget_us`, `event.sort_interval_us`, `command.boundary_budget_permille`, `command.busy_retry_permille`, `command.undo_wait_permille`, `command.play.*` | at the same lot: the budget of a lot — and, with `task.service_workers = 0` or `task.frame_workers = 0`, of each slice of the tasks the loop plays for them —, the interval between two numberings of events at rest, the budget of the boundary and the bounds of the main track of this host |
| `engine.post_retry_us` (formerly `engine.service_only.drain_retry_us`, a name still read: a value written under it, in a file, a session or a `setting.set`, goes to the new one) | at the next refusal: the delay after which work the scheduler refused is posted again — in this host, a drain of the journal, read the next time the loop goes to sleep; in a host with a simulation, a compilation of the graphs of the modules or an application of `task.*`. By default it follows the budget of a lot, never under 100 µs |
| `memory.pressure.*` | at the same lot; turning the reading on (`memory.pressure.poll_interval_ms` from 0) reads the pressure at once. A critical threshold above the threshold of the warning, however it comes (written, or by a rule that follows a share, a ceiling or the memory allowed), is refused at the write |
| `task.*` that take effect at once | at the same lot, by the scheduler |
| a setting that takes effect at the next launch (`reload(host)`, such as `id.session_seed`, `journal.history_records`, `name.intern_shards`) | kept and listed by `setting.pending.list`; in force at the next start when it was written into a file (`setting.project.set`, `setting.user.set`); a value of the session ends with the program |
| build settings (`math.deterministic`, `memory.allocator`, `reflect.descriptions`, `reflect.pattern.*`, `profiling.*`, `command.envelope.max_warnings`) | read only; a write answers `setting.build_time` |
| `frame.*`, `ecs.*`, `engine.role`, and `command.play.*` for a track of simulation | checked, kept and read back with their source; they act once the host has a simulation |

## The state of the host

`engine.host.status` answers what the host's loop and its server did: the lots run, those that
changed a set, the times the loop slept (each counted once it woke to work) and the times the
registry called its wake, the times the journal woke it (`journal_wakes`), the times the boundary
of a program that holds the main track woke it to read a new due of a held stop, without a lot
(`due_wakes`, always 0 for this program, which leaves that track to the host), and the drains of
the journal the loop posted (`drains_posted`), the times an emitter of events on another
thread woke it (`event_wakes`) and the numberings it made at rest, without a lot (`event_sorts`), whether it serves, and the counters of the
server's gate (envelopes no call waited for, rounds and sleeps of its router, calls waiting for
a place). At rest, each lot follows a sleep: a wake of the journal runs no lot and counts no
sleep, the loop posts the drain on its way back to sleep; nor does a drain posted again after a
refusal of the scheduler, which counts in `drains_posted` once posted.

The host also serves the commands of the engine core, as every host does: the journal
(`journal.read`, `journal.channel.list`, `journal.clear`), the memory (`memory.status`,
`memory.info`, `memory.tag.list`, `memory.pressure.get`), the error codes and their descriptions
(`error.list`), the names (`name.status`, `name.get`), `profiling.status`, `engine.info`, and
`engine.stop`, which stops the host in order once the lot that served it ends.

## Following what changes

The host numbers the events of its topics itself, at the end of each lot of its loop: an event
emitted during a lot (`setting.changed` after a write, the topics of the scheduler) is readable
when that lot ends, whoever made the change — an agent, a file read again, a person. An event
emitted between two lots, by a job that tells its progress or by a request for a confirmation,
wakes the loop at rest, which numbers it and sleeps again, without running a lot; two such
numberings are at least `event.sort_interval_us` apart (a millisecond by
default), so a read waiting for such an event is answered within that interval. To follow a
topic, subscribe to it, then read it:

```json
{"jsonrpc": "2.0", "id": 7, "method": "tools/call",
 "params": {"name": "event.subscribe", "arguments": {"topics": ["setting.changed"]}}}
{"jsonrpc": "2.0", "id": 8, "method": "tools/call",
 "params": {"name": "event.read", "arguments": {"topics": ["setting.changed"], "after": 0, "wait_ms": 10000}}}
```

A read with `wait_ms` is answered as soon as an event of its topics is numbered — at the end of the
lot that emitted it, or when an event from elsewhere wakes the loop —, not at its deadline. A topic
nobody reads keeps nothing: its events are kept from the first subscription on. The events told by
the stop itself (`engine.stopped_on_panic`, read at its last look) are numbered too, before the host
lets its registry go.

## What it costs

- **At rest**, the program sleeps: no timer runs to see a call. Its service loop runs when a
  call arrives (the registry wakes it the moment the call is queued), when a job ends or room is
  made for an answer, when a task of the service gives back what it read, or at its next due: a
  delayed save of the player's file, and the reading of the memory pressure, whose interval
  grows while nothing happens (none with `memory.pressure.poll_interval_ms = 0`). The first
  record of the journal written at rest wakes the loop too, which posts the drain of the journal
  and sleeps again, without running a lot.
- **A drain of the journal the scheduler refuses** (its queue of the service, or its reserve of
  tasks, full) is posted again `engine.post_retry_us` later (the former name,
  `engine.service_only.drain_retry_us`, is still read): the loop wakes at that delay, posts the
  drain and sleeps again, still without running a lot. It wakes so only while the refusal lasts;
  the records of the journal wait in their rings until then. A host with a simulation takes up
  the same way, after the same delay, a compilation of the graphs of the modules or an
  application of `task.*` the scheduler refused, by a timer of the scheduler; when that timer is
  refused twice in a row (the table of the timers full), the take-up waits, and with it the
  answer of a `module.enable` or `module.disable` that waits for it, until the next command, the
  next fact or the next outcome of a preparation: any command unblocks it, and the error the
  journal writes names the table to enlarge, `task.max_timers`.
- **A call that goes through the queue of the commands** (most `setting.*` commands) is answered
  at the lot the call wakes, within a lot of the loop. This program leaves the main track to the
  host (`ProgramCommands::NONE`), whereas a program that brings its own commands and holds that
  track on a thread of its own (`MainTrackHolder::Program`, as the editor will once it serves its
  own commands through the host) opens it before any server and has its calls applied there,
  without waking this loop. In a host that runs a simulation, the main track belongs to its
  conductor: the program asks for a track of its own beside it (`MainTrackHolder::Beside`), where
  the calls of its commands go by default; no step and no image waits for it.
- **The workers of the service** of this host take the class `economy` where the machine has
  slower cores: a host that draws no image has no image to keep fast. Under Windows they take
  `prompt`, where a thread below the normal priority waits while other programs fill the cores.
- **Numbering the events**, when nothing was emitted, costs a lot one atomic read; it writes
  nothing and wakes no one. An event of a followed topic costs its emitter one more read, and the
  first one since the last numbering a write and, from another thread, a wake of the loop, which
  only numbers: a job that tells its progress without end runs no lot, and costs the loop at
  most one wake and one numbering per `event.sort_interval_us`. Once a topic has its ring
  (made at its first event), numbering its events allocates nothing.
- **A lot where nothing changes** allocates nothing and recomputes nothing. On macOS, the
  reading of the memory pressure of the system, at its due, allocates in the allocator.
- **A lot that changes a setting** puts in force only the parts of the engine the changed sets
  feed; the scheduler takes its configuration again only for a set it reads.
- **No file is written during a lot**: the journal is drained, and the topology read again
  (`task.topology.reread`), by tasks of the service, off the lots.

## Its stop

When the input ends, the server answers the calls on their way and its threads are asked to
stop; then the player's files that wait are written, and the jobs that go on are ended. The stop waits for them no longer than
`engine.stop.user_files_budget_ms`: past it — a frozen network folder, a disk that no longer
answers — each file not written is named in the journal, its former file stays whole, and the
stop goes on. The scheduler stops. The stacks of panics that still wait are then written to
the journal: a thread stuck in the middle of a panic holds them no longer than what the
player's files and the jobs left of `engine.stop.user_files_budget_ms`, the limit of these waits together,
and the journal says how many were not written. The registry of the commands ends (its folder
of checkpoints, locked while the program runs, is let go: nothing is left behind), and the
file of the journal the host opened is closed.

`engine.stop` gets through even when a caller that never reads its answers has filled the
queues of the commands: it has a place of its own on its way, and one for its answer. The calls
asked before it are served first; it goes ahead of them only when they stay stuck, none of them
moving on, for `command.stop_wait_max_ms` (one second by default; 0 lets it pass at once). The host
sleeps meanwhile: it wakes when an answer is read, or when that time is up, never to look in a
loop. The frame loop page, [frame.md](../frame/frame.md), says more.

The stop tells the end of every job, once, by `job.finished`. A job already done is told
finished, one that failed is told failed. When its end can no longer be applied — a track other
than the main one, closed by the stop — a job done is told failed, its track closed; past the time
of the stop, it is told cancelled. A job still going on is cancelled: the stop waits for it within what the files of the
player left of `engine.stop.user_files_budget_ms`, and past that time it is told cancelled all
the same. The checkpoints of a cancelled job stay, to resume it.

What ended the host decides its exit code: stopped by `engine.stop`, it ends in success,
whatever its server says as it stops; stopped on a panic, in failure; ended by its input, in
success when its server ended well, in failure otherwise, the reason written on the standard
error.

## Stopped by the system

Every engine — this host, a game, a server, the editor — listens to the stop signals of its
system: `SIGTERM`, `SIGINT` (Ctrl+C in a terminal) and `SIGHUP` (the terminal closed) on Linux,
macOS and the other systems of the Unix family; Ctrl+C, Ctrl+Break and the close of the console
under Windows. A signal while no stop goes on stops the engine in order, exactly as
`engine.stop` does, and the program ends in success. The journal says which signal came
(channel `engine`, level `warn`). `SIGHUP` or `SIGINT` ignored by the program's launcher stays
ignored: under `nohup`, `SIGHUP` does nothing; a command started in the background by a script
ignores `SIGINT`. `SIGTERM` is always listened to, so that `docker stop`, systemd or any
supervisor stops the engine in order.

One signal is enough. If the stop it asked has not ended `engine.stop.first_signal_exit_ms` later
(9000 ms by default; at 0, no bound), the journal says so and the process ends, its stop not done,
with the same code as below: a call of the system, such as a shader the driver still compiles, never
holds the program for ever. The files of the player are never cut short: the stop keeps the whole of
`engine.stop.user_files_budget_ms` (5000 ms by default) to write them, even past that bound. The editor closes in its own time: this bound never ends it.

A signal during a stop — after a first signal, after `engine.stop` or a panic, or once the stop
has begun — means "now": if the stop has not ended `engine.stop.second_signal_exit_ms` after it
(2000 ms by default; at 0, at once), the journal says so and the process ends, its stop not done,
with the code a terminal gives a process ended by that signal (143 for `SIGTERM`, 130 for
`SIGINT`; `0xC000013A` under Windows). Before it ends, it waits up to `engine.stop.last_drain_ms`
(200 ms by default) for the last lines of the journal, of the stream of errors and of the standard output to be written and
the file of the journal closed; at 0, it does not wait, and the lines not yet written are lost.
`engine.stop.system_signals` off (on by default) leaves the signals to the program that holds the engine: the system's default then
ends the process. All four are read when the host starts.

The editor listens for its whole life, its engine running or not: the first signal closes it in order,
its changes not saved kept in a rescue copy ([editor.md](../editor/editor.md)). `engine.stop` stops its
engine alone. A program of yours that outlives its engine does the same with
`t3dd_engine::ProgramStopWatch`.

```sh
kill -TERM <pid>   # the engine stops in order, as engine.stop
```

Under Windows, closing the console asks the stop too, but Windows ends the process as soon as it
has told it: the stop does not finish there yet.

## Known limits

- A `job.wait`, or any call that asks to wait, answers `pending` at once for now; follow the job
  with `job.status`.
- The drain of the journal runs on a worker of the service of the scheduler: on a machine
  busy with other work, a record reaches the file of the journal when that worker gets a core.
  The stop of the program waits only for the workers that are at work, such as a drain on its
  way; the workers at rest leave on their own.
- The class of the device is not read yet: every host takes `desktop`, and says so in the
  journal at its start.
