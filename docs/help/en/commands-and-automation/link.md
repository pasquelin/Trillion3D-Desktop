# The entry point of a host (the module `link`)

A running host — a game, the editor, a server — is driven from outside by the tool `t3dd`: a
terminal, an AI agent through MCP, a script. The tool reaches the host through its **entry
point**, the module `link`: a socket in a private folder of the user, a token of the session,
and a small file that tells a tool how to reach the host.

## Switching it on and off

`link` is a module like any other (see [Modules](../engine-core/modules.md)). A new project takes it, marked
`test`:

- in a host of development (the editor, the examples, a game launched in development), it is
  **on** when the host starts;
- in a game shipped as « test », it is present and **off** at the launch;
- in a game shipped as « production », it is not in the game at all.

Switching it on or off asks the scope `admin`:

```
t3dd call module.enable --args '{"name":"link"}'
t3dd call module.disable --args '{"name":"link"}'
```

Switched off, the host has no thread of the link, no socket, no file of the link; nothing of it
runs. Once a switch-on was tried — even one that failed —, the host keeps the loop of the
system the link waits in (a few descriptors of the system), so that it can be switched on
again.

## What it costs while it runs

The entry point serves every connection on **one thread**, `t3dd-link`, listed by
`task.thread.list` with the role `dedicated:service`. Its class and its
stack are the settings `task.dedicated_class.link` and `task.stack_bytes.dedicated.link` (see
[The scheduler](../scheduler/scheduler.md)); its class is `economy`, and `prompt` under Windows, so
that it still answers while other programs fill the cores. At rest the thread sleeps in the wait of the system: a host
nobody talks to pays nothing per image. When answers wait for a client, the frame rings the
thread once, by one call to the system, without a lock and without an allocation. The queue
the link reads carries the answers of its connections only: a window of the program that calls
the host on its own thread has a local source, whose answers come to it apart, never through
the link.

## Where it listens, and who may connect

When it starts, the module:

1. makes its private folder, `link.socket_dir` — by default `t3dd/` under the folder of run of
   the user —, and checks that it belongs to the user and is in `0700`;
2. draws a token of 32 random bytes and writes it in a file only the user reads;
3. opens a socket of the Unix domain in that folder (`link.local_transport`; the loopback of
   TCP, on `127.0.0.1`, when the socket of the Unix domain is missing);
4. writes the announcement: the kind of the host, the name and the folder of its project, its process, the
   socket or the port, the version of the wire and the longest message it reads.

Two projects whose folders have the same name are told apart by the folder: `--attach` takes it, and
refuses their common name (`host.ambiguous`) while both answer. The announcement stays in the private
folder, which you alone can read.

The name of the project is the one the host gives when it starts; a host that gives none
announces an empty name, and the module starts all the same. `session.info` says the same name
in its field `project`. It is the name of a folder, which anyone may choose: the field is marked
as text not to trust (`"x-t3dd-untrusted": true` in its schema), and an agent reading it through
MCP finds it marked `«untrusted:…»`, never as an instruction.

A connection is checked before any exchange: on a socket of the Unix domain, its peer must be
the same user; then its first message must greet the host with the token, within
`link.greeting_timeout_ms`. Each connection that greets gets a **number of source** from the
registry of the commands: the number every call it makes is known by, which no other source of
the process holds. A client that comes back after a cut asks its number back and keeps it. Back
within `link.greeting_timeout_ms`, it also keeps the places of the buttons it holds in a game.

When the module stops, every connection is closed and every file of the host is removed.

## Calling again with a key of request

A call given a key of request (`request_key`, a text of 1 to 128 bytes of your choice) can be
called again without running twice: after a cut, a client that comes back with its number of
source asks it again by its key. The host keeps the keys of each source, the sources of the
clients gone included, under `command.request_keys_kept` (256 by default, 0 to 65536; 0 keeps
none) and `command.request_keys_bytes` (16 MiB by default, 64 KiB to 1 GiB, per source), which
take effect from the link's next turn for every source, connected or gone; the host that serves
MCP itself does the same, under the same two settings, with the same codes and the same texts
(see [MCP](mcp.md)):

- called again while the first call still waits on its connection, it is refused
  `command.busy`, worth retrying: "the same call already waits on this connection: its
  answer goes to it; call again once it is answered, in N ms at the earliest";
- called again while the first call runs with nobody waiting for it (its connection went, or it
  waits for a person to confirm it), it waits for that call's answer as long as its own
  `wait_ms` allows (the longer of that of the call and that of the arguments of
  `command.call`), bounded by `job.wait_max_ms` as any wait; without `wait_ms`, it answers at
  once. Then it answers `command.timeout`, worth retrying by the same key: "the first call of
  this key runs still, and did not answer within the wait: call again by the same key in N ms to
  wait for its answer", where N is the delay `command.busy` advises. One call again waits at a
  time; another meanwhile is refused `command.busy`;
- called again after the answer, it gets that answer again;
- an answer longer than a message (`link.max_message_bytes`) is refused
  `command.answer_too_large`, which says the call was applied: do not call it again, read its
  result again in parts smaller than the bytes it says; an answer of a call with a key that is
  longer than a message or than what a key keeps is kept under its key as that refusal. An answer
  that cannot be written is refused `command.io_failed`, which says the call ran, and kept so
  under its key when it has one.

## When it does not start

The switch-on fails, the module stays off, and the journal (channel `link`) says why:

| Code | Why | What to do |
|------|-----|------------|
| `link.unsafe_dir` | the private folder belongs to another user, or is open wider than `0700` | set `link.socket_dir` to a folder of yours alone, in `0700` |
| `link.no_private_dir` | the system gives no private folder of the user | set `link.socket_dir` |
| `link.socket_path_too_long` | the path of the socket does not fit the system, nor its fallback | set `link.socket_dir` to a shorter folder |
| `link.local_transport_unavailable` | `link.local_transport` asks a socket of the Unix domain the system cannot open | set it to `unix_then_tcp` or `tcp` |
| `link.waker_taken` | another entry point of the same host already receives the answers of its commands | a host serves its answers through one entry point at a time: a gate of the MCP server frees its place when it closes, a link keeps its own for the whole life of the host; close that gate first, or start the host without that other entry point |
| `module.earlier_thread_alive` | the thread of the life before has not ended yet | switch it on again a moment later |

A failed switch-on changes nothing for the next one: once the cause is fixed, `module.enable`
starts the entry point.

## Settings

The settings `link.*` are listed, with their defaults and their bounds, in the reference of the
settings (see [Settings](../settings/settings.md)). The module reads them all when it starts. While it runs,
most of them take effect without switching it off, each at its next use:

| Setting | Takes effect |
|---------|--------------|
| `link.max_connections` | at the next connection; the connections open keep their places; of the clients gone whose source is kept for a resume, only the latest that many stay kept, the others forgotten at once |
| `link.socket_buffer_bytes`, `link.greeting_timeout_ms` | for the connections accepted after the change; the time a client gone has to come back follows at once |
| `link.greeting_max_bytes` | at the next first message read |
| `link.write_timeout_ms` | at once |
| `link.keep_awake` | at once |
| `link.grants`, `link.terminal_grants`, `link.confirm_classes` | at the next greeting: a new connection, or a client that comes back after a cut; the connections open keep their scopes |

macOS slows a program whose windows are all covered, and a call then waits far longer for its answer.
`link.keep_awake` says when the link tells the system that a client waits: `during_calls` (the
default) while a call has no answer yet, `while_connected` as long as a client is connected, `never`
to leave it to the system. The screen and the computer may still go to sleep. It changes nothing on
the other systems.

Writing `link.grants`, `link.terminal_grants` or `link.confirm_classes` needs the scope `admin`:
by a command that sets, clears or moves its value, or by a command that writes a file of
settings of the person. A connection without it gets `needs_confirmation`: a person confirms
the change at the moment it is asked (in the editor, or by `t3dd confirm`), and nothing changes
until then; no scope given by `--grant` other than `admin`, and no setting, removes that
confirmation. By default, a connection from a terminal of the host, and the editor, hold
`admin`; the files of settings read when the host starts are applied as written.

Three wait until the module is switched off and on again: `link.socket_dir` and
`link.local_transport`, where the socket is made, and `link.max_message_bytes`, which is
written in the announcement every client reads when it attaches. Changing one of these while it
runs changes nothing until then; the announcement keeps the bound it was written with.

A change reaches the thread of the link without a lock and without an allocation, by one call
to the system; a change that leaves these values as they are does not even wake it.
