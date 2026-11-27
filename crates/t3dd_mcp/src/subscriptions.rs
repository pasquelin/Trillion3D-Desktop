//! The events of the engine offered as resources (docs/design/commandes.md §3.7.3, §3.12.2,
//! amendment 32 point 18): each topic is a resource `t3dd://events/<topic>`, listed, read (a page
//! of `event.read`), and subscribed to, by `subscriptions/listen` at the revision `2026-07-28`
//! or by `resources/subscribe` at `2025-11-25`; a subscriber is told
//! `notifications/resources/updated` when its resource changed, and reads it again. What both
//! servers share, written once: the table of the open subscriptions, what to watch, and the
//! messages they are told.
//!
//! - **A publication pays nothing here.** The server reads the events through the host, by
//!   `event.read`, a command of observation, on a thread of its own: a publication of the
//!   engine never waits for this server nor for its client.
//! - **One notification waiting per subscription and topic.** Once told, the topic of a
//!   subscription leaves the watch until its client reads the resource: a topic that publishes a
//!   thousand times between two reads is told once, and its events are not even read meanwhile.
//! - **One read watches every subscription**: the topics not told yet, after the least number
//!   each read last; it waits in the host (`mcp.event_watch_ms`), and is made again at its end.
//!   A host that cannot keep a read that waits (it answers `pending`) is read at each request
//!   instead, never in a loop.
//! - **Nothing kept of a closed subscription.**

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

/// Fixed (structure): the most events the first read of a subscription asks: as many as the
/// host gives in one read, its own bound (`event.read_limit_max`) taking the place of this one;
/// what its topics hold already is not news to the subscription.
const AS_MANY_AS_THE_HOST_GIVES: u32 = u32::MAX;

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

/// What a client asks when it opens a subscription: its resources that name a topic, each with
/// the first read of its topic, which says where the subscription starts (what the topic holds
/// already is not news to it) and whether the host knows that topic.
pub(crate) struct Opening {
    pub(crate) stream: Stream,
    /// The resources asked that name a topic, as the client wrote them, each once, and their
    /// topics.
    pub(crate) uris: Vec<(String, Box<str>)>,
    /// Whether it asks `notifications/resources/list_changed`.
    pub(crate) resources_list_changed: bool,
    /// Whether it asks `notifications/tools/list_changed`.
    pub(crate) tools_list_changed: bool,
    /// The arguments of the first read of each topic, in the order of `uris`: its events after
    /// the greatest number a subscription of it read last, as many as the host gives.
    first_reads: Vec<String>,
}

impl Opening {
    /// The opening of `stream` to the resources `uris`, the subscriptions open being
    /// `subscriptions`.
    pub(crate) fn new(
        stream: Stream,
        uris: Vec<(String, Box<str>)>,
        resources_list_changed: bool,
        tools_list_changed: bool,
        subscriptions: &Subscriptions,
    ) -> Self {
        let first_reads = uris
            .iter()
            .map(|(_, topic)| {
                json!({"topics": [topic], "after": subscriptions.read_up_to(topic),
                       "limit": AS_MANY_AS_THE_HOST_GIVES})
                .to_string()
            })
            .collect();
        Self {
            stream,
            uris,
            resources_list_changed,
            tools_list_changed,
            first_reads,
        }
    }

    /// Makes the first read of each of its topics through `host`, one after the other: their
    /// envelopes, in the order of its resources, as one array of JSON.
    pub(crate) fn read_first(&self, host: &dyn McpHost) -> Vec<u8> {
        let mut answered = vec![b'['];
        for (rank, args) in self.first_reads.iter().enumerate() {
            if rank > 0 {
                answered.push(b',');
            }
            answered.extend(host.call(&HostCall::new(EVENT_READ, args)));
        }
        answered.push(b']');
        answered
    }
}

/// One topic a subscription watches.
struct Watch {
    /// The resource, as its client wrote it.
    uri: String,
    topic: Box<str>,
    /// The number of the last event known to the subscription: one after it is news.
    after: u64,
    /// Told, and not read since: no longer watched.
    told: bool,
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
}

/// A read that watches the topics of the open subscriptions, given to a thread out of the
/// reading loop.
pub(crate) struct WatchRead {
    /// The arguments of `event.read`.
    pub(crate) args: String,
    /// The topics it reads.
    topics: Vec<Box<str>>,
}

/// The open subscriptions of a connection, and their watch.
#[derive(Default)]
pub(crate) struct Subscriptions {
    open: Vec<Subscription>,
    /// A read that watches is out of the loop.
    watching: bool,
    /// The host answers a read that waits at once (`pending`): reads are then made at the
    /// requests of the client, waiting for nothing.
    at_once: bool,
    /// The next read waits for a request: after a read of a host that answers at once, or a
    /// read that failed; never a loop of reads.
    parked: bool,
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

    /// The number of the last event of `topic` its subscriptions all know: the greatest any
    /// read last, 0 when none watches it.
    fn read_up_to(&self, topic: &str) -> u64 {
        self.watches()
            .filter(|watch| *watch.topic == *topic)
            .map(|watch| watch.after)
            .max()
            .unwrap_or_default()
    }

    /// Every topic watched, of every subscription.
    fn watches(&self) -> impl Iterator<Item = &Watch> {
        self.open
            .iter()
            .flat_map(|subscription| &subscription.watches)
    }

    /// The subscriptions of `resources/subscribe`, when one is open.
    fn subscribed(&self) -> Option<&Subscription> {
        self.open
            .iter()
            .find(|subscription| subscription.stream == Stream::Subscribed)
    }

    /// Whether `uri` is one of the subscriptions of `resources/subscribe`: a second
    /// subscription to it changes nothing.
    pub(crate) fn has_subscribed(&self, uri: &str) -> bool {
        self.subscribed()
            .is_some_and(|subscribed| subscribed.watches.iter().any(|watch| watch.uri == uri))
    }

    /// Opens what `opening` asks, by the call `number`, the first read of each of its topics
    /// having said the number of the last event it holds (`lasts`, in the order of its
    /// resources; `None` for a topic the host does not know, or did not read: that resource is
    /// not accepted). The acknowledgment of a stream, which names what it accepted, or `None`
    /// for `resources/subscribe`. Refused past `mcp.open_subscriptions` or
    /// `mcp.subscription_uris`.
    pub(crate) fn open(
        &mut self,
        opening: &Opening,
        number: u64,
        lasts: &[Option<u64>],
        settings: &McpSettings,
    ) -> Result<Option<Vec<u8>>, RpcError> {
        let accepted: Vec<(&str, &str, u64)> = opening
            .uris
            .iter()
            .zip(lasts)
            .filter_map(|((uri, topic), last)| Some((uri.as_str(), &**topic, (*last)?)))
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
                    .map(|(uri, topic, last)| self.watch(uri, topic, *last, number))
                    .collect();
                self.open.push(Subscription {
                    stream: opening.stream.clone(),
                    watches,
                    resources_list_changed: opening.resources_list_changed,
                    tools_list_changed: opening.tools_list_changed,
                    tell_resources: false,
                    tell_tools: false,
                });
                Ok(Some(acknowledged(id, opening, &accepted)))
            }
            Stream::Subscribed => {
                let Some(&(uri, topic, last)) = accepted.first() else {
                    return Ok(None);
                };
                if self.has_subscribed(uri) {
                    return Ok(None);
                }
                let rank = self
                    .open
                    .iter()
                    .position(|subscription| subscription.stream == Stream::Subscribed);
                let held = rank.map_or(0, |rank| self.open[rank].watches.len());
                if beyond(held + 1, uris_bound) {
                    return Err(past_bound(McpSettings::SUBSCRIPTION_URIS, uris_bound));
                }
                let watch = self.watch(uri, topic, last, number);
                match rank {
                    Some(rank) => self.open[rank].watches.push(watch),
                    None => {
                        if beyond(self.open.len() + 1, open_bound) {
                            return Err(past_bound(McpSettings::OPEN_SUBSCRIPTIONS, open_bound));
                        }
                        self.open.push(Subscription {
                            stream: Stream::Subscribed,
                            watches: vec![watch],
                            resources_list_changed: false,
                            tools_list_changed: false,
                            tell_resources: false,
                            tell_tools: false,
                        });
                    }
                }
                Ok(None)
            }
        }
    }

    /// The watch of `topic`, named `uri`, opened by the call `number`, from the event `last`
    /// its first read found, or from the one its other subscriptions know when they know more.
    fn watch(&self, uri: &str, topic: &str, last: u64, number: u64) -> Watch {
        Watch {
            uri: uri.to_owned(),
            topic: Box::from(topic),
            after: last.max(self.read_up_to(topic)),
            told: false,
            opened_by: number,
            answered: false,
        }
    }

    /// The answer of the call `number`, which opened subscriptions, is written: its topics are
    /// watched from now on, and the watch is looked at again.
    pub(crate) fn answered(&mut self, number: u64) {
        for watch in self
            .open
            .iter_mut()
            .flat_map(|subscription| &mut subscription.watches)
            .filter(|watch| watch.opened_by == number)
        {
            watch.answered = true;
        }
        self.parked = false;
    }

    /// Ends the stream of the request `id`, the most recent of that identifier, when one is
    /// open: nothing of it is kept, and no answer is written (its client cancelled it).
    pub(crate) fn end(&mut self, id: &Value) -> bool {
        let stream = Stream::Listen(id.clone());
        match self
            .open
            .iter()
            .rposition(|subscription| subscription.stream == stream)
        {
            Some(rank) => {
                self.open.remove(rank);
                true
            }
            None => false,
        }
    }

    /// Ends the subscription of `resources/subscribe` to `uri`; nothing is kept of the last.
    pub(crate) fn unsubscribe(&mut self, uri: &str) {
        if let Some(rank) = self
            .open
            .iter()
            .position(|subscription| subscription.stream == Stream::Subscribed)
        {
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

    /// The read that watches, when there is one to make now: the topics of the open
    /// subscriptions answered and not told, after the least number each read last; it waits
    /// `mcp.event_watch_ms` in the host, or nothing in a host that answers at once. `requested`:
    /// a request of the client came, which a read waits for after one of a host that answers
    /// at once, or after a read that failed. Nothing allocated while nothing is to watch.
    pub(crate) fn next_watch(&mut self, requested: bool, wait_ms: u32) -> Option<WatchRead> {
        if requested {
            self.parked = false;
        }
        if self.watching || self.parked {
            return None;
        }
        let mut after = u64::MAX;
        let mut topics: Vec<Box<str>> = Vec::new();
        for watch in self.watches().filter(|watch| watch.answered && !watch.told) {
            after = after.min(watch.after);
            if !topics.contains(&watch.topic) {
                topics.push(watch.topic.clone());
            }
        }
        if topics.is_empty() {
            return None;
        }
        let wait_ms = if self.at_once { 0 } else { wait_ms };
        self.watching = true;
        Some(WatchRead {
            args: json!({"topics": topics, "after": after, "wait_ms": wait_ms}).to_string(),
            topics,
        })
    }

    /// The read that watches was lost on its way: the next one waits for a request.
    #[cfg(feature = "rmcp")]
    pub(crate) fn lost(&mut self) {
        self.watching = false;
        self.parked = true;
    }

    /// What the host answered to the read `read` (`None` when its call failed): each topic of
    /// it that changed for a subscription not told yet is told to it once, in `out`; every
    /// other topic of the read is known up to the last event read.
    pub(crate) fn watched(
        &mut self,
        read: &WatchRead,
        answered: Option<&[u8]>,
        out: &mut Vec<Vec<u8>>,
    ) {
        self.watching = false;
        let envelope: Value = answered
            .and_then(|answered| serde_json::from_slice(answered).ok())
            .unwrap_or_default();
        match envelope["status"].as_str() {
            Some("done") => self.parked = self.at_once,
            Some("pending") => {
                self.at_once = true;
                self.parked = true;
                return;
            }
            _ => {
                self.parked = true;
                return;
            }
        }
        let page = &envelope["result"];
        let last = number_of(&page["last"]).unwrap_or_default();
        // The newest event of each topic of the page; a gap is news whatever its number.
        let mut newest: Vec<(&str, u64)> = Vec::new();
        let events = page["events"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|event| Some((event["topic"].as_str()?, number_of(&event["seq"])?)));
        let gaps = page["gaps"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|gap| Some((gap.as_str()?.split_once(": ")?.0, u64::MAX)));
        for (topic, seq) in events.chain(gaps) {
            match newest.iter_mut().find(|(known, _)| *known == topic) {
                Some((_, newest)) => *newest = (*newest).max(seq),
                None => newest.push((topic, seq)),
            }
        }
        for subscription in &mut self.open {
            let Subscription {
                stream, watches, ..
            } = subscription;
            for watch in watches
                .iter_mut()
                .filter(|watch| watch.answered && !watch.told && read.topics.contains(&watch.topic))
            {
                let news = newest
                    .iter()
                    .find(|(topic, _)| *topic == &*watch.topic)
                    .is_some_and(|(_, seq)| *seq > watch.after);
                if news {
                    watch.told = true;
                    out.push(updated(stream, &watch.uri));
                } else {
                    watch.after = watch.after.max(last);
                }
            }
        }
    }

    /// The client read the resource of `topic` up to the event `last`: what each subscription
    /// was told of it is read, and the topic is watched again after that event.
    pub(crate) fn read(&mut self, topic: &str, last: u64) {
        for watch in self
            .open
            .iter_mut()
            .flat_map(|subscription| &mut subscription.watches)
            .filter(|watch| *watch.topic == *topic)
        {
            watch.told = false;
            watch.after = watch.after.max(last);
        }
        self.parked = false;
    }

    /// The list of tools, or of resources, changed: each stream that asked it is told, once.
    pub(crate) fn lists_changed(&mut self, tools: bool, resources: bool) {
        for subscription in &mut self.open {
            subscription.tell_tools |= tools && subscription.tools_list_changed;
            subscription.tell_resources |= resources && subscription.resources_list_changed;
        }
    }

    /// The changes of a list still to tell, in `out`.
    pub(crate) fn take_notices(&mut self, out: &mut Vec<Vec<u8>>) {
        for subscription in &mut self.open {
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

/// The notification that the list of resources changed.
pub(crate) const RESOURCES_LIST_CHANGED: &str = "notifications/resources/list_changed";
/// The notification that the list of tools changed.
const TOOLS_LIST_CHANGED: &str = "notifications/tools/list_changed";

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
mod tests {
    use super::*;

    /// A stream of the identifier `id` that subscribes to `topics`.
    fn opening(id: u64, topics: &[&str]) -> Opening {
        Opening::new(
            Stream::Listen(Value::from(id)),
            topics
                .iter()
                .map(|topic| (uri_of(topic), Box::from(*topic)))
                .collect(),
            false,
            false,
            &Subscriptions::default(),
        )
    }

    /// A page of `event.read` of the events `events` (topic, number), its last `last`.
    fn page(events: &[(&str, u64)], last: u64) -> Vec<u8> {
        let events: Vec<Value> = events
            .iter()
            .map(|(topic, seq)| json!({"topic": topic, "seq": seq}))
            .collect();
        json!({"status": "done", "result": {"events": events, "last": last, "gaps": []}})
            .to_string()
            .into_bytes()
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
        let wait = settings.event_watch_ms();
        let mut subscriptions = Subscriptions::default();
        let asked = opening(1, &["job.finished", "job.progress"]);
        let number = 7;
        subscriptions
            .open(&asked, number, &[Some(10), Some(10)], &settings)
            .map_err(|error| error.message)?;
        // Not watched before its acknowledgment is written.
        assert!(subscriptions.next_watch(false, wait).is_none());
        subscriptions.answered(number);
        let read = subscriptions.next_watch(false, wait).ok_or("a read")?;
        let args: Value = serde_json::from_str(&read.args).map_err(|error| error.to_string())?;
        assert_eq!(args["after"], 10);
        // One read at a time.
        assert!(subscriptions.next_watch(true, wait).is_none());
        let mut out = Vec::new();
        subscriptions.watched(
            &read,
            Some(&page(&[("job.finished", 11), ("job.finished", 12)], 12)),
            &mut out,
        );
        assert_eq!(out.len(), 1, "one notification for the topic");
        // The topic told is no longer read: the other one alone, after the last event read.
        let read = subscriptions.next_watch(false, wait).ok_or("a read")?;
        let args: Value = serde_json::from_str(&read.args).map_err(|error| error.to_string())?;
        assert_eq!(args["topics"], json!(["job.progress"]));
        assert_eq!(args["after"], 12);
        subscriptions.watched(&read, Some(&page(&[], 12)), &mut out);
        // Read by the client up to 12: watched again after it.
        subscriptions.read("job.finished", 12);
        let read = subscriptions.next_watch(false, wait).ok_or("a read")?;
        let args: Value = serde_json::from_str(&read.args).map_err(|error| error.to_string())?;
        assert_eq!(args["topics"], json!(["job.finished", "job.progress"]));
        Ok(())
    }

    #[test]
    fn a_host_that_answers_at_once_is_read_at_each_request() -> Result<(), String> {
        let settings = McpSettings::default();
        let wait = settings.event_watch_ms();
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
        let read = subscriptions.next_watch(false, wait).ok_or("a read")?;
        let pending = br#"{"status": "pending", "result": null}"#;
        let mut out = Vec::new();
        subscriptions.watched(&read, Some(pending), &mut out);
        // No loop of reads: the next one at a request, waiting for nothing.
        assert!(subscriptions.next_watch(false, wait).is_none());
        let read = subscriptions
            .next_watch(true, wait)
            .ok_or("a read at a request")?;
        let args: Value = serde_json::from_str(&read.args).map_err(|error| error.to_string())?;
        assert_eq!(args["wait_ms"], 0);
        subscriptions.watched(&read, Some(&page(&[], 0)), &mut out);
        assert!(subscriptions.next_watch(false, wait).is_none());
        Ok(())
    }
}
