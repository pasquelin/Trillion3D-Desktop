//! What the test programs of lot L5 that listen to the topics `task.*` share: the topics of
//! a list of names, every one of them declared.

use t3dd_command::{Registry, TopicId};

/// The topics `names` of `registry`, every one of them declared: none is left out unseen.
pub fn topics(registry: &Registry, names: &[&str]) -> Vec<TopicId> {
    let found: Vec<_> = names
        .iter()
        .filter_map(|name| registry.topic(name))
        .collect();
    assert_eq!(found.len(), names.len(), "every topic is declared");
    found
}
