//! The output stage of the main track: written by the lot `frame-L7`.

use t3dd_engine::EngineBuilder;

/// What the output stage adds to the engine before its start: nothing yet.
pub(crate) fn enter(builder: EngineBuilder) -> EngineBuilder {
    builder
}
