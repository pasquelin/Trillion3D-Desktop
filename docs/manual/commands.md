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
t3dd --attach 4242 session info          # by the number of its process
t3dd --attach /path/to/h4242.json …      # by the file of its announcement
```

When none answers, a command of a host is refused with `host.none`, and its hint says how to
launch one. Launch a host as a child of the tool, and wait until it answers:

```
t3dd launch path/to/p1-simulation
```

`launch` asks the scope `admin` (it runs a program you choose); it waits at most
`cli.call_timeout_ms` for the host to announce itself, looking every `cli.launch_look_ms`.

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

A few words are shortcuts to commands of the catalogue:

| Terminal | Command |
|----------|---------|
| `t3dd hosts` | `host.list` |
| `t3dd launch <program> [--args …]` | `host.launch` |
| `t3dd confirm <token>` | `confirmation.approve` |

The commands of the domains of the tool (`host`, `utcp`, `cli`, `mcp`, `http`, `project`, and
`dev` of the tooling) are served by the tool itself; every other command goes to the host.

## Read the answer

Written to a terminal, an answer is for a person: `key: value` lines, and a table for a list.
Written to a pipe or a file, it is the envelope `t3dd.result.v1`, as one line of JSON, for a
program. `--json` always writes the envelope; the setting `cli.output` (`auto`, `json`, `human`)
chooses the default.

The exit status says how the call ended:

| Status | Meaning |
|:------:|---------|
| 0 | done, or nothing to do |
| 1 | the command failed |
| 2 | the command line is not understood: an unknown command, invalid arguments |
| 3 | refused: a scope not granted, a confirmation needed, a module off or absent |
| 4 | the link: no host, the link broke, no answer in time |
| 5 | a batch went on past a failed step |

A call waits at most `cli.call_timeout_ms` for its answer. Past it, the answer is `command.timeout`:
the host may still apply the call; read its state before calling again.

## Serve an AI agent (MCP)

```
t3dd mcp                                   # relay to the host that answers
t3dd mcp --attach 4242                     # relay to this host
t3dd mcp --launch path/to/host -- --set …  # launch a host for the agent, stop it when it leaves
```

makes the standard input and output of the tool a channel of MCP. Configure your agent to run
it as a local server. The agent sees the catalogue merged: the commands of the host and those of
the tool.

An agent is read-only by default: `mcp.grants` grants it `observe` only, and a call of another
class is refused `command.permission_denied` before anything is sent to the host. Grant more by
`mcp.grants`, or by `--grant` at the launch of the tool. A command that waits for the confirmation
of a person is refused the same way when the tool relays it to a host: the link does not carry a
confirmation yet.

A message of the agent longer than `mcp.max_message_bytes` (its line break not counted) is
refused with the error `-32600`. When that bound is above the one of the host
(`link.max_message_bytes`), the tool says it once in its journal when it attaches, and a call
longer than the host reads is refused `command.limit_exceeded`, nothing sent.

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
| `cli.provider.*` | — | the calls of the tooling of the repository, a child process each (`call_wait_ms`, `queue_capacity`, `error_tail_bytes`, `event_line_bytes`, `stopped_look_ms`) |
| `utcp.templates`, `utcp.cli.program`, `utcp.cli.inherited_variables` | `cli`, `http`; `t3dd`; the variables of your system | what the manual of UTCP offers its client (`t3dd utcp get_manual`) |

The tool also reads `mcp.*` (see [Following the engine from an AI agent](mcp.md)), `link.socket_dir`
(where it finds the hosts) and the settings `project.*` of the tools of a project.

## The tooling of the repository

In a repository of the engine, the commands `dev.*` of the tooling (`cargo xtask`) are offered by
the tool once enabled:

```
t3dd command provider enable --name dev
```

Each call runs `cargo xtask` as a child process; a call cancelled, too long, or ended leaves no
process behind. The provider lives as long as the tool's process: enable it in a long-running
`t3dd mcp`.
