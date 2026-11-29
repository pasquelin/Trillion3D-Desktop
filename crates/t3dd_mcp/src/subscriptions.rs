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

use std::sync::{Condvar, Mutex, PoisonError};
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use t3dd_command::codes;
use t3dd_settings::SettingRef;

use crate::host::{HostCall, McpHost};
use crate::server::{INVALID_PARAMS, META_SERVER_INFO, RpcError, server_info};
use crate::settings::{McpSettings, name_of};

/// The start of the resource of a topic of events: `t3dd://events/<topic>`.
pub(crate) const EVENTS_URI: &str = "t3dd://events/";
/// What a resource of a topic adds to be read after a number: `?after=<number>`.
const AFTER_QUERY: &str = "?after=";
/// The type of the text of the resource of a topic: the page of `event.read`, as JSON.
pub(crate) const EVENTS_MIME_TYPE: &str = "application/json";
/// The command that reads events.
pub(crate) const EVENT_READ: &str = "event.read";
/// The command that lists the topics of events.
pub(crate) const LIST_TOPICS: &str = "event.list_topics";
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
    let mut error = RpcError::new(
        INVALID_PARAMS,
        format!("past {name}, {limit}: close a subscription first, or name fewer resources"),
    );
    error.data = Some(
        json!({"code": codes::LIMIT_EXCEEDED.as_str(), "setting": name,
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
}

impl Opening {
    /// The level of the topics of its resources, read through `host`: one newest read of all of
    /// them; when the host refuses it (a topic it does not know), one of each, to know which.
    /// Their envelopes, as one array of JSON: one for all, or one per resource.
    pub(crate) fn read_first(&self, host: &dyn McpHost) -> Vec<u8> {
        let level = |topics: &[&str]| {
            let args = json!({"topics": topics, "newest": true, "limit": LEVEL_READ_LIMIT});
            host.call(&HostCall::new(EVENT_READ, &args.to_string()))
        };
        let topics: Vec<&str> = self.uris.iter().map(|(_, topic)| &**topic).collect();
        let all = level(&topics);
        let read_all = serde_json::from_slice::<Value>(&all)
            .is_ok_and(|envelope| envelope["status"] == "done");
        if read_all || topics.len() == 1 {
            envelopes_of(std::iter::once(all))
        } else {
            envelopes_of(topics.iter().map(|topic| level(&[topic])))
        }
    }
}

/// The envelopes `answers` gives, as one array of JSON, in their order.
fn envelopes_of(answers: impl Iterator<Item = Vec<u8>>) -> Vec<u8> {
    let mut answered = vec![b'['];
    for (rank, envelope) in answers.enumerate() {
        if rank > 0 {
            answered.push(b',');
        }
        answered.extend(envelope);
    }
    answered.push(b']');
    answered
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
}

impl WatchRead {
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
    /// of each, their envelopes as one array of JSON, in the order of its topics.
    pub(crate) fn make(&self, host: &dyn McpHost) -> Vec<u8> {
        if !self.apart {
            return host.call(&HostCall::new(EVENT_READ, &self.args));
        }
        envelopes_of(self.topics.iter().map(|topic| {
            let args = json!({"topics": [topic], "after": self.after});
            host.call(&HostCall::new(EVENT_READ, &args.to_string()))
        }))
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
    }

    /// The server closes: each stream is answered `complete` (the end its client reads), and
    /// nothing of any subscription is kept.
    pub(crate) fn close(&mut self, out: &mut Vec<Vec<u8>>) {
        for subscription in self.open.drain(..) {
            if let Stream::Listen(id) = &subscription.stream {
                out.push(completed(id));
            }
        }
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
        read: &WatchRead,
        answered: Option<&[u8]>,
        out: &mut Vec<Vec<u8>>,
    ) {
        self.watching = false;
        if read.epoch != self.epoch {
            self.brought = true;
            return;
        }
        let answer: Value = answered
            .and_then(|answered| serde_json::from_slice(answered).ok())
            .unwrap_or_default();
        let envelopes: Vec<(Option<&str>, &Value)> = match &answer {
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

    /// [`events_page`], as the host gives it.
    fn page(events: &[(&str, u64)], last: u64) -> Vec<u8> {
        events_page(events, last).to_string().into_bytes()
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
        let read = subscriptions.next_watch(period).ok_or("a read")?;
        assert_eq!(args_of(&read)?["after"], 10);
        assert!(!read.paced);
        // One read at a time.
        assert!(subscriptions.next_watch(period).is_none());
        let mut out = Vec::new();
        subscriptions.watched(
            &read,
            Some(&page(&[("job.finished", 11), ("job.finished", 12)], 12)),
            &mut out,
        );
        assert_eq!(out.len(), 1, "one notification for the topic");
        // The topic told is no longer read: the other one alone, after the last event read.
        let read = subscriptions.next_watch(period).ok_or("a read")?;
        assert_eq!(args_of(&read)?["topics"], json!(["job.progress"]));
        assert_eq!(args_of(&read)?["after"], 12);
        // It brought something: at once.
        assert!(!read.paced);
        subscriptions.watched(&read, Some(&page(&[], 12)), &mut out);
        // Read by the client, an older page: watched again from what it was told, nothing new.
        subscriptions.read("job.finished", 11);
        let read = subscriptions.next_watch(period).ok_or("a read")?;
        assert_eq!(
            args_of(&read)?["topics"],
            json!(["job.finished", "job.progress"])
        );
        assert_eq!(args_of(&read)?["after"], 12);
        // The read before brought nothing: this one waits for its period.
        assert!(read.paced);
        subscriptions.watched(&read, Some(&page(&[("job.finished", 12)], 12)), &mut out);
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
        let read = subscriptions.next_watch(period).ok_or("a read")?;
        assert_eq!(args_of(&read)?["after"], 10);
        // A gap of the topic known ahead is no news to it: what it lost, it had read.
        let gapped = json!({"status": "done", "result": {"events": [], "last": 10,
                                                            "gaps": ["job.progress: 3"]}});
        let mut out = Vec::new();
        subscriptions.watched(&read, Some(gapped.to_string().as_bytes()), &mut out);
        assert!(out.is_empty(), "{out:?}");
        // A gap of the topic known no further than the read is news.
        let read = subscriptions.next_watch(period).ok_or("a read")?;
        let gapped = json!({"status": "done", "result": {"events": [], "last": 10,
                                                            "gaps": ["job.finished: 3"]}});
        subscriptions.watched(&read, Some(gapped.to_string().as_bytes()), &mut out);
        assert_eq!(out.len(), 1, "{out:?}");
        // A watch answered while a read from further was out is left to the next read.
        let mut subscriptions = watching(&["job.finished"], &[40])?;
        let read = subscriptions.next_watch(period).ok_or("a read")?;
        subscriptions
            .open(
                &opening(2, &["job.finished"]),
                2,
                &[Some(5)],
                &McpSettings::default(),
            )
            .map_err(|error| error.message)?;
        subscriptions.answered(2);
        subscriptions.watched(&read, Some(&page(&[("job.finished", 41)], 41)), &mut out);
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
        let read = subscriptions.next_watch(period).ok_or("a read")?;
        assert_eq!(args_of(&read)?["after"], 10);
        let gapped = json!({"status": "done", "result": {"events": [], "last": 50,
                                                            "gaps": ["job.finished: 3"]}});
        let mut out = Vec::new();
        subscriptions.watched(&read, Some(gapped.to_string().as_bytes()), &mut out);
        assert_eq!(out.len(), 1, "the one behind told: {out:?}");
        // The one ahead stays where it is: the next read starts from it, and tells it.
        let read = subscriptions.next_watch(period).ok_or("a read")?;
        assert_eq!(args_of(&read)?["after"], 40);
        subscriptions.watched(&read, Some(gapped.to_string().as_bytes()), &mut out);
        assert_eq!(out.len(), 2, "the one ahead told: {out:?}");
        Ok(())
    }

    #[test]
    fn a_vanished_topic_is_found_apart_and_back_at_a_new_generation() -> Result<(), String> {
        let period = Duration::from_millis(u64::from(McpSettings::default().event_watch_ms()));
        let mut subscriptions = watching(&["job.finished", "gone.topic"], &[0, 0])?;
        let refused = br#"{"status": "failed", "error": {"code": "command.not_found"}}"#;
        let mut out = Vec::new();
        let read = subscriptions.next_watch(period).ok_or("a read")?;
        subscriptions.watched(&read, Some(refused), &mut out);
        // The next read reads each topic apart, to know which one the host no longer knows.
        let read = subscriptions.next_watch(period).ok_or("a read")?;
        assert!(read.apart);
        let apart = format!(
            "[{},{}]",
            String::from_utf8_lossy(&page(&[("job.finished", 1)], 1)),
            String::from_utf8_lossy(refused)
        );
        subscriptions.watched(&read, Some(apart.as_bytes()), &mut out);
        assert_eq!(out.len(), 1, "the other topic still told: {out:?}");
        // Read again by its client: the vanished topic alone is no longer read.
        subscriptions.read("job.finished", 1);
        let read = subscriptions.next_watch(period).ok_or("a read")?;
        assert!(!read.apart);
        assert_eq!(args_of(&read)?["topics"], json!(["job.finished"]));
        subscriptions.watched(&read, Some(&page(&[], 1)), &mut out);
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
        let read = subscriptions.next_watch(period).ok_or("a read")?;
        assert_eq!(args_of(&read)?["wait_ms"], settings.event_watch_ms());
        let mut out = Vec::new();
        subscriptions.watched(&read, Some(br#"{"status": "pending"}"#), &mut out);
        // The next one asks no wait, in its period: never a loop of reads.
        let read = subscriptions.next_watch(period).ok_or("a read")?;
        assert_eq!(args_of(&read)?["wait_ms"], 0);
        assert!(read.paced);
        subscriptions.watched(&read, Some(&page(&[], 0)), &mut out);
        // Nothing came: one read a period, still asking none.
        let read = subscriptions.next_watch(period).ok_or("a read")?;
        assert_eq!(args_of(&read)?["wait_ms"], 0);
        assert!(read.paced);
        subscriptions.watched(&read, Some(&page(&[("job.finished", 1)], 1)), &mut out);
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
        let bound = Duration::from_secs(30);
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
}
