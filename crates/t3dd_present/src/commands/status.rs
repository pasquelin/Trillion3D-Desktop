//! The state of the module the commands read, and what they answer (`docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/026-presentation-surface-de-commande.md`
//! §9): every read takes the outputs as the last point of service left them,
//! and their counts without a lock.

use std::sync::Arc;

use t3dd_command::CommandError;
use t3dd_ecs::{Resource, ResourceSet};
use t3dd_platform::WindowId;
use t3dd_reflect::Reflect;
use t3dd_render_graph::RenderOutputId;

use crate::counters::{LostReason, OutputCounters};
use crate::final_pass::{FinalProfile, OutputContent};
use crate::module::{OutputRecord, PresentShared};
use crate::source::ClockPath;

/// The name of the state of the module, as its installation registers it.
pub(crate) const STATE_RESOURCE: &str = <PresentState as Resource>::DECL.desc.stable_name;

/// The state of the module its commands read and ask through.
#[derive(Reflect, Resource)]
#[reflect(name = "present.state")]
pub(crate) struct PresentState {
    #[reflect(skip)]
    pub(crate) shared: Arc<PresentShared>,
}

impl core::fmt::Debug for PresentState {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("PresentState").finish_non_exhaustive()
    }
}

/// The resources of the module `present`, for the registry of the types of its world.
pub(crate) static PRESENT_RESOURCES: ResourceSet = ResourceSet {
    module: crate::MODULE_NAME.0,
    resources: &[PresentState::DECL],
    events: &[],
};

/// Read from `t3dd_base::RAW_HANDLE_TEXT_BYTES`: the longest identifier of a window given in an
/// argument; narrowed exactly, at compile time.
pub(crate) const ID_ARG_MAX_BYTES: u32 =
    t3dd_base::exact_u32_of_usize(t3dd_base::RAW_HANDLE_TEXT_BYTES);

/// The refusal of an output no window of the module has.
pub(crate) fn unknown_output() -> CommandError {
    CommandError::new(
        crate::codes::UNKNOWN_OUTPUT,
        t3dd_base::message!("no output shows images on this window";
            hint_command = super::PresentOutputListCommand::NAME),
    )
}

/// The record of the output of `window` among `outputs`, or the refusal of an unknown output.
fn record_of(outputs: &[OutputRecord], window: WindowId) -> Result<&OutputRecord, CommandError> {
    outputs
        .iter()
        .find(|record| record.window == window)
        .ok_or_else(unknown_output)
}

/// Whether a final pass drew the last image of `record`.
fn drawn(record: &OutputRecord) -> bool {
    record.shared.content() == OutputContent::Drawn
}

/// The window an argument names: a text that does not read as one is a bad argument.
pub(crate) fn window_of(text: &str) -> Result<WindowId, CommandError> {
    WindowId::parse(text).map_err(|_| {
        CommandError::new(
            t3dd_command::codes::INVALID_ARGUMENTS,
            t3dd_base::message!("the argument output is the identifier of a window"),
        )
    })
}

/// Images lost for one reason.
#[t3dd_command::command_result]
#[reflect(name = "present.lost_count", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct LostCount {
    /// The reason.
    #[reflect(trusted)]
    pub reason: String,
    /// The images lost for it.
    pub count: u64,
}

/// What `present.status` says of one output.
#[t3dd_command::command_result]
#[reflect(name = "present.output_status", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct OutputStatus {
    /// Its window, as `window.list` writes it.
    #[reflect(trusted)]
    pub window: String,
    /// `creating`, `running`, `releasing`, `failed` or `ended`.
    #[reflect(trusted)]
    pub state: String,
    /// Its stage, once the conductor added it.
    pub stage: Option<u32>,
    /// The generation of the place of its stage.
    pub generation: Option<u32>,
    /// Its output of the graph of rendering, as `render_graph.status` names it; none before one.
    pub graph_output: Option<String>,
    /// The path of its clock: `display_link`, the signal of its display, or `timer`, the fallback at
    /// the cadence of its display.
    #[reflect(trusted)]
    pub clock: String,
    /// Why: `display_signal`, `no_signal_path` (no surface yet, or a system whose signal is not read),
    /// `link_refused` (`link_refusal` says the code) or `signal_lost` (taken back at the next signal).
    #[reflect(trusted)]
    pub clock_reason: String,
    /// The code that refused the signal of its display.
    #[reflect(trusted)]
    pub link_refusal: Option<String>,
    /// The settings of its signal the system refused: the ones before kept.
    pub link_setting_refused: u64,
    /// The signals of its display missed: none for `present.signal_timeout_periods` periods while
    /// one was awaited.
    pub signal_missed: u64,
    /// The images launched by the conductor.
    pub rendered: u64,
    /// The images presented.
    pub presented: u64,
    /// Those of them shown while the card had skipped commands of theirs: what they show is not
    /// whole (`encode.skipped` of `gpu.status` counts the commands).
    pub presented_incomplete: u64,
    /// Why the last of them was: `faulty` (a command recorded wrong), `object_gone` (a command names
    /// an object gone, or the card refused the image), `not_resident_yet` (a resource still on its
    /// way) or `path_blocked` (a command this card does not encode); absent before the first.
    #[reflect(trusted)]
    pub incomplete_reason: Option<String>,
    /// The images that had nothing to show.
    pub empty: u64,
    /// The images presented late by a loan of the surface.
    pub loan_delayed: u64,
    /// The lists of tapes lost after a fault of a node.
    pub tapes_lost: u64,
    /// The images of the layer let go as no longer fitting it, a replacement refused too.
    pub stale_images: u64,
    /// The images whose image shown was in another format than the output's: nothing copied.
    pub format_mismatch: u64,
    /// The images painted by the processor sent into the output.
    pub painted_sent: u64,
    /// The bytes they sent to the card.
    pub painted_bytes: u64,
    /// The times the upload ring could not take one (no room, or its region not open yet): sent
    /// again by the next image.
    pub painted_refused: u64,
    /// The images in flight, as the stage last read the card: the notices waiting and the
    /// presentations the card had not reached.
    pub in_flight: u32,
    /// The notices of its window lost because their ring was full.
    pub notices_lost: u64,
    /// The notices of size of its window merged into one because their ring was full.
    pub notices_merged: u64,
    /// The images lost, by reason, those counted only.
    pub lost: Vec<LostCount>,
    /// Every restart since the output was made.
    pub restarts: u32,
    /// The restarts counted against `present.output.max_restarts`.
    pub restarts_counted: u32,
    /// The code that failed it last.
    #[reflect(trusted)]
    pub failure: Option<String>,
    /// The command that starts it again, when it failed.
    #[reflect(trusted)]
    pub restart_with: Option<String>,
    /// The surfaces made for its window.
    pub surfaces_made: u64,
    /// The formats its surface announced at the last read of its capabilities.
    pub formats: u32,
    /// The modes of presentation its surface announced then.
    pub present_modes: u32,
    /// The reads of the capabilities of its surface its thread made, of three causes: each one
    /// `present.output.reread` asked, each one a change of the range of the display of its window
    /// caused (its brightness, another display), and each change found when its surface is made
    /// again; a change of another display reads nothing.
    pub capability_reads: u64,
    /// Those of them that found the capabilities or the range changed since the last.
    pub capability_changes: u64,
    /// `present.mode` as applied.
    #[reflect(trusted)]
    pub mode_asked: String,
    /// The mode in service: `fifo_paced`, `mailbox`, `fifo` or `immediate`; absent before its
    /// surface is made.
    #[reflect(trusted)]
    pub mode: Option<String>,
    /// Why it is the one in service.
    #[reflect(trusted)]
    pub mode_reason: Option<String>,
    /// The mode of its surface, as the card says it.
    #[reflect(trusted)]
    pub surface_mode: Option<String>,
    /// `present.images_in_flight` as applied: `auto`, `one` or `two`.
    #[reflect(trusted)]
    pub in_flight_asked: String,
    /// The images that may be in flight now.
    pub in_flight_effective: u32,
    /// Why they are as many: as chosen, `auto` until its rule, or held under the images of the
    /// layer or under `gpu.images_in_flight_capacity`.
    #[reflect(trusted)]
    pub in_flight_reason: String,
    /// Which card drives the display of its window, read when its surface was last made:
    /// `this_device`, `another_card`, `not_said` (the card cannot say), `no_display` (the window
    /// on none) or `unread` (no surface made yet).
    #[reflect(trusted)]
    pub display_card: String,
}

impl OutputStatus {
    /// The status of `record`.
    fn of(record: &OutputRecord) -> Self {
        let shared = &record.shared;
        let counters = &shared.counters;
        let state = shared.state();
        let failed = state == crate::stage::OutputState::Failed;
        let window = record.window.to_string();
        let ([formats, present_modes], capability_reads, capability_changes) =
            shared.capabilities();
        let ring = record.entry.notices.get();
        let mode = shared.mode();
        let (in_flight_effective, in_flight_reason) = shared.in_flight_effective();
        let (presented_incomplete, incomplete_cause) = counters.incomplete();
        Self {
            restart_with: failed.then(|| format!("present.output.run {{\"output\":\"{window}\"}}")),
            window,
            state: state.name().to_owned(),
            stage: record.stage.map(|(stage, _)| u32::from(stage.to_raw())),
            generation: record.stage.map(|(_, generation)| generation),
            graph_output: record.graph.map(RenderOutputId::to_text),
            clock: shared.clock().path().name().to_owned(),
            clock_reason: shared.clock().name().to_owned(),
            link_refusal: record
                .entry
                .link
                .refused()
                .map(|code| code.as_str().to_owned()),
            link_setting_refused: record
                .entry
                .link
                .refusals
                .load(core::sync::atomic::Ordering::Relaxed),
            signal_missed: OutputCounters::read(&counters.signal_missed),
            rendered: OutputCounters::read(&counters.rendered),
            presented: OutputCounters::read(&counters.presented),
            presented_incomplete,
            incomplete_reason: incomplete_cause.map(|cause| cause.name().to_owned()),
            empty: OutputCounters::read(&counters.empty),
            loan_delayed: OutputCounters::read(&counters.loan_delayed),
            tapes_lost: OutputCounters::read(&counters.tapes_lost),
            stale_images: OutputCounters::read(&counters.stale_images),
            format_mismatch: OutputCounters::read(&counters.format_mismatch),
            painted_sent: OutputCounters::read(&counters.painted_sent),
            painted_bytes: OutputCounters::read(&counters.painted_bytes),
            painted_refused: OutputCounters::read(&counters.painted_refused),
            in_flight: shared.in_flight.last_count(),
            notices_lost: ring.map_or(0, |ring| ring.lost()),
            notices_merged: ring.map_or(0, |ring| ring.merged()),
            lost: LostReason::ALL
                .iter()
                .map(|reason| LostCount {
                    reason: reason.name().to_owned(),
                    count: counters.lost(*reason),
                })
                .filter(|count| count.count > 0)
                .collect(),
            restarts: record.restarts.total,
            restarts_counted: record.restarts.counted(),
            failure: record.failure.map(|code| code.as_str().to_owned()),
            surfaces_made: record
                .entry
                .made
                .load(core::sync::atomic::Ordering::Relaxed),
            formats,
            present_modes,
            capability_reads,
            capability_changes,
            display_card: record.entry.display_card().name().to_owned(),
            mode_asked: shared.mode_choice().name().to_owned(),
            mode: mode.map(|mode| mode.mode.name().to_owned()),
            mode_reason: mode.map(|mode| mode.reason.name().to_owned()),
            surface_mode: mode.map(|mode| mode.surface.as_str().to_owned()),
            in_flight_asked: shared.in_flight_asked().name().to_owned(),
            in_flight_effective,
            in_flight_reason: in_flight_reason.name().to_owned(),
        }
    }
}

/// What `present.status` answers.
#[t3dd_command::command_result]
#[reflect(name = "present.status_result", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct PresentStatus {
    /// No module `window`: no window to show images on.
    pub no_window: bool,
    /// No board of the outputs: a host without a conductor poses no stage.
    pub no_output_board: bool,
    /// No device in the module `gpu`.
    pub no_device: bool,
    /// The device has no watcher: no output is posed until another device comes.
    pub device_unwatched: bool,
    /// The stages a full board sent back, deposited again at the next point of service.
    pub stage_requests_refused: u64,
    /// The gates of the image asked of a device: one per device, never asked again of a device
    /// refused for want of a watcher.
    pub gates_asked: u64,
    /// The closings of a window whose surface was slow to go, past
    /// `window.surface_release_warn_ms` each time, said by `window.surface_release_slow`.
    pub slow_releases: u64,
    /// The modes `present.mode` resolved to that a surface refused, the mode before kept.
    pub modes_refused: u64,
    /// The restarts after a failure the module could not pose (the queue of the commands full),
    /// or posed and put aside as they applied (the output started again meanwhile): an output
    /// left failed is said with the command that starts it again.
    pub restarts_unposed: u64,
    /// The outputs, or the one asked.
    pub outputs: Vec<OutputStatus>,
}

/// One line of the table of the paths.
#[t3dd_command::command_result]
#[reflect(name = "present.path_row", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct PathRow {
    /// The capability.
    #[reflect(trusted)]
    pub capability: String,
    /// The path.
    #[reflect(trusted)]
    pub path: String,
    /// `taken` or `blocked`.
    #[reflect(trusted)]
    pub state: String,
    /// Why.
    #[reflect(trusted)]
    pub reason: String,
}

/// What `present.path.list` answers.
#[t3dd_command::command_result]
#[reflect(name = "present.path_list", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct PathList {
    /// The lines.
    pub rows: Vec<PathRow>,
}

/// Fixed (format): why the signals of the other systems are not taken yet.
const SIGNALS_LATER: &str =
    "comes with the surfaces of its system, which the engine does not make yet (presentation-L2)";

/// Fixed (format): why the display link is not taken.
const LINK_ELSEWHERE: &str = "only the systems of Apple have it";

/// Fixed (format): why the timer is taken, or stands behind the signal.
const TIMER_TAKEN: &str =
    "the fallback, at the cadence of the display read, where no signal is read or comes";

/// Fixed (format): why the display link is taken.
const LINK_TAKEN: &str = "the signal of the display of each window";

/// Fixed (format): why the profile of the standard range is taken.
const STANDARD_RANGE: &str = "the range every screen shows";

/// The line of `path` of `capability`, taken or blocked, and why.
fn path_row(capability: &str, path: &str, taken: bool, reason: &str) -> PathRow {
    PathRow {
        capability: capability.to_owned(),
        path: path.to_owned(),
        state: if taken { "taken" } else { "blocked" }.to_owned(),
        reason: reason.to_owned(),
    }
}

/// One output, as `present.output.list` says it.
#[t3dd_command::command_result]
#[reflect(name = "present.output_entry", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct OutputEntry {
    /// Its window.
    #[reflect(trusted)]
    pub window: String,
    /// `window`.
    #[reflect(trusted)]
    pub kind: String,
    /// What its last image holds: `none`, `copied` (the image shown) or `drawn` (by a final pass).
    #[reflect(trusted)]
    pub content: String,
    /// The profile of its final pass; absent while no pass draws it.
    #[reflect(trusted)]
    pub profile: Option<String>,
    /// The tone curve its final pass applies (`present.final.tone_curve`); absent while no pass
    /// draws it.
    #[reflect(trusted)]
    pub tone_curve: Option<String>,
    /// Its state.
    #[reflect(trusted)]
    pub state: String,
    /// The code that failed it last.
    #[reflect(trusted)]
    pub failure: Option<String>,
    /// Every restart since it was made.
    pub restarts: u32,
    /// The images lost on the panic of a consumer of the simulation (`frame.consumer.list` says
    /// which): counted among the images lost too.
    pub consumer_faults: u64,
    /// Its output of the graph of rendering, as the commands `render_graph.*` name it; absent
    /// while it is not open.
    #[reflect(trusted)]
    pub graph_output: Option<String>,
    /// Where its graph stands: `compiling` (its first form), `waiting` (a graph waits for its
    /// exchange), `on_trial` (no image of the new form left yet), `in_force`, or `refused` (the
    /// last one; a form in place draws on).
    #[reflect(trusted)]
    pub graph_state: Option<String>,
    /// The code its last form or its last graph was refused or given up by, while it stands.
    #[reflect(trusted)]
    pub graph_failure: Option<String>,
}

/// What `present.output.list` answers.
#[t3dd_command::command_result]
#[reflect(name = "present.output_list", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct OutputList {
    /// The outputs.
    pub outputs: Vec<OutputEntry>,
}

/// What `present.output.run` and `present.output.reread` answer.
#[t3dd_command::command_result]
#[reflect(name = "present.output_asked", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct OutputAsked {
    /// The output.
    #[reflect(trusted)]
    pub output: String,
    /// Whether something is asked: a restart only of an output that failed, a read only of an
    /// output whose thread runs.
    pub asked: bool,
    /// Its state when asked.
    #[reflect(trusted)]
    pub state: String,
}

impl PresentState {
    /// The state over `shared`.
    pub(crate) fn new(shared: Arc<PresentShared>) -> Self {
        Self { shared }
    }

    /// What `present.status` answers, for `output` alone when named.
    pub(crate) fn status(&self, output: Option<WindowId>) -> Result<PresentStatus, CommandError> {
        use core::sync::atomic::Ordering::Relaxed;
        let shared = &self.shared;
        let outputs: Vec<OutputStatus> = shared
            .outputs()
            .iter()
            .filter(|record| output.is_none_or(|window| record.window == window))
            .map(OutputStatus::of)
            .collect();
        if output.is_some() && outputs.is_empty() {
            return Err(unknown_output());
        }
        Ok(PresentStatus {
            no_window: shared.no_window.load(Relaxed),
            no_output_board: shared.no_output_board.load(Relaxed),
            no_device: shared.no_device.load(Relaxed),
            device_unwatched: shared.device_unwatched.load(Relaxed),
            stage_requests_refused: shared.stage_requests_refused.load(Relaxed),
            gates_asked: shared.gates_asked.load(Relaxed),
            slow_releases: shared.handoff.slow_releases.load(Relaxed),
            modes_refused: shared.handoff.modes_refused.load(Relaxed),
            restarts_unposed: shared.restarts_unposed.load(Relaxed),
            outputs,
        })
    }

    /// What `present.path.list` answers: the lines of the clock, then those of the profiles of the
    /// final pass.
    pub(crate) fn paths() -> PathList {
        let clocks = ClockPath::ALL.iter().map(|path| {
            let taken = *path == ClockPath::OF_THE_TARGET;
            let reason = match path {
                ClockPath::Timer => TIMER_TAKEN,
                ClockPath::DisplayLink if taken => LINK_TAKEN,
                ClockPath::DisplayLink => LINK_ELSEWHERE,
                _ => SIGNALS_LATER,
            };
            path_row("clock", path.name(), taken, reason)
        });
        let profiles = FinalProfile::ALL.iter().map(|profile| {
            let blocked = profile.blocked();
            let reason = blocked.unwrap_or(STANDARD_RANGE);
            path_row("final_profile", profile.name(), blocked.is_none(), reason)
        });
        PathList {
            rows: clocks.chain(profiles).collect(),
        }
    }

    /// What `present.output.list` answers.
    pub(crate) fn outputs(&self) -> OutputList {
        OutputList {
            outputs: self
                .shared
                .outputs()
                .iter()
                .map(|record| OutputEntry {
                    window: record.window.to_string(),
                    kind: "window".to_owned(),
                    content: record.shared.content().name().to_owned(),
                    profile: drawn(record).then(|| FinalProfile::OF_OUTPUTS.name().to_owned()),
                    tone_curve: drawn(record).then(|| record.shared.tone_curve().name().to_owned()),
                    state: record.shared.state().name().to_owned(),
                    failure: record.failure.map(|code| code.as_str().to_owned()),
                    restarts: record.restarts.total,
                    consumer_faults: OutputCounters::read(&record.shared.counters.consumer_faults),
                    graph_output: record.graph.map(RenderOutputId::to_text),
                    graph_state: record
                        .graph_facts
                        .map(|facts| facts.state.name().to_owned()),
                    graph_failure: record
                        .graph_facts
                        .and_then(|facts| facts.failure)
                        .map(|code| code.as_str().to_owned()),
                })
                .collect(),
        }
    }

    /// The output of `window`, its state.
    pub(crate) fn state_of(
        &self,
        window: WindowId,
    ) -> Result<crate::stage::OutputState, CommandError> {
        let outputs = self.shared.outputs();
        record_of(&outputs, window).map(|record| record.shared.state())
    }

    /// Asks the restart of the output of `window`, when it failed.
    /// `after_failure`: posed by the module after a failure (`reason = failure`), the restart
    /// counts against `present.output.max_restarts`; otherwise asked from outside.
    pub(crate) fn restart(
        &self,
        window: WindowId,
        after_failure: bool,
    ) -> Result<OutputAsked, CommandError> {
        let state = self.state_of(window)?;
        let asked = state == crate::stage::OutputState::Failed;
        if asked {
            self.shared.ask_restart(window, after_failure);
        }
        Ok(OutputAsked {
            output: window.to_string(),
            asked,
            state: state.name().to_owned(),
        })
    }

    /// Asks the capabilities of the surface of the output of `window` read again by its thread
    /// of presentation: asked only while a thread runs on it (making its surface, presenting, or
    /// waiting for an older one to go); said not asked otherwise.
    pub(crate) fn reread(&self, window: WindowId) -> Result<OutputAsked, CommandError> {
        let outputs = self.shared.outputs();
        let record = record_of(&outputs, window)?;
        let state = record.shared.state();
        // A thread alive on it, whatever its state: a fresh output not started yet says
        // `creating` with none.
        let asked = record.shared.alive();
        if asked {
            record.shared.ask_reread();
        }
        Ok(OutputAsked {
            output: window.to_string(),
            asked,
            state: state.name().to_owned(),
        })
    }
}
