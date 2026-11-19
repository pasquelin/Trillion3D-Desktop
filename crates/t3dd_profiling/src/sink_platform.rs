//! Sink of the tracer of the platform, beside the Tracy client: Instruments and its
//! signposts under Apple, Perfetto under Linux and Android, PIX under Windows and Xbox.
//!
//! Reserved by the feature `sink-platform`, and empty: it compiles to nothing until it is
//! wired to each tracer, after the search for a way that needs no `unsafe`
//! (`docs/design/workspace.md`, §15.17). `tests/zero_cost.rs` checks that turning the
//! feature on adds nothing to an executable.
