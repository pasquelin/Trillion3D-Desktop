//! H-A: the host-side echo server in form A (standard library, and nix for the peer).
//!
//! A leaf of `prep-commandes-compilation`.

/// The line the bench edits for an incremental build.
const REVISION: u32 = 0;

fn main() -> std::process::ExitCode {
    std::hint::black_box(REVISION);
    prep_commandes_echo::host_main()
}
