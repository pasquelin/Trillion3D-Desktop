//! Sink of the tracer of the platform, beside the Tracy client: Instruments and its
//! signposts under Apple, Perfetto under Linux and Android, PIX under Windows and Xbox.
//!
//! Reserved by the feature `sink-platform`, and empty: it compiles to nothing until it is
//! wired to each tracer, after the search for a way that needs no `unsafe`
//! (`docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/005-workspace-lot-outillage-p1.md`, §15.17). Turning the feature on adds this empty module
//! and nothing else: no call of the interface goes through it yet. `tests/zero_cost.rs`
//! shows it: without instrumentation, a program that calls the whole interface is the same
//! file, byte for byte, with the feature on and with it off.
