//! The class of a thread, posed by `gdt-cpus` and read back by `objc2-foundation`, and the
//! energy state of the machine: platform calls reached through safe interfaces only.

use gdt_cpus::ThreadPriority;
use objc2_foundation::{NSProcessInfo, NSProcessInfoThermalState, NSQualityOfService, NSThread};
use serde_json::{Value, json};

/// A class asked of the system for a thread, by its name in the bench (the demand's table of
/// part A), and the level of `gdt-cpus` that poses it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Class {
    /// A thread made by `std::thread`, nothing else.
    Unset,
    Interactive,
    InteractiveMinus4,
    UserInitiated,
    Default,
    Utility,
    Background,
    RoundRobin47,
}

/// Every class, with its name in the bench.
pub const CLASSES: [(Class, &str); 8] = [
    (Class::Unset, "none"),
    (Class::Interactive, "interactive"),
    (Class::InteractiveMinus4, "interactive-4"),
    (Class::UserInitiated, "user-initiated"),
    (Class::Default, "default"),
    (Class::Utility, "utility"),
    (Class::Background, "background"),
    (Class::RoundRobin47, "round-robin-47"),
];

impl Class {
    pub fn named(name: &str) -> Result<Class, String> {
        CLASSES
            .iter()
            .find(|(_, n)| *n == name)
            .map(|(c, _)| *c)
            .ok_or_else(|| {
                format!(
                    "unknown class '{name}'; known: {}",
                    CLASSES.map(|(_, n)| n).join(", ")
                )
            })
    }

    pub fn name(self) -> &'static str {
        CLASSES
            .iter()
            .find(|(c, _)| *c == self)
            .map_or("?", |(_, n)| n)
    }

    /// The level of `gdt-cpus` that poses this class on macOS (read in its source, version
    /// 0.2606.1; the demand's table).
    fn level(self) -> Option<ThreadPriority> {
        match self {
            Class::Unset => None,
            Class::Interactive => Some(ThreadPriority::Highest),
            Class::InteractiveMinus4 => Some(ThreadPriority::AboveNormal),
            Class::UserInitiated => Some(ThreadPriority::Normal),
            Class::Default => Some(ThreadPriority::BelowNormal),
            Class::Utility => Some(ThreadPriority::Lowest),
            Class::Background => Some(ThreadPriority::Background),
            Class::RoundRobin47 => Some(ThreadPriority::TimeCritical),
        }
    }
}

/// Poses `class` on the calling thread; what `gdt-cpus` says it applied, or its error.
pub fn pose(class: Class) -> Value {
    let Some(level) = class.level() else {
        return json!({ "asked": class.name(), "posed": "nothing" });
    };
    described(class, level, &gdt_cpus::set_thread_priority(level))
}

/// Poses `class` on the calling thread, the call to the system alone timed: its nanoseconds, and
/// whether it failed ([`failed`], the rule [`pose_failed`] reads in what [`pose`] writes).
/// Nothing is built around the call, nor after it: a switching thread poses in its measure.
pub fn pose_timed(class: Class) -> (u64, bool) {
    let Some(level) = class.level() else {
        return (0, false);
    };
    let start = std::time::Instant::now();
    let posed = gdt_cpus::set_thread_priority(level);
    let took = crate::stats::to_u64(start.elapsed().as_nanos());
    (took, failed(&posed))
}

/// Whether a pose `gdt-cpus` gave failed: an error, or less granted than asked (`degraded`).
/// [`described`] writes the same two cases (`error`, `degraded`), which [`pose_failed`] reads.
fn failed(posed: &gdt_cpus::Result<gdt_cpus::AppliedPriority>) -> bool {
    posed.as_ref().map_or(true, |applied| applied.degraded())
}

/// What a pose of `class` at `level` gave, as a result writes it.
fn described(
    class: Class,
    level: ThreadPriority,
    posed: &gdt_cpus::Result<gdt_cpus::AppliedPriority>,
) -> Value {
    match posed {
        Ok(applied) => json!({
            "asked": class.name(),
            "level": level.to_string(),
            "applied": applied.to_string(),
            "degraded": applied.degraded(),
        }),
        Err(error) => json!({
            "asked": class.name(),
            "level": level.to_string(),
            "error": error.to_string(),
        }),
    }
}

/// Whether a pose of [`pose`] failed: `gdt-cpus` gave an error, or granted less than the class
/// asked (`degraded`). A pose that never came back (`null`, a thread that panicked, which only a
/// build that unwinds lets the others see: the probe's release build aborts the whole process)
/// counts as one where the joins read it (parts B, B4 and C); part A counts the threads that came
/// back. A thread of no class asked poses nothing and never fails. A series with a failed pose is
/// not the series it says: every series counts its failures (`pose_failures`), and a rule that
/// reads one with a failure says "not measured".
pub fn pose_failed(posed: &Value) -> bool {
    posed.is_null() || posed.get("error").is_some() || posed["degraded"] == json!(true)
}

/// The poses of `posed` that failed ([`pose_failed`]).
pub fn pose_failures<'a>(posed: impl IntoIterator<Item = &'a Value>) -> usize {
    posed.into_iter().filter(|p| pose_failed(p)).count()
}

/// The class of the calling thread as the system reports it
/// (`NSThread::currentThread().qualityOfService()`).
pub fn read_class() -> &'static str {
    objc2::rc::autoreleasepool(|_| {
        let class = NSThread::currentThread().qualityOfService();
        class_name(class)
    })
}

/// The name of a raw class, as [`read_class_raw`] gives it (part D reads them in its leaves).
pub fn class_name_raw(raw: isize) -> &'static str {
    class_name(NSQualityOfService(raw))
}

fn class_name(class: NSQualityOfService) -> &'static str {
    match class {
        NSQualityOfService::UserInteractive => "interactive",
        NSQualityOfService::UserInitiated => "user-initiated",
        NSQualityOfService::Utility => "utility",
        NSQualityOfService::Background => "background",
        NSQualityOfService::Default => "default",
        _ => "other",
    }
}

/// The raw class of the calling thread: the cheapest read, for the timings of part E.
pub fn read_class_raw() -> isize {
    objc2::rc::autoreleasepool(|_| NSThread::currentThread().qualityOfService().0)
}

/// The thermal state of the machine (`NSProcessInfo.thermalState`).
pub fn thermal_state() -> &'static str {
    objc2::rc::autoreleasepool(|_| match NSProcessInfo::processInfo().thermalState() {
        NSProcessInfoThermalState::Nominal => "nominal",
        NSProcessInfoThermalState::Fair => "fair",
        NSProcessInfoThermalState::Serious => "serious",
        NSProcessInfoThermalState::Critical => "critical",
        _ => "other",
    })
}

/// The raw thermal state, for the timings of part E.
pub fn thermal_state_raw() -> isize {
    objc2::rc::autoreleasepool(|_| NSProcessInfo::processInfo().thermalState().0)
}

/// Whether the low power mode is on (`NSProcessInfo.isLowPowerModeEnabled`).
pub fn low_power_mode() -> bool {
    objc2::rc::autoreleasepool(|_| NSProcessInfo::processInfo().isLowPowerModeEnabled())
}

/// The processors the system gives the process now (`NSProcessInfo.activeProcessorCount`).
pub fn active_processors() -> usize {
    objc2::rc::autoreleasepool(|_| NSProcessInfo::processInfo().activeProcessorCount())
}

/// The processors of the machine (`NSProcessInfo.processorCount`).
pub fn processors() -> usize {
    objc2::rc::autoreleasepool(|_| NSProcessInfo::processInfo().processorCount())
}

/// The energy state: the part `energy`, read by the bench's command before it measures.
pub fn energy() -> Value {
    json!({
        "low_power_mode": low_power_mode(),
        "thermal_state": thermal_state(),
        "active_processors": active_processors(),
        "processors": processors(),
        "class_of_the_main_thread": read_class(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classes_are_named_both_ways() {
        for (class, name) in CLASSES {
            assert_eq!(Class::named(name), Ok(class));
            assert_eq!(class.name(), name);
        }
        assert!(Class::named("realtime").is_err());
    }

    /// The fact the demand asks the bench to confirm: a class posed by `gdt-cpus` is read
    /// back by `objc2-foundation`.
    #[test]
    fn a_posed_class_reads_back() {
        let read = std::thread::spawn(|| {
            let _posed = pose(Class::Utility);
            read_class()
        })
        .join();
        assert!(matches!(read, Ok("utility")), "{read:?}");
    }

    #[test]
    fn a_failed_pose_is_an_error_or_a_degraded_grant() {
        let error =
            json!({ "asked": "round-robin-47", "level": "TimeCritical", "error": "denied" });
        let degraded = json!({ "asked": "interactive", "applied": "Normal", "degraded": true });
        let granted = json!({ "asked": "interactive", "applied": "Highest", "degraded": false });
        let nothing = pose(Class::Unset);
        assert!(pose_failed(&error));
        assert!(pose_failed(&degraded));
        assert!(!pose_failed(&granted));
        assert!(!pose_failed(&nothing));
        assert!(pose_failed(&Value::Null));
        assert_eq!(pose_failures([&error, &granted, &degraded, &nothing]), 2);
        // A real pose of this machine is granted.
        let posed = std::thread::spawn(|| pose(Class::Interactive)).join();
        assert!(posed.is_ok_and(|p| !pose_failed(&p)));
    }
}
