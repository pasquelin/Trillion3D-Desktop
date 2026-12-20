//! What a test of a window says, skipped, where the system sees no screen, written once
//! (`011-affichage-a-l-ecran-et-latence/amendements/032-le-harnais-d-un-essai-en-fenetre-ne-lit-plus-les-arguments.md`): a module of the aids of the tests of this crate,
//! and included by path by the test programs of the bridge to Metal, which the step `bridge-alloc`
//! builds without the debug assertions, where these aids do not exist.

/// What a test of a window says, skipped, where the system sees no screen.
pub(crate) const NO_SCREEN: &str = "the system sees no screen";
