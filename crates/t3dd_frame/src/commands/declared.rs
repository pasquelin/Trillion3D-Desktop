//! The commands `frame.*` that read the state of the loop (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/009-surface-de-commande.md` §9): global,
//! immediate, read on the caller's thread from the board the conductor writes at each cycle,
//! which the host publishes with the registry (`StatusReader`).

pub use set::{
    ActivityClearArgs, ActivityClearResult, ActivityHolderEntry, ActivityListArgs,
    ActivityPlaceEntry, ActivityStageEntry, CADENCE_CHANGED, CLOCK_SOURCE_LOST,
    CLOCK_SOURCE_RESTORED, CONSUMER_ADDED, CONSUMER_REMOVED, CONSUMER_RESERVE_SHORT,
    ConductorEntry, ConsumerListArgs, FrameStatus, HistoryFingerprintEntry, HistoryImageEntry,
    HistoryPage, HistoryQuotaEntry, HistoryReadArgs, HistoryRecordEntry, IdleCheckArgs,
    IdleCheckResult, IdleWriterEntry, LATE_OVERFLOW, MemberStep, OUTPUT_ACTIVITY_RELEASED,
    OUTPUT_ADDED, OUTPUT_GRAPH_REPLACED, OUTPUT_REMOVED, OutputActivityList, OutputEntry,
    PHASE_MASTER_FALLBACK, PauseResult, RELOAD_OVERRAN, RequestImageArgs, RequestImageResult,
    ResumeResult, SET, STAGE_FAILED, STATE_PUBLISHED, SYSTEM_DISABLED, SYSTEM_ENABLED, SourceEntry,
    StatusArgs, StepArgs, StepResult, TRACK_PAUSED, TRACK_RATE_CHANGED, TRACK_RESUMED,
    TRACK_ROLE_CHANGED, TRACK_SLEPT, TRACK_STEPPED, TRACK_TICKED, TRACK_TIME_DROPPED, TRACK_WOKE,
    TrackArgs, TrackEntry, TrackList, TrackListEntry, ViewRunEntry, WaitArgs, WaitResult,
};

pub use set::markers;

// The name of `frame.track.list` that the crates below this one cite, held once by
// `t3dd_command::grammar::cited_below`: it is the name declared here.
t3dd_base::named_below! {
    set::FrameTrackListCommand::NAME => t3dd_command::grammar::cited_below::FRAME_TRACK_LIST,
}

#[t3dd_command::command_set(markers)]
mod set {
    use core::convert::Infallible;
    use core::ops::ControlFlow;

    use t3dd_base::TrackId;
    use t3dd_collections::NameId;
    use t3dd_command::{
        Applied, CommandError, ControlCtx, EventRecord, HandlerResult, NoArgs, ObserveCtx, Plan,
        TopicCondition, TopicId, TopicWait, TopicWaitWords, published,
    };
    use t3dd_reflect::Reflect;

    use super::super::HoldWord;
    use super::super::control::codes::{
        CONTROL_GROUP_CHANGED, CONTROL_IN_PROGRESS, CONTROL_LOT_FAILED, CONTROL_STALLED,
        CONTROL_SUPERSEDED, NOT_PAUSED,
    };
    use super::super::control::errors as control_errors;
    use super::super::control::{
        ControlAsk, ControlOrder, ControlState, ControlView, ORDER_AT_BOUNDARY, TrackControl,
        cell_in,
    };
    use crate::history::{
        CASE_NAMES, FLAG_CUT, FLAG_SERVICE, FLAG_SETTINGS, FLAG_WROTE, ImageRecord, PrintRecord,
        QuotaRecord, StepRecord,
    };
    use crate::settings::{FrameCommandSettings, STEP_MAX_HIGHEST};
    use crate::step::codes::{SYSTEM_SWITCH_DIVERGES, UNKNOWN_SYSTEM};

    use super::super::board::{
        ConductorCycle, ConductorHolds, ConductorRecord, ConductorTallies, CycleCounts,
        OutputImages, OutputPlace, OutputRecord, SourceTally, StateWord, StatusReader, TrackAsked,
        TrackCounts, TrackProgress, TrackRecord, ViewRecord, count_of,
    };
    use super::super::consumers::{ChannelList, ConsumerList};
    use super::super::systems::{
        self, SystemArgs, SystemDescription, SystemList, SystemListArgs, SystemSwitched,
    };
    use crate::clock::{ClockMode, StepMode};
    use crate::clock_source::ClockSourceKind;
    use crate::conductor::codes::{UNKNOWN_ACTIVITY_HOLDER, UNKNOWN_OUTPUT};
    use crate::conductor::{
        ImageReason, LotKind, OutputBoard, OutputBoardDoor, OutputId, OutputRedraw,
        StageActivityView, WaitMethod, WaitPrecision,
    };
    use crate::track::codes::UNKNOWN_TRACK;

    /// Fixed (format): the longest name of a track an argument gives, the highest bound of
    /// `name.max_bytes`, which bounds the name of a track: a name the table holds is never
    /// refused for its length, whatever that setting is.
    const TRACK_ARG_MAX_BYTES: u32 = t3dd_collections::settings::NAME_MAX_BYTES_HIGHEST;

    /// The board the host published, or why there is none.
    fn reader_of(ctx: &ObserveCtx<'_>) -> Result<StatusReader, CommandError> {
        reader_in(ctx.registry())
    }

    /// As `reader_of`, in the registry of any call.
    fn reader_in(registry: &t3dd_command::Registry) -> Result<StatusReader, CommandError> {
        published::<StatusReader>(registry)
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
                t3dd_base::message!("no track has this number or this name"; hint_command = FrameTrackListCommand::NAME),
            )
        })
    }

    /// The text of the interned name numbered `raw`.
    fn name_of(raw: u32) -> &'static str {
        NameId::from_raw(raw).map_or("", NameId::text)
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
            WaitMethod::StrictTimer => "strict_timer",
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
        /// Where it is in its steps.
        #[reflect(flatten)]
        pub progress: TrackProgress,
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
        /// Its limits in effect, its counts and its lots.
        #[reflect(flatten)]
        pub counts: TrackCounts,
        /// What its next step waits for: `at` a real instant, `now`, `next_image`,
        /// `next_beat`, or `graph`, its graph of steps taken out while its mode of authority
        /// changes.
        #[reflect(trusted)]
        pub due: String,
        /// The real instant its next step is due, when it is due at one, in nanoseconds.
        pub due_at_ns: Option<u64>,
        /// The control that holds it: `none`, `stepping` or `idle_checking` for a track alone,
        /// `group_stopping`, `group_stepping`, `group_checking` or `group_failing` for its
        /// group.
        #[reflect(trusted)]
        pub hold: String,
        /// The step it pauses or stops at under the control; none when free.
        pub hold_until: Option<u64>,
        /// The answers the control holds for the calls the track received.
        pub held_answers: u32,
        /// Whether the tracks of its group, all paused, are paused at the same step; none for a
        /// track alone or a group that plays. Not after a control that failed or stalled, or a
        /// fault out of any control: the next step or resume of the group realigns them.
        pub aligned: Option<bool>,
        /// The values of the settings of its clock that may be `auto`, as asked, beside the
        /// values in effect above.
        #[reflect(flatten)]
        pub asked: TrackAsked,
        /// The systems that kept it awake at the end of its last lot of steps, present and run
        /// at each step (they read the clock, or are declared `always`), in the order they
        /// were placed: at most 16 named.
        #[reflect(untrusted)]
        pub awake_systems: Vec<String>,
        /// How many systems kept it awake, named above or not.
        pub awake_system_count: u32,
        /// Its lots of service that failed in a row: while not 0, its next lot of service waits,
        /// longer at each failure (`frame.service.fail_retry_ms`, up to
        /// `frame.service.fail_retry_max_ms`).
        pub service_failures: u32,
    }

    impl TrackEntry {
        /// The entry of `record`, under a conductor whose main track is `main`: what
        /// `frame.track.list` says of it, written once (`TrackListEntry::of`), and the rest.
        fn of(record: &TrackRecord, main: Option<u16>) -> Self {
            // Its next step is in its progress, taken whole.
            let TrackListEntry {
                track,
                name,
                role,
                group,
                state,
                next_tick: _,
                rate,
            } = TrackListEntry::of(record);
            Self {
                track,
                name,
                main: main == Some(record.track),
                role,
                authority: record.authority.map(u32::from),
                group,
                state,
                progress: record.progress,
                rate,
                step_mode: step_mode_text(record.step_mode).to_owned(),
                clock_mode: clock_mode_text(record.clock_mode).to_owned(),
                time_scale: f64::from_bits(record.speed_bits),
                counts: record.counts,
                due: record.due.as_str().to_owned(),
                due_at_ns: record.due_at,
                hold: record.hold.kind.as_str().to_owned(),
                hold_until: record.hold.until,
                held_answers: record.hold.receipts,
                aligned: None,
                asked: record.asked,
                awake_systems: record
                    .awake
                    .numbers()
                    .map(|number| name_of(number).to_owned())
                    .collect(),
                awake_system_count: record.awake.count,
                service_failures: record.service_failures,
            }
        }

        /// The entry of `record`, its alignment read from the records of its group in
        /// `reader`.
        fn of_group(record: &TrackRecord, main: Option<u16>, reader: &StatusReader) -> Self {
            Self {
                aligned: record.group.and_then(|group| aligned_of(reader, group)),
                ..Self::of(record, main)
            }
        }
    }

    /// Whether the tracks of `group`, all paused, are paused at the same step: none when one
    /// plays. A pass over the records of the tracks, on the caller's thread.
    fn aligned_of(reader: &StatusReader, group: u16) -> Option<bool> {
        let mut first = None;
        let mut aligned = true;
        let flow = reader.tracks(|record| {
            if record.group != Some(group) {
                return ControlFlow::Continue(());
            }
            let at = match record.state {
                StateWord::Paused => record.progress.state_tick,
                _ => None,
            };
            let Some(at) = at else {
                return ControlFlow::Break(());
            };
            aligned &= *first.get_or_insert(at) == at;
            ControlFlow::Continue(())
        });
        match flow {
            ControlFlow::Break(()) => None,
            ControlFlow::Continue(()) => first.map(|_| aligned),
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
        /// The times it was lost and came back.
        #[reflect(flatten)]
        pub tally: SourceTally,
    }

    /// The conductor, as `frame.status` gives it.
    #[t3dd_command::command_result]
    #[reflect(name = "frame.conductor_entry", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct ConductorEntry {
        /// Its instant, its sleep, its wakes and its lots in flight, as its last cycle left them.
        #[reflect(flatten)]
        pub cycle: ConductorCycle,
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
        /// What held its lots back, and the lots it launched for settings.
        #[reflect(flatten)]
        pub holds: ConductorHolds,
        /// The main track, if any.
        pub main_track: Option<u32>,
        /// The output stage that sets the phase of the simulation, if any.
        pub phase_master: Option<u32>,
        /// Whether `frame.output.phase_master` named no stage and the loop took `main`, or
        /// the first stage (`frame.phase_master_fallback`).
        pub phase_master_fallback: bool,
        /// The name `frame.output.phase_master` asks, beside the stage in effect above: a name
        /// no stage bears is asked, and the master falls back. Written by the author.
        #[reflect(untrusted)]
        pub phase_master_asked: String,
        /// The lateness of its wakes at the 99th centile, in nanoseconds, computed when read.
        pub wait_p99_ns: u64,
        /// The lateness of its wakes at the 99.9th centile, in nanoseconds.
        pub wait_p999_ns: u64,
        /// How it waits: `park`, `park_then_spin`, `helper_sleep`, `futex_deadline` or
        /// `strict_timer`.
        #[reflect(trusted)]
        pub wait_method: String,
        /// The wakes at a deadline its precision is measured on.
        pub wait_samples: u32,
        /// The period of an image it aims at, in nanoseconds, if any.
        pub frame_period_ns: Option<u64>,
        /// The external source that drives the loop, if one does.
        pub clock_source: Option<SourceEntry>,
        /// Its tallies: the journal, the main service, the births, the clocks, the images
        /// asked by the system and the output stages.
        #[reflect(flatten)]
        pub tallies: ConductorTallies,
    }

    impl ConductorEntry {
        /// The entry of the record `record` of the conductor, of the counts `cycle` of its
        /// last cycle, and of the precision `wait` of its wakes, each read apart.
        fn of(record: &ConductorRecord, cycle: &CycleCounts, wait: Option<WaitPrecision>) -> Self {
            Self {
                cycle: cycle.conductor,
                step_lots_refused: count_of(&record.run_refused, LotKind::Step),
                service_lots_refused: count_of(&record.run_refused, LotKind::Service),
                image_lots_refused: count_of(&record.run_refused, LotKind::Image),
                step_lots_failed: count_of(&record.stage_failed, LotKind::Step),
                service_lots_failed: count_of(&record.stage_failed, LotKind::Service),
                image_lots_failed: count_of(&record.stage_failed, LotKind::Image),
                holds: record.holds,
                main_track: record.main_track.map(u32::from),
                phase_master: record.phase_master.map(u32::from),
                phase_master_fallback: record.master_fell_back,
                phase_master_asked: record.master_asked.as_str().to_owned(),
                wait_p99_ns: wait.map_or(0, |wait| wait.p99_ns),
                wait_p999_ns: wait.map_or(0, |wait| wait.p999_ns),
                wait_method: wait_method_text(record.wait_method).to_owned(),
                wait_samples: wait.map_or(0, |wait| wait.samples),
                frame_period_ns: record.frame_period_ns,
                // The standing of the source (`SourceStanding`) is not flattened here: its beats,
                // read apart from the record, come between whether it is lost and its losses.
                clock_source: record.source.map(|source| SourceEntry {
                    kind: source_kind_text(source.kind).to_owned(),
                    rate: source.cadence.to_string(),
                    lost: source.lost,
                    beats: cycle.source_beats,
                    tally: record.source_tally,
                }),
                tallies: record.tallies,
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
        /// Its name, kept when it was added: the scope of its settings. Empty when the conductor
        /// did not keep it: past `frame.output.names_limit` new names, or refused by the table of
        /// names.
        #[reflect(untrusted)]
        pub name: String,
        /// Its place, its group and whether it sets the phase.
        #[reflect(flatten)]
        pub place: OutputPlace,
        /// Its images and their times.
        #[reflect(flatten)]
        pub images: OutputImages,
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
            let Drawing {
                redraw,
                resting_since_ns,
                last_image_reason,
            } = Drawing::of(record);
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
                name: record.name.map_or("", name_of).to_owned(),
                place: record.place,
                images: record.images,
                redraw,
                last_image_reason,
                last_image_ns: record.last_image_ns,
                resting_since_ns,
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

    /// How a stage draws, as `frame.status` and `frame.output.activity.list` say it, written
    /// once: their orders differ, so neither flattens it.
    #[derive(Default)]
    struct Drawing {
        redraw: String,
        resting_since_ns: Option<u64>,
        last_image_reason: Option<String>,
    }

    impl Drawing {
        /// How the stage of `record` draws.
        fn of(record: &OutputRecord) -> Self {
            Self {
                redraw: redraw_text(record.redraw).to_owned(),
                resting_since_ns: record.rested_at_ns,
                last_image_reason: record.reason.and_then(reason_text).map(str::to_owned),
            }
        }
    }

    /// The text of a rule of drawing.
    fn redraw_text(rank: u64) -> &'static str {
        OutputRedraw::from_wide_word(rank).map_or("", OutputRedraw::name)
    }

    /// The text of the reason of rank `rank`.
    fn reason_text(rank: u64) -> Option<&'static str> {
        ImageReason::from_wide_word(rank).map(ImageReason::name)
    }

    /// The board of the outputs the door the host published leads to, if there is one.
    fn board_behind(registry: &t3dd_command::Registry) -> Option<OutputBoard> {
        published::<OutputBoardDoor>(registry).and_then(OutputBoardDoor::board)
    }

    /// The board of the outputs of the host, or why there is none.
    fn output_board_of(registry: &t3dd_command::Registry) -> Result<OutputBoard, CommandError> {
        board_behind(registry).ok_or_else(|| {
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
                                hint = "read the stages"; hint_command = FrameStatusCommand::NAME),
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
                // Empty before the conductor's first cycle.
                let Drawing {
                    redraw,
                    resting_since_ns,
                    last_image_reason,
                } = drawn
                    .iter()
                    .find(|record| record.output == stage.output)
                    .map(Drawing::of)
                    .unwrap_or_default();
                ActivityStageEntry {
                    output: u32::from(stage.output),
                    redraw,
                    resting_since_ns,
                    last_image_reason,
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
        no_way_back(reason = "what the holder asked of the output"),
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

    /// The arguments of `frame.output.request_image`.
    #[t3dd_command::command_args]
    #[reflect(name = "frame.output_request_image_args", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct RequestImageArgs {
        /// Only this output stage, by its name or its number (the stage of that exact name first,
        /// else the stage of that number); every stage when absent.
        #[reflect(length(1..=TRACK_ARG_MAX_BYTES))]
        pub output: Option<String>,
    }

    /// What `frame.output.request_image` answers.
    #[t3dd_command::command_result]
    #[reflect(name = "frame.output_request_image_result", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct RequestImageResult {
        /// The output stages asked, by their numbers, in their order.
        pub outputs: Vec<u32>,
    }

    /// The board of the outputs of `registry`, and the stage `args` names; none for every stage.
    fn image_asked(
        args: &RequestImageArgs,
        registry: &t3dd_command::Registry,
    ) -> Result<(OutputBoard, Option<OutputId>), CommandError> {
        let board = output_board_of(registry)?;
        let Some(text) = args.output.as_deref() else {
            return Ok((board, None));
        };
        let reader = reader_in(registry)?;
        conductor_of(&reader)?;
        let raw = named_output(&reader, text)?;
        // The state is the one of the last cycle: the stage may have left since.
        let output = OutputId(raw);
        if board.holds_stage(output) {
            Ok((board, Some(output)))
        } else {
            Err(no_output(u32::from(raw)))
        }
    }

    /// Ask for one image of an output stage, or of every stage.
    ///
    /// The route a window shown again takes: the next cycle of the loop has the stage draw one
    /// image from the last state published, however many requests come before it. No step is
    /// played for it, a sleeping track stays asleep, and a loop at rest is woken once.
    #[command(
        name = "frame.output.request_image",
        effect = control,
        phase = immediate,
        scope = global,
        errors(UNKNOWN_OUTPUT),
        example(args = "{\"output\":\"main\"}"),
    )]
    fn frame_output_request_image(
        args: &RequestImageArgs,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<RequestImageResult, CommandError> {
        let (board, output) = image_asked(args, ctx.registry())?;
        let requests = board.image_requests();
        let outputs = match output {
            Some(output) => {
                requests.request(output);
                vec![u32::from(output.to_raw())]
            }
            None => {
                requests.request_all();
                board
                    .list(None)
                    .iter()
                    .map(|stage| u32::from(stage.output))
                    .collect()
            }
        };
        Ok(RequestImageResult { outputs })
    }

    /// What `frame.output.request_image` would ask.
    #[plan]
    fn frame_output_request_image_plan(
        args: &RequestImageArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        let (_, output) = image_asked(args, ctx.registry())?;
        Ok(Plan {
            summary: match output {
                Some(output) => format!(
                    "one image of the output stage {} would be asked for",
                    output.to_raw()
                ),
                None => "one image of every output stage would be asked for".to_owned(),
            },
            ..Plan::default()
        })
    }

    /// The arguments of `frame.consumer.list`.
    #[t3dd_command::command_args]
    #[reflect(name = "frame.consumer_list_args", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct ConsumerListArgs {
        /// Only this output stage, by its number; every stage when absent.
        #[reflect(range(0..=65535))]
        pub output: Option<u32>,
    }

    /// Consumers of the slots of each output stage: what each takes and holds.
    ///
    /// Per stage, each consumer: its module, its key, the track it follows, whether it takes the
    /// lanes of the transforms, its channels (rank, name, type), the images it was fed, the steps
    /// given to it, the packages it holds and the bytes its reserve holds, and the images a slot
    /// was lent to it, its reserve short. Then the requests of inscription in flight, their
    /// bound, those refused and those cancelled, the state of each lease that waits (its case,
    /// the stage and the generation it names, `waiting`, `added_unread`, `refused_unread` with its
    /// code, or `cancelled`), the packages thrown because a consumer panicked in its call, and
    /// those calls. A stage named that does not exist gives
    /// `frame.unknown_output`. An inscription is refused when the stage holds its most consumers
    /// (`frame.consumers_full`), when the consumer wants more channels than one takes or a channel
    /// its reserve has no room for (`frame.channels_full`), when its reserve was made for other
    /// channels or with lanes of another type (`frame.channel_type_mismatch`), or when another
    /// key takes the same, or its own key is held with other wants (`frame.consumer_conflict`).
    #[command(
        name = "frame.consumer.list",
        effect = observe,
        phase = immediate,
        scope = global,
        idempotent,
        errors(UNKNOWN_OUTPUT),
        example(args = "{}"),
    )]
    fn frame_consumer_list(
        args: &ConsumerListArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<ConsumerList, CommandError> {
        let board = output_board_of(ctx.registry())?;
        let output = args.output.map(output_of).transpose()?;
        if let Some(output) = output
            && !board.holds_stage(output)
        {
            return Err(no_output(u32::from(output.to_raw())));
        }
        Ok(super::super::consumers::consumer_list(&board, output))
    }

    /// Channels of publication of the modules: their ranks and who takes them.
    ///
    /// Each channel of the registry: its rank, its name, the type of its values, the module that
    /// declared it, the consumers that take it, and whether none does (what its module writes is
    /// then thrown when its slot is free again).
    #[command(
        name = "frame.channel.list",
        effect = observe,
        phase = immediate,
        scope = global,
        idempotent,
        example(args = "{}"),
    )]
    fn frame_channel_list(
        _args: &NoArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<ChannelList, CommandError> {
        let board = output_board_of(ctx.registry())?;
        Ok(super::super::consumers::channel_list(&board))
    }

    /// The holds of a place of activity of an output stage ended at once.
    ///
    /// Its stage, its holder, its module, the holds it had, and why: its key dropped, its module
    /// stopped, a reset by command, or its stage removed.
    ///
    /// Its words: `{output, holder, module, holds, cause}`, the holder and the module by their
    /// number of name, the cause 0 `key_dropped`, 1 `module_stopped`, 2 `command`, 3
    /// `stage_removed`.
    #[event_topic(name = "frame.output_activity_released")]
    pub type OutputActivityReleased;

    /// An output stage was added, before the loop or at the request of a module.
    ///
    /// Its place, the generation of its place, and its name: a place left by a stage that was
    /// removed is taken again with a generation one higher.
    ///
    /// Its words: `{output, generation, name}`, the name by its number of name; the largest word
    /// for a name the table of names did not keep.
    #[event_topic(name = "frame.output_added")]
    pub type OutputAdded;

    /// An output stage was removed, once its image was home.
    ///
    /// Its place, the generation it held, and why: the lease of its module dropped, or the
    /// conductor closed.
    ///
    /// Its words: `{output, generation, cause}`, the cause 0 `lease_dropped`, 1
    /// `conductor_closed`.
    #[event_topic(name = "frame.output_removed")]
    pub type OutputRemoved;

    /// The graph of the image of an output stage was replaced by its module, between two images.
    ///
    /// Its place, the generation of its place, how many times its graph was replaced, this one
    /// included, and the first image the new graph draws.
    ///
    /// Its words: `{output, generation, replaced, image}`.
    #[event_topic(name = "frame.output_graph_replaced")]
    pub type OutputGraphReplaced;

    /// A consumer of the slots of an output stage was inscribed by its module.
    ///
    /// Its stage, its place and the generation of its place: it is fed from the next image of
    /// its stage, a complete publication on its way from each track it follows.
    ///
    /// Its words: `{output, consumer, generation}`.
    #[event_topic(name = "frame.consumer_added")]
    pub type ConsumerAdded;

    /// A consumer of the slots of an output stage left, between two images.
    ///
    /// Its stage, its place, the generation it held, and why: the lease of its module dropped,
    /// or its stage was removed.
    ///
    /// Its words: `{output, consumer, generation, cause}`, the cause 0 `lease_dropped`, 1
    /// `stage_removed`.
    #[event_topic(name = "frame.consumer_removed")]
    pub type ConsumerRemoved;

    /// The reserve of a consumer was short at an image: a slot was lent to it.
    ///
    /// Its stage, its place and the image; at most one per image and consumer. The slot was lent
    /// for the call only, and the reserve grows before the next image.
    ///
    /// Its words: `{output, consumer, image}`.
    #[event_topic(name = "frame.consumer_reserve_short")]
    pub type ConsumerReserveShort;

    /// The channel presented late of an image passed its reserve.
    ///
    /// Its stage, the image, and the records past the reserve (`frame.consumers.late_reserve`),
    /// which grows before the next image.
    ///
    /// Its words: `{output, image, records}`.
    #[event_topic(name = "frame.late_overflow")]
    pub type LateOverflow;

    /// A track played steps in a cycle of the loop.
    ///
    /// Said once per cycle where it advanced, never once per step.
    ///
    /// Its words: `{track, first, last}`, the first and the last step played.
    #[event_topic(name = "frame.tick")]
    pub type TrackTicked;

    /// A track paused.
    ///
    /// The event carries the call that paused it; a pause of the host or on a fault carries
    /// none.
    ///
    /// Its words: `{track, at, group, members}`: the step it is paused at (its next step), its
    /// group (2⁶⁴ − 1 for none) and the tracks of its group that are paused (0 for a track
    /// alone).
    #[event_topic(name = "frame.paused")]
    pub type TrackPaused;

    /// A paused track plays again.
    ///
    /// Its words: `{track, at}`: the step it plays from.
    #[event_topic(name = "frame.resumed")]
    pub type TrackResumed;

    /// A track fell asleep: nothing changes in its world, its steps are skipped and counted.
    ///
    /// Its words: `{track, since, until}`: the step it fell asleep at, and the step it sleeps
    /// until (2⁶⁴ − 1 for none: until something wakes it).
    #[event_topic(name = "frame.slept")]
    pub type TrackSlept;

    /// An asleep track woke.
    ///
    /// Its words: `{track, at}`: its next step.
    #[event_topic(name = "frame.woke")]
    pub type TrackWoke;

    /// The rate of the steps of a track changed.
    ///
    /// Its words: `{track, num, den, from_tick}`: the new rate as a fraction, and the step it
    /// governs from.
    #[event_topic(name = "frame.rate_changed")]
    pub type TrackRateChanged;

    /// What a track is to the others changed: it mirrors another, predicts, or decides again.
    ///
    /// Its words: `{track, role, authority}`: the role it takes (0 authority, 1 mirror,
    /// 2 predicting, 3 view), and the track its role follows (2⁶⁴ − 1 for none).
    #[event_topic(name = "frame.track.role_changed")]
    pub type TrackRoleChanged;

    /// The steps of a `frame.step` ended: the track paused again.
    ///
    /// Said for a track alone and for each track of a group.
    ///
    /// Its words: `{track, from, to, cut_short}`: the step the steps began at, the step it is
    /// paused at now (the first not played), and 1 when a pause or a resume ended them before
    /// the steps asked.
    #[event_topic(name = "frame.stepped")]
    pub type TrackStepped;

    /// A track fell behind past what it may catch up: steps were dropped.
    ///
    /// The steps due beyond its backlog are dropped, and its time moves on without them.
    ///
    /// Its words: `{track, ticks, ns}`: the steps dropped, and the real time they stood for, in
    /// nanoseconds, since it last dropped time.
    #[event_topic(name = "frame.time_dropped")]
    pub type TrackTimeDropped;

    /// A lot of the loop failed: a node of a step, of a point of service or of an image.
    ///
    /// A track whose lot failed pauses at its fault.
    ///
    /// Its words: `{kind, place, failures}`: the kind of the lot (0 steps, 1 service, 2 image),
    /// the track or the output stage it belongs to, and the lots of that kind of it that failed
    /// so far.
    #[event_topic(name = "frame.stage_failed")]
    pub type StageFailed;

    /// A swap of the game code passed its cap.
    ///
    /// Its pause or its photo lasted longer than its settings allow
    /// (`frame.reload.max_pause_steps`, `frame.reload.snapshot_max_permille`).
    ///
    /// Its words: `{swaps_overran}`: the swaps that passed their cap so far.
    #[event_topic(name = "frame.reload_overran")]
    pub type ReloadOverran;

    /// The external source that drives the loop is lost.
    ///
    /// The tracks it drove run in real time until it comes back.
    ///
    /// Its words: `{kind}`: what the source is, by its rank (0 test, 1 genlock, 2 timecode,
    /// 3 ptp, 4 xr_runtime, 5 audio).
    #[event_topic(name = "frame.clock_source_lost")]
    pub type ClockSourceLost;

    /// The external source that drives the loop came back.
    ///
    /// The tracks it drives follow its beats again.
    ///
    /// Its words: `{kind}`, as `frame.clock_source_lost` gives it.
    #[event_topic(name = "frame.clock_source_restored")]
    pub type ClockSourceRestored;

    /// The phase master named no living stage: the loop took another.
    ///
    /// The name `frame.output.phase_master` gives names no living stage; the stage taken sets
    /// the phase of the simulation.
    ///
    /// Its words: `{output}`: the stage taken, 2⁶⁴ − 1 when no stage is held.
    #[event_topic(name = "frame.phase_master_fallback")]
    pub type PhaseMasterFallback;

    /// The case of the cadences of an output stage changed.
    ///
    /// Said when the image that drew in the new case comes back, from what its head node said
    /// (`ImageInput::note_shown`).
    ///
    /// Its words: `{output, period_ns, case, changes}`: the stage, the period of its images
    /// (2⁶⁴ − 1 without a cadence of its own), the case by its rank (0 locked, 1
    /// images_per_step, 2 steps_per_image, 3 measured, 4 follow_sim), and its changes so far.
    #[event_topic(name = "frame.cadence_changed")]
    pub type CadenceChanged;

    /// The loop published its state, as a wait asked.
    ///
    /// Said at the end of the cycle that found the request of a wait (`frame.wait`) whose
    /// condition was not true when it counted itself, after every record of the board of that
    /// cycle: the wait judges the state again on it. Never said otherwise.
    ///
    /// Its words: `{cycle}`: the count of the cycles of the conductor.
    #[event_topic(name = "frame.state_published")]
    pub type StatePublished;

    /// Fixed (format): what `frame.control_in_progress` says holds the track when its table of
    /// the answers held is full.
    const ANSWERS_FULL: &str = "answers_full";

    /// The word of `frame.status` of the steps a track alone plays under `view`.
    fn alone_hold(view: ControlView) -> &'static str {
        if view.idle_check {
            HoldWord::IdleChecking.as_str()
        } else {
            HoldWord::Stepping.as_str()
        }
    }

    /// The cell of control the loop lends the call, or why the call has none.
    fn cell_of<'c>(ctx: &'c mut ControlCtx<'_>) -> Result<&'c mut TrackControl, CommandError> {
        cell_in(ctx.owner_state())
    }

    /// Leaves `order` in the cell, for the conductor to take once this boundary is over.
    fn place_order(ctx: &mut ControlCtx<'_>, order: ControlOrder) -> Result<(), CommandError> {
        cell_of(ctx)?.place(order);
        ctx.site().orders_the_track();
        Ok(())
    }

    /// The view of the cell lent to the call, refused for a boundary that already applied an
    /// order.
    fn judged_view(ctx: &mut ControlCtx<'_>) -> Result<ControlView, CommandError> {
        let track = ctx.site().track();
        let retry_after_ms = ctx.registry().retry_after_ms(track);
        let cell = cell_of(ctx)?;
        if cell.ordered() {
            return Err(control_errors::in_progress(
                track,
                retry_after_ms,
                ORDER_AT_BOUNDARY,
            ));
        }
        Ok(cell.view())
    }

    /// The view of `judged_view` for a call that asks the track to play, refused with the code of
    /// the scheduler while it refuses the graph of steps of the track.
    fn playable_view(ctx: &mut ControlCtx<'_>) -> Result<ControlView, CommandError> {
        let view = judged_view(ctx)?;
        match view.refused {
            Some(refusal) => {
                let (track, tick) = (ctx.site().track(), ctx.site().tick());
                Err(control_errors::steps_refused(track, tick, refusal))
            }
            None => Ok(view),
        }
    }

    /// A call of control on a track of a group
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/006-multijoueur-par-defaut.md` A17.151),
    /// or a resume judged on the return of its lot (`ControlView::served`): only the
    /// conductor sees the group, the graph that lot brings and its failure, so the handler never
    /// answers itself. It holds the answer and leaves `ask` with its receipt; the conductor judges
    /// it when the lot comes back and answers through the cell. A full table of answers held is a
    /// control already under way; a call that cannot hold its answer (sent by a system) leaves its
    /// order without a receipt, and its end goes nowhere.
    fn hold_for_conductor(ctx: &mut ControlCtx<'_>, ask: ControlAsk) -> HandlerResult {
        let track = ctx.site().track();
        let retry_after_ms = ctx.registry().retry_after_ms(track);
        let (_, stall_after_ms) = command_settings_of(ctx)?;
        let held = match ctx.site().hold_answer() {
            Ok(held) => Some(held),
            Err(error) if error.code() == t3dd_command::codes::BUSY => {
                return Err(control_errors::in_progress(
                    track,
                    retry_after_ms,
                    ANSWERS_FULL,
                ));
            }
            Err(_) => None,
        };
        let by = ctx.site().invocation();
        place_order(
            ctx,
            ControlOrder {
                ask,
                held,
                retry_after_ms,
                stall_after_ms,
                by,
            },
        )?;
        Ok(if held.is_some() {
            Applied::Pending
        } else {
            Applied::Done
        })
    }

    /// `frame.command.step_max` and `frame.command.hold_stall_ms` in the copy of the settings of
    /// the world of the call, each its default where the world holds no copy of it.
    fn command_settings_of(ctx: &mut ControlCtx<'_>) -> Result<(u64, u64), CommandError> {
        let (step_max, stall, _) = guards_of(ctx)?;
        Ok((step_max, stall))
    }

    /// `frame.command.step_max`, `frame.command.hold_stall_ms` and
    /// `frame.command.idle_check_max_ticks` in the copy of the settings of the world of the
    /// call, each its default where the world holds no copy of it.
    fn guards_of(ctx: &mut ControlCtx<'_>) -> Result<(u64, u64, u64), CommandError> {
        let world = ctx.world()?;
        let held = world
            .as_any_mut()
            .downcast_mut::<t3dd_ecs::World>()
            .and_then(|world| {
                crate::settings::read_copy(world, FrameCommandSettings::DECL, |copy| {
                    let step_max = copy
                        .read(FrameCommandSettings::STEP_MAX.field)
                        .as_unsigned();
                    let stall = copy
                        .read(FrameCommandSettings::HOLD_STALL_MS.field)
                        .as_unsigned();
                    let check = copy
                        .read(FrameCommandSettings::IDLE_CHECK_MAX_TICKS.field)
                        .as_unsigned();
                    Some((step_max, stall, check))
                })
            });
        let defaults = FrameCommandSettings::default();
        let (step_max, stall, check) = held.unwrap_or_default();
        Ok((
            step_max.unwrap_or(defaults.step_max),
            stall.unwrap_or(defaults.hold_stall_ms),
            check.unwrap_or(defaults.idle_check_max_ticks),
        ))
    }

    /// What `frame.pause` answers.
    #[t3dd_command::command_result]
    #[reflect(name = "frame.pause_result", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct PauseResult {
        /// The track.
        pub track: u32,
        /// The step it is paused at: it played up to the step before, and does not open this
        /// one.
        pub paused_at: u64,
        /// The group of the track, if it has one.
        pub group: Option<u32>,
        /// The step each track of the group is paused at; empty for a track alone.
        pub members: Vec<MemberStep>,
        /// Whether the tracks of the group are paused at the same step: always, but after a
        /// control that failed or stalled, or a fault out of any control.
        pub aligned: bool,
    }

    /// A track of a group and its step.
    #[t3dd_command::command_result]
    #[reflect(name = "frame.member_step", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct MemberStep {
        /// The track.
        pub track: u32,
        /// Its step.
        pub tick: u64,
    }

    /// Pause a track at the boundary of its next step.
    ///
    /// The step of the boundary is not opened: the track has played up to the step before. On
    /// a track already paused, nothing changes and the step it is paused at is said. An asleep
    /// track is woken by the call and pauses where an awake one would. A pause during the steps
    /// of a `frame.step` stops them there; that call answers then, its steps cut short. On a
    /// track of a group, the whole group stops at one common step, and the call answers then.
    #[command(
        name = "frame.pause",
        effect = control,
        errors(
            CONTROL_IN_PROGRESS,
            CONTROL_LOT_FAILED,
            CONTROL_GROUP_CHANGED,
            CONTROL_STALLED
        ),
        example(args = "{}"),
    )]
    fn frame_pause(
        _args: &NoArgs,
        result: &mut PauseResult,
        ctx: &mut ControlCtx<'_>,
    ) -> HandlerResult {
        let (track, tick) = (ctx.site().track(), ctx.site().tick());
        let view = judged_view(ctx)?;
        result.track = u32::from(track.to_raw());
        result.aligned = true;
        if view.grouped {
            return hold_for_conductor(ctx, ControlAsk::Pause);
        }
        // Said before the answer goes out: a replay gives its next line then, whether this pass
        // opened the step or not.
        if let ControlState::Paused { at } = view.state {
            ctx.registry().track_paused_at(track, at);
            result.paused_at = at.0;
            return Ok(Applied::Unchanged);
        }
        let by = ctx.site().invocation();
        place_order(
            ctx,
            ControlOrder {
                ask: ControlAsk::Pause,
                held: None,
                retry_after_ms: 0,
                stall_after_ms: 0,
                by,
            },
        )?;
        ctx.registry().track_paused_at(track, tick);
        result.paused_at = tick.0;
        Ok(Applied::Done)
    }

    /// What `frame.pause` would do.
    #[plan]
    fn frame_pause_plan(_args: &NoArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        Ok(control_plan("would pause at the boundary of its next step"))
    }

    /// The arguments of `frame.step`.
    #[t3dd_command::command_args]
    #[reflect(name = "frame.step_args", default)]
    #[derive(Clone, Copy, Debug, Default, PartialEq)]
    pub struct StepArgs {
        /// The steps to play, from 1 to `frame.command.step_max`.
        #[reflect(range(1..=STEP_MAX_HIGHEST))]
        pub steps: u64,
    }

    /// What `frame.step` answers.
    #[t3dd_command::command_result]
    #[reflect(name = "frame.step_result", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct StepResult {
        /// The steps played.
        pub steps_played: u64,
        /// The last step played; none when none was.
        pub last_tick: Option<u64>,
        /// Whether a pause or a resume stopped the steps before the last one.
        pub cut_short: bool,
        /// The step each track of a group was paused at before the group was realigned to
        /// the same step; empty when it was aligned, and for a track alone.
        pub realigned_from: Vec<MemberStep>,
    }

    /// Play a number of steps of a paused track, then pause it again.
    ///
    /// The steps follow the clock mode of the track: at their time in real time, as fast as
    /// possible, with the images in lockstep, with the beats of an external source. The answer
    /// comes once the track is paused again, with the steps played; a `frame.pause` or a
    /// `frame.resume` stops the steps first, the answer saying so. Refused on a track that is
    /// not paused, and while the steps of another call play. On a track of a group, the whole
    /// group plays the steps, realigned and checked first.
    #[command(
        name = "frame.step",
        effect = control,
        errors(
            NOT_PAUSED,
            CONTROL_IN_PROGRESS,
            CONTROL_LOT_FAILED,
            CONTROL_SUPERSEDED,
            CONTROL_GROUP_CHANGED,
            CONTROL_STALLED
        ),
        example(args = "{\"steps\":1}"),
    )]
    fn frame_step(
        args: StepArgs,
        result: &mut StepResult,
        ctx: &mut ControlCtx<'_>,
    ) -> HandlerResult {
        let (step_max, stall_after_ms) = command_settings_of(ctx)?;
        if !(1..=step_max).contains(&args.steps) {
            return Err(control_errors::steps_out_of_range(step_max));
        }
        let track = ctx.site().track();
        let retry_after_ms = ctx.registry().retry_after_ms(track);
        let view = playable_view(ctx)?;
        *result = StepResult::default();
        if view.grouped {
            return hold_for_conductor(ctx, ControlAsk::Step { steps: args.steps });
        }
        match view.state {
            ControlState::Playing => return Err(control_errors::not_paused(track)),
            ControlState::Stepping { .. } => {
                return Err(control_errors::in_progress(
                    track,
                    retry_after_ms,
                    alone_hold(view),
                ));
            }
            ControlState::Paused { .. } => {}
        }
        let held = ctx.site().hold_answer()?;
        let by = ctx.site().invocation();
        place_order(
            ctx,
            ControlOrder {
                ask: ControlAsk::Step { steps: args.steps },
                held: Some(held),
                retry_after_ms: 0,
                stall_after_ms,
                by,
            },
        )?;
        Ok(Applied::Pending)
    }

    /// What `frame.step` would do.
    #[plan]
    fn frame_step_plan(args: &StepArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        Ok(control_plan(&format!(
            "would play {} steps from its pause, then pause again",
            args.steps
        )))
    }

    /// The arguments of `frame.idle.check`.
    #[t3dd_command::command_args]
    #[reflect(name = "frame.idle_check_args", default)]
    #[derive(Clone, Copy, Debug, Default, PartialEq)]
    pub struct IdleCheckArgs {
        /// The steps to play and check, from 1 to `frame.command.idle_check_max_ticks`.
        #[reflect(range(1..=STEP_MAX_HIGHEST))]
        pub ticks: u64,
    }

    /// What wrote in a step the sleep would have skipped.
    #[t3dd_command::command_result]
    #[reflect(name = "frame.idle_writer", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct IdleWriterEntry {
        /// The system that wrote; none when no system did.
        pub system: Option<String>,
        /// What wrote: `system`, or, without a system, `structure` (an entity made or removed,
        /// a component added or taken away), `event` (an event was ranged) or
        /// `exclusive_resource` (a resource of an exclusive node was written).
        pub cause: String,
        /// The first step it wrote in that the sleep would have skipped.
        pub tick: u64,
    }

    /// What `frame.idle.check` answers.
    #[t3dd_command::command_result]
    #[reflect(name = "frame.idle_check_result", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct IdleCheckResult {
        /// The track.
        pub track: u32,
        /// The steps played.
        pub ticks_played: u64,
        /// The first step the sleep would have skipped; none when the track never would have
        /// slept.
        pub would_sleep_from: Option<u64>,
        /// Each writer of a step the sleep would have skipped, once, at its first such step:
        /// empty when the sleep is right.
        pub writers: Vec<IdleWriterEntry>,
        /// Whether a pause or a resume stopped the steps before the last one.
        pub cut_short: bool,
    }

    /// Check the sleep of a paused track over a number of steps.
    ///
    /// The steps play as those of a `frame.step`, the sleep decided at each one as if
    /// `frame.idle.sleep` were on, the track kept awake: from the first step it would sleep at,
    /// every write is noted with the systems that wrote, as `frame.idle.verify` does. The answer
    /// comes once the track is paused again: the first step the sleep would have skipped, and
    /// each system that wrote in such a step, at its first; none when the activation declared
    /// is right. Refused on a track that is not paused, and while another control holds it. On
    /// a track of a group, the whole group plays the steps, realigned and checked first, each
    /// track watched as a track alone; the answer says the track the call named.
    #[command(
        name = "frame.idle.check",
        effect = control,
        errors(
            NOT_PAUSED,
            CONTROL_IN_PROGRESS,
            CONTROL_LOT_FAILED,
            CONTROL_SUPERSEDED,
            CONTROL_GROUP_CHANGED,
            CONTROL_STALLED
        ),
        example(args = "{\"ticks\":120}"),
    )]
    fn frame_idle_check(
        args: IdleCheckArgs,
        result: &mut IdleCheckResult,
        ctx: &mut ControlCtx<'_>,
    ) -> HandlerResult {
        let (_, stall_after_ms, max_ticks) = guards_of(ctx)?;
        if !(1..=max_ticks).contains(&args.ticks) {
            return Err(control_errors::ticks_out_of_range(max_ticks));
        }
        let track = ctx.site().track();
        let retry_after_ms = ctx.registry().retry_after_ms(track);
        let view = playable_view(ctx)?;
        *result = IdleCheckResult {
            track: u32::from(track.to_raw()),
            ..IdleCheckResult::default()
        };
        if view.grouped {
            return hold_for_conductor(ctx, ControlAsk::IdleCheck { ticks: args.ticks });
        }
        match view.state {
            ControlState::Playing => return Err(control_errors::not_paused(track)),
            ControlState::Stepping { .. } => {
                return Err(control_errors::in_progress(
                    track,
                    retry_after_ms,
                    alone_hold(view),
                ));
            }
            ControlState::Paused { .. } => {}
        }
        let held = ctx.site().hold_answer()?;
        let by = ctx.site().invocation();
        place_order(
            ctx,
            ControlOrder {
                ask: ControlAsk::IdleCheck { ticks: args.ticks },
                held: Some(held),
                retry_after_ms: 0,
                stall_after_ms,
                by,
            },
        )?;
        Ok(Applied::Pending)
    }

    /// What `frame.idle.check` would do.
    #[plan]
    fn frame_idle_check_plan(
        args: &IdleCheckArgs,
        _ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        Ok(control_plan(&format!(
            "would play and check {} steps from its pause, then pause again",
            args.ticks
        )))
    }

    /// What `frame.resume` answers.
    #[t3dd_command::command_result]
    #[reflect(name = "frame.resume_result", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct ResumeResult {
        /// The track.
        pub track: u32,
        /// The step it plays again from.
        pub resumed_at: u64,
        /// As for `frame.step`: the steps a group was realigned from.
        pub realigned_from: Vec<MemberStep>,
    }

    /// Resume a paused track, or stop the steps of a `frame.step`.
    ///
    /// The track plays again from the step it was paused at, its next step due at once, with
    /// no burst of the steps the pause covered. During the steps of a `frame.step`, it goes on
    /// playing from where it is; that call answers then, its steps cut short. On a track that
    /// plays, nothing changes. On a track of a group, the whole group plays again, realigned
    /// and checked first.
    #[command(
        name = "frame.resume",
        effect = control,
        errors(
            CONTROL_IN_PROGRESS,
            CONTROL_LOT_FAILED,
            CONTROL_SUPERSEDED,
            CONTROL_GROUP_CHANGED,
            CONTROL_STALLED
        ),
        example(args = "{}"),
    )]
    fn frame_resume(
        _args: &NoArgs,
        result: &mut ResumeResult,
        ctx: &mut ControlCtx<'_>,
    ) -> HandlerResult {
        let (track, tick) = (ctx.site().track(), ctx.site().tick());
        let view = playable_view(ctx)?;
        result.track = u32::from(track.to_raw());
        if view.grouped {
            return hold_for_conductor(ctx, ControlAsk::Resume);
        }
        let at = match view.state {
            ControlState::Playing => {
                result.resumed_at = tick.0;
                return Ok(Applied::Unchanged);
            }
            ControlState::Paused { at } => at,
            ControlState::Stepping { .. } => tick,
        };
        if view.served {
            return hold_for_conductor(ctx, ControlAsk::Resume);
        }
        let by = ctx.site().invocation();
        place_order(
            ctx,
            ControlOrder {
                ask: ControlAsk::Resume,
                held: None,
                retry_after_ms: 0,
                stall_after_ms: 0,
                by,
            },
        )?;
        // Said before the answer goes out: a replay waits for the steps again.
        ctx.registry().track_resumed(track);
        result.resumed_at = at.0;
        Ok(Applied::Done)
    }

    /// What `frame.resume` would do.
    #[plan]
    fn frame_resume_plan(_args: &NoArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        Ok(control_plan("would play again from its pause"))
    }

    /// The plan of a command of control: judged at node 2, where the cell is not lent
    /// (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md` §3.7.1); what the call would do, without a promise: the
    /// boundary judges it on the state of the track then.
    fn control_plan(would: &str) -> Plan {
        Plan {
            summary: format!(
                "the track {would}, as judged at its boundary; a track of a group is judged by the conductor"
            ),
            ..Plan::default()
        }
    }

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
    /// and in effect, its lots, the rows it published sheared, and when its next step is due. Per stage: the generation of its
    /// place, whether it leaves, its group of images, the times its graph was replaced and whether
    /// a new one waits, its images, the steps it skipped, the load of its last image, and, for a
    /// stage that may skip, whether it counts as hidden and its run of publications on each track
    /// with the complete publications it opened on. The
    /// conductor: its cycles and wakes, the lots it had refused or failed, what held back its
    /// service, the main track, the phase master and whether its name fell back, the precision of
    /// its wait, the external source, the swaps of the game code, the stages added and removed,
    /// the requests of stages, and of the graphs that replace theirs, refused, cancelled and in
    /// flight with their bound, the exchanges of graphs put off, and the waits of a stage for its
    /// group. Read as the last cycle of the conductor left it.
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
            Some(record) => vec![TrackEntry::of_group(record, main, &reader)],
            None => {
                let mut tracks = Vec::new();
                let ControlFlow::<Infallible>::Continue(()) = reader.tracks(|record| {
                    tracks.push(TrackEntry::of_group(&record, main, &reader));
                    ControlFlow::Continue(())
                });
                tracks
            }
        };
        // The board keeps no count of the stages either.
        let mut outputs = Vec::new();
        // The places of every stage, read once for the call.
        let activities = board_behind(ctx.registry())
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
                outputs.push(OutputEntry::of(
                    &record,
                    &activities,
                    (&views, cycle.conductor.now_ns),
                ));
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

    impl TrackListEntry {
        /// The entry of `record`: what `frame.status` and `frame.track.describe` say of it too.
        fn of(record: &TrackRecord) -> Self {
            Self {
                track: u32::from(record.track),
                name: name_of(record.name).to_owned(),
                role: record.role.as_str().to_owned(),
                group: record.group.map(u32::from),
                state: record.state.as_str().to_owned(),
                next_tick: record.progress.next_tick,
                rate: record.rate.to_string(),
            }
        }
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
            tracks.push(TrackListEntry::of(&record));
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
        Ok(TrackEntry::of_group(
            &find_track(&reader, &args.track)?,
            main,
            &reader,
        ))
    }

    /// Fixed (format): the kind of `frame.history.read` that reads the steps of a track.
    const HISTORY_KIND_TICK: &str = "tick";
    /// Fixed (format): the kind of `frame.history.read` that reads the images of a stage.
    const HISTORY_KIND_IMAGE: &str = "image";
    /// Fixed (format): the kind of `frame.history.read` that reads the quotas of the families of
    /// a track.
    const HISTORY_KIND_QUOTA: &str = "quota";
    /// Fixed (format): the kind of `frame.history.read` that reads the fingerprints of the
    /// world of a track.
    const HISTORY_KIND_FINGERPRINT: &str = "fingerprint";

    /// The arguments of `frame.history.read`.
    #[t3dd_command::command_args]
    #[reflect(name = "frame.history_read_args", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct HistoryReadArgs {
        /// The track whose steps, quotas or fingerprints to read, by its name or its number, as
        /// `frame.track.list` gives them; the main track when absent. Not with the kind
        /// `image`.
        pub track: Option<String>,
        /// The stage whose images to read, by its name or its number; the stage that sets the
        /// phase when absent. Only with the kind `image`.
        pub output: Option<String>,
        /// The number to read after, as an answer gave it in `last`; the oldest record still
        /// held when absent.
        #[reflect(range(0..=t3dd_reflect::EXACT_JSON_INTEGER))]
        pub after: Option<u64>,
        /// The most records to read: `frame.history.read_limit` when absent, at most
        /// `frame.history.read_limit_max`.
        pub limit: Option<u32>,
        /// What to read: `tick`, the steps of a track (the default), `image`, the images of a
        /// stage, `quota`, the quotas of the families of a track as they changed, or
        /// `fingerprint`, the fingerprints of the world of a track every
        /// `frame.fingerprint.every_ticks` steps.
        pub kind: Option<String>,
    }

    /// One record of the history of a track: a step played, a step a pause cut before it was
    /// played, or a pass of the global commands after a step of the main track.
    #[t3dd_command::command_result]
    #[reflect(name = "frame.history_record", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct HistoryRecordEntry {
        /// Its number: what `after` takes to read on from it.
        pub number: u64,
        /// The step.
        pub tick: u64,
        /// Whether it is a pass of the global commands rather than a step.
        pub service: bool,
        /// The real instant the step was due at, in nanoseconds of the engine; none outside the
        /// mode `realtime`.
        pub due_ns: Option<u64>,
        /// The instant the step began; none when `frame.history.step_times` is off.
        pub start_ns: Option<u64>,
        /// The instant the step ended; none when `frame.history.step_times` is off, or for a
        /// step cut.
        pub end_ns: Option<u64>,
        /// Whether the step wrote the world.
        pub wrote: bool,
        /// Whether a version of the settings was applied at its boundary.
        pub settings_applied: bool,
        /// Whether a pause cut it before it was played.
        pub cut: bool,
        /// Its rank in its lot of steps, from zero.
        pub rank: u32,
        /// The calls its boundaries applied; for a pass of service, the global commands.
        pub commands: u32,
        /// The number of its lot of steps, from one.
        pub lot: u64,
        /// The steps skipped asleep just before it.
        pub slept: u64,
        /// Its duration, in nanoseconds.
        pub duration_ns: u64,
    }

    impl HistoryRecordEntry {
        /// The entry of `record`, numbered `number`.
        fn of(number: u64, record: StepRecord) -> Self {
            let flag = |flag: u8| record.flags & flag != 0;
            Self {
                number,
                tick: record.tick,
                service: flag(FLAG_SERVICE),
                due_ns: record.due.map(|at| at.0),
                start_ns: record.start.map(|at| at.0),
                end_ns: record.end.map(|at| at.0),
                wrote: flag(FLAG_WROTE),
                settings_applied: flag(FLAG_SETTINGS),
                cut: flag(FLAG_CUT),
                rank: u32::from(record.rank),
                commands: record.commands,
                lot: record.lot,
                slept: record.slept,
                duration_ns: record.duration_ns,
            }
        }
    }

    /// One record of the history of the images of a stage: an image that came back.
    #[t3dd_command::command_result]
    #[reflect(name = "frame.history_image", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct HistoryImageEntry {
        /// Its number: what `after` takes to read on from it.
        pub number: u64,
        /// The number of the image.
        pub image: u64,
        /// The instant it started at, in nanoseconds of the engine.
        pub at_ns: u64,
        /// The delay of display it was placed by, in nanoseconds; none when the head node of
        /// the image did not say it.
        pub delay_ns: Option<u64>,
        /// Where the instant it showed fell in its step, from 0 to 1; none when its head node
        /// did not say it.
        pub fraction: Option<f64>,
        /// The case of the cadences it was drawn in (`locked`, `images_per_step`,
        /// `steps_per_image`, `measured`, `follow_sim`); empty when its head node did not say
        /// it.
        pub case: String,
        /// Whether it took no step: it showed nothing new.
        pub starved: bool,
        /// The slots it took.
        pub slots: u32,
        /// The steps the stage skipped at it, to show newer ones.
        pub steps_skipped: u64,
        /// The first step it took; none when it took none.
        pub first_tick: Option<u64>,
        /// The last step it took; none when it took none.
        pub last_tick: Option<u64>,
        /// Its time on the processor, from its launch to its return, in nanoseconds: its work, then
        /// its wait.
        pub cpu_ns: u64,
        /// The part of it the processor worked, until the image was handed to the graphics card; none
        /// when the stage did not say it.
        pub cpu_work_ns: Option<u64>,
        /// The part of it the processor waited for the image to come back; none likewise.
        pub cpu_wait_ns: Option<u64>,
        /// Its time on the graphics card, when the stage said it.
        pub gpu_ns: Option<u64>,
        /// The time between its start and the start of the image before, in nanoseconds.
        pub period_ns: u64,
        /// Whether it ended a rest: nothing new was to show since the image before, and `period_ns`
        /// is no time of an image.
        pub after_rest: bool,
        /// Whether it shows nothing new of what is measured, as who paints it says (the interface
        /// around a view, painted alone): its times are of no figure.
        pub aside: bool,
    }

    impl HistoryImageEntry {
        /// The entry of `record`, numbered `number`.
        fn of(number: u64, record: ImageRecord) -> Self {
            Self {
                number,
                image: record.image,
                at_ns: record.at.0,
                delay_ns: record.delay_ns,
                fraction: record.fraction,
                case: record
                    .case
                    .and_then(|case| CASE_NAMES.get(usize::from(case)))
                    .map_or_else(String::new, |name| (*name).to_owned()),
                starved: record.starved,
                slots: u32::from(record.slots),
                steps_skipped: u64::from(record.skipped),
                first_tick: record.first,
                last_tick: record.last,
                cpu_ns: record.cpu_ns,
                cpu_work_ns: record.cpu_work_ns,
                cpu_wait_ns: record
                    .cpu_work_ns
                    .map(|work| record.cpu_ns.saturating_sub(work)),
                gpu_ns: record.gpu_ns,
                period_ns: record.period_ns,
                after_rest: record.after_rest,
                aside: record.aside,
            }
        }
    }

    /// One record of the history of the quotas of a track: from this step, a family takes
    /// this quota.
    #[t3dd_command::command_result]
    #[reflect(name = "frame.history_quota", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct HistoryQuotaEntry {
        /// Its number: what `after` takes to read on from it.
        pub number: u64,
        /// The step the quota is in force from.
        pub tick: u64,
        /// The rank of the family in the graph of the steps of the track.
        pub family: u32,
        /// The units of all the nodes of the family at each step, until the next record of it.
        pub quota: u32,
    }

    impl HistoryQuotaEntry {
        /// The entry of `record`, numbered `number`.
        fn of(number: u64, record: QuotaRecord) -> Self {
            Self {
                number,
                tick: record.tick,
                family: u32::from(record.family),
                quota: record.quota,
            }
        }
    }

    /// One record of the history of the fingerprints of a track: the fingerprint `layout` of its
    /// world at the end of a step.
    #[t3dd_command::command_result]
    #[reflect(name = "frame.history_fingerprint", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct HistoryFingerprintEntry {
        /// Its number: what `after` takes to read on from it.
        pub number: u64,
        /// The step at whose end it was taken.
        pub tick: u64,
        /// The fingerprint, in hexadecimal.
        pub fingerprint: String,
    }

    impl HistoryFingerprintEntry {
        /// The entry of `record`, numbered `number`.
        fn of(number: u64, record: PrintRecord) -> Self {
            Self {
                number,
                tick: record.tick,
                fingerprint: record.hash.to_string(),
            }
        }
    }

    /// What `frame.history.read` answers.
    #[t3dd_command::command_result]
    #[reflect(name = "frame.history_page", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct HistoryPage {
        /// The track read, for the kinds `tick`, `quota` and `fingerprint`.
        pub track: Option<u32>,
        /// The output stage read, for the kind `image`.
        pub output: Option<u32>,
        /// The records of the steps, oldest first, for the kind `tick`.
        pub records: Vec<HistoryRecordEntry>,
        /// The records of the images, oldest first, for the kind `image`.
        pub images: Vec<HistoryImageEntry>,
        /// The records of the quotas, oldest first, for the kind `quota`.
        pub quotas: Vec<HistoryQuotaEntry>,
        /// The fingerprints, oldest first, for the kind `fingerprint`.
        pub fingerprints: Vec<HistoryFingerprintEntry>,
        /// The number to read after next time.
        pub last: u64,
        /// The records after the number asked that the history no longer held: a gap, never a
        /// silence.
        pub lost: u64,
    }

    /// Fixed (format): the rank of the argument `track` of `frame.history.read`.
    const HISTORY_ARG_TRACK: u8 = 0;
    /// Fixed (format): the rank of the argument `output`, likewise.
    const HISTORY_ARG_OUTPUT: u8 = 1;
    /// Fixed (format): the rank of the argument `limit`, likewise.
    const HISTORY_ARG_LIMIT: u8 = 3;
    /// Fixed (format): the rank of the argument `kind`, likewise.
    const HISTORY_ARG_KIND: u8 = 4;

    /// The field of the argument at `rank` of `frame.history.read`.
    fn history_field(rank: u8) -> t3dd_base::FieldPath {
        let mut field = t3dd_base::FieldPath::EMPTY;
        // A rank under 128 takes one byte: it always fits.
        let _ = field.push(u32::from(rank));
        field
    }

    /// The limit of a read: `limit`, by default the one the box says, within its most.
    fn read_limit_of(
        limit: Option<u32>,
        (default, most): (u32, u32),
    ) -> Result<usize, CommandError> {
        let limit = limit.unwrap_or(default);
        if limit == 0 || limit > most {
            return Err(CommandError::new(
                t3dd_command::codes::INVALID_ARGUMENTS,
                t3dd_base::message!("limit must be from 1 to {most}", most = most;
                                    hint = t3dd_base::joined_text!("raise ", crate::settings::FrameHistorySettings::READ_LIMIT_MAX_NAME);
                                    hint_command = t3dd_settings::commands::commands::SetCommand::NAME),
            )
            .at_field(history_field(HISTORY_ARG_LIMIT)));
        }
        Ok(usize::try_from(limit).unwrap_or(usize::MAX))
    }

    /// The stage `text` names, by its name or its number; the stage that sets the phase in
    /// `conductor` when none is named.
    fn find_output(
        reader: &StatusReader,
        conductor: &ConductorRecord,
        text: Option<&str>,
    ) -> Result<u16, CommandError> {
        match text {
            Some(text) => named_output(reader, text),
            None => conductor.phase_master.ok_or_else(|| {
                CommandError::new(
                    UNKNOWN_OUTPUT,
                    t3dd_base::message!("the frame loop has no output stage: name one"; hint_command = FrameStatusCommand::NAME),
                )
            }),
        }
    }

    /// The stage held that `text` names: the stage of that exact name first, else the stage of
    /// that number.
    fn named_output(reader: &StatusReader, text: &str) -> Result<u16, CommandError> {
        let name = t3dd_collections::find_name(text).map(t3dd_collections::NameId::raw);
        let mut found = None;
        reader.outputs(|record| {
            if found.is_none() && record.live && name.is_some() && record.name == name {
                found = Some(record.output);
            }
        });
        if found.is_none()
            && let Ok(raw) = text.parse::<u16>()
        {
            reader.outputs(|record| {
                if record.live && record.output == raw {
                    found = Some(raw);
                }
            });
        }
        found.ok_or_else(|| {
            CommandError::new(
                UNKNOWN_OUTPUT,
                t3dd_base::message!("no output stage has this name or this number"; hint_command = FrameStatusCommand::NAME),
            )
        })
    }

    /// Read the history of a track, its quotas or an output stage, after a number: gaps said.
    ///
    /// The kind `tick` (the default) reads the steps a track played (`track`, the main track by
    /// default), with their due instant, the instants they began and ended (when
    /// `frame.history.step_times` is on), whether they wrote the world, whether settings were
    /// applied, the calls applied at their boundary, their lot, the steps slept before them and
    /// their duration; a step a pause cut; the passes of the global commands of the main track.
    /// The kind `image` reads the images of a stage (`output`, the stage that sets the phase by
    /// default): their instant, the delay and the case they were drawn in, the steps they took
    /// and skipped, their load. The kind `quota` reads the quotas of the families of a track
    /// (`track`, the main track by default), each from the step it is in force. The kind
    /// `fingerprint` reads the fingerprints of the world of a track, taken every
    /// `frame.fingerprint.every_ticks` steps, for a replay to compare. The history
    /// reaches back `frame.history.span_ms`. Read again from `last` to follow it; the records
    /// lost in between are counted, never silent.
    #[command(
        name = "frame.history.read",
        effect = observe,
        phase = immediate,
        scope = global,
        idempotent,
        errors(UNKNOWN_TRACK, UNKNOWN_OUTPUT),
        example(args = "{\"limit\":120}"),
    )]
    fn frame_history_read(
        args: &HistoryReadArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<HistoryPage, CommandError> {
        /// What a read reads.
        enum Kind {
            Tick,
            Image,
            Quota,
            Fingerprint,
        }
        let kind = match args.kind.as_deref() {
            None | Some(HISTORY_KIND_TICK) => Kind::Tick,
            Some(HISTORY_KIND_IMAGE) => Kind::Image,
            Some(HISTORY_KIND_QUOTA) => Kind::Quota,
            Some(HISTORY_KIND_FINGERPRINT) => Kind::Fingerprint,
            Some(_) => {
                return Err(CommandError::new(
                    t3dd_command::codes::INVALID_ARGUMENTS,
                    t3dd_base::message!("kind is tick, image, quota or fingerprint"),
                )
                .at_field(history_field(HISTORY_ARG_KIND)));
            }
        };
        let images = matches!(kind, Kind::Image);
        if !images && args.output.is_some() {
            return Err(CommandError::new(
                t3dd_command::codes::INVALID_ARGUMENTS,
                t3dd_base::message!("output names a stage, read with the kind image only"),
            )
            .at_field(history_field(HISTORY_ARG_OUTPUT)));
        }
        if images && args.track.is_some() {
            return Err(CommandError::new(
                t3dd_command::codes::INVALID_ARGUMENTS,
                t3dd_base::message!(
                    "track names a track, read with the kind tick, quota or fingerprint"
                ),
            )
            .at_field(history_field(HISTORY_ARG_TRACK)));
        }
        let reader = reader_of(ctx)?;
        let mut page = HistoryPage {
            last: args.after.unwrap_or(0),
            ..HistoryPage::default()
        };
        let read = if images {
            let conductor = conductor_of(&reader)?;
            let output = find_output(&reader, &conductor, args.output.as_deref())?;
            page.output = Some(u32::from(output));
            let Some(post) = reader.image_history(output) else {
                // A stage with no history yet: nothing to read.
                return Ok(page);
            };
            let limit = read_limit_of(args.limit, reader.history_limits())?;
            post.read(args.after, limit, |number, record| {
                page.images.push(HistoryImageEntry::of(number, record));
            })
        } else {
            let record = match args.track.as_deref() {
                Some(text) => find_track(&reader, text)?,
                None => conductor_of(&reader)?
                    .main_track
                    .and_then(|raw| reader.track(TrackId::from_raw(raw)))
                    .ok_or_else(|| {
                        CommandError::new(
                            UNKNOWN_TRACK,
                            t3dd_base::message!("the frame loop has no main track: name a track"),
                        )
                    })?,
            };
            let id = TrackId::from_raw(record.track);
            page.track = Some(u32::from(record.track));
            let Some(post) = reader.history(id) else {
                // A track with no history yet: nothing to read.
                return Ok(page);
            };
            let limit = read_limit_of(args.limit, reader.history_limits())?;
            match kind {
                Kind::Quota => {
                    // A track born before any history of quotas: nothing to read.
                    let Some(quotas) = reader.quota_history(id) else {
                        return Ok(page);
                    };
                    quotas.read(args.after, limit, |number, record| {
                        page.quotas.push(HistoryQuotaEntry::of(number, record));
                    })
                }
                Kind::Fingerprint => {
                    // A track born before any history of fingerprints: nothing to read.
                    let Some(prints) = reader.print_history(id) else {
                        return Ok(page);
                    };
                    prints.read(args.after, limit, |number, record| {
                        page.fingerprints
                            .push(HistoryFingerprintEntry::of(number, record));
                    })
                }
                Kind::Tick | Kind::Image => post.read(args.after, limit, |number, record| {
                    page.records.push(HistoryRecordEntry::of(number, record));
                }),
            }
        };
        page.last = read.last;
        page.lost = read.lost;
        Ok(page)
    }

    /// The arguments of `frame.wait`: exactly one condition.
    #[t3dd_command::command_args]
    #[reflect(name = "frame.wait_args", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct WaitArgs {
        /// The track, by its name or its number, as `frame.track.list` gives them; the main
        /// track when absent.
        pub track: Option<String>,
        /// Wait until the next step of the track is this step or later.
        #[reflect(range(0..=t3dd_reflect::EXACT_JSON_INTEGER))]
        pub until_tick: Option<u64>,
        /// Wait until the track has played this many steps more than at the call.
        #[reflect(range(1..=t3dd_reflect::EXACT_JSON_INTEGER))]
        pub ticks: Option<u64>,
        /// Wait until the track is asleep.
        pub until_asleep: bool,
        /// Wait until the track is paused.
        pub until_paused: bool,
        /// How long to wait, in milliseconds: 0 answers at once with the state read now; at
        /// most `event.read_wait_max_ms`.
        pub wait_ms: u32,
    }

    /// What `frame.wait` answers.
    #[t3dd_command::command_result]
    #[reflect(name = "frame.wait_result", default)]
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct WaitResult {
        /// Whether the condition holds.
        pub reached: bool,
        /// The next step of the track.
        pub tick: u64,
        /// Whether it plays: `awake`, `asleep` or `paused`.
        pub state: String,
        /// The events of the loop lost while the call waited: a short pause that fell into
        /// such a gap may have passed unseen.
        pub lost: u64,
    }

    /// Fixed (format): the condition of `frame.wait` that waits for a step, as the words of its
    /// wait hold it.
    const WAIT_UNTIL_TICK: u64 = 0;
    /// Fixed (format): the condition that waits for the track asleep, likewise.
    const WAIT_UNTIL_ASLEEP: u64 = 1;
    /// Fixed (format): the condition that waits for the track paused, likewise.
    const WAIT_UNTIL_PAUSED: u64 = 2;

    /// The condition of `frame.wait`, judged on the board the host published
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/010-reglages.md` A17.159):
    /// words `{track, condition, step}`; what it finds, `{next step, state, reached}`.
    struct WaitCondition;

    /// The one condition of `frame.wait`.
    static WAIT_CONDITION: WaitCondition = WaitCondition;

    impl WaitCondition {
        /// The next step and the state of the track of `args` on the board now, and whether
        /// the condition holds; none for a board or a track not there.
        fn read(
            registry: &t3dd_command::Registry,
            args: &TopicWaitWords,
        ) -> Option<(u64, StateWord, bool)> {
            let raw = u16::try_from(args[0]).ok()?;
            let record = published::<StatusReader>(registry)?.track(TrackId::from_raw(raw))?;
            let next = record.progress.next_tick;
            let reached = match args[1] {
                WAIT_UNTIL_TICK => next >= args[2],
                WAIT_UNTIL_ASLEEP => record.state == StateWord::Asleep,
                _ => record.state == StateWord::Paused,
            };
            Some((next, record.state, reached))
        }

        /// The words of what `read` found.
        fn words((next, state, reached): (u64, StateWord, bool)) -> TopicWaitWords {
            [
                next,
                WAIT_STATES
                    .iter()
                    .position(|held| *held == state)
                    .map_or(0, |at| u64::try_from(at).unwrap_or(0)),
                u64::from(reached),
                0,
            ]
        }
    }

    /// Fixed (format): the states of a track, by the word a wait keeps them as.
    const WAIT_STATES: [StateWord; 3] = [StateWord::Awake, StateWord::Asleep, StateWord::Paused];

    impl TopicCondition for WaitCondition {
        fn holds(
            &self,
            registry: &t3dd_command::Registry,
            args: &TopicWaitWords,
        ) -> Option<TopicWaitWords> {
            Self::read(registry, args)
                .filter(|(_, _, reached)| *reached)
                .map(Self::words)
        }

        fn met(
            &self,
            registry: &t3dd_command::Registry,
            _event: &EventRecord,
            args: &TopicWaitWords,
        ) -> Option<TopicWaitWords> {
            // The board is written before its events are said: the state read now is at least
            // the state the event says.
            self.holds(registry, args)
        }

        fn answer(
            &self,
            found: Option<TopicWaitWords>,
            lost: u64,
            registry: &t3dd_command::Registry,
            args: &TopicWaitWords,
        ) -> Box<dyn Reflect + Send> {
            let state = |word: u64| {
                usize::try_from(word)
                    .ok()
                    .and_then(|at| WAIT_STATES.get(at))
                    .copied()
                    .unwrap_or(StateWord::Awake)
            };
            // Not reached: the state read now, as the condition judged it last.
            let [next, word, reached, _] = found.unwrap_or_else(|| {
                Self::read(registry, args).map_or_else(TopicWaitWords::default, Self::words)
            });
            Box::new(WaitResult {
                reached: reached != 0,
                tick: next,
                state: state(word).as_str().to_owned(),
                lost,
            })
        }

        fn nudge(&self, registry: &t3dd_command::Registry) {
            if let Some(reader) = published::<StatusReader>(registry) {
                reader.ask_publication();
            }
        }
    }

    /// The field of the argument at `rank` of `frame.wait`.
    fn wait_field(rank: u32) -> t3dd_base::FieldPath {
        let mut field = t3dd_base::FieldPath::EMPTY;
        // A rank under 128 takes one byte: it always fits.
        let _ = field.push(rank);
        field
    }

    /// Wait for a track to reach a step, to fall asleep or to pause.
    ///
    /// Exactly one of `until_tick`, `ticks` (that many steps from its next one at the call),
    /// `until_asleep` and `until_paused`; the main track unless `track` names one. With
    /// `wait_ms` 0 (the default), the answer says at once whether the condition holds; longer,
    /// the call answers as soon as it holds, or at the end of the wait with what it reads then.
    /// Never a false answer: `lost` says the events lost while it waited.
    #[command(
        name = "frame.wait",
        effect = observe,
        phase = immediate,
        scope = global,
        idempotent,
        errors(UNKNOWN_TRACK),
        example(args = "{\"ticks\":60,\"wait_ms\":2000}"),
    )]
    fn frame_wait(
        args: &WaitArgs,
        out: &mut WaitResult,
        ctx: &mut ObserveCtx<'_>,
    ) -> HandlerResult {
        let asked = [
            args.until_tick.is_some(),
            args.ticks.is_some(),
            args.until_asleep,
            args.until_paused,
        ];
        if asked.iter().filter(|asked| **asked).count() != 1 {
            return Err(CommandError::new(
                t3dd_command::codes::INVALID_ARGUMENTS,
                t3dd_base::message!(
                    "give exactly one of until_tick, ticks, until_asleep and until_paused"
                ),
            )
            .at_field(wait_field(1)));
        }
        let reader = reader_of(ctx)?;
        let record = match args.track.as_deref() {
            Some(text) => find_track(&reader, text)?,
            None => conductor_of(&reader)?
                .main_track
                .and_then(|raw| reader.track(TrackId::from_raw(raw)))
                .ok_or_else(|| {
                    CommandError::new(
                        UNKNOWN_TRACK,
                        t3dd_base::message!("the frame loop has no main track: name a track"),
                    )
                })?,
        };
        let (condition, step) = match (args.until_tick, args.ticks) {
            (Some(tick), _) => (WAIT_UNTIL_TICK, tick),
            (None, Some(ticks)) => (
                WAIT_UNTIL_TICK,
                record.progress.next_tick.saturating_add(ticks),
            ),
            (None, None) if args.until_asleep => (WAIT_UNTIL_ASLEEP, 0),
            (None, None) => (WAIT_UNTIL_PAUSED, 0),
        };
        let registry = ctx.registry();
        let topic = |name: &str| registry.topic(name);
        // Its own topic, and the publication of the state it asks when its condition is not
        // true at once
        // (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/002-architecture-conducteur-et-lots.md`
        // A19.176): two topics at most.
        let own = match condition {
            WAIT_UNTIL_TICK => TRACK_TICKED.name,
            WAIT_UNTIL_ASLEEP => TRACK_SLEPT.name,
            _ => TRACK_PAUSED.name,
        };
        let topics: Vec<TopicId> = [own, STATE_PUBLISHED.name]
            .into_iter()
            .filter_map(topic)
            .collect();
        ctx.wait_on_topics(
            TopicWait {
                topics: &topics,
                wait_ms: args.wait_ms,
                args: [u64::from(record.track), condition, step, 0],
                condition: &WAIT_CONDITION,
            },
            out,
        )
    }

    // ----- the systems of a track ------------------------------------------------------------

    /// The systems of a track: their state, their runs, their skips and their times.
    ///
    /// In the order of their ranks: the module, the phase, the family, the policy and the classes
    /// of each, whether it is on, off or suspended after a panic, the steps it ran in and those it
    /// skipped, the time it took (when `task.node_timing` is on) and the version of the world at
    /// its last plan. A system compiled in passes has a row per pass. The systems of the authority
    /// a world leaves out of its graph come last, `in_graph` false. `system.describe` says more of
    /// one.
    #[command(
        name = "system.list",
        effect = observe,
        idempotent,
        example(args = r#"{"phase":"simulate","limit":100}"#),
    )]
    fn system_list(
        args: &SystemListArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<SystemList, CommandError> {
        systems::list(args, ctx)
    }

    /// One system of a track: its nodes, what it writes, its order and its conflicts.
    ///
    /// Its rows, as `system.list` gives them; the types and resources it writes; the systems and
    /// modules its declaration orders it after or before; the systems of its phase a constraint
    /// places after it; and those of its phase that never run at the same time as it.
    #[command(
        name = "system.describe",
        effect = observe,
        idempotent,
        errors(UNKNOWN_SYSTEM),
        example(args = r#"{"name":"flock.advance"}"#),
    )]
    fn system_describe(
        args: &SystemArgs,
        ctx: &ObserveCtx<'_>,
    ) -> Result<SystemDescription, CommandError> {
        systems::describe(args, ctx)
    }

    /// Switch a system of a track on again, from the step of the boundary.
    ///
    /// It then sees everything that changed since its last run. A system suspended after a panic
    /// stays so: `task.system.resume` runs it again. `system.disable` switches it back.
    #[command(
        name = "system.enable",
        effect = control,
        errors(UNKNOWN_SYSTEM, SYSTEM_SWITCH_DIVERGES),
        example(args = r#"{"name":"flock.advance"}"#),
    )]
    fn system_enable(
        args: &SystemArgs,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<SystemSwitched, CommandError> {
        systems::switch(args, ctx, true)
    }

    /// Whether `system.enable` would switch the system.
    #[plan]
    fn system_enable_plan(args: &SystemArgs, ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        systems::switch_plan(args, ctx, true)
    }

    /// Switch a system of a track off, from the step of the boundary.
    ///
    /// It plans nothing until `system.enable`, the other systems run as usual, and it stays off
    /// when the graph of the track is compiled again. The answer names the systems ordered after
    /// it, which run without it. A system predicted or of the authority is refused while another
    /// world plays the same steps (`frame.system_switch_diverges`).
    #[command(
        name = "system.disable",
        effect = control,
        errors(UNKNOWN_SYSTEM, SYSTEM_SWITCH_DIVERGES),
        example(args = r#"{"name":"flock.advance"}"#),
    )]
    fn system_disable(
        args: &SystemArgs,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<SystemSwitched, CommandError> {
        systems::switch(args, ctx, false)
    }

    /// Whether `system.disable` would switch the system.
    #[plan]
    fn system_disable_plan(args: &SystemArgs, ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        systems::switch_plan(args, ctx, false)
    }

    /// A system of a track was switched on.
    ///
    /// Its words: `{name, module}`, each by the first eight bytes of the hash of its text; the
    /// track, the step and the call are those of the event.
    #[event_topic(name = "system.enabled")]
    pub type SystemEnabled;

    /// A system of a track was switched off.
    ///
    /// Its words: `{name, module}`, each by the first eight bytes of the hash of its text; the
    /// track, the step and the call are those of the event.
    #[event_topic(name = "system.disabled")]
    pub type SystemDisabled;
}

/// The public names of the commands `frame.*` and `system.*`, written in clear: besides their
/// declarations, the one place they are written, since every other citation takes
/// `<Function>Command::NAME`; a renaming fails here.
#[cfg(test)]
mod declared_names {
    /// The names of the set, in their order.
    const NAMES: [&str; 18] = [
        "frame.channel.list",
        "frame.consumer.list",
        "frame.history.read",
        "frame.idle.check",
        "frame.output.activity.clear",
        "frame.output.activity.list",
        "frame.output.request_image",
        "frame.pause",
        "frame.resume",
        "frame.status",
        "frame.step",
        "frame.track.describe",
        "frame.track.list",
        "frame.wait",
        "system.describe",
        "system.disable",
        "system.enable",
        "system.list",
    ];

    #[test]
    fn the_names_of_the_set_are_pinned() {
        t3dd_command::test_support::assert_names_pinned(&super::set::SET, &NAMES);
    }
}
