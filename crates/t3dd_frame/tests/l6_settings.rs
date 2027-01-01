//! The settings of the frame loop (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/009-surface-de-commande.md` §9): every set `frame.*` enters a
//! registry with its defaults and its scopes, and the blend of the interpolation lasts the
//! same time on screen at any rate (DEC-224). A host that runs a conductor inscribes only the
//! sets that code reads.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use t3dd_base::test_support::{
    Outcome, TEST_MODULE_START, rust_files, without_comments, without_items,
};
use t3dd_base::{HostKind, HostProfile, Rate};
use t3dd_frame::commands::FRAME_SET;
#[cfg(feature = "paired-tracks")]
use t3dd_frame::settings::FramePairingSettings;
use t3dd_frame::settings::{
    FAMILY_KEYS, FrameCadenceSettings, FrameChannelSettings, FrameClockSourceSettings,
    FrameCommandSettings, FrameConsumerSettings, FrameFamilyBudgets, FrameFamilySettings,
    FrameFingerprintSettings, FrameHistorySettings, FrameIdleSettings,
    FrameInterpolationBlendSettings, FrameInterpolationSettings, FrameLockstepSettings,
    FrameMailboxSettings, FrameOutputRateSettings, FrameOutputSettings, FramePacingSettings,
    FramePipelineSettings, FramePublishProbeSettings, FramePublishSettings, FrameReloadSettings,
    FrameRunSettings, FrameServiceSettings, FrameSimSettings, FrameTimeSettings,
    FrameTracksSettings, FrameVariableStepSettings, FrameWaitHelperSettings, FrameWaitSettings,
    OutputBoardSettings, SETS_TO_RUN, SETTING_SETS, declare_sets_to_show,
};
#[cfg(feature = "rollback")]
use t3dd_frame::settings::{
    FrameEffectsSettings, FrameResimSettings, FrameRewindSettings, FrameRollbackSettings,
};
use t3dd_settings::SettingSetDecl;
use t3dd_settings::{Address, Lookup, Scope, SettingValue, SettingsBuilder, SettingsRegistry};

/// A registry of settings with every set `frame.*`, of a host with no family of systems.
fn frame_registry() -> SettingsRegistry {
    let mut builder = SettingsBuilder::new(&[], HostKind::Game, HostProfile::Development);
    builder.declare_keys(FAMILY_KEYS, &[]);
    if let Err(error) = declare_sets_to_show(&mut builder) {
        panic!("the sets frame.* are taken: {error}");
    }
    match builder.freeze() {
        Ok((registry, _)) => registry,
        Err(error) => panic!("the registry of settings freezes: {error}"),
    }
}

#[test]
fn blend_auto_follows_rate() {
    let interpolation = FrameInterpolationBlendSettings::default();
    // The nearest whole number of steps of the duration, at the rates of a display and of the
    // television: the same time on screen at any rate.
    for (hz, steps) in [(60, 4), (120, 8), (144, 10), (240, 16)] {
        assert_eq!(
            interpolation.ticks_at(Rate::whole(hz)),
            steps,
            "at {hz} per second"
        );
    }
    // A rational rate: 67 ms at 24000/1001 per second are 1.6 steps, rounded to 2.
    assert_eq!(interpolation.ticks_at(Rate::new_const(24_000, 1_001)), 2);
    // A half rounds up: 125 ms at 4 per second are half a step, one step.
    let half = FrameInterpolationBlendSettings {
        blend_span_ms: 125,
        blend_ticks: None,
    };
    assert_eq!(half.ticks_at(Rate::whole(4)), 1);
    // At least one step, at most the upper bound of the setting.
    let shortest = FrameInterpolationBlendSettings {
        blend_span_ms: *FrameInterpolationBlendSettings::BLEND_SPAN_MS_RANGE.start(),
        blend_ticks: None,
    };
    assert_eq!(
        shortest.ticks_at(Rate::whole(1)),
        *FrameInterpolationBlendSettings::BLEND_TICKS_RANGE.start()
    );
    let longest = FrameInterpolationBlendSettings {
        blend_span_ms: *FrameInterpolationBlendSettings::BLEND_SPAN_MS_RANGE.end(),
        blend_ticks: None,
    };
    assert_eq!(
        longest.ticks_at(Rate::whole(1_000)),
        *FrameInterpolationBlendSettings::BLEND_TICKS_RANGE.end()
    );
    // A number of steps the author writes is kept at any rate.
    let written = FrameInterpolationBlendSettings {
        blend_ticks: Some(3),
        ..FrameInterpolationBlendSettings::default()
    };
    assert_eq!(written.ticks_at(Rate::whole(240)), 3);
}

#[test]
fn frame_settings_declared() {
    let registry = frame_registry();
    let index = registry.decl_index();
    let key = |name: &str| match index.lookup(name) {
        Lookup::Found { key, .. } => key,
        _ => panic!("{name} is declared"),
    };
    // A setting of each set the crate declares, with the scope it takes effect in.
    for (name, scope) in [
        (
            t3dd_frame::settings::FrameTimeSettings::CLOCK_MODE_NAME,
            Scope::Global,
        ),
        (
            t3dd_frame::settings::FrameTimeSettings::TIME_SCALE_NAME,
            Scope::Track,
        ),
        (
            t3dd_frame::settings::FrameTracksSettings::LIMIT_NAME,
            Scope::Global,
        ),
        (
            t3dd_frame::settings::FramePipelineSettings::SLOTS_NAME,
            Scope::Global,
        ),
        (
            t3dd_frame::settings::FrameSimSettings::CATCHUP_SPAN_MS_NAME,
            Scope::Track,
        ),
        (
            t3dd_frame::settings::FrameVariableStepSettings::MIN_STEP_FRACTION_NAME,
            Scope::Track,
        ),
        (
            t3dd_frame::settings::FrameLockstepSettings::SUBSTEPS_NAME,
            Scope::Track,
        ),
        (
            t3dd_frame::settings::FrameMailboxSettings::MAILBOX_SLOTS_NAME,
            Scope::Global,
        ),
        (
            t3dd_frame::settings::FrameClockSourceSettings::EXTERNAL_TIMEOUT_PERIODS_NAME,
            Scope::Global,
        ),
        (
            t3dd_frame::settings::FrameOutputSettings::PHASE_MASTER_NAME,
            Scope::Global,
        ),
        (
            t3dd_frame::settings::FramePacingSettings::MARKERS_NAME,
            Scope::Global,
        ),
        (
            t3dd_frame::settings::FrameWaitSettings::PRECISION_WINDOW_NAME,
            Scope::Global,
        ),
        (
            t3dd_frame::settings::FrameWaitHelperSettings::HELPER_THREADS_NAME,
            Scope::Global,
        ),
        (
            t3dd_frame::settings::FrameFamilySettings::QUOTA_WEIGHT_NAME,
            Scope::Global,
        ),
        (
            t3dd_frame::settings::FrameReloadSettings::MAX_PAUSE_STEPS_NAME,
            Scope::Global,
        ),
        (
            t3dd_frame::settings::FrameIdleSettings::SLEEP_NAME,
            Scope::Track,
        ),
        (
            t3dd_frame::settings::FrameRunSettings::STOP_AFTER_TICKS_NAME,
            Scope::Global,
        ),
        (
            t3dd_frame::settings::FrameRunSettings::STOP_AFTER_MS_NAME,
            Scope::Global,
        ),
        (
            t3dd_frame::settings::FrameWaitSettings::TIMER_SLACK_NS_NAME,
            Scope::Global,
        ),
        (
            FrameInterpolationBlendSettings::BLEND_SPAN_MS_NAME,
            Scope::Output,
        ),
        (
            FrameInterpolationBlendSettings::BLEND_TICKS_NAME,
            Scope::Output,
        ),
    ] {
        let decl = index
            .decl(key(name))
            .unwrap_or_else(|| panic!("{name} has a declaration"));
        assert_eq!(decl.scope, scope, "the scope of {name}");
        assert_eq!(
            index.module(key(name)).map(|module| module.0),
            Some("frame")
        );
    }
    // The blend of a late presentation is declared by the work that reads it, not here.
    for name in ["frame.late.blend_span_ms", "frame.late.blend_ticks"] {
        assert!(
            !matches!(index.lookup(name), Lookup::Found { .. }),
            "{name} has no reader yet"
        );
    }
    // The default of the duration of the blend, and its rule `auto` left empty.
    let value = |name: &str| registry.effective(key(name), Address::Common).cloned();
    let interpolation = FrameInterpolationBlendSettings::default();
    assert_eq!(
        value(FrameInterpolationBlendSettings::BLEND_SPAN_MS_NAME),
        Some(SettingValue::Unsigned(u64::from(
            interpolation.blend_span_ms
        )))
    );
    assert_eq!(interpolation.blend_ticks, None);
    // A loop runs until it is told to stop, and the timer slack is the system's: 0 each.
    for name in [
        t3dd_frame::settings::FrameRunSettings::STOP_AFTER_TICKS_NAME,
        t3dd_frame::settings::FrameRunSettings::STOP_AFTER_MS_NAME,
        t3dd_frame::settings::FrameWaitSettings::TIMER_SLACK_NS_NAME,
    ] {
        assert_eq!(value(name), Some(SettingValue::Unsigned(0)), "{name}");
    }
    // Declared twice, the sets are refused: one name has one owner.
    let mut twice = SettingsBuilder::new(&[], HostKind::Game, HostProfile::Development);
    twice.declare_keys(FAMILY_KEYS, &[]);
    assert!(declare_sets_to_show(&mut twice).is_ok());
    assert!(declare_sets_to_show(&mut twice).is_err());
}

/// The commands of the surface of command of the loop (`009-surface-de-commande.md` §9) this crate
/// declares.
const COMMANDS_HERE: [&str; 14] = [
    "frame.status",
    "frame.pause",
    "frame.resume",
    "frame.step",
    "frame.wait",
    "frame.history.read",
    "frame.track.list",
    "frame.track.describe",
    "frame.idle.check",
    "frame.output.request_image",
    "frame.output.activity.list",
    "frame.output.activity.clear",
    "frame.consumer.list",
    "frame.channel.list",
];

/// Its other commands, each with the work that declares it.
const COMMANDS_LATER: [(&str, &str); 10] = [
    ("frame.clock_source.list", "xr-L1"),
    (
        "frame.pairing.create",
        "t3dd_engine, with the births of the tracks",
    ),
    (
        "frame.pairing.destroy",
        "t3dd_engine, with the births of the tracks",
    ),
    (
        "frame.pairing.status",
        "t3dd_engine, with the births of the tracks",
    ),
    (
        "frame.resim.enable",
        "this crate, under the option `rollback`",
    ),
    (
        "frame.resim.disable",
        "this crate, under the option `rollback`",
    ),
    ("frame.resim.run", "this crate, under the option `rollback`"),
    (
        "frame.resim.status",
        "this crate, under the option `rollback`",
    ),
    (
        "frame.rollback.restore",
        "this crate, under the option `rollback`",
    ),
    (
        "frame.rollback.replay",
        "this crate, under the option `rollback`",
    ),
];

/// The topics of the surface this crate declares.
const TOPICS_HERE: [&str; 24] = [
    "frame.paused",
    "frame.resumed",
    "frame.stepped",
    "frame.slept",
    "frame.woke",
    "frame.time_dropped",
    "frame.rate_changed",
    "frame.track.role_changed",
    "frame.cadence_changed",
    "frame.stage_failed",
    "frame.state_published",
    "frame.tick",
    "frame.reload_overran",
    "frame.clock_source_lost",
    "frame.clock_source_restored",
    "frame.phase_master_fallback",
    "frame.output_activity_released",
    "frame.output_added",
    "frame.output_removed",
    "frame.output_graph_replaced",
    "frame.consumer_added",
    "frame.consumer_removed",
    "frame.consumer_reserve_short",
    "frame.late_overflow",
];

/// Its other topics, each with the work that declares it.
const TOPICS_LATER: [(&str, &str); 6] = [
    ("frame.image_skipped", "frame-images-sautees"),
    (
        "frame.ui_over_budget",
        "the work of P3b that counts the time of the interface",
    ),
    (
        "frame.resimulated",
        "this crate, under the option `rollback`",
    ),
    ("frame.rewound", "this crate, under the option `rollback`"),
    ("frame.pairing.created", "frame-L9"),
    ("frame.pairing.destroyed", "frame-L9"),
];

/// The settings of the surface (`010-reglages.md`) this crate declares, by their names written.
const SETTINGS_HERE: &[&str] = &[
    "frame.sim.rate_hz",
    "frame.sim.step_mode",
    "frame.sim.max_ticks_per_job",
    "frame.sim.catchup_span_ms",
    "frame.sim.max_backlog_ticks",
    "frame.sim.backlog_lots",
    "frame.sim.variable.max_step_ticks",
    "frame.sim.variable.min_step_fraction",
    "frame.time_scale",
    "frame.clock_mode",
    "frame.pipeline.slots",
    "frame.pipeline.trim_keep_permille",
    "frame.pipeline.max_pending_ticks",
    "frame.idle.sleep",
    "frame.idle.verify",
    "frame.interpolation.mode",
    "frame.interpolation.delay_window_ticks",
    "frame.interpolation.delay_quantile_permille",
    "frame.interpolation.delay_slew_fraction",
    "frame.interpolation.starved_raise_fraction",
    "frame.interpolation.extrapolate_max_ticks",
    "frame.interpolation.delay_margin_fraction",
    "frame.interpolation.blend_ticks",
    "frame.interpolation.blend_span_ms",
    "frame.interpolation.snap_distance_m",
    "frame.cadence.lock",
    "frame.cadence.lock_tolerance_ppm",
    "frame.wait.method",
    "frame.wait.spin_margin_us",
    "frame.service.budget_fraction",
    "frame.output.rate_hz",
    "frame.history.span_ms",
    "frame.publish.threads",
    "frame.publish.reserve_ticks",
    "frame.publish.peak_release_ms",
    "frame.publish.peak_release_permille",
    "frame.publish.peak_release_min_bytes",
    "frame.publish.probe.bytes",
    "frame.publish.probe.rounds",
    "frame.publish.probe.min_gain_permille",
    "frame.history.image_rate_ceiling_hz",
    "frame.tracks.initial",
    "frame.tracks.limit",
    "frame.run.stop_after_ticks",
    "frame.run.stop_after_ms",
    "frame.command.step_max",
    "frame.command.idle_check_max_ticks",
    "frame.command.hold_stall_ms",
    "frame.history.step_times",
    "frame.history.read_limit",
    "frame.history.read_limit_max",
    "frame.lockstep.substeps",
    "frame.clock.external_timeout_periods",
    "frame.output.phase_master",
    "frame.output.hidden_after_ms",
    "frame.output.hidden_after_periods",
    "frame.output.names_limit",
    "frame.pacing.markers",
    "frame.wait.helper_threads",
    "frame.wait.timer_slack_ns",
    "frame.family.quota_weight",
    "frame.fingerprint.every_ticks",
    "frame.reload.max_pause_steps",
    "frame.reload.snapshot_max_permille",
    "frame.output.activity_holders_max",
    "frame.family.*.budget_permille",
    "frame.channels.max",
    "frame.consumers.late_reserve",
    "frame.consumers.max_channels",
    "frame.consumers.max_per_stage",
    "frame.consumers.requests_max",
    "frame.consumers.reserve_growth_max_images",
    "frame.consumers.reserve_margin_images",
    "frame.output.graph_requests_max",
    "frame.output.graph_retry_ms",
    "frame.output.stage_requests_max",
    "frame.service.fail_retry_max_ms",
    "frame.service.fail_retry_ms",
    "frame.settings.mailbox_slots",
    "frame.wait.helper_slice_ms",
    "frame.wait.play_slice_us",
    "frame.wait.precision_window",
    #[cfg(feature = "paired-tracks")]
    "frame.pairing.compare",
    #[cfg(feature = "rollback")]
    "frame.effects.cancel_fade_ms",
    #[cfg(feature = "rollback")]
    "frame.effects.late_max_ms",
    #[cfg(feature = "rollback")]
    "frame.effects.max_per_step",
    #[cfg(feature = "rollback")]
    "frame.effects.ledger_capacity",
    #[cfg(feature = "rollback")]
    "frame.resim.budget_permille",
    #[cfg(feature = "rollback")]
    "frame.rollback.keep_abandoned",
    #[cfg(feature = "rollback")]
    "frame.rewind.from_start",
];

/// What declares the names of the option `rollback` in a build without it.
#[cfg(not(feature = "rollback"))]
const ROLLBACK_BUILD: &str = "a build of the option rollback";

/// Its other settings, each with the work that declares it.
const SETTINGS_LATER: &[(&str, &str)] = &[
    (
        "frame.interpolation.render_path",
        "the work of P3 on the stage of render, which reads it",
    ),
    ("frame.late.blend_ticks", "frame-presentation-tardive"),
    ("frame.late.blend_span_ms", "frame-presentation-tardive"),
    ("frame.background.sim", "presentation-L2"),
    ("frame.output.background_rate_hz", "presentation-L2"),
    ("frame.output.redraw", "presentation-L2"),
    ("frame.clock.external_source", "xr-L1"),
    ("frame.pacing.vendor_sleep", "basse-latence-L1"),
    (
        "frame.ui.budget_permille",
        "the work of P3b that counts the time of the interface",
    ),
    ("frame.effects.rate_hz", "the work of P6b on the effects"),
    (
        "frame.effects.max_steps_per_image",
        "the work of P6b on the effects",
    ),
    (
        "frame.effects.follow_game_pause",
        "the work of P6b on the effects",
    ),
    #[cfg(not(feature = "paired-tracks"))]
    (
        "frame.pairing.compare",
        "a build of the option paired-tracks",
    ),
    #[cfg(not(feature = "rollback"))]
    ("frame.effects.cancel_fade_ms", ROLLBACK_BUILD),
    #[cfg(not(feature = "rollback"))]
    ("frame.effects.late_max_ms", ROLLBACK_BUILD),
    #[cfg(not(feature = "rollback"))]
    ("frame.effects.max_per_step", ROLLBACK_BUILD),
    #[cfg(not(feature = "rollback"))]
    ("frame.effects.ledger_capacity", ROLLBACK_BUILD),
    #[cfg(not(feature = "rollback"))]
    ("frame.resim.budget_permille", ROLLBACK_BUILD),
    #[cfg(not(feature = "rollback"))]
    ("frame.rollback.keep_abandoned", ROLLBACK_BUILD),
    #[cfg(not(feature = "rollback"))]
    ("frame.rewind.from_start", ROLLBACK_BUILD),
];

/// Every name of the surface of command of the loop is declared by this crate, or sent to the
/// work that declares it (`010-reglages.md`, A17.165), never both: the day that work comes, this
/// test asks to move its names. A name declared and placed nowhere fails too: the lists stay whole.
#[test]
fn frame_surface_has_a_lot_for_every_name() {
    let commands = FRAME_SET.commands.iter().map(|command| command.name);
    let topics = FRAME_SET.topics.iter().map(|topic| topic.name);
    let settings = SETTING_SETS
        .iter()
        .flat_map(|set| set.settings)
        .map(|setting| setting.name);
    each_name_is_placed("command", commands, &COMMANDS_HERE, &COMMANDS_LATER);
    each_name_is_placed("topic", topics, &TOPICS_HERE, &TOPICS_LATER);
    each_name_is_placed("setting", settings, SETTINGS_HERE, SETTINGS_LATER);
}

/// The names `declared` of the loop are those of `here`, and none of `later`, each with its work.
/// The crate declares the switch of a system too (`system.*`), of another surface.
fn each_name_is_placed(
    sort: &str,
    declared: impl Iterator<Item = &'static str>,
    here: &[&str],
    later: &[(&str, &str)],
) {
    let declared: BTreeSet<&str> = declared.filter(|name| name.starts_with("frame.")).collect();
    for (name, work) in later {
        assert!(
            !declared.contains(name),
            "the {sort} {name} is declared: move it out of the names that wait for {work}"
        );
    }
    let here: BTreeSet<&str> = here.iter().copied().collect();
    let missing: Vec<_> = here.difference(&declared).collect();
    let unplaced: Vec<_> = declared.difference(&here).collect();
    assert!(
        missing.is_empty() && unplaced.is_empty(),
        "each {sort} is declared or sent to a work: {missing:?} are neither, {unplaced:?} are \
         declared and in no list"
    );
}

/// Each set of the crate with the name of its type, as its readers write it: the name made by
/// the compiler from the type itself, never typed by hand.
macro_rules! typed {
    ($($(#[$built:meta])? $set:ident),* $(,)?) => {
        &[$($(#[$built])? ($set::DECL, stringify!($set))),*]
    };
}

/// Every set the crate declares, with the name of its type.
const TYPED: &[(&SettingSetDecl, &str)] = typed!(
    FrameTimeSettings,
    FrameTracksSettings,
    FramePipelineSettings,
    FrameSimSettings,
    FrameVariableStepSettings,
    FrameLockstepSettings,
    FrameMailboxSettings,
    FrameClockSourceSettings,
    FrameOutputSettings,
    OutputBoardSettings,
    FramePacingSettings,
    FrameWaitSettings,
    FrameFamilySettings,
    FrameFamilyBudgets,
    FrameReloadSettings,
    FrameServiceSettings,
    FrameIdleSettings,
    FramePublishSettings,
    FramePublishProbeSettings,
    FrameInterpolationSettings,
    FrameInterpolationBlendSettings,
    FrameCadenceSettings,
    FrameOutputRateSettings,
    FrameWaitHelperSettings,
    FrameConsumerSettings,
    FrameChannelSettings,
    FrameCommandSettings,
    FrameHistorySettings,
    FrameFingerprintSettings,
    FrameRunSettings,
    #[cfg(feature = "paired-tracks")]
    FramePairingSettings,
    #[cfg(feature = "rollback")]
    FrameEffectsSettings,
    #[cfg(feature = "rollback")]
    FrameResimSettings,
    #[cfg(feature = "rollback")]
    FrameRewindSettings,
    #[cfg(feature = "rollback")]
    FrameRollbackSettings,
);

/// The sets that stay in `SETS_TO_RUN` before code reads them, each with the work that will
/// read it (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/010-reglages.md` A69.6,
/// option (a) decided by the driving agent on 2026-12-17: the window of settings of the editor
/// shows them through its host until then).
const READ_LATER: [(&SettingSetDecl, &str); 1] = [(
    FramePublishProbeSettings::DECL,
    "demarrage-etalonnage, which runs the probe of the copies at start",
)];

/// The name of the type of `set`, as its readers write it.
fn type_word(set: &SettingSetDecl) -> &'static str {
    match TYPED.iter().find(|(typed, _)| core::ptr::eq(*typed, set)) {
        Some((_, word)) => word,
        None => panic!("{} has the name of its type in TYPED", set.type_name),
    }
}
/// Whether `word` appears in `code` as a whole identifier.
fn names(code: &str, word: &str) -> bool {
    let is_identifier = |c: char| c.is_alphanumeric() || c == '_';
    code.match_indices(word).any(|(at, _)| {
        let before = code[..at].chars().next_back();
        let after = code[at + word.len()..].chars().next();
        !before.is_some_and(is_identifier) && !after.is_some_and(is_identifier)
    })
}

/// Whether `path` holds only tests: a file or a folder `tests`, a file ending in `_tests`.
fn test_file(path: &Path, root: &Path) -> bool {
    // Within the folder read only: a folder above it named `tests` says nothing of the file.
    let within = path.strip_prefix(root).unwrap_or(path);
    within.components().any(|part| {
        let part = part.as_os_str().to_string_lossy();
        part == "tests"
            || part == "tests.rs"
            || part.ends_with("_tests.rs")
            || part == "test_support"
            || part == "test_support.rs"
    })
}

/// The code of `text` a build runs: its comments aside, and its modules of tests.
fn shipped_code(text: &str) -> String {
    without_comments(&without_items(text, &[TEST_MODULE_START]))
}

/// The code the build runs of every reader of the settings `frame.*`: this crate, but for where
/// its sets are declared; the facade, which reads the sets of its host; and the example of P1,
/// whose stage of trial reads the cadence of its scope (`frame.output.rate_hz`, spec 343).
fn readers_code() -> Result<Vec<(PathBuf, String)>, std::io::Error> {
    let crate_root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let declared = crate_root.join("src").join("settings");
    let mut code = Vec::new();
    for folder in [
        crate_root.join("src"),
        crate_root.join("..").join("t3dd_engine").join("src"),
        crate_root
            .join("..")
            .join("..")
            .join("examples")
            .join("p1-simulation")
            .join("src"),
    ] {
        for path in rust_files(&folder)? {
            if path.starts_with(&declared) || test_file(&path, &folder) {
                continue;
            }
            let text = std::fs::read_to_string(&path)?;
            code.push((path, shipped_code(&text)));
        }
    }
    Ok(code)
}

/// Each set a host that runs a conductor inscribes has its reader in the code the build runs:
/// its type named outside the declarations and the tests, in this crate or in the facade
/// (`010-reglages.md` A14.119 (b)). The sets read later stay in the table, named with the work
/// that reads them, and none of them is read yet: the day its reader comes, this test asks to
/// take it out of `READ_LATER`.
#[test]
fn sets_to_run_have_their_readers() -> Outcome {
    // Every set the crate declares has its type named here, once.
    assert_eq!(
        TYPED.len(),
        SETTING_SETS.len(),
        "every set of the crate is typed"
    );
    for set in SETTING_SETS {
        let _ = type_word(set);
    }
    let code = readers_code()?;
    assert!(code.len() > 10, "the source of the readers is read");
    let read_by = |set: &SettingSetDecl| {
        code.iter()
            .find(|(_, text)| names(text, type_word(set)))
            .map(|(path, _)| path.display().to_string())
    };
    for set in SETS_TO_RUN {
        let later = READ_LATER
            .iter()
            .find(|(held, _)| core::ptr::eq(*held, *set));
        match (later, read_by(set)) {
            (None, None) => panic!("{} is inscribed, and no code reads it", set.type_name),
            (Some((_, work)), Some(reader)) => panic!(
                "{} is read by {reader}: take it out of READ_LATER (was waiting for {work})",
                set.type_name
            ),
            (None, Some(_)) | (Some(_), None) => {}
        }
    }
    for (set, work) in READ_LATER {
        assert!(
            SETS_TO_RUN.iter().any(|listed| core::ptr::eq(*listed, set)),
            "{} stays inscribed until {work}",
            set.type_name
        );
    }
    // The reading sees a reader and no comment nor test.
    assert!(names("let x = FrameRunSettings::DECL;", "FrameRunSettings"));
    assert!(!names("FrameRunSettingsMore", "FrameRunSettings"));
    let shipped = shipped_code("let a = A; // B\n#[cfg(test)]\nmod tests {\n    C\n}\n");
    assert!(names(&shipped, "A") && !names(&shipped, "B") && !names(&shipped, "C"));
    Ok(())
}

/// A file is a file of tests by its place within the folder read, never by a folder above it;
/// the aids of the tests are tests.
#[test]
fn a_file_of_tests_is_told_within_its_folder() {
    let root = Path::new("/work/tests/engine/src");
    assert!(!test_file(&root.join("conductor").join("cycle.rs"), root));
    assert!(test_file(&root.join("conductor").join("tests.rs"), root));
    assert!(test_file(&root.join("test_support").join("aids.rs"), root));
    assert!(test_file(&root.join("test_support.rs"), root));
}
