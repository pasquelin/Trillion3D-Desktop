//! A command of the tests that holds its answer, as a call of another module may: calls of it
//! fill the table of the answers a track holds (`LOOP_HELD_PLACES` places), which a call of
//! control then finds full.

use t3dd_command::command_set;

/// The command of the module `tally` that holds its answer.
#[command_set(module = "tally")]
pub mod holds {
    use t3dd_command::{
        Applied, CommandError, ControlCtx, HandlerResult, NoArgs, NoResult, ObserveCtx, Plan,
    };

    /// Hold the answer of the call, which waits: it is answered when the table of its track closes.
    #[command(name = "tally.answer.wait", effect = control, example(args = "{}"))]
    pub fn hold(_args: &NoArgs, _result: &mut NoResult, ctx: &mut ControlCtx<'_>) -> HandlerResult {
        ctx.site().hold_answer()?;
        Ok(Applied::Pending)
    }

    /// What `tally.answer.wait` would change.
    #[plan]
    pub fn hold_plan(_args: &NoArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        Ok(Plan::default())
    }
}
