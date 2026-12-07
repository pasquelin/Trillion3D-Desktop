//! What the tests of the facade that call commands share: the source of a person at the
//! interface, and an envelope read as JSON.

use t3dd_command::{CallSource, Envelope, Grants, Registry};

/// A source of calls of a person at the interface.
pub fn person() -> CallSource {
    let mut source = CallSource::interface(u32::MAX);
    source.set_grants(Grants::interface().grant_all());
    source
}

/// The envelope `envelope` of `registry`, as JSON.
pub fn envelope_json(registry: &Registry, envelope: &Envelope) -> serde_json::Value {
    let mut bytes = Vec::new();
    if let Err(error) = envelope.write_json(registry, &mut bytes) {
        panic!("the envelope is written: {error}");
    }
    serde_json::from_slice(&bytes).unwrap_or_else(|error| panic!("the envelope is JSON: {error}"))
}
