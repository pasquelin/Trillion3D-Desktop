//! What an endpoint makes and reads beside the gate: the envelope of a call it will not
//! answer, and the waits of a source, read without its lock.

use super::*;
use crate::envelope::Status;
use crate::ids::InvocationId;

#[test]
fn a_link_interrupted_envelope_reads_by_the_schema_of_the_envelopes() -> Outcome {
    let registry = registry()?;
    let mut source = linked_agent(3);
    let schema = crate::schema::envelope_schema(serde_json::json!({"type": "object"}));
    let validator = jsonschema::validator_for(&schema).map_err(|error| error.to_string())?;
    // Of a call numbered by the gate, and of a call that had no number yet.
    for invocation in [source.next_invocation(), InvocationId::NONE] {
        let envelope = Envelope::link_interrupted(invocation);
        assert_eq!(envelope.status, Status::Failed);
        assert_eq!(envelope.invocation, invocation);
        let written: serde_json::Value = serde_json::from_str(&envelope.to_json(&registry))?;
        let faults: Vec<String> = validator
            .iter_errors(&written)
            .map(|error| format!("{error} at {}", error.instance_path()))
            .collect();
        assert!(faults.is_empty(), "{faults:#?}\n{written}");
        assert_eq!(written["status"], "failed", "{written}");
        assert_eq!(written["error"]["code"], "link.interrupted", "{written}");
        assert_eq!(written["error"]["retryable"], true, "{written}");
        assert_eq!(
            written["invocation"]["id"],
            invocation.to_string(),
            "{written}"
        );
    }
    // A code of the grammar of the codes, and none this crate owns: the module `link` does.
    assert!(t3dd_base::is_valid_error_code("link.interrupted"));
    assert!(
        crate::codes::ALL
            .iter()
            .all(|code| code.as_str() != "link.interrupted")
    );
    Ok(())
}
