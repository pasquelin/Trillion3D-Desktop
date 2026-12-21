//! The thread classes a setting of the benches of commands may name: written once, read by the
//! probe, which poses them, and by the command (`prep-commandes-common`, `#[path]`).

/// Five of the six thread classes of `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`, each posed by one level of `gdt-cpus`
/// (its table §3.4), or `unset`: the thread keeps the class it was born with. The sixth,
/// `FixedRealtime`, is left out: it takes the thread out of the classes for good, and the
/// design never makes it a default.
pub const CLASSES: [&str; 6] = ["critical", "prompt", "standard", "economy", "idle", "unset"];
