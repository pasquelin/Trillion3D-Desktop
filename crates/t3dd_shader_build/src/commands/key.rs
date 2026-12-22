//! The command of the key of development of the machine: only a program that may sign has it.

use t3dd_command::command_result;

/// What `shader_build.key.create` answers.
#[command_result]
#[reflect(name = "shader_build.public_key", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct PublicKeyResult {
    /// The public key, 64 hexadecimal digits: what `gpu.shader.trust_key` takes.
    pub(crate) public_key: String,
    /// Whether the key was drawn by this call.
    pub(crate) created: bool,
}

/// The command of the key.
#[t3dd_command::command_set]
pub mod shader_key {
    use t3dd_command::{CommandError, JobCtx, JobStep, NoArgs, ObserveCtx, Plan};

    use super::PublicKeyResult;
    use crate::codes::KEY_UNREADABLE;
    use crate::commands::host::{refusal, refusal_text, serving};
    use crate::signing::{development_public_key, machine_key, public_key_text};

    /// Give the public key of development of the machine, drawn at the first call.
    ///
    /// Its seed is kept in the folder of data of the person, and is never replaced nor erased by a
    /// command: a new key would refuse every package made before. A seed that others can read is
    /// refused.
    #[command(
        name = "shader_build.key.create",
        effect = persist,
        phase = background,
        scope = global,
        example(args = "{}"),
    )]
    pub(crate) fn shader_build_key_create(
        _args: &NoArgs,
        out: &mut PublicKeyResult,
        ctx: &mut JobCtx<'_>,
    ) -> Result<JobStep, CommandError> {
        let serving = serving().map_err(|error| refusal(&error))?;
        let data = serving.host.user_data.as_deref();
        let before = development_public_key(data);
        if ctx.dry_run() {
            out.created = before.is_none();
            out.public_key = before.unwrap_or_default();
            return Ok(JobStep::Done);
        }
        let key =
            machine_key(data).map_err(|error| refusal_text(KEY_UNREADABLE, &error.to_string()))?;
        out.public_key = public_key_text(&key);
        out.created = before.is_none();
        Ok(JobStep::Done)
    }

    /// What `shader_build.key.create` would do.
    #[plan]
    fn shader_build_key_create_plan(
        _args: &NoArgs,
        _ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        let serving = serving().map_err(|error| refusal(&error))?;
        let known = development_public_key(serving.host.user_data.as_deref()).is_some();
        Ok(Plan {
            summary: if known {
                "read the key of development of the machine".to_owned()
            } else {
                "draw the key of development of the machine, once".to_owned()
            },
            starts_job: true,
            ..Plan::default()
        })
    }
}
