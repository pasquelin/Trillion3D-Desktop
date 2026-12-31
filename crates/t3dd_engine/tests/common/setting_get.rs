//! The value of a setting as `setting.get` answers it, in the tests that read one back: included
//! only by them, next to `calls`.

use t3dd_engine::RunningHost;
use t3dd_settings::commands::commands::GetCommand;

use crate::calls::{call, json};

/// The value of `name` as `setting.get` answers it, and its position.
pub fn get(host: &mut RunningHost, name: &str) -> (String, String) {
    let envelope = call(
        host,
        GetCommand::NAME,
        &format!(r#"{{"names":["{name}"]}}"#),
    );
    let value = json(host, &envelope);
    let state = &value["result"]["states"][0];
    (
        state["value"].as_str().unwrap_or_default().to_owned(),
        state["position"].as_str().unwrap_or_default().to_owned(),
    )
}
