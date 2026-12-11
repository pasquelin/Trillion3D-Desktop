//! What the test programs that read the events of the domain `task` share: the words of the
//! events told on a topic, and how an event names a text.

use t3dd_command::{EVENT_PAYLOAD_WORDS, EventSorter, Registry, TopicId};

/// The words of every event of `topic` told so far, oldest first.
pub fn payloads(
    registry: &Registry,
    sorter: &mut EventSorter,
    topic: TopicId,
) -> Vec<[u64; EVENT_PAYLOAD_WORDS]> {
    registry.sort_events(sorter);
    registry
        .read_events(&[topic], 0, usize::MAX)
        .events
        .iter()
        .map(|record| record.payload)
        .collect()
}
