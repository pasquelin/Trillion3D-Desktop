//! The settings of the frame loop (`docs/design/frame.md` §9): every set `frame.*` enters a
//! registry with its defaults and its scopes, and the blend of the interpolation lasts the
//! same time on screen at any rate (DEC-224).

use t3dd_base::{HostKind, HostProfile, Rate};
use t3dd_frame::settings::{FAMILY_KEYS, FrameInterpolationBlendSettings, declare_sets_to_show};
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
