//! The settings of the frame loop (`docs/design/frame.md` §9): every set `frame.*` enters a
//! registry with its defaults and its scopes, and the blends last the same time on screen at
//! any rate (DEC-224).

use t3dd_base::{HostKind, HostProfile, Rate};
use t3dd_frame::settings::{FrameInterpolationBlendSettings, FrameLateSettings, declare_sets};
use t3dd_settings::{Address, Lookup, Scope, SettingValue, SettingsBuilder, SettingsRegistry};

/// A registry of settings with every set `frame.*`.
fn frame_registry() -> SettingsRegistry {
    let mut builder = SettingsBuilder::new(&[], HostKind::Game, HostProfile::Development);
    if let Err(error) = declare_sets(&mut builder) {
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
    let late = FrameLateSettings::default();
    // The nearest whole number of steps of the duration, at the rates of a display and of the
    // television: the same time on screen at any rate.
    for (hz, interpolated, presented_late) in [(60, 4, 2), (120, 8, 4), (144, 10, 5), (240, 16, 8)]
    {
        let rate = Rate::whole(hz);
        assert_eq!(
            interpolation.ticks_at(rate),
            interpolated,
            "at {hz} per second"
        );
        assert_eq!(late.ticks_at(rate), presented_late, "at {hz} per second");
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
    let shortest = FrameLateSettings {
        blend_span_ms: *FrameLateSettings::BLEND_SPAN_MS_RANGE.start(),
        blend_ticks: None,
    };
    assert_eq!(
        shortest.ticks_at(Rate::whole(1)),
        *FrameLateSettings::BLEND_TICKS_RANGE.start()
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
    let written = FrameLateSettings {
        blend_ticks: Some(3),
        ..FrameLateSettings::default()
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
        ("frame.clock_mode", Scope::Global),
        ("frame.time_scale", Scope::Track),
        ("frame.tracks.limit", Scope::Global),
        ("frame.pipeline.slots", Scope::Global),
        ("frame.sim.catchup_span_ms", Scope::Track),
        ("frame.sim.variable.min_step_fraction", Scope::Track),
        ("frame.lockstep.substeps", Scope::Track),
        ("frame.settings.mailbox_slots", Scope::Global),
        ("frame.clock.external_timeout_periods", Scope::Global),
        ("frame.output.phase_master", Scope::Global),
        ("frame.pacing.markers", Scope::Global),
        ("frame.wait.precision_window", Scope::Global),
        ("frame.wait.helper_threads", Scope::Global),
        ("frame.family.quota_weight", Scope::Global),
        ("frame.reload.max_pause_steps", Scope::Global),
        ("frame.idle.sleep", Scope::Track),
        ("frame.interpolation.blend_span_ms", Scope::Output),
        ("frame.interpolation.blend_ticks", Scope::Output),
        ("frame.late.blend_span_ms", Scope::Track),
        ("frame.late.blend_ticks", Scope::Track),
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
    // The defaults of the durations of the blends, and their rules `auto` left empty.
    let value = |name: &str| registry.effective(key(name), Address::Common).cloned();
    let interpolation = FrameInterpolationBlendSettings::default();
    let late = FrameLateSettings::default();
    assert_eq!(
        value("frame.interpolation.blend_span_ms"),
        Some(SettingValue::Unsigned(u64::from(
            interpolation.blend_span_ms
        )))
    );
    assert_eq!(
        value("frame.late.blend_span_ms"),
        Some(SettingValue::Unsigned(u64::from(late.blend_span_ms)))
    );
    assert_eq!(interpolation.blend_ticks, None);
    assert_eq!(late.blend_ticks, None);
    // Declared twice, the sets are refused: one name has one owner.
    let mut twice = SettingsBuilder::new(&[], HostKind::Game, HostProfile::Development);
    assert!(declare_sets(&mut twice).is_ok());
    assert!(declare_sets(&mut twice).is_err());
}
