# The settings host

`p1-settings-host` is a program without a window that starts the engine's foundation and serves
its settings to an MCP client — an agent, an editor, a script — on its standard input and
output. It is a host of the kind `tool` with the launch profile `headless`: never a game, it
runs no simulation and opens no window. Every setting of the engine can be listed, described,
read and written through it, with the same rules as anywhere else (bounds, sources, who may
write, when a value takes effect).

## Launching it

```sh
cargo run -p p1-settings-host -- --project path/to/project
```

The program reads requests on its standard input, one JSON-RPC message per line, and writes
one answer per line on its standard output. **The standard output holds MCP messages only.**
Everything else the program says — a file it could not read, a refused start — goes to the
standard error. When the input ends, the program answers the calls still on their way, writes
the player's settings that wait, stops and returns.

An MCP client launches it as a server over standard input and output (`stdio` transport). For
instance, in a client that takes a command and its arguments:

```json
{
  "command": "cargo",
  "args": ["run", "-q", "-p", "p1-settings-host", "--", "--project", "/path/to/project", "--grant", "control"]
}
```

## Its arguments

| Argument | Effect |
|----------|--------|
| `--project <folder>` | the folder of the project, whose `settings/` holds its files; by default, the working folder |
| `--set <name>=<value>` | a value of the session, the strongest source; repeated for several settings |
| `--settings-file <path>` | a file of settings read into the session, TOML or JSON by its extension; a path of the working folder (relative, or absolute inside it), or a logical path such as `project:settings/trial.toml` |
| `--fact <name>=<value>` | a fact of the machine given instead of the one read (a folder, a count of cores, the low power mode…) |
| `--grant <scopes>` | the classes of effect granted to the agent's connection without confirmation (`control`, `persist`…, separated by commas), and `admin`; never `approve` |

Any other argument is refused, by name: nothing is ignored in silence. Each form also accepts
`--flag=value`.

## What it reads at the start

In this order, the strongest last:

1. the defaults of every setting, with the facts of the machine read once: memory, cores and
   their levels, power, the four folders of the user, the resolution of the clock;
2. `settings/project.toml` of the project, then `settings/platforms/<name>.toml` and
   `settings/profiles/<name>.toml`, in the order of their names;
3. the player's file: for a host that is not a shipped game, one file per project under
   `t3dd/projects/<project folder name>/settings.json` of the user's configuration folder.
   The project is known by the name of its folder for now: two projects whose folders bear the
   same name share this file;
4. the files of `--settings-file`, then the values of `--set`;
5. after the registry is frozen, the file of given facts `setting.facts_override` names, when
   it names one (the same kind of path as `--settings-file`): one fact per line,
   `name=value`, `#` for a comment.

Every file is read through the storage of the host, by a logical path: `project:` for the
folder of the project, `user:` for the user's configuration folder, `local:` for the working
folder of the program. A path outside these folders is refused.

A file that cannot be read, or a value out of its bounds, is said on the standard error and
left out; with `--set setting.strict_files=true`, the start stops instead, says the file, the
line, the column and the admitted range, and the program returns a failure. A start refused
writes nothing on the standard output.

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
< {"jsonrpc":"2.0","id":3,"result":{"structuredContent":{"status":"unchanged","result":{"states":[{"name":"name.max_bytes","value":"«untrusted:255»","position":"«untrusted:default»",…}]},…}}}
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
| `memory.*`, `journal.*`, `name.*`, `id.*`, the settings of the commands, `setting.*` | at the lot of the loop that applies the write: the call wakes the loop, which runs that lot at once |
| `engine.service_only.lot_budget_us`, `command.boundary_budget_permille`, `command.busy_retry_permille`, `command.play.*` | at the same lot: the budget of a lot, of the boundary and the bounds of the main track of this host |
| `memory.pressure.*` | at the same lot; turning the reading on (`memory.pressure.poll_interval_ms` from 0) reads the pressure at once |
| `task.*` that take effect at once | at the same lot, by the scheduler |
| a setting that takes effect at the next launch (`reload(host)`) | kept, listed by `setting.pending.list`, and in force at the next start |
| build settings (`math.deterministic`, `memory.allocator`, `reflect.descriptions`, `reflect.pattern.*`, `profiling.*`, `command.envelope.max_warnings`) | read only; a write answers `setting.build_time` |
| `frame.*`, `ecs.*`, `engine.role`, and `command.play.*` for a track of simulation | checked, kept and read back with their source; they act once the host has a simulation |

## The state of the host

`engine.host.status` answers what the host's loop and its server did: the lots run, those that
changed a set, the times the loop fell asleep and was woken, whether it serves, and the
counters of the server's gate (envelopes no call waited for, rounds and sleeps of its router,
calls waiting for a place).

## What it costs

- **At rest**, the program sleeps: no timer runs to see a call. Its service loop runs when a
  call arrives (the registry wakes it the moment the call is queued), when a job ends or room is
  made for an answer, when the journal receives a record, when a task of the service gives back
  what it read, or at its next due: a delayed save of the player's file, and the reading of the
  memory pressure, whose interval grows while nothing happens (none with
  `memory.pressure.poll_interval_ms = 0`).
- **A call that goes through the queue of the commands** (most `setting.*` commands) is answered
  at the lot the call wakes, within a lot of the loop.
- **The workers of the service** of this host take the class `economy` where the machine has
  slower cores: a host that draws no image has no image to keep fast.
- **A lot where nothing changes** allocates nothing and recomputes nothing. On macOS, the
  reading of the memory pressure of the system, at its due, allocates in the allocator.
- **A lot that changes a setting** puts in force only the parts of the engine the changed sets
  feed; the scheduler takes its configuration again only for a set it reads.
- **No file is written during a lot**: the journal is drained, and the topology read again
  (`task.topology.reread`), by tasks of the service, off the lots.

## Known limits

- A `job.wait`, or any call that asks to wait, answers `pending` at once for now; follow the job
  with `job.status`.
- The drain of the journal runs on a worker of the service of the scheduler: on a machine
  busy with other work, a record reaches the file of the journal when that worker gets a core.
  The stop of the program waits only for the workers that are at work, such as a drain on its
  way; the workers at rest leave on their own.
- The class of the device is not read yet: every host takes `desktop`, and says so in the
  journal at its start.
