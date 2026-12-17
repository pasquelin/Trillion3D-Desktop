//! Two commands of the tests: one that holds its answer, as a call of another module may (calls
//! of it fill the table of the answers a track holds, `LOOP_HELD_PLACES` places, which a call of
//! control then finds full); one that holds the lot of its track out at its boundary while the
//! test raises `GATE`, so that a test drives what comes home before it, cycle by cycle.

use std::sync::atomic::AtomicBool;

use t3dd_command::command_set;

/// Raised by a test (`t3dd_base::test_support::Lift::holding`): a call of `tally.gate.wait`
/// holds the lot of its track at its boundary until it falls.
pub static GATE: AtomicBool = AtomicBool::new(false);

/// The commands of the module `tally` that hold an answer or a lot.
#[command_set(module = "tally")]
pub mod holds {
    use t3dd_command::{
        Applied, CommandError, ControlCtx, HandlerResult, NoArgs, NoResult, ObserveCtx, Plan,
    };

    /// Hold the lot of the track at its boundary while the gate of the test is raised.
    #[command(name = "tally.gate.wait", effect = control, example(args = "{}"))]
    pub fn gate(
        _args: &NoArgs,
        _result: &mut NoResult,
        _ctx: &mut ControlCtx<'_>,
    ) -> HandlerResult {
        t3dd_base::test_support::held_while(&super::GATE);
        Ok(Applied::Done)
    }

    /// What `tally.gate.wait` would change.
    #[plan]
    pub fn gate_plan(_args: &NoArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        Ok(Plan::default())
    }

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
