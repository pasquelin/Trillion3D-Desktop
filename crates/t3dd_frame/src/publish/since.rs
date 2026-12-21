//! The parameter that says since when a system of publication publishes (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`
//! amendment 55 point 8, amendment 57 point 5): the version after which its run reads the
//! changes, read in the cursor of the channels of its graph, or « never » for a complete
//! publication — a cursor « never », or a gap of the structure log after the cursor.

use t3dd_ecs::change::WorldVersion;
use t3dd_ecs::{EcsError, NeedBuild, NeedPlan, RunCtx, SystemNeed};

use super::channel_out::{RoundWatch, build_watch, since_watch};

/// Since when the system publishes: `None` for a complete publication, which says every row and
/// which its writer says in the head of its step, even without a row; `Some(v)` for the changes
/// after `v`, its queries reading the changes after it already, and the removals after it
/// (`ChannelOut::removals`). The same refusals, gate and plan as `ChannelOut`, but the query: it
/// writes no case.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct PublishSince {
    since: Option<WorldVersion>,
}

impl PublishSince {
    /// The version after which the run reads the changes; `None` for a complete publication.
    #[inline]
    pub fn since(&self) -> Option<WorldVersion> {
        self.since
    }
}

impl SystemNeed for PublishSince {
    type State = RoundWatch;
    type Item<'a, 'b>
        = PublishSince
    where
        'b: 'a;

    fn build(need: &mut NeedBuild<'_>) -> Result<Self::State, EcsError> {
        let host = build_watch(need)?;
        Ok(since_watch(need, host))
    }

    fn plan(state: &mut Self::State, plan: &mut NeedPlan<'_>) -> Result<(), EcsError> {
        let owed = state.plan(plan)?;
        let _ = state.keep_owed(owed);
        Ok(())
    }

    fn gate(state: &Self::State, plan: &NeedPlan<'_>) -> bool {
        let _ = plan;
        state.gate()
    }

    fn asks_run(state: &Self::State, plan: &NeedPlan<'_>) -> bool {
        state.asks_run(plan.share())
    }

    fn fetch<'a, 'c: 'a, 'b: 'c>(
        state: &'a Self::State,
        ctx: &'a RunCtx<'c, 'b>,
    ) -> Result<Self::Item<'a, 'b>, EcsError> {
        let _ = ctx;
        Ok(PublishSince {
            since: state.since(),
        })
    }
}
