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

A topic keeps its events while something in the engine reads it (the interface, a tool, a
subscription made with the command `event.subscribe`, or a subscription to its resource, see
below). A read alone (`resources/read`) subscribes to nothing: the resource of a topic nobody
reads stays empty. Once you subscribe to its resource, the topic keeps its events, with no
person to confirm anything: the server takes for it one subscription in the engine, by
`event.subscribe` on its own connection, at the first subscription that names the topic,
whatever the number of subscriptions that name it after. It gives it back, by
`event.unsubscribe`, as soon as no subscription names the topic any more (`resources/unsubscribe`,
or the end of a stream), and when the server ends, its connection broken or not. Over HTTP, which
subscribes to nothing, the server takes none.

That subscription in the engine counts as any other: it takes a place of
`event.max_subscriptions` in its topic, and one of `event.max_source_subscriptions` of the
connection of the server (16 at the defaults: one per topic followed, beside the subscriptions
you make with `event.subscribe`). When the engine has no place left, your subscription is
refused with `-32602`, whose `data` names the code `command.limit_exceeded`, the setting of the
engine that refused it and its value, as for a bound of the server (see "Settings" below); a
subscription refused takes nothing. When the engine refuses for a while (it is busy), your
subscription is accepted, and the server asks the engine again at its next read that watches.
When the catalogue of the host changes (a module reloaded), the engine has a new registry,
without the subscriptions of the one before: the server takes the topics still followed again,
at its next read that watches. The subscriptions the server holds for your resources are not
yours to end with the tool `event.unsubscribe`: their numbers answer `command.not_found`, as
any number your connection did not open.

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

## Following a topic with the tools

The resources tell you when a topic changes. You can also follow a topic with the tools, as
with any command, and read it when you choose, without notifications. Call `event.subscribe`
(directly, or through `command.call` in the mode `search`), keep the number it gives, and read
from where you stopped with `event.read` and that number; or read the topics after the last
number you saw, and wait for the next event with `wait_ms`:

```json
{"jsonrpc": "2.0", "id": 7, "method": "tools/call",
 "params": {"name": "event.subscribe", "arguments": {"topics": ["job.finished"]}}}
{"jsonrpc": "2.0", "id": 8, "method": "tools/call",
 "params": {"name": "event.read", "arguments": {"subscription": 1}}}
{"jsonrpc": "2.0", "id": 9, "method": "tools/call",
 "params": {"name": "event.read", "arguments": {"topics": ["job.finished"], "after": 0, "wait_ms": 10000}}}
```

`event.subscribe` and `event.unsubscribe` are commands of observation: the default grants of MCP
are enough, and no person confirms them. A subscription changes nothing in what you make with
the engine, but it is not a plain read: the tools say so to your client (`readOnlyHint` false;
each `event.subscribe` opens one more subscription; `event.unsubscribe` ends only what your
connection opened, and is not destructive).
A subscription belongs to the connection of the server to the engine. It lasts until
`event.unsubscribe`, or until that connection ends, which is when the server ends. Over HTTP,
the clients of one server share its connection, and so its subscriptions. A read by the number of
a subscription answers at once; a read of topics with `wait_ms` is answered as soon as an event
comes, at the latest after `wait_ms` (at most `event.read_wait_max_ms`), whether or not anyone
subscribed to them. An event nobody reads is not kept: subscribe first when none may be lost
between two reads. The number of a
subscription that ended, or of another connection, answers `command.not_found`.

A subscription names one topic at least (`topics: []` is refused `command.invalid_arguments`); a
topic named twice counts once. Each subscription takes a place of `event.max_subscriptions` in
each of its topics, and one connection holds `event.max_source_subscriptions` subscriptions at
most: by default `event.max_subscriptions` divided by `event.source_subscriptions_divisor` (4,
a quarter), at least one (16 at the defaults), so a project that lowers
`event.max_subscriptions` alone lowers it too. One more is refused `command.limit_exceeded`,
which says how many the connection holds and the most allowed. It is at
most `event.max_subscriptions`, checked by `event.*`: a value written above is refused; at
equality, one connection alone may take every place of a topic. Call `event.unsubscribe` when
you are done.

## How the server watches

The server reads the events through the host with `event.read`, a command of observation, on
a thread of its own: an event published by the engine never waits for the server nor for your
client, and a topic nobody subscribed to costs nothing; one you subscribed to costs the engine
what any subscription costs, a record of fixed size kept at each event. One read watches every open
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

Each track where commands are played has its local player 0 from its opening, the main track
included, and every source is bound to that player by default: a game action you call plays as
player 0 of the track it aims at, unless the source is bound to another player.

A change of players that the engine dates for a group of tracks (`play.player.add`,
`play.player.remove` in a session whose worlds play in step) first answers `pending`, and its
real answer comes once the change applies, at its step. The host that serves MCP does not hand
you that first `pending`: it holds the call until its real answer, for `job.wait_max_ms` at
most. If that time runs out first, you get the `pending`, without the mark that says an answer
follows; ask the call's state again later. A call cancelled while it is held leaves at once,
with no answer. A call cancelled while it still waits for the step that runs it keeps its place
among the calls served at once until the engine answers it, then leaves, with no answer.

You see this only once the changes of players dated for a group are plugged into the loop of
the engine; until then, a change of players answers at its step, as any other call.

If the connection breaks on an error of its input, the answers already queued are still
written, each line whole; if its output fails, they are dropped. Either way, the calls still in
flight are cancelled; a job is cancelled only for a call you had cancelled yourself; and the
subscriptions the server held in the engine for your resources are given back.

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

The host keeps `command.request_keys_kept` keys (256 by default; their bounds are in
[The entry point of a host](link.md)), the oldest answers forgotten first, never a call still in
flight. With every place taken by calls in flight, a new key is refused `busy`. The answers kept take at most `command.request_keys_bytes` (16 MiB by default);
an answer longer than that is kept as the refusal `command.answer_too_large`, which says the call
was applied: do not call it again, read its result again in parts smaller than the bytes it
says. An answer that cannot be written is kept as `command.io_failed`, which says the call ran.
At `command.request_keys_kept` 0, no key is kept, and a call again runs. Only the link and the
host that serves MCP itself follow these two settings: here they take effect at the next call
with a key; the link applies them to its sources at its next turn.

The bridge `t3dd mcp` and UTCP, which reach a host through the link, keep their keys the same
way, under the same two settings, with the same codes and the same texts (see
[The entry point of a host](link.md)).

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
`command.limit_exceeded`, the setting and its value; the same for a bound of the engine
(`event.max_subscriptions`, `event.max_source_subscriptions`). These settings, like `mcp.exposure`,
`mcp.pinned`, `mcp.domains`, `mcp.list_page_size`, `mcp.list_ttl_ms` and `mcp.text_mirror`,
take effect while the session stays open. A new value of `mcp.exposure`, `mcp.pinned`,
`mcp.domains` or `mcp.list_page_size` makes a new list of tools: it is told changed
(`notifications/tools/list_changed`, as above), and a cursor of the list before is refused
(`-32602`): list again from the start. A new `mcp.list_page_size` makes a new list of resources
too; the other three leave it as it was, its cursors still good.
