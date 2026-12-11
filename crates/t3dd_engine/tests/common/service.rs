//! The classes the workers of service of a host asked, read once for the tests of the facade
//! that look at them.

/// The classes the workers of service asked, read in the answer `listed` of `task.thread.list`.
pub fn service_classes_requested(listed: &serde_json::Value) -> Vec<String> {
    listed["result"]["threads"]
        .as_array()
        .map(|threads| {
            threads
                .iter()
                .filter(|thread| thread["role"] == "worker:service")
                .map(|thread| thread["requested"].as_str().unwrap_or_default().to_owned())
                .collect()
        })
        .unwrap_or_default()
}
