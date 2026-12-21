//! How a test of a program without the standard harness ended, written once
//! (`docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/001-mires-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`):
//! included by path by the runner of those programs (`main_thread_runner.rs`, beside it) and by the
//! aids of the tests of `t3dd_platform` (`src/test_support.rs`, its module `outcome`), never a
//! module of a crate's own aids, so that a program built without them (the programs of the bridge
//! to Metal, which the step `bridge-alloc` builds without the debug assertions) speaks of the same
//! result, and the option `test-support` of `t3dd_platform` turns nothing on.

/// The result of a test: passed (`None`), skipped with its reason (`Some`), or the message of its
/// failure.
pub type Ran = Result<Option<&'static str>, String>;
