//! The rate, the mode of the step and the wait the creation of the conductor reads
//! (`docs/design/core.md` amendment 29 point 1, `docs/design/frame.md` §9): each method of the
//! wait the target carries gives its wait, the margin of `park_then_spin` taken; a method it
//! does not carry is refused (`frame.wait_method_unavailable`); the rate is held within its
//! bounds, and the rule of the wait follows the system.

#[expect(
    dead_code,
    reason = "the helpers of the tests of the conductor, shared whole: this program uses the scheduler of the tests alone"
)]
mod l2_common;

use t3dd_base::{HostKind, HostProfile, ModuleName, Rate};
use t3dd_frame::clock::StepMode;
use t3dd_frame::conductor::WaitMethod;
use t3dd_frame::settings::{FrameSimSettings, FrameWaitHelperSettings, FrameWaitSettings};
use t3dd_settings::test_support::common_value as value;
use t3dd_settings::{
    CommandLineSetting, EntryValue, FactSet, FactValue, SettingType, SettingValue, SettingsBuilder,
    SettingsRegistry,
};
use t3dd_tasks::Scheduler;

use l2_common::{config, within};

/// The methods this target carries.
fn carried() -> Vec<WaitMethod> {
    let mut methods = vec![WaitMethod::Park, WaitMethod::ParkThenSpin];
    if cfg!(not(all(target_arch = "wasm32", target_os = "unknown"))) {
        methods.push(WaitMethod::HelperSleep);
    }
    if cfg!(any(target_os = "linux", target_os = "android")) {
        methods.push(WaitMethod::FutexDeadline);
    }
    methods
}

/// The settings of the wait at their defaults, but `method` and a margin of `margin_us`.
fn wait_of(method: WaitMethod, margin_us: u32) -> FrameWaitSettings {
    FrameWaitSettings {
        method,
        spin_margin_us: margin_us,
        ..FrameWaitSettings::default()
    }
}

#[test]
fn waiter_made_from_its_settings() {
    within(|| {
        let scheduler = match Scheduler::start(
            &config(1, None),
            &t3dd_topology::test_support::one_level_machine(2),
        ) {
            Ok(scheduler) => scheduler,
            Err(error) => panic!("{error}"),
        };
        let helpers = FrameWaitHelperSettings::default();
        for method in carried() {
            let made = wait_of(method, 100).make_waiter(&helpers, &scheduler);
            let waiter = match made {
                Ok(waiter) => waiter,
                Err(error) => panic!("{method:?} is carried: {error}"),
            };
            // A park reads no margin; a park then a spin waits by its margin: one ignored would
            // say `park`.
            assert_eq!(waiter.precision().method, method, "{method:?}");
        }
        // The margin is that of the setting: none, and the park then spin is a park.
        let made = wait_of(WaitMethod::ParkThenSpin, 0).make_waiter(&helpers, &scheduler);
        match made {
            Ok(waiter) => assert_eq!(waiter.precision().method, WaitMethod::Park),
            Err(error) => panic!("{error}"),
        }
        // A margin past its bounds, which only a host that builds the settings by hand can
        // give, is refused with them.
        let above = FrameWaitSettings::SPIN_MARGIN_US_RANGE.end() + 1;
        let made = wait_of(WaitMethod::ParkThenSpin, above).make_waiter(&helpers, &scheduler);
        match made {
            Ok(_) => panic!("a margin of {above} us is outside its bounds"),
            Err(error) => {
                assert_eq!(error.code, t3dd_settings::codes::OUT_OF_RANGE);
                assert!(
                    error
                        .to_string()
                        .contains(t3dd_frame::settings::FrameWaitSettings::SPIN_MARGIN_US_NAME)
                );
            }
        }
        // A window past its bounds, the same way, is refused with them, never reserved.
        let wide = FrameWaitSettings {
            precision_window: FrameWaitSettings::PRECISION_WINDOW_RANGE.end() + 1,
            ..wait_of(WaitMethod::Park, 0)
        };
        match wide.make_waiter(&helpers, &scheduler) {
            Ok(_) => panic!("a window past its bounds is refused"),
            Err(error) => {
                assert_eq!(error.code, t3dd_settings::codes::OUT_OF_RANGE);
                assert!(
                    error
                        .to_string()
                        .contains(t3dd_frame::settings::FrameWaitSettings::PRECISION_WINDOW_NAME)
                );
            }
        }
        scheduler.stop();
    });
}

#[test]
fn an_unavailable_wait_method_is_refused() {
    within(|| {
        let scheduler = match Scheduler::start(
            &config(1, None),
            &t3dd_topology::test_support::one_level_machine(2),
        ) {
            Ok(scheduler) => scheduler,
            Err(error) => panic!("{error}"),
        };
        let helpers = FrameWaitHelperSettings::default();
        let refused: Vec<WaitMethod> = [
            WaitMethod::Park,
            WaitMethod::ParkThenSpin,
            WaitMethod::HelperSleep,
            WaitMethod::FutexDeadline,
        ]
        .into_iter()
        .filter(|method| !carried().contains(method))
        .collect();
        for method in refused {
            let Err(error) = wait_of(method, 0).make_waiter(&helpers, &scheduler) else {
                panic!("{method:?} is not carried, and refused");
            };
            assert_eq!(
                error.code,
                t3dd_frame::conductor::codes::WAIT_METHOD_UNAVAILABLE
            );
            let text = error.to_string();
            assert!(text.contains(std::env::consts::OS), "{text}");
        }
        scheduler.stop();
    });
}

/// A registry of the two sets, over the system `os`, with the rate `rate` given at the
/// command line, if any.
fn registry_on(os: &str, rate: Option<Rate>) -> Result<SettingsRegistry, String> {
    let mut builder = SettingsBuilder::new(&[], HostKind::Game, HostProfile::Development);
    for set in [FrameSimSettings::DECL, FrameWaitSettings::DECL] {
        builder
            .add_set(ModuleName("frame"), set)
            .map_err(|error| error.to_string())?;
    }
    builder.add_facts(FactSet::new().with(
        t3dd_settings::fact_names::OS,
        FactValue::Text(Box::from(os)),
    ));
    if let Some(rate) = rate {
        builder.add_command_line(&[CommandLineSetting {
            target: Box::from(t3dd_frame::settings::FrameSimSettings::RATE_HZ_NAME),
            value: EntryValue::Value(SettingValue::Rate(rate)),
            argument: 0,
        }]);
    }
    builder
        .freeze()
        .map(|(registry, _)| registry)
        .map_err(|error| error.to_string())
}

#[test]
fn the_rule_of_the_wait_follows_the_system() {
    for (os, method) in [
        ("windows", WaitMethod::HelperSleep),
        ("xbox", WaitMethod::HelperSleep),
        ("macos", WaitMethod::Park),
        ("linux", WaitMethod::Park),
        ("android", WaitMethod::Park),
    ] {
        let registry = match registry_on(os, None) {
            Ok(registry) => registry,
            Err(error) => panic!("{error}"),
        };
        assert_eq!(
            value(
                &registry,
                t3dd_frame::settings::FrameWaitSettings::METHOD_NAME
            ),
            Some(method.to_value()),
            "{os}"
        );
        assert_eq!(
            value(
                &registry,
                t3dd_frame::settings::FrameWaitSettings::SPIN_MARGIN_US_NAME
            ),
            Some(SettingValue::Unsigned(0)),
            "{os}"
        );
        assert_eq!(
            value(
                &registry,
                t3dd_frame::settings::FrameSimSettings::RATE_HZ_NAME
            ),
            Some(SettingValue::Rate(FrameSimSettings::default().rate_hz))
        );
        assert_eq!(
            value(
                &registry,
                t3dd_frame::settings::FrameSimSettings::STEP_MODE_NAME
            ),
            Some(StepMode::Fixed.to_value())
        );
    }
}

#[test]
fn the_rate_is_held_within_its_bounds() {
    // From 1 to 1 000 steps per second (§9), both bounds taken, a fraction between them.
    for rate in [
        Rate::whole(1),
        Rate::new_const(30_000, 1_001),
        Rate::whole(1_000),
    ] {
        let registry = match registry_on("macos", Some(rate)) {
            Ok(registry) => registry,
            Err(error) => panic!("{rate} is within the bounds: {error}"),
        };
        assert_eq!(
            value(
                &registry,
                t3dd_frame::settings::FrameSimSettings::RATE_HZ_NAME
            ),
            Some(SettingValue::Rate(rate))
        );
    }
    for rate in [Rate::new_const(1, 2), Rate::new_const(1_000_001, 1_000)] {
        let Err(error) = registry_on("macos", Some(rate)) else {
            panic!("{rate} is outside the bounds, and refused");
        };
        assert!(
            error.contains(t3dd_frame::settings::FrameSimSettings::RATE_HZ_NAME),
            "{error}"
        );
    }
}
