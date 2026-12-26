//! A command that forgets work not saved, as those of the editor do: what the tests of the
//! ways in call to see whether a person is asked first ([`crate::FORGETS_WORK`]).

use crate::{command_args, command_result, command_set};

/// The arguments of a scene to open.
#[command_args]
#[reflect(name = "session.scene_args", default)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SceneArgs {
    /// Forget the changes not saved of the scene shown.
    pub discard: bool,
}

/// What the command was allowed.
#[command_result]
#[reflect(name = "session.scene_opened", default)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SceneOpened {
    /// Whether a person agreed that this call loses work.
    pub may_lose: bool,
}

/// The command that opens a scene, of the class `control`.
#[command_set]
pub mod scenes {
    use super::{SceneArgs, SceneOpened};
    use crate::{CommandError, ControlCtx, ObserveCtx, Plan};

    /// Open a scene in place of the one shown.
    #[command(name = "session.scene.open", effect = control, example(args = "{}"))]
    fn scene_open(
        _args: &SceneArgs,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<SceneOpened, CommandError> {
        let may_lose = ctx.caller_grants().loss_agreed();
        Ok(SceneOpened { may_lose })
    }

    /// What `session.scene.open` would change.
    #[plan]
    fn scene_open_plan(_args: &SceneArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        Ok(Plan::default())
    }
}
