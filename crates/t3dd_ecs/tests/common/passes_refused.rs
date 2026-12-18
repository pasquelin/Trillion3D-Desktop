//! The check of a refusal of the setting of the passes, shared by the programs of tests that
//! judge it.

use t3dd_ecs::EcsError;

/// `refused` is a refusal of passes that says `said`.
#[track_caller]
pub fn assert_passes_refused(refused: &EcsError, said: &str) {
    assert_eq!(
        t3dd_base::HasErrorCode::code(refused),
        t3dd_ecs::codes::PASSES_REFUSED
    );
    assert!(refused.to_string().contains(said), "{said}: {refused}");
}
