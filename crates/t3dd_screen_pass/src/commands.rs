//! The command of the domain `screen_pass` and its event (PF.13).

pub(crate) use set::{SET, UNAVAILABLE};

#[t3dd_command::command_set(module = crate::MODULE_NAME)]
mod set {
    use t3dd_command::{CommandError, NoArgs, ObserveCtx};

    use crate::module::ScreenPassState;
    use crate::pipelines::{Draws, reason_of};

    /// One pipeline of the final pass, as `screen_pass.status` says it.
    #[t3dd_command::command_result]
    #[reflect(name = "screen_pass.status_row", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct StatusRow {
        /// The profile it writes: `sdr`, `extended_linear`, `hdr10_pq` or `hlg`.
        #[reflect(trusted)]
        pub profile: String,
        /// The format of the output it writes.
        #[reflect(trusted)]
        pub format: String,
        /// Whether it lays what a painted interface shows over a view; else it draws the view.
        pub covers: bool,
        /// `ready`, `waiting`, `blocked` or `refused`.
        #[reflect(trusted)]
        pub state: String,
        /// Why it does not draw, its code first; absent once it is ready.
        #[reflect(trusted)]
        pub reason: Option<String>,
    }

    /// What `screen_pass.status` answers.
    #[t3dd_command::command_result]
    #[reflect(name = "screen_pass.status_result", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct StatusResult {
        /// One line per profile and format, then those of the covers of a view.
        pub rows: Vec<StatusRow>,
    }

    /// The pipelines of the final pass, by profile and format: ready or not, and why.
    #[command(name = "screen_pass.status", effect = observe, scope = global, idempotent, example(args = "{}"))]
    fn screen_pass_status(
        _args: &NoArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<StatusResult, CommandError> {
        ctx.with_module_state::<ScreenPassState, _>(|state| {
            state.pass.with_lines(|lines| StatusResult {
                rows: lines
                    .iter()
                    .map(|line| StatusRow {
                        profile: line.profile.name().to_owned(),
                        format: line.format.as_str().to_owned(),
                        covers: line.draws == Draws::Covers,
                        state: line.state.name().to_owned(),
                        reason: reason_of(line),
                    })
                    .collect(),
            })
        })
    }

    /// A pipeline of the final pass will not draw: the windows that need it keep their copy.
    ///
    /// Its words: the format of the output by its number (its rank among the formats plus one), then
    /// the code by its number (its rank among the codes of `screen_pass` plus one). Said once as it
    /// happens; `screen_pass.status` says both by name.
    #[event_topic(name = "screen_pass.unavailable")]
    pub(crate) type Unavailable;
}
