//! The classes the workers of service of a host asked, read once for the tests of the facade
//! that look at them.

/// The classes the workers of service asked, read in the answer `listed` of `task.thread.list`;
/// an answer without threads, or a worker of service whose class asked is absent or not a text,
/// is an error.
pub fn service_classes_requested(listed: &serde_json::Value) -> Result<Vec<String>, String> {
    listed["result"]["threads"]
        .as_array()
        .ok_or_else(|| format!("task.thread.list says no threads: {listed}"))?
        .iter()
        .filter(|thread| thread["role"] == "worker:service")
        .map(|thread| {
            thread["requested"]
                .as_str()
                .map(str::to_owned)
                .ok_or_else(|| format!("a worker of service without its class asked: {thread}"))
        })
        .collect()
}
