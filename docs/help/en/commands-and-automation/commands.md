# Driving the engine from a terminal (the tool `t3dd`)

Every action of the engine is a command: the same name, the same arguments and the same answer
from a terminal, from an AI agent through MCP, and from a client of UTCP. The tool `t3dd` is
where those three meet. It finds a running host — a game, the editor, a server — by the file the
host's entry point writes (see [The entry point of a host](link.md)), and passes each call to it.

Build it with `cargo build -p t3dd_cli`; the program is `target/<profile>/t3dd`.

## Find a host

```
t3dd hosts
```

lists the hosts announced in your private folder (the setting `link.socket_dir`) and says which
answer. A host that was killed leaves its file behind: it is listed, `reachable: false`.

When exactly one host answers, every call goes to it. When several answer, name one:

```
t3dd --attach my-game session info       # by the name of its project, its editor first
t3dd --attach /path/to/my-game …         # by the folder of its project
t3dd --attach 4242 session info          # by the number of its process
t3dd --attach /path/to/h4242.json …      # by the file of its announcement
```

When none answers, a command of a host is refused with `host.none`, and its hint says how to
launch one. Launch a host as a child of the tool, and wait until it answers:

```
t3dd launch path/to/p1-simulation
```

`launch` asks the scope `admin` (it runs a program you choose); it waits at most
`cli.call_timeout_ms` for the host to announce itself, looking every `cli.launch_look_ms`. The
host outlives the tool; while the tool runs, it waits for the end of each host it launched, so
that none stays behind as a process of the tool's. What the host writes goes to the error stream
of the tool: a pipe that reads the output of the tool alone (`t3dd launch … | more`) ends with the
tool; one that reads its errors too (`2>&1`) ends with the host. The program may be a launcher
that starts the host in turn
(`t3dd launch cargo --args '{"host_args": ["run", "-p", "p1-simulation"]}'`): on
Linux and macOS the launched program leads a group of its own, the host is recognised by that
group, and a host that does not announce itself in time is stopped with the whole group. Under
Windows, launch the program of the host itself.

The arguments of the host give it no scope and do not move where its settings come from: of the
options the engine reads at a launch, they take `--project` and `--fact os.user_runtime_dir=…`
alone; `--grant`, `--set`, `--settings-file` and every other `--fact` are refused
(`command.permission_denied`). Scopes pass by `host_grant` (`--host_grant control`), never more
than you hold yourself.

For one call, or one script run as a batch, launch the host with the call itself: the tool
launches it, sends it the call, writes the answer, then stops it before it ends. The arguments of
the host come after `--`:

```
t3dd --launch path/to/p1-simulation script run batch.t3s -- --project path/to/project
```

A private folder that cannot be read is said at once (`command.io_failed`), never taken for a
folder without hosts.

## Call a command

Each command of the catalogue is a subcommand, under its domain; each field of its arguments is
an option:

```
t3dd frame step --steps 4
t3dd command provider enable --name dev
```

A field that holds a list or an object is given as JSON (`--ids '[1,2]'`). The whole arguments
can be given at once, and a field given as an option replaces its value:

```
t3dd call frame.step --args '{"steps": 4}'
```

`--dry-run` says what a call would do and does nothing. `t3dd --help`, and `--help` after any
subcommand, list what the catalogue offers; the commands of the host appear once a host answers.

A field named like an option of the tool (`name`, `args`, `attach`, `json`, `project`, `set`…) is
read from its own option when it has one, and never from the tool's: give it by `--args` when its
name is one of the options every subcommand takes.

A few words are shortcuts to commands of the catalogue:

| Terminal | Command |
|----------|---------|
| `t3dd hosts` | `host.list` |
| `t3dd launch <program> [--host_args …] [--host_grant …]` | `host.launch`; `host_grant` launches the host with `--grant`, never with a scope you do not hold yourself; `host_args` take `--project` and `--fact os.user_runtime_dir=…` alone of the options of the engine |
| `t3dd confirm <token>` | `confirmation.approve`, for the token of a host (`--attach`): the token of a call of the tool itself is answered where it is asked |
| `t3dd http on`, `t3dd http off` | `http.enable`, `http.disable` |
| `t3dd script run <file>` | `script.run`, the text of the file as its script |
| `t3dd utcp manual` | `utcp.get_manual` |

`t3dd project create --name Castle --folder ~/Games` makes a new project without an editor: a folder
of that name with its folders, an empty first scene, its settings and its files for git. A folder
that holds something is refused (`project.already_exists`). An editor makes one, then opens it, by
`editor.project.create`.

A command that runs as a job (every command that writes files does, and `launch`) answers
`pending` at once; the terminal waits for the end of the job and writes it: the end itself for a
job of the tool or of the tooling `dev`, by `job.wait` asked of the host for a job of a host. A job
that fails or is cancelled exits with the status 1; a wait cut by a stop signal exits with the
status 4, never 0. Asked without `wait_ms`, `job.wait` answers at once: a job that just ended may then show
an empty `result`, still on its way. Give `wait_ms` to receive the end with its result.

A call of the class `destroy` or `external` waits for a person, even at the terminal. When the tool runs at a terminal, it asks: it writes what the call would do and
`confirm? [y/N]`; `y` runs the call and writes its own answer, anything else refuses it. Without
a terminal (a script, a pipe), the answer is `command.needs_confirmation`, with the status 3, and
the tool says how to go on: run the call from a terminal, or launch the tool with
`--grant <class>`, which takes the class out of confirmation. A call of a host is asked in front of
that host when it shows its questions (the editor); on a host without a window, the terminal asks the
question itself, in the same words. Without a terminal, a call that waits for a person does nothing: its
question ends with the tool. The answer keeps what the call would do (`plan`), holds no token, and its
`hint` says to run the call again from a terminal.

A call with `discard` that would lose work not saved waits for a person too, by every way in: the
terminal, MCP, HTTP, UTCP, a direct link, alone or as a step of a batch. No setting nor option agrees
to it ahead: `*.grants`, `*.confirm_classes` and `--grant destroy` do not take it out of confirmation.
A connection refused the class `destroy` is refused (`command.permission_denied`). When nothing is
unsaved, nothing is asked. In front of the editor, which shows the question, a call of the terminal,
MCP, HTTP or UTCP waits for the answer of the person. A caller that leaves before it (a client gone,
a terminal stopped) takes its question away. A direct link reads `command.needs_confirmation` at
once, and so does every way when nobody is shown the question. The answer says what happened:
`command.needs_confirmation` (a person answers with `confirmation.approve` or `confirmation.reject`),
`command.cancelled` (the person refused), `command.confirmation_expired` (nobody answered in time).
In these three cases the work is still there: save it, then call without `discard`. The plan of the
call, in a dry run and in `command.needs_confirmation`, says that the changes not saved are lost and
that this cannot be undone; that of a batch says that a step may lose them. Before a call that
destroys, leaves the project or has `discard`, the terminal says on its error stream that it may wait
for the person, and for how long at most (`confirmation.ttl_ms`). The same call with `discard` made again
on the same connection asks nothing more: it joins the question that waits already. When the scene
changed since, the first question is taken away (`command.confirmation_expired`) and a new one is asked. An approval
stands only for the changes the person was told of: when the scene changed since, `confirmation.approve` answers
`command.conflict`, nothing is done, and the question still waits. `confirmation.list` gives those changes as a number
in `work`, 0 when nothing is lost; give it back in `work` of `confirmation.approve`. A script that nobody watches
waits for that time too when an editor is open: save the scene first, or stop the call.

## Several commands in one call

`command.run_batch` runs several commands at one step, in order. A step can use the result of an
earlier one: write `{"$step": n, "pointer": "/field"}` in the place of a value. `n` is the number
of the earlier step, from 0; `pointer` is the JSON pointer of the value in its result, and without
it the whole result is taken.

With `"atomic": true`, the batch is all or nothing, so it refuses what it could not undo: a control
command, and `history.undo`, `history.redo`, `history.clear` or `history.restore`. Without it, an undo
or a redo too large for one step of the engine is refused as a step of the batch, before it changes
anything; the `message` of the failed step says so. Call `history.undo` or `history.redo` alone
instead: it then goes on over several steps. A short undo stays a step of the batch. An undo said to be short that never ends also fails after `history.max_slices` slices (`history.step_failed`), and it leaves its document half done.

When a step of an `atomic` batch fails, the steps before it are undone, and what could be redone
before the batch still can be. If one of these undos fails
too, the batch stops there. The error then says the number of the step that failed and why, why the
undo stopped, and each document that still holds steps of the batch, with the oldest of them
(`document 1v1 down to step 4`). Undo those steps with `history.undo`, one at a time, until that step
is undone; `history.list` shows what is applied. A document that is not named was put back.

An `atomic` batch may hold more steps than `history.max_steps`: the history keeps them all until the
batch ends, so that a failure can undo every one. Then the oldest steps leave, and the topic
`history.trimmed` says so. The memory stays bounded: when the steps of the batch alone hold more than
`history.max_bytes` in one document, the batch fails (`command.limit_exceeded`) and is put back. Raise
that setting, or cut the batch into smaller ones.

An edit that may take several steps of the engine is refused the same way, in every batch, before
it changes anything; an `atomic` batch that holds one is refused before its first step. Call it
alone: it then goes on over several steps, and each step keeps its time budget. A short edit stays
a step of the batch, and always ends in it. Every edit command says in its declaration whether it
may take several steps: `takes_several_boundaries = true` or `= false`. A declaration without it is
refused; an edit that cannot know says `true`. An edit that says `false` and asks to go on all the
same runs again at once, to its end, inside the batch; a debug build reports its false declaration.
After `history.max_slices` runs, its step fails (`history.step_failed`). The `history.*` commands
say `false`: the batch reads the length of their undo before it changes anything.

A reference holds these two keys alone. Anything else beside `$step`, or a step that does not come
before, is refused before the first command runs (`command.ref_dangling`). When your own arguments
hold a key named `$step`, write it `$$step`: the command receives `$step`.

## Undo what a command took away

A command that takes something away, or puts something in its place, says how it comes back. Read
the member `way_back` of its answer:

| `way_back` | What to do |
|------------|------------|
| `{"kind": "step"}` | call `history.undo` on the document |
| `{"kind": "command", "command": …, "args": …}` | call that command with those arguments, as they are |
| `{"kind": "result"}` | create it again from what `result` gives: a window, several batches of aids |
| `{"kind": "none", "reason": …, "loses_work": …}` | nothing undoes it; `reason` says what is lost |
| `null` | nothing was taken away, or the call failed |

`command.describe` and a dry run give `way_back` before the call. They do not know the arguments yet.
`{"kind": "result"}` there means that the answer will name the command, or give what it takes. `while` says when the way back
holds: `module.disable` is undone by `module.enable` as long as it switched off one module alone. A tool
of MCP that nothing undoes says « Cannot be undone. » in its description, with what is lost.

A command that replaces or removes files keeps a copy of each one first. When a copy cannot be kept,
it touches no file. The copies of one call form a group, and `way_back` gives that group to
`backup.restore`:

```
t3dd backup list --path project:scenes/a.toml
t3dd backup list --group <group>
t3dd backup restore --group <group>
t3dd backup restore --path project:scenes/a.toml --copy 1
```

- `backup.list` gives the newest copy of each file first. `origin` says why it was kept: `replaced`, `removed`, or
  `discarded` (given up, never written anywhere else). `group` names the call. Without `path` and
  `group`, it lists every copy.
- `backup.restore` with `group` puts every file of the call back at once. It waits for a person, except
  for a caller that has the scope `admin`. With `path`, it puts one file back; `copy` is its rank, 1 for
  the newest.
- A restore keeps a copy of what it writes over. Its own `way_back` undoes it.
- A file of settings put back is read again at once, as `setting.file.reload` does. `read_again` names the
  files read, `changed` the settings that changed, and `refused` the files or the lines the engine did not
  take, with the reason. A platform removed, then put back, applies again. A host whose main track is not open puts the files back and reads none again:
  `read_again` is empty.
- Without the scope `admin`, a restore of a file of settings or of the user waits for a person too
  (see [Settings marked admin](../settings/settings.md#settings-marked-admin)).
- The groups are still there after a restart. `persist.backups_kept` says how many copies of each file
  are kept. When one copy of a group is gone, `backup.list` names its file in `missing`, and
  `backup.restore` puts nothing of that group back (`backup.unknown_copy`).
- A call that writes one file many times keeps what the file held before the call for the longest. The
  versions in between go first. The file can then have one copy more than `persist.backups_kept`, until
  the next call that writes it.
- A file that did not exist before the call has no copy. Its restore cannot remove it again.

A command marked `loses_work` loses the work of a person, as `editor.rescue.remove` does. It waits for a
person each time, whatever the connection was granted, `admin` too. An approval for the session never
covers it, and no agent can approve it.

## Follow events

```
t3dd events follow --topics job.finished,engine.stopped_on_panic
```

writes each event of those topics as one line of JSON, as they come, until you stop it (Ctrl-C,
which ends it with the status 4). `--after <number>` starts after an event already read.

The commands of the domains of the tool (`host`, `utcp`, `cli`, `mcp`, `http`, `project`, and
`dev` of the tooling) are served by the tool itself, and so are the commands `setting.*` that read
or write only the settings of the tool (`cli.*`, `http.*`, `utcp.*`, `mcp.*`); every other command
goes to the host. Without a host, a command the tool does not know answers `host.none`, with the
status 4.

## Read the answer

Written to a terminal, an answer is for a person: `key: value` lines, and a table for a list;
in colour by default (the error in red, the keys in bold), as `cli.color` says (`auto`: towards
a terminal only, and never when the variable `NO_COLOR` is set; `always`; `never`).
Written to a pipe or a file, it is the envelope `t3dd.result.v1`, as one line of JSON, for a
program. `--json` always writes the envelope; the setting `cli.output` (`auto`, `json`, `human`)
chooses the default.

The exit status says how the call ended:

| Status | Meaning |
|:------:|---------|
| 0 | done, or nothing to do |
| 1 | the command failed |
| 2 | the command line is not understood: an unknown command, invalid arguments, an argument of the launch that is not UTF-8 |
| 3 | refused: a scope not granted, a confirmation needed or not given in time, a module off or absent |
| 4 | the link: no host, the link broke, no answer in time |
| 5 | a batch went on past a failed step |

A call waits at most `cli.call_timeout_ms` for its answer. Once the host says that a question is in
front of a person, or comes next once she closes the box open in front of her, a call that waits for her waits `confirmation.ttl_ms` more. A host that is stuck
shows no question: the call ends in the normal time. Past that time, the answer is `command.timeout`:
the host may still apply the call; read its state before calling again. A call that reads waits for the
end of its job for `wait_ms` when it gives one, else for that whole time. A wait the tool asks of a
host (`job.wait`, `event.read`) is `cli.call_timeout_ms` less `cli.timeout_margin_ms`, the margin
the tool keeps to write and carry the answer; never under 100 ms, even when the margin is as long
as the delay.

## Serve an AI agent (MCP)

```
t3dd mcp                                   # relay to the host that answers
t3dd mcp --attach /path/to/my-game         # relay to the host of this project, its editor first
t3dd mcp --attach 4242                     # relay to this host
t3dd mcp --launch path/to/host -- --set …  # launch a host for the agent, stop it when it leaves
```

makes the standard input and output of the tool a channel of MCP. Configure your agent to run
it as a local server: `t3dd call mcp.get_client_config` gives the entry of its configuration
(`mcpServers`, a server of the type `stdio`), with the words of your private folder, and
`--attach <folder of the project>` when a host answers, so that the entry still holds after the host
starts again and never reaches another project whose folder has the same name (`--attach <pid>` for a host without a project); `--args '{"launch_program": "path/to/host"}'` gives the
entry that launches that host for the agent instead, and stops it when the agent leaves. The agent sees the catalogue merged: the commands of the host and those of
the tool.

A stop signal (Ctrl-C, or `SIGTERM`) closes the tool's gate, cuts the calls it relays, and ends
the bridge at once, whatever the agent still sends; a host it launched is asked to stop, and
stopped with its launcher's group when it has not ended within `cli.call_timeout_ms`. A signal
the launcher of the tool ignores (`nohup`) stays ignored.

An agent is read-only by default: `mcp.grants` grants it `observe` only. Every call is judged by
these scopes, and so is every command a call holds: the command a `command.call` names, each step
of a `command.run_batch`, each line of a script given to `script.run` in its text. A class not
granted is refused `command.permission_denied`; a class under confirmation (`mcp.confirm_classes`)
answers `command.needs_confirmation`, never an effect. Grant more by `mcp.grants`, or by `--grant`
at the launch of the tool.

When the host is an editor, a command of the host under confirmation is asked to the person in
front of it: an alert says in plain words what the agent wants to do, what it erases for good or
that the person can undo it, and the call waits for the answer. « Accept » runs this call. « Accept for this session » runs it, and lets the same agent
change the project without asking again until the editor closes or another project opens; the status bar then says so, and a
click on it takes that approval back. « Refuse », the first button, answers `command.cancelled`.
Without an answer within `confirmation.ttl_ms`, the agent reads
`command.confirmation_expired`. The approval of a session never covers the classes `destroy` and
`external`, a command that needs `admin`, or a path outside the project: these ask each time. It
covers a fixed list of commands, each known to act inside the project or the running engine and to
be undone, kept or made again. Any other command asks each time, alone or as a step of a batch: one
that acts outside the project (`setting.save`, `setting.user.*`, `setting.all_projects.*`,
`editor.recent_project.remove`, `editor.shortcut.*`, `shader_build.key.create`, `shader_build.run`,
`shader_build.job_cache.trim`, `persist.pending.resume`, `command.provider.enable`,
`input.event.simulate`, a copy to the clipboard), one that opens another project or loses something
for good (`editor.project.open`, `editor.scene.save_as`, `history.clear`, `engine.stop`,
`entity.destroy`, `entity.relation.add` and `.remove`, `world.track.close`, `window.destroy`,
`editor.log.clear`; and, since they empty the steps of undo, `editor.scene.open`,
`editor.app.close`, `editor.rescue.restore`, `editor.swarm.*`), and a command added since that
nobody has listed. So do a call that names a setting of the history or of the copies kept
(`editor.history.depth`, `history.max_*`, `history.total_*`, `persist.backup*`) or takes them by
`prefix` or `all`, one that forgets changes not saved
(`discard`), `script.run`, a command that applies, writes or puts back a file of settings
(`setting.file.reload`, `setting.file.merge`, `setting.file.migrate`, `setting.import` with a
`path`, `setting.platform.create`, `.remove`, `.order.set`, `.match.*`, `backup.restore`), one that
changes the facts of the machine (`setting.fact.simulate`, `setting.fact.clear`), one that nothing
undoes (`task.counter.clear`, `editor.collection.create`), one that gives the game actions of the
other players (`session.export_script` with `other_players`, `play.binding.set`), and a step of a batch that cites the result of another (`$step`)
elsewhere than in its argument `entity`. The approval also covers how the editor is laid out
(`editor.panel.*`, `editor.layout.*`, `editor.debug.set`, `editor.readout.set`), kept with the files of the person. The
person who accepts too late is told so by a second alert: her approval started nothing, and the
agent must ask again. An agent never gives itself an approval: `confirmation.approve`,
`confirmation.reject` and `confirmation.session.remove` are refused to it.
An agent stops the work it started itself (`job.cancel`) without a question. To stop the work of
another agent, or of the person, it asks. Over HTTP, a client that cancels a request
(`notifications/cancelled`) cancels its own alone, told by the header `T3dd-Session` below.
A host without a person in front of it answers
`command.needs_confirmation` at once; a person then runs the command from a terminal attached to
the host (`t3dd --attach <pid> call <command>`), which asks the confirmation there. A command the
catalogue does not know (its class is not known) is refused, and so is a script named by its path
(`path`), whose calls the tool cannot read: give its text in `script`; a script the tool cannot
read is refused too (`command.invalid_arguments`).

A message of the agent longer than `mcp.max_message_bytes` (its line break not counted) is
refused with the error `-32600`. When that bound is above the one of the host
(`link.max_message_bytes`), the tool says it once in its journal when it attaches, and a call
longer than the host reads is refused `command.limit_exceeded`, nothing sent.

## Serve over HTTP

```
t3dd serve --http        # keep the tool running, its HTTP server on
t3dd http on             # the same, from a running bridge (`t3dd mcp`)
t3dd http status
```

`t3dd serve --attach 4242` serves the host named; when it does not answer, the tool ends at once
with the status 4. `t3dd serve --help` and `t3dd mcp --help` say their options; a misspelt option of either ends
with the status 2. `t3dd serve --http --json` writes the answer of `http.enable` as JSON. The
server is not started again once the tool stops. A private folder for the token that is not
yours alone (0700) is refused, the message naming it.

The server listens on `127.0.0.1` only, on `http.port` (0: a port the system gives). Every request
carries the bearer token of the server: the tool writes it, with the address, in two files of
your private folder, `t<pid>.http.json` and `t<pid>.http.token`, readable by you alone, written
once the server listens (a file whole, or none), removed first when the server stops. In
`t3dd mcp`, the server has its own connection to the host, made when it is switched on.

```
curl -X POST -H "Authorization: Bearer $(cat …/t4242.http.token)" \
     http://127.0.0.1:<port>/v1/commands/session.info
```

| Route | What it serves |
|-------|----------------|
| `POST /mcp` | MCP over HTTP |
| `POST /v1/commands/<name>` | one command, its arguments as the body; `?dry_run=true` for a dry run (any other parameter, or another value, is refused `400`) |
| `GET /utcp` | the manual of UTCP, its `http` template on this server |

A command under confirmation asks the person in front of the editor, as it does for an agent of
MCP: the request waits for her answer. The header `T3dd-Session` tells your client from the others
of the server. With it, « Accept for this session » is offered, and holds for your client alone.
Without it, each such command asks. Its value is a secret of 64 digits of base 16, in small letters
(`openssl rand -hex 32` makes one), the same at each request; any other value is refused `400`. The
manual of `GET /utcp` holds a new secret for each reader, in the `headers` of its templates: a client
of UTCP has nothing to set. A client of `POST /mcp` sets the header in its own configuration. The
secret gives no right: the bearer token is still asked. The clients of one server still share the
player chosen (`play.binding.set`), the subscriptions to events, and the calls an export gives
(`session.export_script`).

A request without the token is refused `401`; one whose `Host` is not the local loopback, or
that comes from a web page (`Origin`, compared without its case) not listed in
`http.allowed_origins`, `403`; past `http.max_requests_per_s` requests a second on a
connection, `429`; one with a parameter other than `dry_run`, `400`; a body that does not come
within `http.idle_timeout_ms`, `408`; a body longer than `mcp.max_message_bytes`, `413`; a route
the server does not serve, `404`; a request the tool fails to serve, `500`. Each refusal carries
an envelope `t3dd.result.v1` whose error has a stable code (`http.unauthorized`,
`http.forbidden`, `http.too_many_requests`, `http.bad_request`, `http.body_timeout`,
`http.body_too_large`, `http.route_unknown`, `command.internal`) and a message that says why. At most `http.max_connections` connections
are served at once, the next one waiting; a connection silent for `http.idle_timeout_ms` is
closed. A connection of HTTP has the scopes of `http.grants` (by default every class but
`destroy` and `external`), judged as those of an agent are (see above), a class of
`http.confirm_classes` answering `command.needs_confirmation`; a change of those two settings
takes effect at the next call; `http.enable` and `http.disable`
ask `admin`. When the server stops — `http.disable`, called through the server itself or not,
`engine.stop`, a stop signal — its files go first and it accepts no more. Each request it had
read whole is answered, `http.disable` and `engine.stop` included. The answers have
`command.stop_wait_max_ms` (one second by default), all together; past it, what is left is cut.
A client whose request never came whole is cut at once. `t3dd serve` runs until a stop signal
(Ctrl-C) or `engine.stop`.

## The settings of the tool

The tool reads its settings from your user files and from its command line (`--set name=value`,
`--settings-file path`), like any host. Its own:

| Setting | Default | What it does |
|---------|---------|--------------|
| `cli.output` | `auto` | the answer as JSON (`json`), for a person (`human`), or JSON when written to a pipe (`auto`) |
| `cli.color` | `auto` | colour towards a terminal only |
| `cli.call_timeout_ms` | 60 000 | how long a call waits for its answer |
| `cli.timeout_margin_ms` | 1 000 | what the tool keeps of that wait to write and carry an answer |
| `cli.catalog_cache_dir` | `t3dd/` in your cache folder | where the catalogues of hosts are kept by their fingerprints, so that a host's catalogue is read once; marked `admin` |
| `cli.launch_look_ms` | 20 | how often `launch` looks for the announcement of the host it launched |
| `cli.catalog_retry_ms` | 1 000 | how long the tool waits before it reads again a catalogue of a host it could not read (meanwhile it lists its own commands) |
| `cli.launch_args_max` | 256 | the most arguments `host.launch` gives the host it launches (16 to 4 096) |
| `cli.provider.*` | — | the calls of the tooling of the repository, a child process each (`call_wait_ms`, `queue_capacity`, `error_tail_bytes`, `event_line_bytes`, `stopped_look_ms`) |
| `http.port` | 0 | the port of the HTTP server on `127.0.0.1`; 0: one the system gives |
| `http.allowed_origins` | none | the origins of a browser admitted |
| `http.max_requests_per_s` | 200 | the requests of a connection in a second, on average over `http.rate_window_s` |
| `http.rate_window_s` | 1 | the time the requests of a connection are counted over (1 to 60): longer, a short burst passes |
| `http.max_connections` | 64 | the connections served at once |
| `http.idle_timeout_ms` | 30 000 | how long a connection may stay silent: headers, a body, or between two requests |
| `http.accept_retry_ms` | 1 000 | the pause after a connection the system refused to accept |
| `http.local_sources` | 2 | the calls of HTTP to the tool's own commands served at once: a slow one does not hold the others |
| `http.grants`, `http.confirm_classes` | every class but `destroy` and `external`; `destroy`, `external` | the scopes of a connection of HTTP; marked `admin` |
| `utcp.templates`, `utcp.cli.program`, `utcp.cli.inherited_variables` | `cli`, `http`; `t3dd`; the variables of your system | what the manual of UTCP offers its client (`t3dd utcp get_manual`, `t3dd utcp export_manual --path project:manual.json`); a program that is not one plain word, a variable that is not a name, or a template asked twice is refused when it is set |

The tool also reads `mcp.*` (see [Following the engine from an AI agent](mcp.md)), `link.socket_dir`
(where it finds the hosts) and the settings `project.*` of the tools of a project. A change of a
setting made while the tool runs (`t3dd serve`, `t3dd mcp`) is read at the next call, the scopes
of HTTP (`http.grants`, `http.confirm_classes`) too; `http.port` and `http.local_sources` are read
at each start of the server (`http.enable`). The templates of `utcp.templates` are read at each
manual written. `http.max_connections`, `http.idle_timeout_ms`, `http.accept_retry_ms` and
`http.local_sources` may also be given for one run (`--set`).

## The tooling of the repository

In a repository of the engine, the commands `dev.*` of the tooling (`cargo xtask`) are offered by
the tool once enabled:

```
t3dd command provider enable --name dev
```

Each call runs `cargo xtask` as a child process; a call cancelled, too long, or ended leaves no
process behind. The provider lives as long as the tool's process: enable it in a long-running
`t3dd mcp`.
