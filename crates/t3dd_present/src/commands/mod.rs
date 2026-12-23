//! The commands of the domain `present` this lot carries (`docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/026-presentation-surface-de-commande.md` §9):
//! `present.status`, `present.path.list`, `present.output.list`, `present.output.reread`,
//! `present.output.run`, and the events of an output that fails or starts again.

mod status;

#[cfg(test)]
pub(crate) use set::PresentOutputRereadCommand;
pub(crate) use set::{
    HDR_CHANGED, IN_FLIGHT_CHANGED, MODE_CHANGED, OUTPUT_FAILED, OUTPUT_RESTARTED,
    PresentOutputListCommand, PresentOutputRunCommand, SET,
};
#[cfg(test)]
pub(crate) use status::{OutputAsked, OutputEntry, OutputStatus};
pub(crate) use status::{PRESENT_RESOURCES, PresentState, STATE_RESOURCE};

#[t3dd_command::command_set(module = crate::MODULE_NAME)]
mod set {
    use t3dd_command::{
        Applied, CommandError, ControlCtx, HandlerResult, NoArgs, ObserveCtx, Plan,
    };

    use super::status::{
        OutputAsked, OutputList, PathList, PresentState, PresentStatus, window_of,
    };
    use crate::codes::UNKNOWN_OUTPUT;

    /// The arguments of `present.status`.
    #[t3dd_command::command_args]
    #[reflect(name = "present.status_args", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct StatusArgs {
        /// The output, by the identifier of its window as `window.list` writes it; all when
        /// absent.
        #[reflect(length(0..=super::status::ID_ARG_MAX_BYTES))]
        pub output: Option<String>,
    }

    /// The presentation: its outputs, their images, their losses by reason, their restarts.
    ///
    /// For each output: its state, its stage, the path of its clock, the images launched,
    /// presented and lost by reason, the images in flight, the restarts and the command that
    /// starts a failed one again; for the module, why no output is posed when none is.
    #[command(
        name = "present.status",
        effect = observe,
        scope = global,
        idempotent,
        errors(UNKNOWN_OUTPUT),
        example(args = "{}"),
    )]
    fn present_status(
        args: &StatusArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<PresentStatus, CommandError> {
        let output = args.output.as_deref().map(window_of).transpose()?;
        ctx.with_module_state::<PresentState, _>(|state| state.status(output))?
    }

    /// The paths of the clock and the profiles of the final pass, taken or blocked, and why.
    #[command(
        name = "present.path.list",
        effect = observe,
        scope = global,
        idempotent,
        example(args = "{}"),
    )]
    fn present_path_list(_args: &NoArgs, _ctx: &ObserveCtx<'_>) -> Result<PathList, CommandError> {
        Ok(PresentState::paths())
    }

    /// The outputs: window, state, the failure, the restarts, and where the graph of each stands.
    ///
    /// `graph_output` names the output for the commands `render_graph.*`: its passes, its times.
    #[command(
        name = "present.output.list",
        effect = observe,
        scope = global,
        idempotent,
        example(args = "{}"),
    )]
    pub(crate) fn present_output_list(
        _args: &NoArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<OutputList, CommandError> {
        ctx.with_module_state::<PresentState, _>(PresentState::outputs)
    }

    /// The arguments of the commands that name one output.
    #[t3dd_command::command_args]
    #[reflect(name = "present.output_args", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct OutputArgs {
        /// The output, by the identifier of its window as `window.list` writes it.
        #[reflect(length(1..=super::status::ID_ARG_MAX_BYTES))]
        pub output: String,
    }

    /// Read the capabilities of an output again: its formats and colour spaces, its modes, its range.
    ///
    /// Read by its thread of presentation, off the image, and compared with what its surface
    /// announced as it was made: changed, the surface is configured again and
    /// `present.hdr_changed` is said. Asked only of an output whose thread runs; nothing waits.
    #[command(
        name = "present.output.reread",
        effect = control,
        scope = global,
        errors(UNKNOWN_OUTPUT),
        example(args = "{\"output\":\"0v1\"}"),
    )]
    pub(crate) fn present_output_reread(
        args: &OutputArgs,
        result: &mut OutputAsked,
        ctx: &mut ControlCtx<'_>,
    ) -> HandlerResult {
        let window = window_of(&args.output)?;
        *result = ctx.with_module_state::<PresentState, _>(|state| state.reread(window))??;
        Ok(Applied::Done)
    }

    /// What `present.output.reread` would ask.
    #[plan]
    fn present_output_reread_plan(
        args: &OutputArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        let window = window_of(&args.output)?;
        ctx.with_module_state::<PresentState, _>(|state| state.state_of(window))??;
        Ok(Plan {
            summary:
                "the capabilities of the surface of the output would be read again by its thread"
                    .to_owned(),
            ..Plan::default()
        })
    }

    /// The arguments of `present.output.run`.
    #[t3dd_command::command_args]
    #[reflect(name = "present.output_run_args", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct RunArgs {
        /// The output, by the identifier of its window as `window.list` writes it.
        #[reflect(length(1..=super::status::ID_ARG_MAX_BYTES))]
        pub output: String,
        /// `failure` when the module poses it after a failure of the output: the restart counts
        /// against `present.output.max_restarts`; absent, or given by any other source than the
        /// module's own, asked from outside, the count starts from a base.
        #[reflect(pattern = "^failure$")]
        pub reason: Option<String>,
    }

    /// Start a failed output again: a new thread, a new surface, an image.
    ///
    /// Asked from outside (without `reason`, or with it from any source but the module's own),
    /// its count of restarts starts from a base, the total read on; posed by the module after a
    /// failure (`reason` `failure`), the restart counts against `present.output.max_restarts`.
    /// Without effect on an output that runs, and said.
    #[command(
        name = "present.output.run",
        effect = control,
        scope = global,
        errors(UNKNOWN_OUTPUT),
        example(args = "{\"output\":\"0v1\"}"),
    )]
    pub(crate) fn present_output_run(
        args: &RunArgs,
        result: &mut OutputAsked,
        ctx: &mut ControlCtx<'_>,
    ) -> HandlerResult {
        let window = window_of(&args.output)?;
        // `failure` is the module's own word: from any other source, the restart is one asked
        // from outside.
        let source = ctx.site().invocation().source;
        let reason = args.reason.is_some();
        *result = ctx.with_module_state::<PresentState, _>(|state| {
            state.restart(window, reason && state.shared.handoff.is_own_source(source))
        })??;
        Ok(Applied::Done)
    }

    /// What `present.output.run` would ask.
    #[plan]
    fn present_output_run_plan(args: &RunArgs, ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        let window = window_of(&args.output)?;
        ctx.with_module_state::<PresentState, _>(|state| state.state_of(window))??;
        Ok(Plan {
            summary: "a failed output would start again; one that runs would not change".to_owned(),
            ..Plan::default()
        })
    }

    /// An output failed.
    ///
    /// Its words: the window (its slot, its generation), then its cause by number (the rank of
    /// the code among the codes of `present` plus one, 0 for a code of another domain, which
    /// `present.status` says), then the restarts counted, then `present.output.max_restarts`,
    /// then 1 when a restart follows.
    #[event_topic(name = "present.output_failed")]
    pub(crate) type OutputFailed;

    /// An output started again.
    ///
    /// Its words: the window (its slot, its generation), then the cause of its failure by number
    /// as `present.output_failed` gives it, then the restarts counted, then every restart since
    /// it was made, then 1 for a restart after a failure and 0 for one asked from outside.
    #[event_topic(name = "present.output_restarted")]
    pub(crate) type OutputRestarted;

    /// The capabilities of an output read again changed.
    ///
    /// Its words: the window, then 1 when its surface announces a range past the standard one,
    /// then the bits of the headroom of its display now as a 32-bit float, 0 when the display
    /// does not say it.
    #[event_topic(name = "present.hdr_changed")]
    pub(crate) type HdrChanged;

    /// The mode in service of an output changed.
    ///
    /// Its words: the window, then the mode by its number in `present.mode` (1 `fifo_paced`, 2
    /// `mailbox`, 3 `fifo`, 4 `immediate`), then its reason by its number (0 chosen, 1 a signal
    /// of the display, 2 no signal of the display, 3 neither a signal nor the mailbox, 4 not
    /// carried by the surface); `present.status` says both by name.
    #[event_topic(name = "present.mode_changed")]
    pub(crate) type ModeChanged;

    /// The images an output keeps in flight changed.
    ///
    /// Its words: the window, then the images in flight now, then their reason by its number (0
    /// chosen, 1 `auto` with one image, the work holds in a refresh, 2 `auto` with two, images
    /// were late, 3 `auto` with two, the work is long, 4 held under the images of the layer, 5
    /// held under the capacity of the device); `present.status` says it by name.
    #[event_topic(name = "present.in_flight_changed")]
    pub(crate) type InFlightChanged;
}

/// The public names of the commands `present.*`, written in clear: besides their declarations, the
/// one place they are written, since every other citation takes `<Function>Command::NAME`; a
/// renaming fails here.
#[cfg(test)]
mod declared_names {
    /// The names of the set, in their order.
    const NAMES: [&str; 5] = [
        "present.output.list",
        "present.output.reread",
        "present.output.run",
        "present.path.list",
        "present.status",
    ];

    #[test]
    fn the_names_of_the_set_are_pinned() {
        t3dd_command::test_support::assert_names_pinned(&super::set::SET, &NAMES);
    }
}
