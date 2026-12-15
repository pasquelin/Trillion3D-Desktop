//! The events of the engine offered as resources (docs/design/commandes.md §3.7.3, §3.12.2,
//! amendment 32 point 18, amendment 37 points 1 to 3): each topic is a resource
//! `t3dd://events/<topic>`, listed, read (its newest events, or those after a number), and
//! subscribed to, by `subscriptions/listen` at the revision `2026-07-28` or by
//! `resources/subscribe` at `2025-11-25`; a subscriber is told `notifications/resources/updated`
//! when its resource has something new, and reads it again. What both servers share, written
//! once: the table of the open subscriptions, what to watch and when, and the messages they are
//! told.
//!
//! - **A publication pays nothing here.** The server reads the events through the host, by
//!   `event.read`, a command of observation, on a thread of its own: a publication of the
//!   engine never waits for this server nor for its client.
//! - **A subscription starts at the level of its topics**, and is told only what is new: an
//!   event published after the highest of what it was told and of what its client read.
//! - **One notification waiting per subscription and topic.** Once told, the topic of a
//!   subscription leaves the watch until its client reads the resource: a topic that publishes a
//!   thousand times between two reads is told once, and its events are not even read meanwhile.
//! - **One read watches every subscription**: the topics not told yet, after the least number
//!   each knows. After a read that brought nothing, the next one waits for `mcp.event_watch_ms`
//!   from the start of that one ([`WatchPace`]), whatever the host does: a host that waits
//!   itself leaves nothing to wait, one that answers at once is read once a period, never in a
//!   loop; a subscription opened, a resource read or the end of the server wakes it. A host
//!   that answers a wait `pending` (it holds none) is read without one, until a read brings
//!   events: one call of the host a period, and the agent told within a period.
//! - **What a read costs.** Its arguments and the page it gives are made anew at each read
//!   (a text of a few topics, the page parsed): once a period, or once an event, never once a
//!   publication; at rest, one call of the host a period and a connection that has a
//!   subscription, none without.
//! - **The acknowledgment of a stream is its first message**: nothing is told to a stream, a
//!   topic nor a list, before it is written.
//! - **Nothing kept of a closed subscription.**
//! - **One subscription of the engine a topic followed** (amendment 36 point 2): a topic nothing
//!   reads in the engine keeps nothing, so the server takes, by `event.subscribe`, one
//!   subscription of the engine for each topic its clients follow, at the first subscription
//!   that names it (with the first read of that subscription, so that a bound of the engine
//!   refuses the subscription of the client), and gives it back, by `event.unsubscribe`, once no
//!   subscription of a client names it any more, nor any opening whose first read is out, and at
//!   its end. Its count is never kept apart: the subscriptions open and the openings are the
//!   truth, looked at when one ends, so it never drifts. A subscription of the engine belongs to
//!   the registry of its generation: a new one (a hot reload) took it away, and the read that
//!   watches takes the topics still followed again. The takes and the gives go out of the
//!   reading loop and of any lock, as every call of the host; the reads of events stay those of
//!   `event.read`, and a publication pays nothing more.

use std::sync::{Condvar, Mutex, PoisonError};
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use t3dd_base::ErrorCode;
use t3dd_command::{EVENT_READ, EVENT_SUBSCRIBE, codes};
use t3dd_settings::SettingRef;

use crate::host::{HostCall, McpHost};
use crate::server::{INVALID_PARAMS, META_SERVER_INFO, RpcError, server_info};
use crate::settings::{McpSettings, name_of};

/// The start of the resource of a topic of events: `t3dd://events/<topic>`.
pub(crate) const EVENTS_URI: &str = "t3dd://events/";
/// What a resource of a topic adds to be read after a number: `?after=<number>`.
const AFTER_QUERY: &str = "?after=";
/// The type of the text of the resource of a topic: the page of `event.read`, as JSON. The
/// `mimeType` of an MCP resource, not the media type of a route of the commands
/// (`t3dd_command::JSON_MEDIA_TYPE`): the two may part.
pub(crate) const EVENTS_MIME_TYPE: &str = "application/json";
/// The key of the `_meta` of a message of a stream that names its subscription.
const META_SUBSCRIPTION_ID: &str = "io.modelcontextprotocol/subscriptionId";

/// Fixed (structure): the number of the call of a subscription opened at its request (one that
/// names no topic: nothing to read first), which no call in flight takes, those being numbered
/// from one; its acknowledgment is handed to the writer with the answers of that request.
pub(crate) const OPENED_NOW: u64 = 0;

/// Fixed (structure): the events the first read of a subscription asks: the newest one of its
/// topics says their level, where the subscription starts.
const LEVEL_READ_LIMIT: u32 = 1;

/// The resource of the topic `topic`.
pub(crate) fn uri_of(topic: &str) -> String {
    format!("{EVENTS_URI}{topic}")
}

/// The topic `uri` names, and the number it reads after (`?after=<number>`), when it is the
/// resource of a topic, or one of its pages.
pub(crate) fn topic_of(uri: &str) -> Option<(&str, Option<u64>)> {
    let rest = uri.strip_prefix(EVENTS_URI)?;
    let (topic, after) = match rest.split_once(AFTER_QUERY) {
        Some((topic, after)) => (topic, Some(after.parse().ok()?)),
        None => (rest, None),
    };
    (!topic.is_empty() && !topic.contains(['?', '#', '/'])).then_some((topic, after))
}

/// The arguments of the read of the resource of `topic`: its newest events, or, after a
/// number (`?after=`), the events after it.
pub(crate) fn read_args(topic: &str, after: Option<u64>) -> String {
    match after {
        None => json!({"topics": [topic], "newest": true}),
        Some(after) => json!({"topics": [topic], "after": after}),
    }
    .to_string()
}

/// The refusal of what would pass the bound `setting`, at `limit`.
pub(crate) fn past_bound(setting: SettingRef, limit: u32) -> RpcError {
    let name = name_of(setting);
    bound_refused(
        format!("past {name}, {limit}: close a subscription first, or name fewer resources"),
        &Value::from(name),
        &Value::from(limit),
    )
}

/// The refusal `-32602` of what would pass a bound, said by `message`: the bound `setting` and
/// its value `limit` in its data, whoever holds the bound (this server, or the engine).
fn bound_refused(message: impl Into<String>, setting: &Value, limit: &Value) -> RpcError {
    let mut error = RpcError::new(INVALID_PARAMS, message);
    error.data = Some(
        json!({"code": codes::LIMIT_EXCEEDED.as_str(), "setting": setting,
                             "limit": limit}),
    );
    error
}

/// The number of an event `value` gives: an envelope writes one that may pass what a number of
/// JSON keeps exactly as a text, and one bounded below it as a number.
pub(crate) fn number_of(value: &Value) -> Option<u64> {
    value
        .as_u64()
        .or_else(|| value.as_str().and_then(|text| text.parse().ok()))
}

/// Whether `count` items go beyond a bound of value `limit`.
pub(crate) fn beyond(count: usize, limit: u32) -> bool {
    u32::try_from(count).map_or(true, |count| count > limit)
}

/// Takes one subscription of the engine for each of `topics`, by `event.subscribe`, through
/// `host`, in order, until the engine refuses one at a bound: for each, its topic, the
/// generation of the registry (read once it answered) and the envelope. Kept as JSON, as every
/// answer of the host: the server reads it under its own state ([`Subscriptions::adopt`]).
pub(crate) fn take_in(host: &dyn McpHost, topics: &[Box<str>]) -> Vec<Value> {
    let mut taken = Vec::with_capacity(topics.len());
    for topic in topics {
        let args = json!({"topics": [&**topic]}).to_string();
        let envelope = host.call_value(&HostCall::new(EVENT_SUBSCRIBE, &args));
        let generation = host.generation();
        // Past a bound of the engine the subscription of the client is refused whole: the
        // topics after are not taken, and what it took is given back.
        let refused = at_engine_bound(&envelope);
        taken.push(json!({"topic": &**topic, "generation": generation, "envelope": envelope}));
        if refused {
            break;
        }
    }
    taken
}

/// The refusal of a subscription of a client the engine refused at one of its bounds
/// (`event.max_subscriptions` the places of a topic, `event.max_source_subscriptions` those of
/// the connection), when `envelope`, an answer of `event.subscribe`, is one: `-32602`, the code
/// of the engine, the setting it names and its value, as a bound of this server is refused.
fn past_engine_bound(envelope: &Value) -> Option<RpcError> {
    if !at_engine_bound(envelope) {
        return None;
    }
    let error = &envelope["error"];
    Some(bound_refused(
        error["message"]
            .as_str()
            .unwrap_or("past a bound of the subscriptions of the engine"),
        &error["details"]["setting"],
        &error["details"]["most"],
    ))
}

/// Whether `envelope`, an answer of `event.subscribe`, is a refusal of the engine at a bound.
fn at_engine_bound(envelope: &Value) -> bool {
    envelope["error"]["code"] == codes::LIMIT_EXCEEDED.as_str()
}

/// A subscription of the engine to give back: its number, and the generation of the registry
/// that gave it (a registry of another generation never knew it).
#[derive(Clone, Copy, Debug)]
pub(crate) struct Give {
    pub(crate) number: u64,
    pub(crate) generation: u64,
}

/// The subscription of the engine the server holds for a topic its clients follow.
struct Held {
    topic: Box<str>,
    /// Its number in the engine; `None` when the engine declined it for good (a ring of no
    /// place, a topic or a command it does not know, a class not granted): the topic keeps what
    /// the engine keeps for others, and is not asked again until a new generation, or until no
    /// one follows it. A refusal that may pass (`command.busy`, a refusal worth retrying, no
    /// answer) and a bound are never held: the topic is asked again.
    number: Option<u64>,
    /// The generation of the registry that gave it.
    generation: u64,
    /// Named by a subscription open or an opening out, at the last look
    /// ([`Subscriptions::give_unnamed`]): a mark, so that the look allocates nothing.
    named: bool,
}

/// What a take of a topic in the engine gave ([`take_in`]).
enum Taken {
    /// A subscription of the engine, of this number.
    Held(u64),
    /// A refusal at a bound of the engine: the subscription of the client is refused.
    Bound(RpcError),
    /// A refusal for good, until a new generation.
    Declined,
    /// A refusal that may pass, or no answer: nothing held, the topic asked again.
    Passing,
}

/// Fixed (standard): the refusals of `event.subscribe` that hold until the registry changes,
/// unless the engine says them worth retrying: a ring of no place, a topic, a command or a
/// module it does not know, a class not granted to the connection. Any other refusal may pass.
const DECLINED_FOR_GOOD: [&ErrorCode; 7] = [
    &codes::UNKNOWN_COMMAND,
    &codes::MODULE_ABSENT,
    &codes::INVALID_ARGUMENTS,
    &codes::UNAVAILABLE,
    &codes::UNSUPPORTED_IN_MODE,
    &codes::PERMISSION_DENIED,
    &codes::NOT_FOUND,
];

/// What `envelope`, an answer of `event.subscribe`, gave.
fn taken_of(envelope: &Value) -> Taken {
    if envelope["status"] == "done" {
        // A host that answers no number keeps no subscription for this server: for good.
        return number_of(&envelope["result"]["subscription"]).map_or(Taken::Declined, Taken::Held);
    }
    if let Some(refused) = past_engine_bound(envelope) {
        return Taken::Bound(refused);
    }
    let error = &envelope["error"];
    let for_good = error["retryable"] != true
        && DECLINED_FOR_GOOD
            .iter()
            .any(|code| error["code"] == code.as_str());
    if for_good {
        Taken::Declined
    } else {
        Taken::Passing
    }
}

/// Which subscription a message tells.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Stream {
    /// A `subscriptions/listen` (`2026-07-28`): the identifier of its request, given back as
    /// is in each message of its stream.
    Listen(Value),
    /// The subscriptions of `resources/subscribe` (`2025-11-25`), together.
    Subscribed,
}

/// What a client asks when it opens a subscription: its resources that name a topic, and the
/// first read of their topics, which says where the subscription starts (what the topics hold
/// already is not news to it) and whether the host knows those topics.
pub(crate) struct Opening {
    pub(crate) stream: Stream,
    /// The resources asked that name a topic, as the client wrote them, each once, and their
    /// topics.
    pub(crate) uris: Vec<(String, Box<str>)>,
    /// Whether it asks `notifications/resources/list_changed`.
    pub(crate) resources_list_changed: bool,
    /// Whether it asks `notifications/tools/list_changed`.
    pub(crate) tools_list_changed: bool,
    /// Its key among the openings whose first read is out ([`Subscriptions::opening`]): its
    /// topics stay held for it until it ends.
    pub(crate) key: u64,
    /// The topics of its resources the server holds no subscription of the engine for: taken
    /// with its first read.
    pub(crate) takes: Vec<Box<str>>,
}

impl Opening {
    /// Its first call of the host: the subscriptions of the engine it takes
    /// ([`Opening::takes`], [`take_in`]), under `taken`; then, unless the engine refused one at
    /// a bound, the level of its topics ([`Opening::levels`]), under `levels`.
    pub(crate) fn read_first(&self, host: &dyn McpHost) -> Value {
        let taken = take_in(host, &self.takes);
        let refused = taken
            .last()
            .is_some_and(|last| at_engine_bound(&last["envelope"]));
        let levels = if refused {
            Value::Array(Vec::new())
        } else {
            self.levels(host)
        };
        json!({"taken": taken, "levels": levels})
    }

    /// The level of the topics of its resources, read through `host`: one newest read of all of
    /// them; when the host refuses it (a topic it does not know), one of each, to know which.
    /// Their envelopes, as one array of JSON values: one for all, or one per resource.
    fn levels(&self, host: &dyn McpHost) -> Value {
        let level = |topics: &[&str]| {
            let args = json!({"topics": topics, "newest": true, "limit": LEVEL_READ_LIMIT});
            host.call_value(&HostCall::new(EVENT_READ, &args.to_string()))
        };
        let topics: Vec<&str> = self.uris.iter().map(|(_, topic)| &**topic).collect();
        let all = level(&topics);
        if all["status"] == "done" || topics.len() == 1 {
            Value::Array(vec![all])
        } else {
            topics.iter().map(|topic| level(&[topic])).collect()
        }
    }
}

/// One topic a subscription watches.
struct Watch {
    /// The resource, as its client wrote it.
    uri: String,
    topic: Box<str>,
    /// The number of the last event known to the subscription, told or read: one after it is
    /// news.
    after: u64,
    /// Told, and not read since: no longer watched.
    told: bool,
    /// Its topic is no longer one the host knows: not watched until a new generation of the
    /// catalogue.
    vanished: bool,
    /// The call that opened it, and whether the answer of that call was written: a topic is
    /// watched only after it, so that the acknowledgment of a stream is its first message.
    opened_by: u64,
    answered: bool,
}

/// One open subscription.
struct Subscription {
    stream: Stream,
    watches: Vec<Watch>,
    resources_list_changed: bool,
    tools_list_changed: bool,
    /// A change of the list of resources, or of tools, to tell, at most one each.
    tell_resources: bool,
    tell_tools: bool,
    /// The call that opened the stream, and whether its acknowledgment was handed to the
    /// writer: no list is told to it before.
    opened_by: u64,
    acknowledged: bool,
}

/// A read that watches the topics of the open subscriptions, given to a thread out of the
/// reading loop.
pub(crate) struct WatchRead {
    /// The arguments of `event.read`, when it reads all its topics at once.
    args: String,
    /// The topics it reads.
    topics: Vec<Box<str>>,
    /// The number it reads after: the least each of its topics knows.
    after: u64,
    /// It reads each topic apart, without a wait: the host refused a read of them all, as one
    /// is no longer a topic it knows.
    apart: bool,
    /// The read before brought nothing: this one waits for its period ([`WatchPace`]).
    pub(crate) paced: bool,
    /// It asks the host to wait for an event, for its period.
    waits: bool,
    /// Its period, `mcp.event_watch_ms`.
    pub(crate) period: Duration,
    /// The numbering of the events it reads ([`Subscriptions::epoch`]).
    epoch: u64,
    /// The topics followed the server holds no subscription of the engine for, when something
    /// asked to look for them ([`Subscriptions::retake`]): taken before the read
    /// ([`WatchRead::take`]).
    takes: Vec<Box<str>>,
    /// What those takes gave ([`take_in`]), until the server keeps it.
    taken: Vec<Value>,
}

impl WatchRead {
    /// Takes, through `host`, the subscriptions of the engine of the topics followed that have
    /// none: nothing when none is to take.
    pub(crate) fn take(&mut self, host: &dyn McpHost) {
        if !self.takes.is_empty() {
            self.taken = take_in(host, &self.takes);
        }
    }

    /// Whether it took something in the engine the server has not kept yet.
    #[cfg(feature = "rmcp")]
    pub(crate) fn took(&self) -> bool {
        !self.taken.is_empty()
    }

    /// The number it reads after.
    #[cfg(test)]
    pub(crate) fn after(&self) -> u64 {
        self.after
    }

    /// Whether it reads each topic apart.
    #[cfg(test)]
    pub(crate) fn is_apart(&self) -> bool {
        self.apart
    }

    /// Makes it through `host`: one read of all its topics, its envelope; or, apart, one read
    /// of each, their envelopes as one array of JSON values, in the order of its topics.
    pub(crate) fn make(&self, host: &dyn McpHost) -> Value {
        if !self.apart {
            return host.call_value(&HostCall::new(EVENT_READ, &self.args));
        }
        self.topics
            .iter()
            .map(|topic| {
                let args = json!({"topics": [topic], "after": self.after});
                host.call_value(&HostCall::new(EVENT_READ, &args.to_string()))
            })
            .collect()
    }
}

/// When the read that watches may start: one that follows a read that brought nothing waits
/// until a period after the start of that one, unless something wakes it first (a subscription
/// opened, a resource read: the topics watched change) or the server stops. The thread that
/// makes the read waits here, never the loop that reads the messages.
#[derive(Default)]
pub(crate) struct WatchPace {
    state: Mutex<PaceState>,
    changed: Condvar,
}

/// What [`WatchPace`] keeps.
#[derive(Default)]
struct PaceState {
    /// When the last read started.
    started: Option<Instant>,
    /// Woken since the last read started.
    woken: bool,
    /// The server stops: no read more.
    stopped: bool,
}

impl WatchPace {
    /// Wakes a read that waits for its period: the topics watched changed.
    pub(crate) fn wake(&self) {
        self.state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .woken = true;
        self.changed.notify_all();
    }

    /// The server stops: a read that waits goes without calling the host, and none starts.
    pub(crate) fn stop(&self) {
        self.state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .stopped = true;
        self.changed.notify_all();
    }

    /// Before `read` starts, on the thread that makes it: waits, for a read paced, until a
    /// period after the start of the read before, a wake or the stop; then counts it started.
    /// Whether to make it: not once the server stops.
    pub(crate) fn start(&self, read: &WatchRead) -> bool {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        if read.paced
            && let Some(until) = state
                .started
                .and_then(|started| started.checked_add(read.period))
        {
            loop {
                let left = until.saturating_duration_since(Instant::now());
                if state.woken || state.stopped || left.is_zero() {
                    break;
                }
                state = self
                    .changed
                    .wait_timeout(state, left)
                    .unwrap_or_else(PoisonError::into_inner)
                    .0;
            }
        }
        state.woken = false;
        state.started = Some(Instant::now());
        !state.stopped
    }
}

/// The open subscriptions of a connection, and their watch.
pub(crate) struct Subscriptions {
    open: Vec<Subscription>,
    /// A read that watches is out of the loop.
    watching: bool,
    /// The last read that watched brought something: the next one goes at once.
    brought: bool,
    /// The next read asks the host to wait: yes after a read that brought events, or that
    /// asked a wait and was answered; no after one answered `pending` (the host holds no wait),
    /// and none after one that asked none and brought nothing. The same rule at each read.
    waits: bool,
    /// The topics watched changed since the read that watches left (a subscription answered, a
    /// topic told read again): that read, waiting for its period, is woken.
    woken: bool,
    /// The host refused the last read of all the topics, one being no longer a topic it knows:
    /// the next one reads each apart, to know which.
    apart: bool,
    /// The resources of a `resources/subscribe` whose first read is out, each with whether a
    /// `resources/unsubscribe` of it came meanwhile: that subscription is then not opened.
    subscribing: Vec<(String, bool)>,
    /// The numbering of the events the watches hold, one more at each new generation: a read
    /// prepared under another one moves no watch.
    epoch: u64,
    /// The subscriptions the server holds in the engine, one a topic followed.
    held: Vec<Held>,
    /// The highest generation of the registry seen: a subscription of the engine of an older
    /// one went with its registry.
    generation: u64,
    /// The openings whose first read is out, by their key, with their topics: held for them.
    openings: Vec<(u64, Vec<Box<str>>)>,
    /// The key of the last opening.
    last_opening: u64,
    /// The next read that watches looks, once, for the topics followed that hold no
    /// subscription of the engine, and takes them first. Raised by its three causes: a new
    /// generation (or a take of a registry gone), a take that did not hold (a refusal that may
    /// pass, a bound, a call of the host that panicked or was not made), an opening that ended
    /// with a topic unheld.
    retake: bool,
    /// The subscriptions of the engine to give back, out of the loop and of any lock.
    gives: Vec<Give>,
}

impl Default for Subscriptions {
    fn default() -> Self {
        Self {
            open: Vec::new(),
            watching: false,
            // The first read goes at once, and asks a wait.
            brought: true,
            waits: true,
            woken: false,
            apart: false,
            subscribing: Vec::new(),
            epoch: 0,
            held: Vec::new(),
            generation: 0,
            openings: Vec::new(),
            last_opening: 0,
            retake: false,
            gives: Vec::new(),
        }
    }
}

impl Subscriptions {
    /// How many subscriptions are open.
    pub(crate) fn len(&self) -> usize {
        self.open.len()
    }

    /// Whether a read that watches is out of the loop.
    pub(crate) fn watching(&self) -> bool {
        self.watching
    }

    /// The numbering of the events the watches hold: a read carries the one of its
    /// preparation, and, should it have changed when its answer comes, moves no watch.
    pub(crate) fn epoch(&self) -> u64 {
        self.epoch
    }

    /// Whether the topics watched changed since this was last asked: a read that waits for its
    /// period is to be woken.
    pub(crate) fn take_woken(&mut self) -> bool {
        std::mem::take(&mut self.woken)
    }

    /// Every topic watched, of every subscription.
    fn watches(&self) -> impl Iterator<Item = &Watch> {
        self.open
            .iter()
            .flat_map(|subscription| &subscription.watches)
    }

    /// Every topic watched, of every subscription, to change.
    fn watches_mut(&mut self) -> impl Iterator<Item = &mut Watch> {
        self.open
            .iter_mut()
            .flat_map(|subscription| &mut subscription.watches)
    }

    /// The rank of the subscriptions of `resources/subscribe`, when one is open.
    fn subscribed_rank(&self) -> Option<usize> {
        self.open
            .iter()
            .position(|subscription| subscription.stream == Stream::Subscribed)
    }

    /// Whether `uri` is one of the subscriptions of `resources/subscribe`: a second
    /// subscription to it changes nothing.
    pub(crate) fn has_subscribed(&self, uri: &str) -> bool {
        self.subscribed_rank()
            .is_some_and(|rank| self.open[rank].watches.iter().any(|watch| watch.uri == uri))
    }

    /// Opens what `opening` asks, by the call `number`, the first read of its topics having
    /// said their level (`levels`, in the order of its resources, or one for all; `None` for a
    /// topic the host does not know, or did not read: that resource is not accepted). The
    /// acknowledgment of a stream, which names what it accepted, or `None` for
    /// `resources/subscribe`. Refused past `mcp.open_subscriptions` or `mcp.subscription_uris`.
    pub(crate) fn open(
        &mut self,
        opening: &Opening,
        number: u64,
        levels: &[Option<u64>],
        settings: &McpSettings,
    ) -> Result<Option<Vec<u8>>, RpcError> {
        let level_of = |rank: usize| {
            if levels.len() == opening.uris.len() {
                levels.get(rank).copied().flatten()
            } else {
                levels.first().copied().flatten()
            }
        };
        let accepted: Vec<(&str, &str, u64)> = opening
            .uris
            .iter()
            .enumerate()
            .filter_map(|(rank, (uri, topic))| Some((uri.as_str(), &**topic, level_of(rank)?)))
            .collect();
        let open_bound = settings.open_subscriptions();
        let uris_bound = settings.subscription_uris();
        match &opening.stream {
            Stream::Listen(id) => {
                if beyond(self.open.len() + 1, open_bound) {
                    return Err(past_bound(McpSettings::OPEN_SUBSCRIPTIONS, open_bound));
                }
                let watches = accepted
                    .iter()
                    .map(|(uri, topic, level)| watch(uri, topic, *level, number))
                    .collect();
                self.open
                    .push(Subscription::opened(opening, watches, number));
                Ok(Some(acknowledged(id, opening, &accepted)))
            }
            Stream::Subscribed => {
                let Some(&(uri, topic, level)) = accepted.first() else {
                    return Ok(None);
                };
                if self.has_subscribed(uri) {
                    return Ok(None);
                }
                let rank = self.subscribed_rank();
                let held = rank.map_or(0, |rank| self.open[rank].watches.len());
                if beyond(held + 1, uris_bound) {
                    return Err(past_bound(McpSettings::SUBSCRIPTION_URIS, uris_bound));
                }
                let watch = watch(uri, topic, level, number);
                match rank {
                    Some(rank) => self.open[rank].watches.push(watch),
                    None => {
                        if beyond(self.open.len() + 1, open_bound) {
                            return Err(past_bound(McpSettings::OPEN_SUBSCRIPTIONS, open_bound));
                        }
                        self.open
                            .push(Subscription::opened(opening, vec![watch], number));
                    }
                }
                Ok(None)
            }
        }
    }

    /// The answer of the call `number`, which opened subscriptions, is handed to the writer: its
    /// topics are watched from now on, and its stream is told the changes of a list.
    pub(crate) fn answered(&mut self, number: u64) {
        for subscription in &mut self.open {
            subscription.acknowledged |= subscription.opened_by == number;
            for watch in &mut subscription.watches {
                if !watch.answered && watch.opened_by == number {
                    watch.answered = true;
                    self.woken = true;
                }
            }
        }
    }

    /// Ends the stream of the request `id`, the most recent of that identifier, when one is
    /// open: nothing of it is kept, and no answer is written (its client cancelled it).
    pub(crate) fn end(&mut self, id: &Value) -> bool {
        match self.open.iter().rposition(
            |subscription| matches!(&subscription.stream, Stream::Listen(open) if open == id),
        ) {
            Some(rank) => {
                self.open.remove(rank);
                self.give_unnamed();
                true
            }
            None => false,
        }
    }

    /// The first read of a `resources/subscribe` of `uri` is out.
    pub(crate) fn subscribing(&mut self, uri: &str) {
        self.subscribing.push((uri.to_owned(), false));
    }

    /// The first read of a `resources/subscribe` of `uri` ended, however it ended: whether a
    /// `resources/unsubscribe` of it came meanwhile, and the subscription is not to open.
    pub(crate) fn withdrawn(&mut self, uri: &str) -> bool {
        self.subscribing
            .iter()
            .position(|(subscribing, _)| subscribing == uri)
            .is_some_and(|rank| self.subscribing.swap_remove(rank).1)
    }

    /// Ends the subscription of `resources/subscribe` to `uri`, and withdraws one whose first
    /// read is out; nothing is kept of the last.
    pub(crate) fn unsubscribe(&mut self, uri: &str) {
        for (subscribing, withdrawn) in &mut self.subscribing {
            *withdrawn |= subscribing == uri;
        }
        if let Some(rank) = self.subscribed_rank() {
            let watches = &mut self.open[rank].watches;
            watches.retain(|watch| watch.uri != uri);
            if watches.is_empty() {
                self.open.remove(rank);
            }
        }
        self.give_unnamed();
    }

    /// The server closes: each stream is answered `complete` (the end its client reads), and
    /// nothing of any subscription is kept; every subscription of the engine is to give back,
    /// and one an opening still out takes is given back when it comes.
    pub(crate) fn close(&mut self, out: &mut Vec<Vec<u8>>) {
        for subscription in self.open.drain(..) {
            if let Stream::Listen(id) = &subscription.stream {
                out.push(completed(id));
            }
        }
        self.openings.clear();
        self.give_unnamed();
    }

    /// Whether the server holds a subscription of the engine for `topic` (or the engine
    /// declined it for good).
    fn holds(&self, topic: &str) -> bool {
        held_rank(&self.held, topic).is_ok()
    }

    /// Holds the subscription `number` of the engine (`None`: a refusal held for good) of the
    /// registry `generation` for `topic`: a subscription taken replaces a refusal held, and one
    /// for a topic held already (two openings took it together) is given back.
    fn hold(&mut self, topic: &str, number: Option<u64>, generation: u64) {
        let rank = match held_rank(&self.held, topic) {
            Ok(rank) => rank,
            Err(rank) => return self.held.insert(rank, held_of(topic, number, generation)),
        };
        let Some(number) = number else { return };
        let held = &mut self.held[rank];
        if held.number.is_some() {
            self.gives.push(Give { number, generation });
        } else {
            held.number = Some(number);
            held.generation = generation;
        }
    }

    /// Whether `number` is a subscription of the engine the server holds for its clients, in the
    /// registry of `generation`, the host's now (the generation the server knows may lag behind
    /// it): an agent's own `event.unsubscribe` of it is answered as of a number unknown to its
    /// connection, never given back from under the server.
    pub(crate) fn holds_number(&self, number: u64, generation: u64) -> bool {
        self.held
            .iter()
            .any(|held| held.number == Some(number) && held.generation == generation)
    }

    /// An opening of the resources `uris` starts its first read: their topics stay held while
    /// it is out. Its key, and the topics the server holds no subscription of the engine for,
    /// to take with that read.
    pub(crate) fn opening(&mut self, uris: &[(String, Box<str>)]) -> (u64, Vec<Box<str>>) {
        let takes = self.unheld(uris.iter().map(|(_, topic)| topic));
        self.last_opening += 1;
        let topics = uris.iter().map(|(_, topic)| topic.clone()).collect();
        self.openings.push((self.last_opening, topics));
        (self.last_opening, takes)
    }

    /// The topics of `topics`, once each, the server holds no subscription of the engine for:
    /// those to take. Nothing allocated when it holds them all.
    fn unheld<'a>(&self, topics: impl Iterator<Item = &'a Box<str>>) -> Vec<Box<str>> {
        let mut takes: Vec<Box<str>> = Vec::new();
        for topic in topics {
            if !self.holds(topic) && !takes.contains(topic) {
                takes.push(topic.clone());
            }
        }
        takes
    }

    /// The opening `key` ended, however it ended (opened, refused, cancelled, failed): its
    /// topics are no longer held for it. One of them its subscriptions now follow without a
    /// subscription of the engine (a new generation took it while the opening was out, or the
    /// engine refused it for a while) is taken again by the next read that watches: looked for
    /// here, once, never at each read.
    pub(crate) fn opened(&mut self, key: u64) {
        if let Some(rank) = self.openings.iter().position(|(open, _)| *open == key) {
            let (_, topics) = self.openings.swap_remove(rank);
            self.retake |= topics.iter().any(|topic| !self.holds(topic));
        }
        self.give_unnamed();
    }

    /// Keeps what the takes `taken` brought ([`take_in`]), whatever becomes of what asked them:
    /// a subscription of the engine for a topic held already (two openings took it together)
    /// is given back, and takes the place of a refusal held for good; one of a registry gone is
    /// not kept, nor is a refusal that may pass, its topic taken again by the next read that
    /// watches. The refusal of the engine at a bound, when one came in the registry the server
    /// knows, for the subscription of the client that asked it.
    pub(crate) fn adopt(&mut self, taken: &[Value]) -> Option<RpcError> {
        let mut refused = None;
        for take in taken {
            let (Some(topic), Some(generation)) =
                (take["topic"].as_str(), take["generation"].as_u64())
            else {
                continue;
            };
            self.seen(generation);
            if generation < self.generation {
                // Of a registry gone: its topic, followed, is taken again by the next read that
                // watches, and its refusal refuses no one.
                self.retake = true;
                continue;
            }
            match taken_of(&take["envelope"]) {
                Taken::Held(number) => self.hold(topic, Some(number), generation),
                Taken::Declined => self.hold(topic, None, generation),
                Taken::Bound(error) => {
                    // Never held: followed (a read that watches met it), it is asked again.
                    self.retake = true;
                    refused.get_or_insert(error);
                }
                Taken::Passing => self.retake = true,
            }
        }
        refused
    }

    /// The registry of `generation` is the host's: a subscription of the engine of an older one
    /// went with its registry, and is no longer held (nor given back); the topics still
    /// followed are taken again by the next read that watches.
    pub(crate) fn seen(&mut self, generation: u64) {
        if generation > self.generation {
            self.generation = generation;
            self.held.retain(|held| held.generation >= generation);
            self.retake = true;
        }
    }

    /// Gives back each subscription of the engine no subscription open, nor any opening whose
    /// first read is out, names any more: each topic named is marked once, by a search among the
    /// subscriptions held, in their order; nothing allocated.
    fn give_unnamed(&mut self) {
        if self.held.is_empty() {
            return;
        }
        for held in &mut self.held {
            held.named = false;
        }
        let Self {
            open,
            openings,
            held,
            gives,
            ..
        } = self;
        let named = open
            .iter()
            .flat_map(|subscription| subscription.watches.iter().map(|watch| &watch.topic))
            .chain(openings.iter().flat_map(|(_, topics)| topics.iter()));
        for topic in named {
            if let Ok(rank) = held_rank(held, topic) {
                held[rank].named = true;
            }
        }
        held.retain(|held| {
            if !held.named
                && let Some(number) = held.number
            {
                gives.push(Give {
                    number,
                    generation: held.generation,
                });
            }
            held.named
        });
    }

    /// Keeps what the takes of the read that watches, `read`, brought, once: a refusal that may
    /// pass or a bound met there refuses no one (its topic is followed already), and is asked
    /// again at a read after, as are takes that brought nothing (the host panicked, or the read
    /// was not made); what no subscription names any more (the server closed meanwhile) is
    /// given back. Once only: its takes are settled with it, so that a second pass (the server
    /// on `rmcp` settles on the thread of the read, then again as the read is watched) finds
    /// nothing to settle and raises nothing.
    pub(crate) fn settle(&mut self, read: &mut WatchRead) {
        if read.takes.is_empty() {
            return;
        }
        read.takes.clear();
        if read.taken.is_empty() {
            // Asked, and nothing came back: asked again.
            self.retake = true;
            return;
        }
        let taken = std::mem::take(&mut read.taken);
        let _no_client = self.adopt(&taken);
        self.give_unnamed();
    }

    /// The subscriptions of the engine to give back now, out of the loop and of any lock.
    pub(crate) fn take_gives(&mut self) -> Vec<Give> {
        std::mem::take(&mut self.gives)
    }

    /// The read that watches, when there is one to make: the topics of the open subscriptions
    /// answered and not told, after the least number each knows; it waits `period` in the host
    /// when it asks a wait (see `waits`), and is paced when the read before brought nothing.
    /// Nothing allocated while nothing is to watch.
    pub(crate) fn next_watch(&mut self, period: Duration) -> Option<WatchRead> {
        if self.watching {
            return None;
        }
        let mut after = u64::MAX;
        let mut topics: Vec<Box<str>> = Vec::new();
        for watch in self.watches().filter(|watch| watch.watched()) {
            after = after.min(watch.after);
            if !topics.contains(&watch.topic) {
                topics.push(watch.topic.clone());
            }
        }
        if topics.is_empty() {
            return None;
        }
        // The topics followed that hold no subscription of the engine, looked for once when one
        // of the three causes of `retake` raised it; lowered here, raised again by a take that
        // does not hold ([`Subscriptions::adopt`], [`Subscriptions::settle`]) or an opening
        // that ends with a topic unheld ([`Subscriptions::opened`]).
        let takes = if self.retake {
            self.retake = false;
            self.unheld(self.watches().map(|watch| &watch.topic))
        } else {
            Vec::new()
        };
        let wait_ms = if self.waits {
            u64::try_from(period.as_millis()).unwrap_or(u64::MAX)
        } else {
            0
        };
        self.watching = true;
        let apart = std::mem::take(&mut self.apart);
        Some(WatchRead {
            args: if apart {
                String::new()
            } else {
                json!({"topics": topics, "after": after, "wait_ms": wait_ms}).to_string()
            },
            topics,
            after,
            apart,
            paced: !self.brought,
            waits: self.waits && !apart,
            period,
            epoch: self.epoch,
            takes,
            taken: Vec::new(),
        })
    }

    /// The read that watches was lost on its way (its task failed): the next one is paced, as
    /// after a read that brought nothing.
    #[cfg(feature = "rmcp")]
    pub(crate) fn lost(&mut self) {
        self.watching = false;
        self.brought = false;
    }

    /// What the host answered to the read `read` (`None` when its call failed, or was not
    /// made): each topic of it that has news for a subscription not told yet is told to it
    /// once, in `out`; every topic of the read is then known up to the last event read, the
    /// level it was told. Only the watches the read covers are taken: one known below the
    /// number it read after is left to the next read, and a gap (events a ring let go) is news
    /// only to a watch known no further than that number. A topic the host no longer knows is
    /// no longer watched; when it refused a read of several topics, the next one reads each
    /// apart. A read that brought nothing new, `pending`, or a failure, paces the next one;
    /// after `pending`, the next one asks no wait, after something new, it asks one. A read
    /// prepared before a new generation, under the numbering before, moves no watch, and marks
    /// no topic: the next read goes at once.
    pub(crate) fn watched(
        &mut self,
        read: &mut WatchRead,
        answered: Option<&Value>,
        out: &mut Vec<Vec<u8>>,
    ) {
        self.settle(read);
        self.watching = false;
        if read.epoch != self.epoch {
            self.brought = true;
            return;
        }
        let envelopes: Vec<(Option<&str>, &Value)> = match answered.unwrap_or(&Value::Null) {
            Value::Array(envelopes) => read
                .topics
                .iter()
                .map(|topic| Some(&**topic))
                .zip(envelopes)
                .collect(),
            envelope => vec![(None, envelope)],
        };
        let (mut brought, mut done, mut pending) = (false, false, false);
        for (alone, envelope) in envelopes {
            if envelope["status"] == "done" {
                done = true;
                brought |= self.take_page(read, alone, &envelope["result"], out);
            } else if envelope["status"] == "pending" {
                pending = true;
            } else if envelope["error"]["code"] == codes::NOT_FOUND.as_str() {
                match alone {
                    Some(topic) => self.vanished(topic),
                    None if read.topics.len() > 1 => self.apart = true,
                    None => read.topics.iter().for_each(|topic| self.vanished(topic)),
                }
            }
        }
        self.brought = brought;
        if pending {
            self.waits = false;
        } else if done && !read.apart {
            self.waits = read.waits;
        }
        self.waits |= brought;
    }

    /// Takes the page `page` of the read `read`, of the topic `alone` when it read each apart:
    /// the notifications it makes, in `out`. Whether it brought something new to a watch.
    fn take_page(
        &mut self,
        read: &WatchRead,
        alone: Option<&str>,
        page: &Value,
        out: &mut Vec<Vec<u8>>,
    ) -> bool {
        let last = number_of(&page["last"]).unwrap_or_default();
        // The newest event of each topic of the page, and whether the page said a gap of it.
        let mut newest: Vec<(&str, u64, bool)> = Vec::new();
        let events = page["events"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|event| Some((event["topic"].as_str()?, number_of(&event["seq"])?, false)));
        let gaps = page["gaps"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|gap| Some((gap.as_str()?.split_once(": ")?.0, 0, true)));
        for (topic, seq, gap) in events.chain(gaps) {
            match newest.iter_mut().find(|(known, _, _)| *known == topic) {
                Some((_, newest, gapped)) => {
                    *newest = (*newest).max(seq);
                    *gapped |= gap;
                }
                None => newest.push((topic, seq, gap)),
            }
        }
        let mut brought = false;
        for subscription in &mut self.open {
            let Subscription {
                stream, watches, ..
            } = subscription;
            for watch in watches.iter_mut().filter(|watch| {
                watch.watched()
                    && watch.after >= read.after
                    && alone.is_none_or(|alone| *watch.topic == *alone)
                    && read.topics.contains(&watch.topic)
            }) {
                let found = newest.iter().find(|(topic, _, _)| *topic == &*watch.topic);
                let news = found.is_some_and(|(_, seq, gap)| {
                    *seq > watch.after || (*gap && watch.after <= read.after)
                });
                if news {
                    watch.told = true;
                    out.push(updated(stream, &watch.uri));
                }
                brought |= news || last > watch.after;
                // A gap met by a read from further back may lie past a watch ahead of it: that
                // watch stays where it is, and the next read, from there, tells it.
                let ahead_of_a_gap =
                    found.is_some_and(|(_, _, gap)| *gap) && watch.after > read.after;
                if news || !ahead_of_a_gap {
                    watch.after = watch.after.max(last);
                }
            }
        }
        brought
    }

    /// The host no longer knows `topic`: its watches are no longer read, and say nothing more,
    /// until a new generation of the catalogue.
    fn vanished(&mut self, topic: &str) {
        for watch in self.watches_mut().filter(|watch| *watch.topic == *topic) {
            watch.vanished = true;
        }
    }

    /// A new generation of the catalogue: the registry of the host may be new, its events
    /// numbered from the start again. Every watch starts again from the start of the numbering
    /// (at most one notification of more), its topic watched again even if it had vanished.
    pub(crate) fn generation_changed(&mut self) {
        self.epoch = self.epoch.wrapping_add(1);
        for watch in self.watches_mut() {
            watch.after = 0;
            watch.told = false;
            watch.vanished = false;
        }
        self.apart = false;
        self.woken |= !self.open.is_empty();
    }

    /// The client read the resource of `topic` up to the event `last`: what each subscription
    /// was told of it is read, and the topic is watched again after the highest of what it was
    /// told and of that event, never from lower.
    pub(crate) fn read(&mut self, topic: &str, last: u64) {
        for watch in self
            .open
            .iter_mut()
            .flat_map(|subscription| &mut subscription.watches)
            .filter(|watch| *watch.topic == *topic)
        {
            self.woken |= watch.told;
            watch.told = false;
            watch.after = watch.after.max(last);
        }
    }

    /// The list of tools, or of resources, changed: each stream that asked it is told, once.
    pub(crate) fn lists_changed(&mut self, tools: bool, resources: bool) {
        for subscription in &mut self.open {
            subscription.tell_tools |= tools && subscription.tools_list_changed;
            subscription.tell_resources |= resources && subscription.resources_list_changed;
        }
    }

    /// Whether a change of a list waits to be told to a stream acknowledged.
    #[cfg(feature = "rmcp")]
    pub(crate) fn has_notices(&self) -> bool {
        self.open.iter().any(|open| {
            open.acknowledged
                && matches!(open.stream, Stream::Listen(_))
                && (open.tell_resources || open.tell_tools)
        })
    }

    /// The changes of a list still to tell to the streams acknowledged, in `out`: a stream whose
    /// acknowledgment is not written yet is told after it.
    pub(crate) fn take_notices(&mut self, out: &mut Vec<Vec<u8>>) {
        for subscription in self.open.iter_mut().filter(|open| open.acknowledged) {
            let Stream::Listen(id) = &subscription.stream else {
                continue;
            };
            if std::mem::take(&mut subscription.tell_resources) {
                out.push(list_changed(id, RESOURCES_LIST_CHANGED));
            }
            if std::mem::take(&mut subscription.tell_tools) {
                out.push(list_changed(id, TOOLS_LIST_CHANGED));
            }
        }
    }
}

/// The watch of `topic`, named `uri`, opened by the call `number`, from the level `level` of its
/// topic at its opening.
fn watch(uri: &str, topic: &str, level: u64, number: u64) -> Watch {
    Watch {
        uri: uri.to_owned(),
        topic: Box::from(topic),
        after: level,
        told: false,
        vanished: false,
        opened_by: number,
        answered: false,
    }
}

impl Watch {
    /// Whether the read that watches reads it: answered, not told, its topic one the host knows.
    fn watched(&self) -> bool {
        self.answered && !self.told && !self.vanished
    }
}

/// The rank of `topic` among the subscriptions of the engine `held`, kept in the order of their
/// topics: `Err` with the rank where it would go when none is for it.
fn held_rank(held: &[Held], topic: &str) -> Result<usize, usize> {
    held.binary_search_by(|held| (*held.topic).cmp(topic))
}

/// The subscription of the engine held for `topic`, of `number`, in the registry of
/// `generation`.
fn held_of(topic: &str, number: Option<u64>, generation: u64) -> Held {
    Held {
        topic: Box::from(topic),
        number,
        generation,
        named: false,
    }
}

impl Subscription {
    /// The subscription `opening` asks, of the topics `watches`, opened by the call `number`:
    /// no change of a list to tell yet, its stream not acknowledged yet.
    fn opened(opening: &Opening, watches: Vec<Watch>, number: u64) -> Self {
        Self {
            stream: opening.stream.clone(),
            watches,
            resources_list_changed: opening.resources_list_changed,
            tools_list_changed: opening.tools_list_changed,
            tell_resources: false,
            tell_tools: false,
            opened_by: number,
            acknowledged: false,
        }
    }
}

/// The notification that the list of resources changed.
pub(crate) const RESOURCES_LIST_CHANGED: &str = "notifications/resources/list_changed";
/// The notification that the list of tools changed.
pub(crate) const TOOLS_LIST_CHANGED: &str = "notifications/tools/list_changed";

/// The notification `method` that a list changed, on the connection (`2025-11-25`): made at a
/// change of a list alone, never at a request.
pub(crate) fn list_changed_line(method: &str) -> Vec<u8> {
    // One allocation: the name is of the constants above, nothing to escape.
    format!("{{\"jsonrpc\":\"2.0\",\"method\":\"{method}\"}}").into_bytes()
}

/// The `_meta` of a message of the stream `id`.
fn stream_meta(id: &Value) -> Value {
    json!({META_SUBSCRIPTION_ID: id})
}

/// The first message of the stream `id`: what it accepted of what `opening` asked, `accepted`
/// of its resources (one it names that is no topic is left out).
fn acknowledged(id: &Value, opening: &Opening, accepted: &[(&str, &str, u64)]) -> Vec<u8> {
    let mut notifications = serde_json::Map::new();
    if !accepted.is_empty() {
        let uris: Vec<&str> = accepted.iter().map(|(uri, _, _)| *uri).collect();
        notifications.insert("resourceSubscriptions".to_owned(), json!(uris));
    }
    if opening.resources_list_changed {
        notifications.insert("resourcesListChanged".to_owned(), Value::Bool(true));
    }
    if opening.tools_list_changed {
        notifications.insert("toolsListChanged".to_owned(), Value::Bool(true));
    }
    json!({"jsonrpc": "2.0", "method": "notifications/subscriptions/acknowledged",
           "params": {"notifications": notifications, "_meta": stream_meta(id)}})
    .to_string()
    .into_bytes()
}

/// The notification that `uri` changed, to `stream`: only the resource, which its client reads
/// again.
fn updated(stream: &Stream, uri: &str) -> Vec<u8> {
    let params = match stream {
        Stream::Listen(id) => json!({"uri": uri, "_meta": stream_meta(id)}),
        Stream::Subscribed => json!({"uri": uri}),
    };
    json!({"jsonrpc": "2.0", "method": "notifications/resources/updated", "params": params})
        .to_string()
        .into_bytes()
}

/// The notification `method` that a list changed, to the stream `id`.
fn list_changed(id: &Value, method: &str) -> Vec<u8> {
    json!({"jsonrpc": "2.0", "method": method, "params": {"_meta": stream_meta(id)}})
        .to_string()
        .into_bytes()
}

/// The answer that ends the stream `id`, as the server closes.
fn completed(id: &Value) -> Vec<u8> {
    let mut meta = stream_meta(id);
    meta[META_SERVER_INFO] = server_info();
    json!({"jsonrpc": "2.0", "id": id, "result": {"resultType": "complete", "_meta": meta}})
        .to_string()
        .into_bytes()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A stream of the identifier `id` that subscribes to `topics`.
    fn opening(id: u64, topics: &[&str]) -> Opening {
        Opening {
            stream: Stream::Listen(Value::from(id)),
            uris: topics
                .iter()
                .map(|topic| (uri_of(topic), Box::from(*topic)))
                .collect(),
            resources_list_changed: false,
            tools_list_changed: false,
            key: 0,
            takes: Vec::new(),
        }
    }

    /// The envelope of a page of `event.read` of the events `events` (topic, number), its last
    /// `last`.
    pub(crate) fn events_page(events: &[(&str, u64)], last: u64) -> Value {
        let events: Vec<Value> = events
            .iter()
            .map(|(topic, seq)| json!({"topic": topic, "seq": seq}))
            .collect();
        json!({"status": "done", "result": {"events": events, "last": last, "gaps": []}})
    }

    /// The arguments of `read`.
    fn args_of(read: &WatchRead) -> Result<Value, String> {
        serde_json::from_str(&read.args).map_err(|error| error.to_string())
    }

    #[test]
    fn the_resource_of_a_topic_and_its_pages() {
        assert_eq!(
            topic_of(&uri_of("job.finished")),
            Some(("job.finished", None))
        );
        assert_eq!(
            topic_of("t3dd://events/job.finished?after=42"),
            Some(("job.finished", Some(42)))
        );
        for refused in [
            "t3dd://events/",
            "t3dd://events/job.finished?after=x",
            "t3dd://events/a/b",
            "file:///job.finished",
        ] {
            assert_eq!(topic_of(refused), None, "{refused}");
        }
    }

    #[test]
    fn a_topic_told_leaves_the_watch_until_it_is_read() -> Result<(), String> {
        let settings = McpSettings::default();
        let period = Duration::from_millis(u64::from(settings.event_watch_ms()));
        let mut subscriptions = Subscriptions::default();
        let asked = opening(1, &["job.finished", "job.progress"]);
        let number = 7;
        subscriptions
            .open(&asked, number, &[Some(10)], &settings)
            .map_err(|error| error.message)?;
        // Not watched before its acknowledgment is written.
        assert!(subscriptions.next_watch(period).is_none());
        subscriptions.answered(number);
        let mut read = subscriptions.next_watch(period).ok_or("a read")?;
        assert_eq!(args_of(&read)?["after"], 10);
        assert!(!read.paced);
        // One read at a time.
        assert!(subscriptions.next_watch(period).is_none());
        let mut out = Vec::new();
        subscriptions.watched(
            &mut read,
            Some(&events_page(
                &[("job.finished", 11), ("job.finished", 12)],
                12,
            )),
            &mut out,
        );
        assert_eq!(out.len(), 1, "one notification for the topic");
        // The topic told is no longer read: the other one alone, after the last event read.
        let mut read = subscriptions.next_watch(period).ok_or("a read")?;
        assert_eq!(args_of(&read)?["topics"], json!(["job.progress"]));
        assert_eq!(args_of(&read)?["after"], 12);
        // It brought something: at once.
        assert!(!read.paced);
        subscriptions.watched(&mut read, Some(&events_page(&[], 12)), &mut out);
        // Read by the client, an older page: watched again from what it was told, nothing new.
        subscriptions.read("job.finished", 11);
        let mut read = subscriptions.next_watch(period).ok_or("a read")?;
        assert_eq!(
            args_of(&read)?["topics"],
            json!(["job.finished", "job.progress"])
        );
        assert_eq!(args_of(&read)?["after"], 12);
        // The read before brought nothing: this one waits for its period.
        assert!(read.paced);
        subscriptions.watched(
            &mut read,
            Some(&events_page(&[("job.finished", 12)], 12)),
            &mut out,
        );
        assert_eq!(out.len(), 1, "nothing new: nothing told");
        Ok(())
    }

    /// The subscriptions `topics` of one stream, answered, at `levels`.
    fn watching(topics: &[&str], levels: &[u64]) -> Result<Subscriptions, String> {
        let mut subscriptions = Subscriptions::default();
        let levels: Vec<Option<u64>> = levels.iter().copied().map(Some).collect();
        let number = 1;
        subscriptions
            .open(
                &opening(1, topics),
                number,
                &levels,
                &McpSettings::default(),
            )
            .map_err(|error| error.message)?;
        subscriptions.answered(number);
        Ok(subscriptions)
    }

    #[test]
    fn a_read_takes_only_the_watches_it_covers() -> Result<(), String> {
        let period = Duration::from_millis(u64::from(McpSettings::default().event_watch_ms()));
        // One topic known far ahead (read by its client), one behind.
        let mut subscriptions = watching(&["job.progress", "job.finished"], &[40, 10])?;
        let mut read = subscriptions.next_watch(period).ok_or("a read")?;
        assert_eq!(args_of(&read)?["after"], 10);
        // A gap of the topic known ahead is no news to it: what it lost, it had read.
        let gapped = json!({"status": "done", "result": {"events": [], "last": 10,
                                                            "gaps": ["job.progress: 3"]}});
        let mut out = Vec::new();
        subscriptions.watched(&mut read, Some(&gapped), &mut out);
        assert!(out.is_empty(), "{out:?}");
        // A gap of the topic known no further than the read is news.
        let mut read = subscriptions.next_watch(period).ok_or("a read")?;
        let gapped = json!({"status": "done", "result": {"events": [], "last": 10,
                                                            "gaps": ["job.finished: 3"]}});
        subscriptions.watched(&mut read, Some(&gapped), &mut out);
        assert_eq!(out.len(), 1, "{out:?}");
        // A watch answered while a read from further was out is left to the next read.
        let mut subscriptions = watching(&["job.finished"], &[40])?;
        let mut read = subscriptions.next_watch(period).ok_or("a read")?;
        subscriptions
            .open(
                &opening(2, &["job.finished"]),
                2,
                &[Some(5)],
                &McpSettings::default(),
            )
            .map_err(|error| error.message)?;
        subscriptions.answered(2);
        subscriptions.watched(
            &mut read,
            Some(&events_page(&[("job.finished", 41)], 41)),
            &mut out,
        );
        let read = subscriptions.next_watch(period).ok_or("a read")?;
        assert_eq!(
            args_of(&read)?["after"],
            5,
            "the later watch, from its own level"
        );
        Ok(())
    }

    #[test]
    fn a_gap_is_told_to_a_watch_ahead_of_the_read() -> Result<(), String> {
        let settings = McpSettings::default();
        let period = Duration::from_millis(u64::from(settings.event_watch_ms()));
        // Two streams of one topic: one behind, one ahead.
        let mut subscriptions = watching(&["job.finished"], &[10])?;
        subscriptions
            .open(&opening(2, &["job.finished"]), 2, &[Some(40)], &settings)
            .map_err(|error| error.message)?;
        subscriptions.answered(2);
        let mut read = subscriptions.next_watch(period).ok_or("a read")?;
        assert_eq!(args_of(&read)?["after"], 10);
        let gapped = json!({"status": "done", "result": {"events": [], "last": 50,
                                                            "gaps": ["job.finished: 3"]}});
        let mut out = Vec::new();
        subscriptions.watched(&mut read, Some(&gapped), &mut out);
        assert_eq!(out.len(), 1, "the one behind told: {out:?}");
        // The one ahead stays where it is: the next read starts from it, and tells it.
        let mut read = subscriptions.next_watch(period).ok_or("a read")?;
        assert_eq!(args_of(&read)?["after"], 40);
        subscriptions.watched(&mut read, Some(&gapped), &mut out);
        assert_eq!(out.len(), 2, "the one ahead told: {out:?}");
        Ok(())
    }

    #[test]
    fn a_vanished_topic_is_found_apart_and_back_at_a_new_generation() -> Result<(), String> {
        let period = Duration::from_millis(u64::from(McpSettings::default().event_watch_ms()));
        let mut subscriptions = watching(&["job.finished", "gone.topic"], &[0, 0])?;
        let refused = json!({"status": "failed", "error": {"code": "command.not_found"}});
        let mut out = Vec::new();
        let mut read = subscriptions.next_watch(period).ok_or("a read")?;
        subscriptions.watched(&mut read, Some(&refused), &mut out);
        // The next read reads each topic apart, to know which one the host no longer knows.
        let mut read = subscriptions.next_watch(period).ok_or("a read")?;
        assert!(read.apart);
        let apart = json!([events_page(&[("job.finished", 1)], 1), refused]);
        subscriptions.watched(&mut read, Some(&apart), &mut out);
        assert_eq!(out.len(), 1, "the other topic still told: {out:?}");
        // Read again by its client: the vanished topic alone is no longer read.
        subscriptions.read("job.finished", 1);
        let mut read = subscriptions.next_watch(period).ok_or("a read")?;
        assert!(!read.apart);
        assert_eq!(args_of(&read)?["topics"], json!(["job.finished"]));
        subscriptions.watched(&mut read, Some(&events_page(&[], 1)), &mut out);
        // A new generation: every topic watched again, from the start of the numbering.
        subscriptions.generation_changed();
        assert!(subscriptions.take_woken());
        let read = subscriptions.next_watch(period).ok_or("a read")?;
        assert_eq!(
            args_of(&read)?["topics"],
            json!(["job.finished", "gone.topic"])
        );
        assert_eq!(args_of(&read)?["after"], 0);
        Ok(())
    }

    #[test]
    fn a_host_that_holds_no_wait_is_read_without_one_in_its_period() -> Result<(), String> {
        let settings = McpSettings::default();
        let period = Duration::from_millis(u64::from(settings.event_watch_ms()));
        let mut subscriptions = Subscriptions::default();
        let number = 1;
        subscriptions
            .open(
                &opening(1, &["job.finished"]),
                number,
                &[Some(0)],
                &settings,
            )
            .map_err(|error| error.message)?;
        subscriptions.answered(number);
        let mut read = subscriptions.next_watch(period).ok_or("a read")?;
        assert_eq!(args_of(&read)?["wait_ms"], settings.event_watch_ms());
        let mut out = Vec::new();
        subscriptions.watched(&mut read, Some(&json!({"status": "pending"})), &mut out);
        // The next one asks no wait, in its period: never a loop of reads.
        let mut read = subscriptions.next_watch(period).ok_or("a read")?;
        assert_eq!(args_of(&read)?["wait_ms"], 0);
        assert!(read.paced);
        subscriptions.watched(&mut read, Some(&events_page(&[], 0)), &mut out);
        // Nothing came: one read a period, still asking none.
        let mut read = subscriptions.next_watch(period).ok_or("a read")?;
        assert_eq!(args_of(&read)?["wait_ms"], 0);
        assert!(read.paced);
        subscriptions.watched(
            &mut read,
            Some(&events_page(&[("job.finished", 1)], 1)),
            &mut out,
        );
        assert_eq!(out.len(), 1, "told");
        // The rule is the same at each read: after events, the next one asks the wait again.
        subscriptions.read("job.finished", 1);
        let read = subscriptions.next_watch(period).ok_or("a read")?;
        assert_eq!(args_of(&read)?["wait_ms"], settings.event_watch_ms());
        assert!(!read.paced);
        Ok(())
    }

    #[test]
    fn a_read_after_nothing_waits_for_its_period_unless_woken() -> Result<(), String> {
        // A period far longer than the bound of the test: a read that waits for it fails the
        // test, never holds it.
        let period = Duration::from_secs(3600);
        let bound = t3dd_base::test_support::TEST_WAIT_LIMIT;
        let pace = std::sync::Arc::new(WatchPace::default());
        // Whether a read, paced or not, starts within the bound, on a thread of its own: `None`
        // when it still waits.
        let started = |paced: bool| {
            let (tell, told) = std::sync::mpsc::channel();
            let waiting = std::sync::Arc::clone(&pace);
            std::thread::spawn(move || {
                let read = WatchRead {
                    args: String::new(),
                    topics: Vec::new(),
                    after: 0,
                    apart: false,
                    paced,
                    waits: true,
                    period,
                    epoch: 0,
                    takes: Vec::new(),
                    taken: Vec::new(),
                };
                let _gone = tell.send(waiting.start(&read));
            });
            told.recv_timeout(bound).ok()
        };
        assert_eq!(started(false), Some(true));
        // Woken (a subscription opened): the paced read goes at once.
        pace.wake();
        assert_eq!(started(true), Some(true), "a wake goes before the period");
        // Stopped: a paced read goes, without calling the host.
        pace.stop();
        assert_eq!(
            started(true),
            Some(false),
            "the stop goes before the period"
        );
        Ok(())
    }

    // The subscriptions of the engine the server holds (amendment 36 point 2, amendment 81).

    /// What a take of `topic` in the registry of `generation` gave: `envelope`.
    fn take(topic: &str, generation: u64, envelope: Value) -> Value {
        json!({"topic": topic, "generation": generation, "envelope": envelope})
    }

    /// The answer of `event.subscribe` that gives the subscription `number`.
    fn subscribed(number: u64) -> Value {
        json!({"status": "done", "result": {"subscription": number}})
    }

    /// A refusal of `event.subscribe` of `code`, worth retrying when `retryable`.
    fn refusal(code: &str, retryable: bool) -> Value {
        json!({"status": "failed", "error": {"code": code, "retryable": retryable, "details": {}}})
    }

    /// The refusal of `event.subscribe` at the bound of the places of a topic.
    fn full() -> Value {
        json!({"status": "failed", "error": {"code": "command.limit_exceeded", "retryable": false,
                "message": "full",
                "details": {"setting": "event.max_subscriptions", "most": 4}}})
    }

    /// The topics the next read that watches takes in the engine first.
    fn takes_of_next_read(subscriptions: &mut Subscriptions) -> Result<Vec<String>, String> {
        let period = Duration::from_millis(u64::from(McpSettings::default().event_watch_ms()));
        let mut read = subscriptions.next_watch(period).ok_or("a read")?;
        let takes = read.takes.iter().map(|topic| topic.to_string()).collect();
        subscriptions.watched(&mut read, Some(&events_page(&[], 0)), &mut Vec::new());
        Ok(takes)
    }

    /// A refusal that may pass (`command.busy`, worth retrying) holds nothing: the next read
    /// that watches asks again, and its subscription is held; a refusal for good (a ring of no
    /// place) is held, and not asked again. Fault posed: every refusal held for good → a busy
    /// gate leaves the topic without a subscription of the engine for ever.
    #[test]
    fn a_refusal_that_may_pass_is_asked_again() -> Result<(), String> {
        let mut subscriptions = watching(&["job.finished"], &[0])?;
        let busy = take("job.finished", 1, refusal("command.busy", true));
        assert!(subscriptions.adopt(&[busy]).is_none());
        assert!(!subscriptions.holds("job.finished"));
        assert_eq!(takes_of_next_read(&mut subscriptions)?, ["job.finished"]);
        let mut read = subscriptions.next_watch(Duration::ZERO).ok_or("a read")?;
        read.taken = vec![take("job.finished", 1, subscribed(5))];
        subscriptions.watched(&mut read, None, &mut Vec::new());
        assert!(subscriptions.holds_number(5, 1));
        assert!(takes_of_next_read(&mut subscriptions)?.is_empty());
        // For good: held without a number, not asked again.
        let mut subscriptions = watching(&["job.finished"], &[0])?;
        let declined = take("job.finished", 1, refusal("command.unavailable", false));
        assert!(subscriptions.adopt(&[declined]).is_none());
        assert!(subscriptions.holds("job.finished"));
        assert!(takes_of_next_read(&mut subscriptions)?.is_empty());
        Ok(())
    }

    /// Two openings of one topic at its last place, ended in the reverse order: the refusal at
    /// the bound is never held, and the subscription taken after it is held, not given back as
    /// a second one; a subscription taken replaces a refusal held for good. Fault posed: the
    /// refusal held first → the real subscription given back as a double, the topic keeping
    /// nothing.
    #[test]
    fn a_subscription_taken_after_a_refusal_is_held() -> Result<(), String> {
        let mut subscriptions = Subscriptions::default();
        let uris = [(uri_of("job.finished"), Box::from("job.finished"))];
        let (first, _) = subscriptions.opening(&uris);
        let (second, _) = subscriptions.opening(&uris);
        let refused = subscriptions.adopt(&[take("job.finished", 1, full())]);
        assert!(refused.is_some(), "the opening refused");
        subscriptions.opened(second);
        assert!(
            !subscriptions.holds("job.finished"),
            "a bound is never held"
        );
        assert!(
            subscriptions
                .adopt(&[take("job.finished", 1, subscribed(7))])
                .is_none()
        );
        assert!(subscriptions.holds_number(7, 1));
        assert!(subscriptions.take_gives().is_empty());
        subscriptions.opened(first);
        // Nothing names it: given back once.
        assert_eq!(subscriptions.take_gives().len(), 1);
        // A refusal for good, then a subscription of the same topic: the subscription is held.
        let mut subscriptions = watching(&["job.progress"], &[0])?;
        let declined = take("job.progress", 1, refusal("command.unavailable", false));
        subscriptions.adopt(&[declined]);
        subscriptions.adopt(&[take("job.progress", 1, subscribed(8))]);
        assert!(subscriptions.holds_number(8, 1));
        assert!(subscriptions.take_gives().is_empty());
        Ok(())
    }

    /// A take of a registry gone refuses no one, holds nothing, and its topic is taken again by
    /// the next read that watches. Fault posed: the refusal read before the generation → a
    /// subscription of a client refused by a registry that is no longer the host's.
    #[test]
    fn a_take_of_a_registry_gone_refuses_no_one() -> Result<(), String> {
        let mut subscriptions = watching(&["job.finished"], &[0])?;
        subscriptions.seen(2);
        let _first = takes_of_next_read(&mut subscriptions)?;
        assert!(
            subscriptions
                .adopt(&[take("job.finished", 1, full())])
                .is_none()
        );
        assert!(
            subscriptions
                .adopt(&[take("job.finished", 1, subscribed(3))])
                .is_none()
        );
        assert!(!subscriptions.holds("job.finished"));
        assert!(
            subscriptions.take_gives().is_empty(),
            "never given to a new registry"
        );
        assert_eq!(takes_of_next_read(&mut subscriptions)?, ["job.finished"]);
        Ok(())
    }

    /// An opening out while the host reloads: what it took belongs to the registry gone; once it
    /// ended, its topic is taken again by the next read that watches, once, and not looked for
    /// at each read after. Fault posed: the topics to take looked for while an opening is out
    /// → a search at each read; or not looked for once it ends → the topic keeps nothing.
    #[test]
    fn an_opening_out_during_a_reload_is_taken_again_once() -> Result<(), String> {
        let settings = McpSettings::default();
        let mut subscriptions = Subscriptions::default();
        let asked = opening(1, &["job.finished"]);
        let (key, takes) = subscriptions.opening(&asked.uris);
        assert_eq!(takes.len(), 1);
        subscriptions.seen(2);
        assert!(
            subscriptions
                .adopt(&[take("job.finished", 1, subscribed(3))])
                .is_none()
        );
        subscriptions
            .open(&asked, 1, &[Some(0)], &settings)
            .map_err(|error| error.message)?;
        subscriptions.answered(1);
        subscriptions.opened(key);
        let mut read = subscriptions.next_watch(Duration::ZERO).ok_or("a read")?;
        assert_eq!(read.takes.len(), 1);
        read.taken = vec![take("job.finished", 2, subscribed(9))];
        subscriptions.watched(&mut read, None, &mut Vec::new());
        assert!(subscriptions.holds_number(9, 2));
        assert!(subscriptions.take_gives().is_empty());
        assert!(!subscriptions.retake, "looked for once");
        assert!(takes_of_next_read(&mut subscriptions)?.is_empty());
        Ok(())
    }

    /// A host whose `event.subscribe` panics; any other call reads an empty page.
    struct PanicsAtTake;

    /// What [`PanicsAtTake`] does at a take.
    fn fail_the_take() -> Vec<u8> {
        panic!("the host of the test fails this take")
    }

    impl McpHost for PanicsAtTake {
        fn generation(&self) -> u64 {
            1
        }

        fn catalog(&self) -> Vec<u8> {
            br#"{"commands": []}"#.to_vec()
        }

        fn call(&self, call: &HostCall<'_>) -> Vec<u8> {
            if call.name == EVENT_SUBSCRIBE {
                return fail_the_take();
            }
            events_page(&[], 0).to_string().into_bytes()
        }
    }

    /// The server on `rmcp` settles the takes of a read that watches twice: on the thread of the
    /// read ([`Subscriptions::settle`]), then as the read is watched. After a take that held, the
    /// second pass raises nothing: the topics are looked for once, not again at the next read.
    /// Fault posed: the second pass reads the takes asked and nothing kept → `retake` raised
    /// after each take that held, a search more at the next read.
    #[test]
    fn a_take_settled_twice_on_rmcp_looks_once() -> Result<(), String> {
        let mut subscriptions = watching(&["job.finished"], &[0])?;
        subscriptions.seen(1);
        let mut read = subscriptions.next_watch(Duration::ZERO).ok_or("a read")?;
        assert_eq!(read.takes.len(), 1);
        read.taken = vec![take("job.finished", 1, subscribed(4))];
        // The two passes of the server on `rmcp`.
        subscriptions.settle(&mut read);
        subscriptions.watched(&mut read, Some(&events_page(&[], 0)), &mut Vec::new());
        assert!(subscriptions.holds_number(4, 1));
        assert!(!subscriptions.retake, "looked for once");
        Ok(())
    }

    /// A take of the read that watches whose call of the host panics brings nothing back: the
    /// topic is asked again at the next read, not left without a subscription of the engine.
    /// Fault posed: `retake` lowered before the take, raised by nothing that came back → the
    /// topic followed keeps nothing until a new generation.
    #[test]
    fn a_take_that_panics_is_asked_again() -> Result<(), String> {
        let mut subscriptions = watching(&["job.finished"], &[0])?;
        subscriptions.seen(1);
        let pace = WatchPace::default();
        let mut read = subscriptions.next_watch(Duration::ZERO).ok_or("a read")?;
        assert_eq!(read.takes.len(), 1);
        let answered = crate::server::watch(&PanicsAtTake, &pace, &mut read);
        assert!(answered.is_none(), "the panic is the failure of the read");
        subscriptions.watched(&mut read, answered.as_ref(), &mut Vec::new());
        assert!(!subscriptions.holds("job.finished"));
        assert_eq!(takes_of_next_read(&mut subscriptions)?, ["job.finished"]);
        Ok(())
    }
}
