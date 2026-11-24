//! The witness executable: it does nothing.
//!
//! A leaf of `prep-commandes-compilation`.

/// The line the bench edits for an incremental build.
const REVISION: u32 = 0;

fn main() {
    std::hint::black_box(REVISION);
}
