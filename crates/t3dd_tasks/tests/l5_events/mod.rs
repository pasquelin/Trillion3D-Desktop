//! What the test programs that read the events of the domain `task` share: the words of the
//! events told on a topic, and how an event names a text.

use t3dd_command::{EventPayload, EventSorter, Registry, TopicId};

/// The words of every event of `topic` told so far, oldest first.
pub fn payloads(
    registry: &Registry,
    sorter: &mut EventSorter,
    topic: TopicId,
) -> Vec<EventPayload> {
    registry.sort_events(sorter);
    registry
        .read_events(&[topic], 0, usize::MAX)
        .events
        .iter()
        .map(|record| record.payload)
        .collect()
}
