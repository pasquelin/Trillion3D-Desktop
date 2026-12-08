# Following the engine from an AI agent (MCP resources)

An AI agent connected to the engine over MCP (on the standard input and output of the server,
or over HTTP, see below) reaches the commands of the engine as tools; in the mode `search` of
`mcp.exposure`, the default, through three meta-tools, besides the tools of `mcp.pinned`:
`command.search` finds a command, `command.describe` gives its schema, `command.call` calls it.
It can also **follow what happens in the engine** without asking again and again: each topic
of events is a resource the agent lists, reads, and subscribes to; the server tells the agent
when the resource has something new, and the agent reads it again.

Both revisions of MCP are served, `2026-07-28` and `2025-11-25`, by both servers (the one on
`rmcp` and the minimal one of the engine), with the same messages. Each revision has its one
way to subscribe: `subscriptions/listen` at `2026-07-28`, `resources/subscribe` at
`2025-11-25`; the method of the other revision is refused (`-32601`).

## The resources

Each topic of events is the resource `t3dd://events/<topic>`, for example
`t3dd://events/job.finished`.

- `resources/list` gives every topic, in the order of their names, by pages of
  `mcp.list_page_size`, with the name, the one-line summary and the type
  `application/json`.
- `resources/read` of `t3dd://events/<topic>` gives the **newest** events the topic keeps (at
  most `event.read_limit`, in their order), as the JSON text of a page of `event.read`: its
  events (`seq`, `topic`, `track`, `tick`, `payload`), and `last`, the number of the newest
  event of the topic. `t3dd://events/<topic>?after=<number>` reads forward instead: the events
  after that number, a page at a time, `last` the number to read after next time, with the
  gaps of what the topic no longer keeps.
- `resources/templates/list` answers an empty list: every topic is a resource of its own.

A topic keeps its events while something in the engine reads it (the interface, a tool, or a
subscription made with the command `event.subscribe`). A topic nobody reads keeps nothing:
its resource stays empty, and never changes.

A resource that is not a topic is refused with `-32602` at `2026-07-28` and `-32002` at
`2025-11-25`; the server never answers it with empty contents.

At `2026-07-28`, every result carries `resultType`, `ttlMs` and `cacheScope`: the lists last
`mcp.list_ttl_ms`, a read of a topic `mcp.event_read_ttl_ms` (by default, a page of events is
not kept: the topic changes at each event). At `2025-11-25`, none of the three.

## Subscribing at 2026-07-28

```json
{"jsonrpc": "2.0", "id": 1, "method": "subscriptions/listen",
 "params": {"notifications": {"resourceSubscriptions": ["t3dd://events/job.finished"],
                              "resourcesListChanged": true},
            "_meta": {"io.modelcontextprotocol/protocolVersion": "2026-07-28", "...": "..."}}}
```

The request stays open: its messages are a stream, each carrying in `_meta` the key
`io.modelcontextprotocol/subscriptionId`, the identifier of the request as you gave it (a number
or a text).

1. The first message is `notifications/subscriptions/acknowledged`: what the server accepted.
   A resource that is no topic, or a topic the host does not know, is left out of it.
2. `notifications/resources/updated` with the `uri` of the resource, when its topic has new
   events: published after the subscription opened, and after the newest you read or were
   told. It carries the resource alone: read it again with `resources/read`.
3. `notifications/resources/list_changed` (only if you asked `resourcesListChanged`) and
   `notifications/tools/list_changed` (only if you asked `toolsListChanged`), when the
   catalogue of the host changed.

The server sends nothing you did not ask for.

**One notification waits per subscription and per topic.** Once a topic was told to a
subscription, it is not told again until you read its resource: a topic that publishes a
thousand times between two of your reads gives you one notification, and the server does not
even read its events meanwhile. After your read, only an event published after the newest you
read, or were told, is told: reading the resource again and again, with nothing published,
gives no notification.

To end a subscription, send `notifications/cancelled` with the identifier of the
`subscriptions/listen` request: nothing of it is kept, and it gets no answer. When the server
closes (the end of its input), each open subscription is answered with a result
`{"resultType": "complete"}` carrying its identifier. After a reconnection, listen again: the
server keeps nothing.

Over HTTP, which this server serves one exchange at a time, the three methods of a stream,
`subscriptions/listen`, `resources/subscribe` and `resources/unsubscribe`, are refused
(`-32601`), and neither `initialize` nor `server/discover` announces `subscribe` or
`listChanged` for the resources: they are listed and read only.

## Subscribing at 2025-11-25

After `initialize`, `resources/subscribe` with the `uri` subscribes to one resource, and
`resources/unsubscribe` ends that subscription; both answer `{}`. Subscribing twice to the same
resource changes nothing. The notification `notifications/resources/updated` carries the `uri`
alone, with the same rule: one waits per resource until you read it.

All the `resources/subscribe` of a connection make **one** subscription together: they count
for one in `mcp.open_subscriptions`, and their resources share `mcp.subscription_uris`.

## How the server watches

The server reads the events through the host with `event.read`, a command of observation, on
a thread of its own: an event published by the engine never waits for the server nor for your
client, and a topic nobody subscribed to costs nothing. One read watches every open
subscription; it waits in the host up to `mcp.event_watch_ms`. After a read that brought
nothing, the next one starts `mcp.event_watch_ms` after the start of that one at the
earliest, whatever the host does: a host that answers at once (it cannot keep a read waiting)
is read once a period, never in a loop. A subscription opened, or a resource read after its
notification, wakes the watch. A client that only listens to its stream, and sends nothing, is
told within `mcp.event_watch_ms` of an event.

At rest, the watch costs one call of the host per period and per connection that has a
subscription; nothing without a subscription. It ends with its connection.

When the catalogue of the host changes (a module reloaded), the events may be numbered from
the start again: every subscription is watched again from the start of the new numbering, at
the price of one notification of more at most. A topic the catalogue no longer has is no
longer watched, and the other topics of the connection are still told.

A change of the list of resources or tools is told when the server reads the catalogue again,
at your next request or after a read that watches; it is never lost. At `2026-07-28` it goes
only on a stream that asked it (`resourcesListChanged`, `toolsListChanged`), after its
acknowledgment, never outside a stream; at `2025-11-25`, `notifications/tools/list_changed`
and `notifications/resources/list_changed` go on the connection, before the answer of your
next request of the tools or the resources (`tools/list`, `tools/call`, `resources/…`; not
`ping`, `initialize` nor `server/discover`).

## Cancelling a call, and a connection that breaks

If you cancel a call (`notifications/cancelled`), it gets no answer, and the job it launched,
if any, is cancelled. A call that waits (`job.wait`, or `event.read` with `wait_ms`) and that
the host holds until its answer leaves at once: its place among the calls served at once
(`mcp.concurrent_calls`) is given back, and nothing more answers it. A call cancelled before it
reached the host never reaches it.

If the connection breaks on an error of its input, the answers already queued are still
written, each line whole; if its output fails, they are dropped. Either way, the calls still in
flight are cancelled; a job is cancelled only for a call you had cancelled yourself.

## Calling again with a key of request

Give a call a key of request (`request_key` in the arguments of `command.call`, a text of 1 to
128 bytes of your choice, a UUID for example) when you may have to call it again without
knowing whether it ran: a wait that ran out, a client that restarted. The host that serves MCP
itself keeps the key, so a call again with it never runs the command twice:

- called again while the first call still waits for its answer, or while that call is being
  cancelled, it is refused `command.busy`, worth retrying: "a call of this key already waits on
  this connection: its answer goes to it; call again once it is answered, in N ms at the
  earliest";
- called again while the first call runs with nobody waiting for it (you cancelled it while its
  job runs, or it waits for a person to confirm it), it waits for that call's answer as long as
  its own `wait_ms` allows; without `wait_ms`, it answers at once. Then it answers
  `command.timeout`, worth retrying by the same key: "the first call of this key runs still, and
  did not answer within the wait: call again by the same key in N ms to wait for its answer",
  where N is the delay `command.busy` advises; wait that long before you call again. One call
  again waits at a time; another meanwhile is refused `command.busy`, worth retrying. It is asked
  of no person again, and cancelling it cancels nothing else;
- called again after the answer, it gets that answer again, of the same invocation, whatever its
  arguments; a call that launched a job gets the answer `pending`, then, once the job ended, its
  answer of end;
- a refusal that ran nothing (worth retrying, a confirmation no person gave in time, a dry run)
  keeps nothing: called again, the call runs;
- the same key for another command is refused `command.invalid_arguments`.

The host keeps `mcp.request_keys_kept` keys, the oldest answers forgotten first, never a call
still in flight. With every place taken by calls in flight, a new key is refused `busy`. The
answers kept take at most `mcp.request_keys_bytes`; an answer longer than that is kept as the
refusal `command.answer_too_large`, which says the call was applied: do not call it again, read
its result again in smaller parts. An answer that cannot be written is kept as `command.io_failed`,
which says the call ran. At `mcp.request_keys_kept` 0, no key is kept, and a call again runs.

The bridge `t3dd mcp` and UTCP, which reach a host through the link, keep their keys too, under
`link.request_keys_kept` and `link.request_keys_bytes`, with three differences for now: an answer
too long for its key is kept there as `link.answer_too_large`, not `command.answer_too_large`;
the refusal `command.busy` of a call again whose first call waits gives no delay to wait; and a
call again joined to a first call nobody waits for waits there until that call answers, without
the bound of its own `wait_ms`. A later version brings the two ways into one.

## Writes that always wait for a person

A setting marked admin (the manual of the settings lists them: `mcp.grants`,
`mcp.confirm_classes`, the settings that choose the player's file, a program the engine runs, a
file it writes…) is written only by a caller that holds the scope `admin`, which a connection of
MCP does not hold by default. Without it, the call answers `command.needs_confirmation`, even
when its class is granted (by `--grant`, or once `mcp.confirm_classes` left it out): a person
confirms it at the moment, or it never changes anything. The answer of a client to the question
it shows does not confirm it.

A script (`script.run`) that holds such a write is refused before anything plays
(`command.permission_denied`, naming its line): call that write alone, and a person confirms
it. The other lines of a script given whole are confirmed with the script, as before.

## Settings

Set by the user.

| Setting | Default | Bounds | What it does |
|---------|---------|--------|--------------|
| `mcp.event_read_ttl_ms` | 0 | 0 to 86400000 | how long a read of a topic stays fresh (`ttlMs`), in milliseconds |
| `mcp.event_watch_ms` | 1000 | 10 to 60000 | the period of the watch, in milliseconds: how long one read that watches waits for an event, and the least time between two reads when nothing comes |
| `mcp.open_subscriptions` | 16 | 1 to 256 | the subscriptions a connection holds open at once (all its `resources/subscribe` count for one); one more is refused |
| `mcp.subscription_uris` | 64 | 1 to 4096 | the resources one subscription names; more are refused |

A refusal past a bound is the error `-32602`, whose `data` names the code
`command.limit_exceeded`, the setting and its value. These settings, like `mcp.exposure`,
`mcp.pinned`, `mcp.domains`, `mcp.list_page_size`, `mcp.list_ttl_ms` and `mcp.text_mirror`,
take effect while the session stays open. A new value of `mcp.exposure`, `mcp.pinned`,
`mcp.domains` or `mcp.list_page_size` makes a new list of tools: it is told changed
(`notifications/tools/list_changed`, as above), and a cursor of the list before is refused
(`-32602`): list again from the start. A new `mcp.list_page_size` makes a new list of resources
too; the other three leave it as it was, its cursors still good.

Set by the project, read when the host starts serving MCP:

| Setting | Default | Bounds | What it does |
|---------|---------|--------|--------------|
| `mcp.request_keys_kept` | 256 | 0 to 65536 | the keys of request the connection keeps, in flight or with their answers; 0 keeps none |
| `mcp.request_keys_bytes` | 16777216 | 65536 to 1073741824 | the bytes (16 MiB by default) the answers kept under those keys may take; the oldest go first |
