# Following the engine from an AI agent (MCP resources)

An AI agent connected to the engine over MCP (`t3dd mcp`, or a host that serves MCP on its own
standard input and output) reaches every command as a tool. It can also **follow what happens
in the engine** without asking again and again: each topic of events is a resource the agent
lists, reads, and subscribes to; the server tells the agent when the resource changed, and the
agent reads it again.

Both revisions of MCP are served, `2026-07-28` and `2025-11-25`, by both servers (the one on
`rmcp` and the minimal one of the engine), with the same messages.

## The resources

Each topic of events is the resource `t3dd://events/<topic>`, for example
`t3dd://events/job.finished`.

- `resources/list` gives every topic, in the order of their names, by pages of
  `mcp.list_page_size`, with the name, the one-line summary and the type
  `application/json`.
- `resources/read` gives one page of `event.read` of that topic, as JSON text: its events
  (`seq`, `topic`, `track`, `tick`, `payload`), the number `last` to read after next time, and
  its gaps. `t3dd://events/<topic>?after=<number>` reads the events after that number.
- `resources/templates/list` answers an empty list: every topic is a resource of its own.

A topic keeps its events while something in the engine reads it (the interface, a tool, or a
subscription made with the command `event.subscribe`). A topic nobody reads keeps nothing:
its resource stays empty, and never changes.

A resource that is not a topic is refused with `-32602` at `2026-07-28` and `-32002` at
`2025-11-25`; the server never answers it with empty contents.

At `2026-07-28`, every result carries `resultType`, `ttlMs` and `cacheScope`: the lists last
`mcp.list_ttl_ms`, a read of a topic `mcp.event_read_ttl_ms` (0 by default: a page of events is
not worth keeping, the topic changes at each event). At `2025-11-25`, none of the three.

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
2. `notifications/resources/updated` with the `uri` of the resource, when its topic had events.
   It carries the resource alone: read it again with `resources/read`.
3. `notifications/resources/list_changed` (only if you asked `resourcesListChanged`) and
   `notifications/tools/list_changed` (only if you asked `toolsListChanged`), when the
   catalogue of the host changed.

The server sends nothing you did not ask for.

**One notification waits per subscription and per topic.** Once a topic was told to a
subscription, it is not told again until you read its resource: a topic that publishes a
thousand times between two of your reads gives you one notification, and the server does not
even read its events meanwhile. After your read, the next event after what you read is told.

To end a subscription, send `notifications/cancelled` with the identifier of the
`subscriptions/listen` request: nothing of it is kept, and it gets no answer. When the server
closes (the end of its input), each open subscription is answered with a result
`{"resultType": "complete"}` carrying its identifier. After a reconnection, listen again: the
server keeps nothing.

Over HTTP, which this server serves one exchange at a time, `subscriptions/listen` is refused
(`-32601`): the resources are listed and read only.

## Subscribing at 2025-11-25

After `initialize`, `resources/subscribe` with the `uri` subscribes to one resource, and
`resources/unsubscribe` ends that subscription; both answer `{}`. Subscribing twice to the same
resource changes nothing. The notification `notifications/resources/updated` carries the `uri`
alone, with the same rule: one waits per resource until you read it.

## How the server watches

The server reads the events through the host with `event.read`, a command of observation, on
a thread of its own: an event published by the engine never waits for the server nor for your
client, and a topic nobody subscribed to costs nothing. One read watches every open
subscription; it waits in the host up to `mcp.event_watch_ms`, and is made again at its end.
A subscription opened, or a resource read, while that read waits is watched from its end.

A host that cannot keep a read waiting (it answers `pending` at once) is read at each of your
requests instead: you are told at your next request.

A change of the list of resources or tools is told while a read watches a topic, or at your
next request.

## Settings

| Setting | Default | What it does |
|---------|---------|--------------|
| `mcp.event_read_ttl_ms` | 0 | how long a read of a topic stays fresh (`ttlMs`) |
| `mcp.event_watch_ms` | 1000 | how long one read that watches waits for an event |
| `mcp.open_subscriptions` | 16 | the subscriptions a connection holds open at once; one more is refused |
| `mcp.subscription_uris` | 64 | the resources one subscription names; more are refused |

A refusal past a bound is the error `-32602`, whose `data` names the code
`command.limit_exceeded`, the setting and its value. These settings, like `mcp.exposure`,
`mcp.pinned`, `mcp.domains`, `mcp.list_page_size`, `mcp.list_ttl_ms` and `mcp.text_mirror`,
take effect while the session stays open. A new value of the first four makes a new list of
tools: the next request tells it changed (`notifications/tools/list_changed`), and a cursor of
the list before is refused (`-32602`): list again from the start.
