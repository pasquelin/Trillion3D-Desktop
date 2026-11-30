//! What the test programs that read the events of the domain `task` share: the words of the
//! events told on a topic, and how an event names a text.

use t3dd_collections::ContentHash;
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

/// The first eight bytes of the hash of `text`: how an event names a node, a module or a task.
pub fn name_head(text: &str) -> u64 {
    let hash = ContentHash::of(text.as_bytes());
    let mut head = [0_u8; size_of::<u64>()];
    head.copy_from_slice(&hash.0[..size_of::<u64>()]);
    u64::from_le_bytes(head)
}
