//! The commands `gpu.*` of the module, and the state they read. They are global: the device
//! belongs to the process, not to a track. Accepted at the boundary of the main track, they run
//! at node S2 of its service lot, on the state of the module in its world, which they copy; a
//! command that asks something of the module writes it in that state and asks its service,
//! and the module does the work at node S3 of the same lot (`RunningModule::serve`).

pub(crate) mod memory;
pub(crate) mod pipeline;
pub(crate) mod queue;
pub(crate) mod read;
pub(crate) mod status;
pub(crate) mod surface;

use std::sync::Arc;

use t3dd_base::{EncodeArg, ErrorCode, ErrorMessage, MessageArgs, MessageTemplate};
use t3dd_command::grammar::cited_below::JOURNAL_READ;
use t3dd_command::{CommandError, Registry};
use t3dd_module::{ModuleBoard, ModuleState};

use crate::commands::status::{GpuState, GpuStatus, STATE_BLOCKED};
use crate::module::GPU_CHANNEL;

#[cfg(test)]
pub(crate) use set::RereadResult;
#[cfg(test)]
pub(crate) use set::{
    GpuAdapterListCommand, GpuAdapterRereadCommand, GpuCapabilityGetCommand,
    GpuCapabilityListCommand,
};

pub(crate) use set::{GpuStatusCommand, SET};

/// The status of a module that has no state in the world: blocked, as the board of the modules
/// says, missing what it names, and where the verdict of each adapter is read; else the
/// refusal of the other commands (`refusal_for`).
fn status_without_state(
    registry: &Registry,
    missing: CommandError,
) -> Result<GpuStatus, CommandError> {
    match module_state(registry) {
        Some(ModuleState::Blocked { capability }) => Ok(GpuStatus {
            state: STATE_BLOCKED.to_owned(),
            detail: capability.to_owned(),
            hint_command: JOURNAL_READ.to_owned(),
            ..GpuStatus::default()
        }),
        state => Err(refusal_for(state, missing)),
    }
}

/// What a command that reads the adapters answers while the module is blocked: where the
/// verdict of each adapter is, and how to read them again.
static BLOCKED_ANSWER: MessageTemplate = MessageTemplate::checked(
    "the module {module} is blocked, no adapter it may open: the verdict of each adapter is in the journal, channel {channel}; to read the adapters again, turn the module off and on",
    &["module", "channel"],
    None,
    Some(JOURNAL_READ),
);

/// The refusal of a command that reads the state of the module when it has none, by the state
/// the board of the modules says.
fn refusal_without_state(registry: &Registry, missing: CommandError) -> CommandError {
    refusal_for(module_state(registry), missing)
}

/// The refusal of a command that reads the state of the module when it has none, the module in
/// `state`: blocked, the answer that says where the verdict of each adapter is; off, the one
/// that says where a switch-on that failed is; `missing` otherwise.
fn refusal_for(state: Option<ModuleState>, missing: CommandError) -> CommandError {
    match state {
        Some(ModuleState::Blocked { .. }) => refusal_with(
            t3dd_command::codes::UNAVAILABLE,
            &BLOCKED_ANSWER,
            &[&crate::MODULE_NAME.0, &GPU_CHANNEL],
        ),
        Some(ModuleState::Off) => refusal_with(
            t3dd_command::codes::MODULE_OFF,
            &OFF_ANSWER,
            &[&crate::MODULE_NAME.0],
        ),
        _ => missing,
    }
}

/// What a command that reads the state of the module answers while it is off: a switch-on
/// that failed is in the journal with its code, and `error.list` says what to do with it. The
/// channel is the host's, which writes that failure.
static OFF_ANSWER: MessageTemplate = MessageTemplate::checked(
    t3dd_base::joined_text!(
        "the module {module} is off: a switch-on that failed is in the journal with its code, channel ",
        t3dd_module::CHANNEL,
        "; error.list says what to do with the code"
    ),
    &["module"],
    None,
    Some(JOURNAL_READ),
);

/// A refusal of `code` whose text is `template`, with `values`: encoded in place, never
/// allocated.
fn refusal_with(
    code: ErrorCode,
    template: &'static MessageTemplate,
    values: &[&dyn EncodeArg],
) -> CommandError {
    let mut args = MessageArgs::EMPTY;
    args.writer().write_all(values);
    CommandError::new(code, ErrorMessage::Encoded { template, args })
}

/// The state of the module, as the board of the modules says it.
fn module_state(registry: &Registry) -> Option<ModuleState> {
    t3dd_command::published::<Arc<ModuleBoard>>(registry)
        .and_then(|board| board.state_of(crate::MODULE_NAME.0))
}

/// The error of a capability that the table of paths does not name.
fn unknown_capability(name: &str) -> CommandError {
    CommandError::new(
        t3dd_command::codes::NOT_FOUND,
        t3dd_base::message!(
            "the table of paths has no capability {name}",
            name = name;
            hint_command = set::GpuCapabilityListCommand::NAME
        ),
    )
}

// The five commands pass the gate while the module is off (`when_module_off = allow`): the gate
// would say only how to switch it on, while each of them, finding no state, says where a
// switch-on that failed is (`refusal_for`); none acts without the state, which only a module on
// installs.
#[t3dd_command::command_set(module = crate::MODULE_NAME)]
mod set {
    use t3dd_command::{
        Applied, CommandError, ControlCtx, HandlerResult, NoArgs, ObserveCtx, Plan,
    };

    use super::{GpuState, refusal_without_state, status_without_state, unknown_capability};
    use crate::commands::status::{
        AdapterList, CapabilityEntry, CapabilityList, CapabilityState, GpuStatus,
    };
    use crate::model::path::{CAPABILITY_NAME_MAX_BYTES, Technique};

    /// The device of the module: its state, realization, generation, adapter and choice.
    ///
    /// `open`, `off` (no device to read: a host without a window under `gpu.headless = none`
    /// opens none, or the device is closed, the module that owned it gone; `detail` says which)
    /// or `blocked` (no adapter the module may open, and what it misses); the realization and the
    /// generation of API it speaks; the adapter opened; the choice of adapter that named
    /// nothing at the floor, when the rule of `auto` was taken instead; the version of the
    /// system the identities carry.
    #[command(
        name = "gpu.status",
        effect = observe,
        scope = global,
        when_module_off = allow,
        idempotent,
        example(args = "{}"),
    )]
    pub(crate) fn gpu_status(
        _args: &NoArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<GpuStatus, CommandError> {
        match ctx.with_module_state::<GpuState, _>(|state| state.status_now()) {
            Ok(status) => Ok(status),
            Err(missing) => status_without_state(ctx.registry(), missing),
        }
    }

    /// The adapters, each with its identity, kind, memory, displays and verdict.
    ///
    /// Every adapter of the list, in its order: its `id:` and `rank:` as `gpu.adapter.choice`
    /// takes them, its driver and the identity the pipeline cache keeps, its memory and the
    /// displays it drives; under the floor, what it misses and why; and the number of the last
    /// reading `gpu.adapter.reread` asked that is done (`last_reread`), with what it changed.
    #[command(
        name = "gpu.adapter.list",
        effect = observe,
        scope = global,
        when_module_off = allow,
        idempotent,
        requires(gpu),
        example(args = "{}"),
    )]
    pub(crate) fn gpu_adapter_list(
        _args: &NoArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<AdapterList, CommandError> {
        ctx.with_module_state::<GpuState, _>(|state| state.adapters.clone())
            .map_err(|missing| refusal_without_state(ctx.registry(), missing))
    }

    /// What `gpu.adapter.reread` answers.
    #[t3dd_command::command_result]
    #[reflect(name = "gpu.reread_result", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct RereadResult {
        /// Whether the reading waits for the next service point of the module.
        pub(crate) pending: bool,
        /// The number of this reading: it is done once `gpu.adapter.list` shows
        /// `last_reread` at least equal to it.
        pub(crate) reread: u64,
    }

    /// Read the adapters again, at the next service point; answers the number of the reading.
    ///
    /// The answer comes at once, the reading pending, with its number. The module reads the
    /// list of the system again at node S3 of this service lot, off the frame, one reading for
    /// every one asked before it; the reading is done once `gpu.adapter.list` shows
    /// `last_reread` at least equal to its number, the adapters added and removed in
    /// `last_change`, and the fact `gpu.adapter_count` follows when the count changes.
    #[command(
        name = "gpu.adapter.reread",
        effect = control,
        scope = global,
        when_module_off = allow,
        requires(gpu),
        example(args = "{}"),
    )]
    pub(crate) fn gpu_adapter_reread(
        _args: &NoArgs,
        result: &mut RereadResult,
        ctx: &mut ControlCtx<'_>,
    ) -> HandlerResult {
        result.reread = ctx
            .with_module_state::<GpuState, _>(|state| {
                let number = state.ask_reread();
                if let Some(requester) = &state.asked.requester {
                    requester.request();
                }
                number
            })
            .map_err(|missing| refusal_without_state(ctx.registry(), missing))?;
        result.pending = true;
        Ok(Applied::Done)
    }

    /// What `gpu.adapter.reread` would do; without a state of the module, the refusal of the
    /// call, never the promise of a reading.
    #[plan]
    fn gpu_adapter_reread_plan(_args: &NoArgs, ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        ctx.with_module_state::<GpuState, _>(|_| ())
            .map_err(|missing| refusal_without_state(ctx.registry(), missing))?;
        Ok(Plan {
            summary: "the adapters would be read again at the next service point".to_owned(),
            ..Plan::default()
        })
    }

    /// The arguments of `gpu.capability.list`.
    #[t3dd_command::command_args]
    #[reflect(name = "gpu.capability_list_args", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct CapabilityListArgs {
        /// Only the capabilities in this state; every one when absent.
        pub(crate) filter: Option<CapabilityState>,
    }

    /// Each capability of the table of paths: path taken, forced or blocked; the limits read.
    ///
    /// For each capability, in the order of the table: its state (`taken` from what was read,
    /// `forced` by a setting, `blocked`), the path in use, why it is blocked, and the settings
    /// that may force it; then the level of driving by the GPU in use and the limits read.
    #[command(
        name = "gpu.capability.list",
        effect = observe,
        scope = global,
        when_module_off = allow,
        idempotent,
        requires(gpu),
        example(args = "{}"),
        example(args = "{\"filter\":\"blocked\"}"),
    )]
    pub(crate) fn gpu_capability_list(
        args: &CapabilityListArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<CapabilityList, CommandError> {
        ctx.with_module_state::<GpuState, _>(|state| {
            let all = &state.capabilities;
            CapabilityList {
                capabilities: all
                    .capabilities
                    .iter()
                    .filter(|entry| args.filter.is_none_or(|kept| entry.state == kept.name()))
                    .cloned()
                    .collect(),
                indirect_level: all.indirect_level,
                limits: all.limits.clone(),
            }
        })
        .map_err(|missing| refusal_without_state(ctx.registry(), missing))
    }

    /// The arguments of `gpu.capability.get`.
    #[t3dd_command::command_args]
    #[reflect(name = "gpu.capability_get_args", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct CapabilityGetArgs {
        /// The capability, as the table of paths names it.
        #[reflect(length(1..=CAPABILITY_NAME_MAX_BYTES))]
        pub(crate) name: String,
    }

    /// One capability of the table of paths, and what fixes it: read, or forced by a setting.
    ///
    /// Its state, the path in use, why it is blocked, and the settings that may force it.
    #[command(
        name = "gpu.capability.get",
        effect = observe,
        scope = global,
        when_module_off = allow,
        idempotent,
        requires(gpu),
        example(args = "{\"name\":\"binding\"}"),
    )]
    pub(crate) fn gpu_capability_get(
        args: &CapabilityGetArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<CapabilityEntry, CommandError> {
        // The table names it, once; the list of the state follows the order of the table.
        let technique =
            Technique::named(&args.name).ok_or_else(|| unknown_capability(&args.name))?;
        ctx.with_module_state::<GpuState, _>(|state| {
            state
                .capabilities
                .capabilities
                .get(technique.rank())
                .cloned()
        })
        .map_err(|missing| refusal_without_state(ctx.registry(), missing))?
        .ok_or_else(|| unknown_capability(&args.name))
    }
}

/// The public names of the commands of the device of the module `gpu` declared here, written in clear: besides their declarations, the
/// one place they are written, since every other citation takes `<Function>Command::NAME`; a
/// renaming fails here.
#[cfg(test)]
mod declared_names {
    /// The names of the set, in their order.
    const NAMES: [&str; 5] = [
        "gpu.adapter.list",
        "gpu.adapter.reread",
        "gpu.capability.get",
        "gpu.capability.list",
        "gpu.status",
    ];

    #[test]
    fn the_names_of_the_set_are_pinned() {
        let mut names: Vec<&str> = super::set::SET
            .commands
            .iter()
            .map(|decl| decl.name)
            .collect();
        names.sort_unstable();
        assert_eq!(names, NAMES);
    }
}
