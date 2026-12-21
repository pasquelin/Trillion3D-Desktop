//! The settings of the frame loop (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/009-surface-de-commande.md` §9): every set `frame.*` enters a
//! registry with its defaults and its scopes, and the blend of the interpolation lasts the
//! same time on screen at any rate (DEC-224). A host that runs a conductor inscribes only the
//! sets that code reads.

use std::path::{Path, PathBuf};

use t3dd_base::test_support::{Outcome, rust_files, without_line_comment};
use t3dd_base::{HostKind, HostProfile, Rate};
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

/// Each set of the crate with the name of its type, as its readers write it: the name made by
/// the compiler from the type itself, never typed by hand.
macro_rules! typed {
    ($($set:ident),* $(,)?) => {
        [$(($set::DECL, stringify!($set))),*]
    };
}

/// Every set the crate declares, with the name of its type.
const TYPED: [(&SettingSetDecl, &str); 30] = typed!(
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
);

/// The sets that stay in `SETS_TO_RUN` before code reads them, each with the work that will
/// read it (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` amendment 69 point 6, option (a) decided by the driving agent
/// on 2026-12-17: the window of settings of the editor shows them through its host until then).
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

/// The code of `text` a build runs: its comments aside, and nothing past the opening of a
/// module of tests (`#[cfg(test)]` then `mod … {`), which closes a file of this workspace.
fn shipped_code(text: &str) -> String {
    let mut code = String::new();
    let mut lines = text.lines().peekable();
    while let Some(line) = lines.next() {
        if line.trim() == "#[cfg(test)]"
            && lines
                .peek()
                .is_some_and(|next| next.trim_start().starts_with("mod ") && next.ends_with('{'))
        {
            break;
        }
        code.push_str(without_line_comment(line));
        code.push('\n');
    }
    code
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
/// (amendment 14 point 119 (b)). The sets read later stay in the table, named with the work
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
