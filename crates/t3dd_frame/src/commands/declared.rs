//! The commands `frame.*` that read the state of the loop (`docs/design/frame.md` §9): global,
//! immediate, read on the caller's thread from the board the conductor writes at each cycle,
//! which the host publishes with the registry (`StatusReader`).

pub use set::{
    ActivityClearArgs, ActivityClearResult, ActivityHolderEntry, ActivityListArgs,
    ActivityPlaceEntry, ActivityStageEntry, ConductorEntry, FrameEventWords, FrameStatus,
    OUTPUT_ACTIVITY_RELEASED, OUTPUT_ADDED, OUTPUT_REMOVED, OutputActivityList, OutputEntry, SET,
    SourceEntry, StatusArgs, TrackArgs, TrackEntry, TrackList, TrackListEntry, ViewRunEntry,
};

#[t3dd_command::command_set]
mod set {
    use core::convert::Infallible;
    use core::ops::ControlFlow;

    use t3dd_base::{Rate, TrackId};
    use t3dd_collections::NameId;
    use t3dd_command::{CommandError, ControlCtx, NoArgs, ObserveCtx, Plan, published};

    use super::super::board::{
        ConductorRecord, CycleCounts, OutputRecord, StatusReader, TrackRecord, ViewRecord, count_of,
    };
    use crate::clock::{ClockMode, StepMode};
    use crate::clock_source::ClockSourceKind;
    use crate::conductor::codes::{UNKNOWN_ACTIVITY_HOLDER, UNKNOWN_OUTPUT};
    use crate::conductor::{
        ImageReason, LotKind, OutputBoard, OutputId, OutputRedraw, StageActivityView, WaitMethod,
        WaitPrecision,
    };
    use crate::track::codes::UNKNOWN_TRACK;

    /// Fixed (format): the longest name of a track an argument gives, the highest bound of
    /// `name.max_bytes`, which bounds the name of a track: a name the table holds is never
    /// refused for its length, whatever that setting is.
    const TRACK_ARG_MAX_BYTES: u32 = t3dd_collections::settings::NAME_MAX_BYTES_HIGHEST;

    /// The board the host published, or why there is none.
    fn reader_of(ctx: &ObserveCtx<'_>) -> Result<StatusReader, CommandError> {
        published::<StatusReader>(ctx.registry())
            .cloned()
            .ok_or_else(|| {
                CommandError::new(
                    t3dd_command::codes::UNAVAILABLE,
                    t3dd_base::message!("this host runs no frame loop: the commands of the domain `frame` have nothing to read"),
                )
            })
    }

    /// The record of the conductor, or why there is none yet.
    fn conductor_of(reader: &StatusReader) -> Result<ConductorRecord, CommandError> {
        reader.conductor().ok_or_else(|| {
            CommandError::new(
                t3dd_command::codes::UNAVAILABLE,
                t3dd_base::message!(
                    "the frame loop has not run a cycle yet: its state is not written"
                ),
            )
        })
    }

    /// The track `text` names: the track of that exact name first, else the track of that
    /// number, so that a track named `7` is reached by its name beside the track numbered 7.
    fn find_track(reader: &StatusReader, text: &str) -> Result<TrackRecord, CommandError> {
        // A text never interned names no track: no walk. Else the walk stops at the track
        // found, the tracks after it not read.
        let by_name = t3dd_collections::find_name(text).and_then(|name| {
            reader
                .tracks(|record| {
                    if record.name == name.raw() {
                        ControlFlow::Break(record)
                    } else {
                        ControlFlow::Continue(())
                    }
                })
                .break_value()
        });
        let found = by_name.or_else(|| {
            text.parse::<u16>()
                .ok()
                .and_then(|raw| reader.track(TrackId::from_raw(raw)))
        });
        found.ok_or_else(|| {
            CommandError::new(
                UNKNOWN_TRACK,
                t3dd_base::message!("no track has this number or this name"; hint_command = "frame.track.list"),
            )
        })
    }

    /// The text of the interned name numbered `raw`.
    fn name_of(raw: u32) -> &'static str {
        NameId::from_raw(raw).map_or("", NameId::text)
    }

    /// The text of the rate `num / den`.
    fn rate_text(num: u32, den: u32) -> String {
        Rate::new(num, den).map_or_else(|_| String::new(), |rate| rate.to_string())
    }

    /// The text form of a step mode.
    const fn step_mode_text(mode: StepMode) -> &'static str {
        match mode {
            StepMode::Fixed => "fixed",
            StepMode::Variable => "variable",
        }
    }

    /// The text form of a clock mode, the name `frame.clock_mode` gives it.
    const fn clock_mode_text(mode: ClockMode) -> &'static str {
        match mode {
            ClockMode::Realtime => "realtime",
            ClockMode::AsFastAsPossible => "as_fast_as_possible",
            ClockMode::Lockstep => "lockstep",
            ClockMode::External => "external",
        }
    }

    /// The text form of a way of waiting.
    const fn wait_method_text(method: WaitMethod) -> &'static str {
        match method {
            WaitMethod::Park => "park",
            WaitMethod::ParkThenSpin => "park_then_spin",
            WaitMethod::HelperSleep => "helper_sleep",
            WaitMethod::FutexDeadline => "futex_deadline",
        }
    }

    /// The text form of a kind of external source.
    const fn source_kind_text(kind: ClockSourceKind) -> &'static str {
        match kind {
            ClockSourceKind::Test => "test",
            ClockSourceKind::Genlock => "genlock",
            ClockSourceKind::Timecode => "timecode",
            ClockSourceKind::Ptp => "ptp",
            ClockSourceKind::XrRuntime => "xr_runtime",
            ClockSourceKind::Audio => "audio",
        }
    }

    /// One track, as `frame.status` and `frame.track.describe` give it.
    #[t3dd_command::command_result]
    #[reflect(name = "frame.track_entry", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct TrackEntry {
        /// Its number.
        pub track: u32,
        /// Its name.
        #[reflect(untrusted)]
        pub name: String,
        /// Whether it is the main track: the one whose lots of service carry the service of the
        /// settings.
        pub main: bool,
        /// Its role: `authority`, `mirror`, `predicting` or `view`.
        #[reflect(trusted)]
        pub role: String,
        /// The track its role follows, if any.
        pub authority: Option<u32>,
        /// The group it pauses and resumes with, if any.
        pub group: Option<u32>,
        /// Whether it plays: `awake`, `asleep` or `paused`.
        #[reflect(trusted)]
        pub state: String,
        /// Asleep, the first step not played; paused, the first step it has not played.
        pub state_tick: Option<u64>,
        /// Asleep, the step it wakes at by itself, if one was asked.
        pub wakes_at: Option<u64>,
        /// Its next step.
        pub next_tick: u64,
        /// The simulated instant its next step starts at, in nanoseconds.
        pub sim_time_ns: u64,
        /// Its rate, steps per second, a whole number or a fraction.
        #[reflect(trusted)]
        pub rate: String,
        /// Its steps: `fixed` or `variable`.
        #[reflect(trusted)]
        pub step_mode: String,
        /// How its steps become due: `realtime`, `as_fast_as_possible`, `lockstep` or
        /// `external`.
        #[reflect(trusted)]
        pub clock_mode: String,
        /// Its speed against real time.
        pub time_scale: f64,
        /// The most steps one lot plays, in effect: the setting, or its rule within its bounds.
        pub max_ticks_per_job: u32,
        /// The most steps due and not begun before the rest is dropped, in effect.
        pub max_backlog_ticks: u32,
        /// The most steps published and not yet shown, in effect.
        pub max_pending_ticks: u32,
        /// In lockstep, the steps of one image, in effect.
        pub lockstep_substeps: u32,
        /// The times it dropped time (`frame.time_dropped`).
        pub drops: u64,
        /// The steps it dropped.
        pub dropped_ticks: u64,
        /// The real time it dropped, in nanoseconds.
        pub dropped_ns: u64,
        /// The steps it played.
        pub steps_played: u64,
        /// The steps it skipped asleep, as if they were played.
        pub steps_slept: u64,
        /// The sleeps it asked in a mode of its clock that keeps it awake (lockstep, external,
        /// a variable step).
        pub sleeps_held: u64,
        /// The slots of its ring asked (`frame.pipeline.slots`).
        pub pipeline_slots_asked: u32,
        /// The slots of its ring in effect: at least those its rate needs under the phase
        /// master.
        pub pipeline_slots: u32,
        /// Whether a lot of it is in flight.
        pub in_flight: bool,
        /// Whether, in lockstep, it waits for an output stage: none is held, so it plays no step
        /// and its game time stays still until a stage is added.
        pub waits_for_output: bool,
        /// Its lots of steps launched.
        pub step_lots: u64,
        /// Its lots of service launched.
        pub service_lots: u64,
        /// Its lots of steps the scheduler refused, tried again.
        pub step_lots_refused: u64,
        /// Its lots of service the scheduler refused, tried again.
        pub service_lots_refused: u64,
        /// How many entries wait in its dated queue.
        pub dated_entries: u32,
        /// What its next step waits for: `at` a real instant, `now`, `next_image`,
        /// `next_beat`.
        #[reflect(trusted)]
        pub due: String,
        /// The real instant its next step is due, when it is due at one, in nanoseconds.
        pub due_at_ns: Option<u64>,
    }

    impl TrackEntry {
        /// The entry of `record`, under a conductor whose main track is `main`.
        fn of(record: &TrackRecord, main: Option<u16>) -> Self {
            Self {
                track: u32::from(record.track),
                name: name_of(record.name).to_owned(),
                main: main == Some(record.track),
                role: record.role.as_str().to_owned(),
                authority: record.authority.map(u32::from),
                group: record.group.map(u32::from),
                state: record.state.as_str().to_owned(),
                state_tick: record.state_tick,
                wakes_at: record.wakes_at,
                next_tick: record.next_tick,
                sim_time_ns: record.sim_ns,
                rate: rate_text(record.rate_num, record.rate_den),
                step_mode: step_mode_text(record.step_mode).to_owned(),
                clock_mode: clock_mode_text(record.clock_mode).to_owned(),
                time_scale: f64::from_bits(record.speed_bits),
                max_ticks_per_job: record.max_ticks_per_job,
                max_backlog_ticks: record.max_backlog_ticks,
                max_pending_ticks: record.max_pending_ticks,
                lockstep_substeps: record.lockstep_substeps,
                drops: record.drops,
                dropped_ticks: record.dropped_ticks,
                dropped_ns: record.dropped_ns,
                steps_played: record.steps_played,
                steps_slept: record.steps_slept,
                sleeps_held: record.sleeps_held,
                pipeline_slots_asked: record.slots_asked,
                pipeline_slots: record.slots,
                in_flight: record.in_flight,
                waits_for_output: record.waits_for_output,
                step_lots: record.step_lots,
                service_lots: record.service_lots,
                step_lots_refused: record.step_lots_refused,
                service_lots_refused: record.service_lots_refused,
                dated_entries: record.dated,
                due: record.due.as_str().to_owned(),
                due_at_ns: record.due_at,
            }
        }
    }

    /// The external source that drives the loop.
    #[t3dd_command::command_result]
    #[reflect(name = "frame.source_entry", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct SourceEntry {
        /// What it is: `test`, `genlock`, `timecode`, `ptp`, `xr_runtime` or `audio`.
        #[reflect(trusted)]
        pub kind: String,
        /// The rate of its beats.
        #[reflect(trusted)]
        pub rate: String,
        /// Whether it is lost: the tracks it drove run in real time.
        pub lost: bool,
        /// The beats it sent.
        pub beats: u64,
        /// The times it was lost (`frame.clock_source_lost`).
        pub losses: u64,
        /// The times it came back (`frame.clock_source_restored`).
        pub restorations: u64,
    }

    /// The conductor, as `frame.status` gives it.
    #[t3dd_command::command_result]
    #[reflect(name = "frame.conductor_entry", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct ConductorEntry {
        /// The instant of its last cycle, in nanoseconds.
        pub now_ns: u64,
        /// The instant it sleeps until, in nanoseconds; none: until something wakes it.
        pub deadline_ns: Option<u64>,
        /// Its cycles.
        pub cycles: u64,
        /// Its wakes at a deadline.
        pub wakes_at_deadline: u64,
        /// Its wakes before a deadline, by a lot that came back or a command.
        pub wakes_woken: u64,
        /// The sleeps it skipped because a lot was already back, or, at rest, because the
        /// system had asked for an image already: a cycle followed at once.
        pub sleeps_skipped: u64,
        /// The lots in flight.
        pub in_flight: u64,
        /// The lots of steps the scheduler refused, tried again (`frame.run_refused`).
        pub step_lots_refused: u64,
        /// The lots of service the scheduler refused, tried again.
        pub service_lots_refused: u64,
        /// The images the scheduler refused, tried again.
        pub image_lots_refused: u64,
        /// The lots of steps that failed (`frame.stage_failed`): their track paused.
        pub step_lots_failed: u64,
        /// The lots of service that failed: their track paused.
        pub service_lots_failed: u64,
        /// The images that failed.
        pub image_lots_failed: u64,
        /// The cycles the main track's lot of service was held back by a mailbox
        /// (`frame.settings.held_back`).
        pub settings_held_back: u64,
        /// The lots of no step launched for a paused track with settings to apply.
        pub settings_only_lots: u64,
        /// The sleeping tracks woken by settings.
        pub woken_by_settings: u64,
        /// The lots that found no slot of their track to write in.
        pub slot_blocked: u64,
        /// The lots held back by `frame.pipeline.max_pending_ticks`.
        pub pending_blocked: u64,
        /// The graphs of service the scheduler refused to install.
        pub service_graphs_refused: u64,
        /// The main track, if any.
        pub main_track: Option<u32>,
        /// The output stage that sets the phase of the simulation, if any.
        pub phase_master: Option<u32>,
        /// Whether `frame.output.phase_master` named no stage and the loop took `main`, or
        /// the first stage (`frame.phase_master_fallback`).
        pub phase_master_fallback: bool,
        /// The lateness of its wakes at the 99th centile, in nanoseconds, computed when read.
        pub wait_p99_ns: u64,
        /// The lateness of its wakes at the 99.9th centile, in nanoseconds.
        pub wait_p999_ns: u64,
        /// How it waits: `park`, `park_then_spin`, `helper_sleep` or `futex_deadline`.
        #[reflect(trusted)]
        pub wait_method: String,
        /// The wakes at a deadline its precision is measured on.
        pub wait_samples: u32,
        /// The period of an image it aims at, in nanoseconds, if any.
        pub frame_period_ns: Option<u64>,
        /// The external source that drives the loop, if one does.
        pub clock_source: Option<SourceEntry>,
        /// The drains of the journal refused at rest, in the process: each woke the loop.
        pub drains_refused: u64,
        /// The swaps of the game code done.
        pub swaps: u64,
        /// The swaps of the game code that failed.
        pub swaps_failed: u64,
        /// The swaps whose pause or photo passed its cap (`frame.reload_overran`).
        pub swaps_overran: u64,
        /// The lots of service of the main track whose node S2 ended past the budget of the
        /// lot.
        pub overran: u64,
        /// What the last lot of service of the main track took up to the end of node S2, in
        /// nanoseconds.
        pub s2_ns: u64,
        /// The times node S1 read the budget of the lot again in the copies of the main track:
        /// at its first lot, then only after a version was applied to them.
        pub budget_reads: u64,
        /// The tracks born at node S2 and added.
        pub births: u64,
        /// The births refused: by the table, by node S2, or when added.
        pub births_refused: u64,
        /// The graphs of steps a lot of service bound that the scheduler refused to install:
        /// the graph before stays.
        pub step_graphs_refused: u64,
        /// The reloads of the clock of a track put in place: its bounds, its steps per image
        /// and the ring they ask, back with its lot of service.
        pub clock_reloads: u64,
        /// The reloads of the clock of a track its world refused, waiting for its next lot of
        /// service.
        pub clock_reloads_refused: u64,
        /// The cycles that found an image asked by the system: a request, an image asked again
        /// after the scheduler refused it, or an empty pass. Never a cycle without a request.
        pub system_image_requests: u64,
        /// The requests of an image by the system that woke it at rest; in play, a request
        /// wakes nothing.
        pub system_image_wakes: u64,
        /// The lots of service of the main track that came back having done nothing: a source
        /// of lots for nothing, the first of each series said in the journal.
        pub service_lots_idle: u64,
        /// The output stages added: before the loop, or at the request of a module through the
        /// board of the outputs.
        pub stages_added: u64,
        /// The output stages removed: the lease of their module dropped, or the conductor
        /// closed.
        pub stages_removed: u64,
        /// The requests of stages given back to their module: every case of answer or place of
        /// the queue taken, or the conductor closed. The module asks again.
        pub stage_requests_refused: u64,
        /// The requests of stages whose lease dropped before the conductor applied them.
        pub stage_requests_cancelled: u64,
        /// The requests of stages in flight: deposited, and whose answer their module has not
        /// read yet.
        pub stage_requests_in_flight: u32,
        /// The bound of the requests in flight (`frame.output.stage_requests_max`).
        pub stage_requests_max: u32,
        /// The cycles at which a stage due waited for the image of its group out: two outputs of
        /// one graphics card, whose images leave in turn.
        pub group_waits: u64,
    }

    impl ConductorEntry {
        /// The entry of the record `record` of the conductor, of the counts `cycle` of its
        /// last cycle, and of the precision `wait` of its wakes, each read apart.
        fn of(record: &ConductorRecord, cycle: &CycleCounts, wait: Option<WaitPrecision>) -> Self {
            Self {
                now_ns: cycle.now,
                deadline_ns: cycle.deadline,
                cycles: cycle.cycles,
                wakes_at_deadline: cycle.wakes_at_deadline,
                wakes_woken: cycle.wakes_woken,
                sleeps_skipped: cycle.sleeps_skipped,
                in_flight: cycle.in_flight,
                step_lots_refused: count_of(&record.run_refused, LotKind::Step),
                service_lots_refused: count_of(&record.run_refused, LotKind::Service),
                image_lots_refused: count_of(&record.run_refused, LotKind::Image),
                step_lots_failed: count_of(&record.stage_failed, LotKind::Step),
                service_lots_failed: count_of(&record.stage_failed, LotKind::Service),
                image_lots_failed: count_of(&record.stage_failed, LotKind::Image),
                settings_held_back: record.settings_held_back,
                settings_only_lots: record.settings_only_lots,
                woken_by_settings: record.woken_by_settings,
                slot_blocked: record.slot_blocked,
                pending_blocked: record.pending_blocked,
                service_graphs_refused: record.service_graphs_refused,
                main_track: record.main_track.map(u32::from),
                phase_master: record.phase_master.map(u32::from),
                phase_master_fallback: record.master_fell_back,
                wait_p99_ns: wait.map_or(0, |wait| wait.p99_ns),
                wait_p999_ns: wait.map_or(0, |wait| wait.p999_ns),
                wait_method: wait_method_text(record.wait_method).to_owned(),
                wait_samples: wait.map_or(0, |wait| wait.samples),
                frame_period_ns: record.frame_period_ns,
                clock_source: record.source.map(|kind| SourceEntry {
                    kind: source_kind_text(kind).to_owned(),
                    rate: rate_text(record.source_num, record.source_den),
                    lost: record.source_lost,
                    beats: cycle.source_beats,
                    losses: record.source_losses,
                    restorations: record.source_restorations,
                }),
                drains_refused: record.drains_refused,
                swaps: record.swaps,
                swaps_failed: record.swaps_failed,
                swaps_overran: record.swaps_overran,
                overran: record.overran,
                s2_ns: record.s2_ns,
                budget_reads: record.budget_reads,
                births: record.births,
                births_refused: record.births_refused,
                step_graphs_refused: record.step_graphs_refused,
                clock_reloads: record.clock_reloads,
                clock_reloads_refused: record.clock_reloads_refused,
                system_image_requests: record.system_image_requests,
                system_image_wakes: record.system_image_wakes,
                service_lots_idle: record.service_lots_idle,
                stages_added: record.stages_added,
                stages_removed: record.stages_removed,
                stage_requests_refused: record.stage_requests_refused,
                stage_requests_cancelled: record.stage_requests_cancelled,
                stage_requests_in_flight: record.stage_requests_in_flight,
                stage_requests_max: record.stage_requests_max,
                group_waits: record.group_waits,
            }
        }
    }

    /// One output stage, as `frame.status` gives it.
    #[t3dd_command::command_result]
    #[reflect(name = "frame.output_entry", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct OutputEntry {
        /// Its number: its place, which a stage added after it was removed may take again.
        pub output: u32,
        /// The generation of its place: one higher for each stage that held it before.
        pub generation: u32,
        /// Whether it leaves: the lease of its module dropped, and it goes once its image is
        /// home.
        pub leaving: bool,
        /// Its group of images, if it has one: the outputs of one graphics card, whose images
        /// are never out together and leave in turn.
        pub group: Option<u32>,
        /// Whether it sets the phase of the simulation.
        pub phase_master: bool,
        /// Its images launched.
        pub images: u64,
        /// Its images the scheduler refused, tried again.
        pub images_refused: u64,
        /// The steps it skipped to show newer ones (`frame.output.steps_skipped`).
        pub steps_skipped: u64,
        /// The time of its last image on the processor, in nanoseconds.
        pub cpu_ns: u64,
        /// The time of its last image on the graphics card, when the stage reported it.
        pub gpu_ns: Option<u64>,
        /// The time between the starts of its last two images, in nanoseconds.
        pub period_ns: u64,
        /// How it draws (`frame.output.redraw`): `on_demand`, `continuous`, or `while_awake`, the
        /// rule of transition until the presentation gives each stage its setting.
        #[reflect(trusted)]
        pub redraw: String,
        /// Why its last image left: `changed_step`, `interpolating`, `input`, `activity`,
        /// `request`, `dated_request` or `continuous`; none before its first image.
        #[reflect(trusted)]
        pub last_image_reason: Option<String>,
        /// When its last image left, on the clock of the engine, in nanoseconds.
        pub last_image_ns: Option<u64>,
        /// Since when it rests, on the clock of the engine, in nanoseconds: none while it draws.
        pub resting_since_ns: Option<u64>,
        /// Who holds its activity now: the places with a hold out, each with its module
        /// (`frame.output.activity.list` says each place taken).
        pub activity_holders: Vec<ActivityHolderEntry>,
        /// A stage that may skip: whether it counts as hidden now, not resting and shown by no
        /// image for longer than `frame.output.hidden_after_ms` and
        /// `frame.output.hidden_after_periods` of its periods; a hidden stage costs nothing more.
        pub hidden: bool,
        /// A stage that may skip: its run of publications on each track.
        pub runs: Vec<ViewRunEntry>,
    }

    /// The run of publications of a view on one track, as `frame.status` gives it.
    #[t3dd_command::command_result]
    #[reflect(name = "frame.output_run_entry", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct ViewRunEntry {
        /// The track, by its number.
        pub track: u32,
        /// Its run: `open` (it holds every change of the track), `owing` (it lost something,
        /// which every lot of steps of the track carries until it reads it), `awaiting` (a
        /// complete publication is on its way to it) or `closed` (hidden, it holds nothing sure
        /// and asks the scene again when it draws).
        #[reflect(trusted)]
        pub run: String,
        /// The complete publications its run opened on: one when the view is added, one more
        /// each time it comes back from hidden or was taken back.
        pub complete_publications: u64,
    }

    /// One holder of the activity of a stage, as `frame.status` gives it.
    #[t3dd_command::command_result]
    #[reflect(name = "frame.output_activity_holder", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct ActivityHolderEntry {
        /// The module of the place.
        #[reflect(untrusted)]
        pub module: String,
        /// Its holder, as the module named it.
        #[reflect(untrusted)]
        pub holder: String,
    }

    impl OutputEntry {
        /// The entry of `record`, with the places of `activities` and the runs of its views on
        /// the tracks said, `views`, sorted by stage; `now`, the instant of the last cycle.
        fn of(
            record: &OutputRecord,
            activities: &[StageActivityView],
            (views, now): (&[ViewRecord], u64),
        ) -> Self {
            let from = views.partition_point(|view| view.output < record.output);
            let to = views.partition_point(|view| view.output <= record.output);
            Self {
                hidden: record.hidden_after_ns.is_some_and(|after| now > after),
                runs: views
                    .get(from..to)
                    .unwrap_or_default()
                    .iter()
                    .map(|view| ViewRunEntry {
                        track: u32::from(view.track),
                        run: view.state.as_str().to_owned(),
                        complete_publications: view.completes,
                    })
                    .collect(),
                output: u32::from(record.output),
                generation: record.generation,
                leaving: record.leaving,
                group: record.group,
                phase_master: record.master,
                images: record.images,
                images_refused: record.images_refused,
                steps_skipped: record.steps_skipped,
                cpu_ns: record.cpu_ns,
                gpu_ns: record.gpu_ns,
                period_ns: record.period_ns,
                redraw: redraw_text(record.redraw).to_owned(),
                last_image_reason: record.reason.and_then(reason_text).map(str::to_owned),
                last_image_ns: record.last_image_ns,
                resting_since_ns: record.rested_at_ns,
                activity_holders: activities
                    .iter()
                    .filter(|stage| stage.output == record.output)
                    .flat_map(|stage| &stage.places)
                    .filter(|place| place.holds > 0)
                    .map(|place| ActivityHolderEntry {
                        module: place.module.to_owned(),
                        holder: place.holder.to_owned(),
                    })
                    .collect(),
            }
        }
    }

    /// The text of a rule of drawing.
    fn redraw_text(rank: u64) -> &'static str {
        usize::try_from(rank)
            .ok()
            .and_then(|rank| OutputRedraw::ALL.get(rank))
            .map_or("", |redraw| redraw.name())
    }

    /// The text of the reason of rank `rank`.
    fn reason_text(rank: u64) -> Option<&'static str> {
        let rank = usize::try_from(rank).ok()?;
        ImageReason::ALL.get(rank).map(|reason| reason.name())
    }

    /// The board of the outputs the host published, or why there is none.
    fn output_board_of(registry: &t3dd_command::Registry) -> Result<&OutputBoard, CommandError> {
        published::<OutputBoard>(registry).ok_or_else(|| {
            CommandError::new(
                t3dd_command::codes::UNAVAILABLE,
                t3dd_base::message!(
                    "this host has no board of the outputs: no stage holds an activity"
                ),
            )
        })
    }

    /// The stage of number `output`, within the numbers of a stage.
    fn output_of(output: u32) -> Result<OutputId, CommandError> {
        u16::try_from(output)
            .map(OutputId)
            .map_err(|_| no_output(output))
    }

    /// No output stage of number `output`.
    fn no_output(output: u32) -> CommandError {
        CommandError::new(
            UNKNOWN_OUTPUT,
            t3dd_base::message!("no output stage {output}", output = output;
                                hint = "read the stages"; hint_command = "frame.status"),
        )
    }

    /// The arguments of `frame.output.activity.list`.
    #[t3dd_command::command_args]
    #[reflect(name = "frame.output_activity_list_args", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct ActivityListArgs {
        /// Only this output stage, by its number; every stage when absent.
        #[reflect(range(0..=65535))]
        pub output: Option<u32>,
    }

    /// One place of activity, as `frame.output.activity.list` gives it.
    #[t3dd_command::command_result]
    #[reflect(name = "frame.output_activity_place", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct ActivityPlaceEntry {
        /// Its holder, as its module named it.
        #[reflect(untrusted)]
        pub holder: String,
        /// The module that holds it.
        #[reflect(untrusted)]
        pub module: String,
        /// Its holds out.
        pub holds: u64,
        /// For how long the place is taken, in nanoseconds.
        pub taken_for_ns: u64,
        /// The generation of its holds: it moves on at each reset.
        pub generation: u64,
    }

    /// One output stage, as `frame.output.activity.list` gives it.
    #[t3dd_command::command_result]
    #[reflect(name = "frame.output_activity_stage", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct ActivityStageEntry {
        /// Its number.
        pub output: u32,
        /// How it draws: `on_demand`, `continuous` or `while_awake`; empty before the conductor's
        /// first cycle.
        #[reflect(trusted)]
        pub redraw: String,
        /// Since when it rests, on the clock of the engine, in nanoseconds: none while it draws.
        pub resting_since_ns: Option<u64>,
        /// Why its last image left.
        #[reflect(trusted)]
        pub last_image_reason: Option<String>,
        /// The holds out on every place.
        pub holds: u64,
        /// Its places (`frame.output.activity_holders_max` when it was added).
        pub places_max: u32,
        /// The places refused at that bound (`frame.activity_holders_full`).
        pub refused: u64,
        /// The resets of a place (`frame.output.activity.clear`).
        pub resets: u64,
        /// The places taken.
        pub places: Vec<ActivityPlaceEntry>,
    }

    /// What `frame.output.activity.list` answers.
    #[t3dd_command::command_result]
    #[reflect(name = "frame.output_activity_list", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct OutputActivityList {
        /// The stages, in the order of their numbers.
        pub outputs: Vec<ActivityStageEntry>,
    }

    /// Activities of the output stages: who keeps each stage drawing, and whether it rests.
    ///
    /// Per stage: whether it rests and since when, why its last image left, each place of activity
    /// taken (its holder, its module, its holds, for how long, its generation), the places refused
    /// at the bound and the resets. A stage that draws on demand draws while a hold is out.
    #[command(
        name = "frame.output.activity.list",
        effect = observe,
        phase = immediate,
        scope = global,
        idempotent,
        errors(UNKNOWN_OUTPUT),
        example(args = "{}"),
    )]
    fn frame_output_activity_list(
        args: &ActivityListArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<OutputActivityList, CommandError> {
        let board = output_board_of(ctx.registry())?;
        let output = args.output.map(output_of).transpose()?;
        // The state of drawing of each stage, as the last cycle of the conductor left it: none
        // before its first cycle, or in a host that publishes no board of the state.
        let mut drawn = Vec::new();
        if let Some(reader) = published::<StatusReader>(ctx.registry()) {
            reader.outputs(|record| drawn.push(record));
        }
        let stages = board.list(output);
        if let Some(output) = output
            && stages.is_empty()
        {
            return Err(no_output(u32::from(output.to_raw())));
        }
        let outputs = stages
            .into_iter()
            .map(|stage| {
                let record = drawn.iter().find(|record| record.output == stage.output);
                ActivityStageEntry {
                    output: u32::from(stage.output),
                    redraw: record
                        .map(|record| redraw_text(record.redraw).to_owned())
                        .unwrap_or_default(),
                    resting_since_ns: record.and_then(|record| record.rested_at_ns),
                    last_image_reason: record
                        .and_then(|record| record.reason)
                        .and_then(reason_text)
                        .map(str::to_owned),
                    holds: stage.total,
                    places_max: stage.bound,
                    refused: stage.refused,
                    resets: stage.resets,
                    places: stage
                        .places
                        .into_iter()
                        .map(|place| ActivityPlaceEntry {
                            holder: place.holder.to_owned(),
                            module: place.module.to_owned(),
                            holds: place.holds,
                            taken_for_ns: place.since_ns,
                            generation: place.generation,
                        })
                        .collect(),
                }
            })
            .collect();
        Ok(OutputActivityList { outputs })
    }

    /// The arguments of `frame.output.activity.clear`.
    #[t3dd_command::command_args]
    #[reflect(name = "frame.output_activity_clear_args", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct ActivityClearArgs {
        /// The output stage, by its number.
        #[reflect(range(0..=65535))]
        pub output: u32,
        /// The module of the place, as `frame.output.activity.list` names it.
        #[reflect(length(1..=TRACK_ARG_MAX_BYTES))]
        pub module: String,
        /// The holder whose holds are cleared, as `frame.output.activity.list` names it.
        #[reflect(length(1..=TRACK_ARG_MAX_BYTES))]
        pub holder: String,
    }

    /// What `frame.output.activity.clear` answers.
    #[t3dd_command::command_result]
    #[reflect(name = "frame.output_activity_clear_result", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct ActivityClearResult {
        /// The output stage.
        pub output: u32,
        /// The module of the place.
        #[reflect(untrusted)]
        pub module: String,
        /// The holder.
        #[reflect(untrusted)]
        pub holder: String,
        /// The holds cleared.
        pub holds: u64,
    }

    /// Clear the holds of one place of activity, which stays taken.
    ///
    /// For a module still running whose hold stayed out (a task blocked): the generation of the
    /// holds of the place moves on, its key stays valid, and the holds that follow count. The
    /// holds cleared do not come back; the module takes a hold again if its output still moves.
    #[command(
        name = "frame.output.activity.clear",
        effect = control,
        phase = immediate,
        scope = global,
        errors(UNKNOWN_OUTPUT, UNKNOWN_ACTIVITY_HOLDER),
        example(args = "{\"output\":0,\"module\":\"camera_module\",\"holder\":\"camera\"}"),
    )]
    fn frame_output_activity_clear(
        args: &ActivityClearArgs,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<ActivityClearResult, CommandError> {
        let board = output_board_of(ctx.registry())?;
        let output = output_of(args.output)?;
        let holds = board
            .reset(output, &args.module, &args.holder)
            .map_err(CommandError::from)?;
        Ok(ActivityClearResult {
            output: args.output,
            module: args.module.clone(),
            holder: args.holder.clone(),
            holds,
        })
    }

    /// What `frame.output.activity.clear` would clear.
    #[plan]
    fn frame_output_activity_clear_plan(
        args: &ActivityClearArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        let board = output_board_of(ctx.registry())?;
        let output = output_of(args.output)?;
        let holds = board
            .holds_of(output, &args.module, &args.holder)
            .map_err(CommandError::from)?;
        Ok(Plan {
            summary: format!(
                "the {holds} holds of the place of {} of the module {} on the output stage {} would be cleared; the place and its key would stay",
                args.holder, args.module, args.output
            ),
            ..Plan::default()
        })
    }

    /// The words of an event of the domain, as the reader of events gives them: for
    /// `frame.output_activity_released`, `{output, holder, module, holds, cause}`, the holder and
    /// the module by their number of name, the cause 0 `key_dropped`, 1 `module_stopped`, 2
    /// `command`, 3 `stage_removed`; for `frame.output_added`, `{output, generation, name}`, the
    /// name by its number of name; for `frame.output_removed`, `{output, generation, cause}`, the
    /// cause 0 `lease_dropped`, 1 `conductor_closed`.
    #[t3dd_command::command_result]
    #[reflect(name = "frame.event_words", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct FrameEventWords {
        /// The words.
        pub words: Vec<u64>,
    }

    /// The holds of a place of activity of an output stage ended at once.
    ///
    /// Its stage, its holder, its module, the holds it had, and why: its key dropped, its module
    /// stopped, a reset by command, or its stage removed.
    #[event_topic(name = "frame.output_activity_released")]
    pub type OutputActivityReleased = FrameEventWords;

    /// An output stage was added, before the loop or at the request of a module.
    ///
    /// Its place, the generation of its place, and its name: a place left by a stage that was
    /// removed is taken again with a generation one higher.
    #[event_topic(name = "frame.output_added")]
    pub type OutputAdded = FrameEventWords;

    /// An output stage was removed, once its image was home.
    ///
    /// Its place, the generation it held, and why: the lease of its module dropped, or the
    /// conductor closed.
    #[event_topic(name = "frame.output_removed")]
    pub type OutputRemoved = FrameEventWords;

    /// The arguments of `frame.status`.
    #[t3dd_command::command_args]
    #[reflect(name = "frame.status_args", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct StatusArgs {
        /// Only this track, by its name or its number (the track of that exact name first,
        /// else the track of that number); every track when absent, the main one marked.
        #[reflect(length(1..=TRACK_ARG_MAX_BYTES))]
        pub track: Option<String>,
    }

    /// What `frame.status` answers.
    #[t3dd_command::command_result]
    #[reflect(name = "frame.status_result", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct FrameStatus {
        /// The conductor.
        pub conductor: ConductorEntry,
        /// The tracks, in the order of their numbers.
        pub tracks: Vec<TrackEntry>,
        /// The output stages, in the order of their numbers.
        pub outputs: Vec<OutputEntry>,
    }

    /// State of the frame loop: each track, each output stage, and the conductor.
    ///
    /// Every track when `track` is absent, the main track marked `main`; with `track`, that
    /// track alone. Per track: its role and group, whether it plays and since which step, its next step and
    /// simulated time, rate, step mode, clock mode and speed, the limits of its catching up in
    /// effect, the time it dropped, the steps it played and slept, the slots of its ring asked
    /// and in effect, its lots, and when its next step is due. Per stage: the generation of its
    /// place, whether it leaves, its group of images, its images, the steps it skipped, the load
    /// of its last image, and, for a stage that may skip, whether it counts as hidden and its run
    /// of publications on each track with the complete publications it opened on. The
    /// conductor: its cycles and wakes, the lots it had refused or failed, what held back its
    /// service, the main track, the phase master and whether its name fell back, the precision of
    /// its wait, the external source, the swaps of the game code, the stages added and removed,
    /// the requests of stages refused, cancelled and in flight with their bound, and the waits of
    /// a stage for its group. Read as the last cycle of the conductor left it.
    #[command(
        name = "frame.status",
        effect = observe,
        phase = immediate,
        scope = global,
        idempotent,
        errors(UNKNOWN_TRACK),
        example(args = "{}"),
    )]
    fn frame_status(args: &StatusArgs, ctx: &ObserveCtx<'_>) -> Result<FrameStatus, CommandError> {
        let reader = reader_of(ctx)?;
        let conductor = conductor_of(&reader)?;
        let main = conductor.main_track;
        // Every track unless one is named: a group, or a preview beside the game, in one call.
        // One track named: one entry, sized so. Every track: the board keeps no count of the
        // tracks alive, and counting them first would read each record twice; the list grows.
        let named = match args.track.as_deref() {
            Some(text) => Some(find_track(&reader, text)?),
            None => None,
        };
        let tracks = match &named {
            Some(record) => vec![TrackEntry::of(record, main)],
            None => {
                let mut tracks = Vec::new();
                let ControlFlow::<Infallible>::Continue(()) = reader.tracks(|record| {
                    tracks.push(TrackEntry::of(&record, main));
                    ControlFlow::Continue(())
                });
                tracks
            }
        };
        // The board keeps no count of the stages either.
        let mut outputs = Vec::new();
        // The places of every stage, read once for the call.
        let activities = published::<OutputBoard>(ctx.registry())
            .map(|board| board.list(None))
            .unwrap_or_default();
        // The runs of the views on the tracks said — the one named, or every one alive — read
        // once for the call, sorted by stage once: each stage takes its part.
        let mut views = Vec::new();
        reader.views(|record| {
            let said = match &named {
                Some(named) => record.track == named.track,
                None => reader.track(TrackId::from_raw(record.track)).is_some(),
            };
            if said {
                views.push(record);
            }
        });
        views.sort_by_key(|view| (view.output, view.track));
        let cycle = reader.cycle();
        reader.outputs(|record| {
            // A stage removed is said no more.
            if record.live {
                outputs.push(OutputEntry::of(&record, &activities, (&views, cycle.now)));
            }
        });
        Ok(FrameStatus {
            conductor: ConductorEntry::of(&conductor, &cycle, reader.wait_precision()),
            tracks,
            outputs,
        })
    }

    /// One track, as `frame.track.list` gives it.
    #[t3dd_command::command_result]
    #[reflect(name = "frame.track_list_entry", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct TrackListEntry {
        /// Its number.
        pub track: u32,
        /// Its name.
        #[reflect(untrusted)]
        pub name: String,
        /// Its role: `authority`, `mirror`, `predicting` or `view`.
        #[reflect(trusted)]
        pub role: String,
        /// The group it pauses and resumes with, if any.
        pub group: Option<u32>,
        /// Whether it plays: `awake`, `asleep` or `paused`.
        #[reflect(trusted)]
        pub state: String,
        /// Its next step.
        pub next_tick: u64,
        /// Its rate, steps per second.
        #[reflect(trusted)]
        pub rate: String,
    }

    /// What `frame.track.list` answers.
    #[t3dd_command::command_result]
    #[reflect(name = "frame.track_list_result", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct TrackList {
        /// The tracks, in the order of their numbers.
        pub tracks: Vec<TrackListEntry>,
    }

    /// Tracks of the frame loop: number, name, role, group, state, next step, rate.
    ///
    /// The number or the name of a track is what the other commands `frame.*` take.
    #[command(
        name = "frame.track.list",
        effect = observe,
        phase = immediate,
        scope = global,
        idempotent,
        example(args = "{}"),
    )]
    fn frame_track_list(_args: &NoArgs, ctx: &ObserveCtx<'_>) -> Result<TrackList, CommandError> {
        let reader = reader_of(ctx)?;
        conductor_of(&reader)?;
        // The board keeps no count of the tracks alive: the list grows.
        let mut tracks = Vec::new();
        let ControlFlow::<Infallible>::Continue(()) = reader.tracks(|record| {
            tracks.push(TrackListEntry {
                track: u32::from(record.track),
                name: name_of(record.name).to_owned(),
                role: record.role.as_str().to_owned(),
                group: record.group.map(u32::from),
                state: record.state.as_str().to_owned(),
                next_tick: record.next_tick,
                rate: rate_text(record.rate_num, record.rate_den),
            });
            ControlFlow::Continue(())
        });
        Ok(TrackList { tracks })
    }

    /// The arguments of `frame.track.describe`.
    #[t3dd_command::command_args]
    #[reflect(name = "frame.track_args", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct TrackArgs {
        /// The track, by its name or its number, as `frame.track.list` gives them: the track
        /// of that exact name first, else the track of that number (`7`, `007` or `+7`).
        #[reflect(length(1..=TRACK_ARG_MAX_BYTES))]
        pub track: String,
    }

    /// One track: its settings in effect, its slots, its dated queue and its counters.
    ///
    /// What `frame.status` says of the track, read as the last cycle of the conductor left it.
    #[command(
        name = "frame.track.describe",
        effect = observe,
        phase = immediate,
        scope = global,
        idempotent,
        errors(UNKNOWN_TRACK),
        example(args = "{\"track\":\"0\"}"),
    )]
    fn frame_track_describe(
        args: &TrackArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<TrackEntry, CommandError> {
        let reader = reader_of(ctx)?;
        let main = conductor_of(&reader)?.main_track;
        Ok(TrackEntry::of(&find_track(&reader, &args.track)?, main))
    }
}
