//! The commands `gpu.validate.*` (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/017-gpu-surface-de-commande.md` §9, `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` lines 6 (f) and 7): what
//! the strict verifier found, and the mark of what was read.

use crate::commands::memory::{handle_text, resource_handle};
use crate::device::GpuDevice;
use crate::verify::replay::VerifyFault;

/// A fault of the verifier, as `gpu.validate.status` says it.
#[t3dd_command::command_result]
#[reflect(name = "gpu.validate_fault", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct FaultLine {
    /// Its code.
    #[reflect(trusted)]
    pub(crate) code: String,
    /// The pass, by the name its header gives.
    pub(crate) pass: u32,
    /// The resource, `<kind>:<index>v<generation>`; empty when it names none.
    #[reflect(trusted)]
    pub(crate) resource: String,
    /// The logical queue of the last access; empty when it names none.
    #[reflect(trusted)]
    pub(crate) queue: String,
    /// How many times it was found.
    pub(crate) count: u64,
}

impl FaultLine {
    /// `fault`, said.
    fn of(fault: &VerifyFault) -> Self {
        let resource = fault
            .resource
            .and_then(resource_handle)
            .map_or_else(String::new, |(sort, raw)| handle_text(sort, raw));
        Self {
            code: fault.code.as_str().to_owned(),
            pass: fault.pass,
            resource,
            queue: fault
                .queue
                .map(|queue| queue.as_str().to_owned())
                .unwrap_or_default(),
            count: fault.count,
        }
    }
}

/// What `gpu.validate.status` answers.
#[t3dd_command::command_result]
#[reflect(name = "gpu.validate_status", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct ValidateStatus {
    /// Whether the boundary checks the declared accesses (`gpu.validate.declared_accesses`).
    pub(crate) declared_accesses: bool,
    /// Whether the strict verifier judges each list (`gpu.validate.tracking`).
    pub(crate) tracking: bool,
    /// Whether the validation of the API was asked (`gpu.validate.api`).
    pub(crate) api: bool,
    /// Whether the validation of the API is in force; asked and absent, the process is to be
    /// launched again with it (`gpu.validate.api_needs_relaunch`).
    pub(crate) api_active: bool,
    /// The cases of subresources taken.
    pub(crate) cases: u32,
    /// The cases reserved (`gpu.validate.max_subresources`).
    pub(crate) capacity: u32,
    /// The textures tracked whole, their cases not found.
    pub(crate) coarse: u64,
    /// The faults found since the opening.
    pub(crate) found: u64,
    /// The faults found since the last `gpu.validate.clear`.
    pub(crate) since_mark: u64,
    /// The changes not undone after a list not sent, their log full.
    pub(crate) lost_undo: u64,
    /// Whether the memory of the verifier was refused for what `gpu.validate.tracking` asks: it
    /// stays off, and tries again once the setting is turned off and on again.
    pub(crate) refused: bool,
    /// The faults of the ring, each once, since the last mark (or since the opening).
    pub(crate) faults: Vec<FaultLine>,
}

/// The arguments of `gpu.validate.status`.
#[t3dd_command::command_args]
#[reflect(name = "gpu.validate_status_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct ValidateStatusArgs {
    /// Every fault of the ring since the opening, not only those after the last mark.
    pub(crate) from_start: bool,
}

/// What `gpu.validate.clear` answers.
#[t3dd_command::command_result]
#[reflect(name = "gpu.validate_clear", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct ValidateClear {
    /// The faults found since the mark before, now under the mark.
    pub(crate) marked: u64,
}

/// What `gpu.validate.status` reads of `device`.
fn status_of(device: &GpuDevice, from_start: bool) -> Result<ValidateStatus, crate::GpuError> {
    let mut faults = Vec::new();
    let status = device
        .verify
        .status(from_start, &mut |fault| faults.push(FaultLine::of(fault)))?;

    Ok(ValidateStatus {
        declared_accesses: status.declared_accesses,
        tracking: status.tracking,
        api: status.api,
        api_active: status.api_active,
        cases: status.cases,
        capacity: status.capacity,
        coarse: status.coarse,
        found: status.found,
        since_mark: status.since_mark,
        lost_undo: status.lost_undo,
        refused: status.refused,
        faults,
    })
}

// The commands of the verifier: they read or mark the device of the module, refused while it is
// off, and answer the block themselves while it waits blocked.
#[t3dd_command::command_set(module = crate::MODULE_NAME)]
mod set {
    use t3dd_command::{
        Applied, CommandError, ControlCtx, HandlerResult, NoArgs, ObserveCtx, Plan,
    };

    use super::{ValidateClear, ValidateStatus, ValidateStatusArgs, status_of};
    use crate::commands::memory::{observe_device, on_device};
    use crate::commands::read::gpu_refusal;
    use crate::commands::refusal_without_state;
    use crate::commands::status::GpuState;

    /// What the strict verifier found: its settings, its state, and its faults, each once.
    ///
    /// Whether the boundary checks the declared accesses, whether the verifier judges and the
    /// validation of the API was asked; the cases of subresources taken of those reserved, the
    /// textures tracked whole; the faults found since the opening and since the last mark; and
    /// each fault of the ring since the last `gpu.validate.clear` (every one with `from_start`):
    /// its code, its pass, its resource, the queue of the last access, its count. Refused with
    /// `gpu.queue_busy` while a list holds the ring: ask again.
    #[command(
        name = "gpu.validate.status",
        when_module_off = answers_blocked,
        effect = observe,
        scope = global,
        idempotent,
        requires(gpu),
        errors(crate::model::error::codes::QUEUE_BUSY),
        example(args = "{}"),
        example(args = "{\"from_start\":true}"),
    )]
    pub(crate) fn gpu_validate_status(
        args: &ValidateStatusArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<ValidateStatus, CommandError> {
        observe_device(ctx, |device| {
            status_of(device, args.from_start).map_err(|error| gpu_refusal(&error))
        })
    }

    /// Marks the faults read: `gpu.validate.status` then says only those found after.
    ///
    /// Answers how many faults were found since the mark before. The ring keeps them:
    /// `gpu.validate.status` with `from_start` still says them. Refused with `gpu.queue_busy`
    /// while a list holds the ring: ask again.
    #[command(
        name = "gpu.validate.clear",
        when_module_off = answers_blocked,
        effect = control,
        scope = global,
        requires(gpu),
        errors(crate::model::error::codes::QUEUE_BUSY),
        example(args = "{}"),
    )]
    pub(crate) fn gpu_validate_clear(
        _args: &NoArgs,
        result: &mut ValidateClear,
        ctx: &mut ControlCtx<'_>,
    ) -> HandlerResult {
        result.marked = ctx
            .with_module_state::<GpuState, _>(|state| {
                on_device(state, |device| device.verify.clear())?
                    .map_err(|error| gpu_refusal(&error))
            })
            .map_err(|missing| refusal_without_state(ctx.registry(), missing))??;
        Ok(Applied::Done)
    }

    /// What `gpu.validate.clear` would mark, nothing changed.
    #[plan]
    fn gpu_validate_clear_plan(_args: &NoArgs, ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        let found = observe_device(ctx, |device| {
            device
                .verify
                .status(false, &mut |_| {})
                .map(|status| status.since_mark)
                .map_err(|error| gpu_refusal(&error))
        })?;
        Ok(Plan {
            summary: format!("{found} faults of the verifier would be marked read"),
            ..Plan::default()
        })
    }
}

pub(crate) use set::SET;

/// The public names of the commands of the verifier, written in clear: a renaming fails here.
#[cfg(test)]
mod declared_names {
    /// The names of the set, in their order.
    const NAMES: [&str; 2] = ["gpu.validate.clear", "gpu.validate.status"];

    #[test]
    fn the_names_of_the_set_are_pinned() {
        t3dd_command::test_support::assert_names_pinned(&super::set::SET, &NAMES);
    }
}
