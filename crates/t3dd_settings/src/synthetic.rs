//! The synthetic machines: the proof that no default supposes the machine (DEC-105,
//! `docs/design/reglages.md` §3.6). Every setting of every crate resolves on each, within its
//! bounds; a design that adds a fact adds its cases here. The machine of measure is one
//! example among them, never a target.

use t3dd_base::NameKey;

use crate::fact::{CpuLevel, FactSet, FactValue};

/// A synthetic machine: its name and its facts.
#[derive(Clone, Debug, PartialEq)]
pub struct SyntheticMachine {
    /// What it stands for.
    pub name: &'static str,
    /// Its facts.
    pub facts: FactSet,
}

/// Bytes in a gibibyte.
const GIB: u64 = 1 << 30;
/// Bytes in a mebibyte.
const MIB: u64 = 1 << 20;
/// A data cache of level 1 of 64 KiB, and of 128 KiB.
const L1D_SMALL: u64 = 64 * 1024;
const L1D_LARGE: u64 = 128 * 1024;
/// A cache of level 2 of 4 MiB, and of 16 MiB.
const L2_SMALL: u64 = 4 * MIB;
const L2_LARGE: u64 = 16 * MIB;
/// A fine clock, in nanoseconds, and the coarse clock of a browser (100 µs).
const CLOCK_FINE_NS: u64 = 1;
const CLOCK_COARSE_NS: u64 = 100_000;
/// The smallest periods a sound device accepts, in samples, and the default one.
const AUDIO_PERIODS: [u64; 3] = [32, 128, 480];
const AUDIO_DEFAULT_PERIOD: u64 = 512;
const AUDIO_MAX_PERIOD: u64 = 4_096;
const AUDIO_RATE: u64 = 48_000;
/// The scale of the text a person chose on the system, and none.
const TEXT_SCALE_LARGE: f64 = 1.5;
const TEXT_SCALE_PLAIN: f64 = 1.0;

/// The cores that share a cache of level 2 on these machines.
const CORES_PER_L2: u32 = 4;

/// What a machine's processor and memory are made of: its instruction set, its cache line,
/// its memory page. No default may suppose one of them (DEC-148).
#[derive(Clone, Copy)]
struct Isa {
    arch: &'static str,
    line_bytes: u64,
    page_bytes: u64,
}

/// An ARM processor with lines of 128 bytes and pages of 16 KiB (a laptop of the kind the
/// measures run on).
const ARM_WIDE: Isa = Isa {
    arch: "aarch64",
    line_bytes: 128,
    page_bytes: 16_384,
};
/// An ARM processor with lines of 64 bytes and pages of 4 KiB (a phone).
const ARM: Isa = Isa {
    arch: "aarch64",
    line_bytes: 64,
    page_bytes: 4_096,
};
/// An x86-64 processor with lines of 64 bytes and pages of 4 KiB (Windows, Linux, a
/// console, a browser on a desktop).
const X86_64: Isa = Isa {
    arch: "x86_64",
    line_bytes: 64,
    page_bytes: 4_096,
};

/// A level of cores, from (name, available, max, level 1 data cache, level 2 cache). Every
/// name of the table is a valid key.
type LevelSpec<'a> = (&'a str, u32, u32, u64, u64);

/// The levels of `specs`, in order.
fn levels(specs: &[LevelSpec<'_>]) -> Vec<CpuLevel> {
    specs
        .iter()
        .filter_map(|&(name, available, max, l1d_bytes, l2_bytes)| {
            Some(CpuLevel {
                name: NameKey::new(name).ok()?,
                available,
                max,
                l1d_bytes,
                l2_bytes,
                cores_per_l2: max.clamp(1, CORES_PER_L2),
            })
        })
        .collect()
}

/// The facts common to every machine, then the ones of this machine.
fn machine(
    os: &str,
    isa: Isa,
    levels: Vec<CpuLevel>,
    allowed_units: u64,
    memory_total: u64,
    memory_allowed: u64,
    device: &str,
) -> FactSet {
    let available: u64 = levels.iter().map(|level| u64::from(level.available)).sum();
    FactSet::new()
        .with("os", FactValue::Text(os.into()))
        .with("arch", FactValue::Text(isa.arch.into()))
        .with("cpu.model", FactValue::Text("synthetic".into()))
        .with("cpu.levels", FactValue::Levels(levels.into_boxed_slice()))
        .with("cpu.allowed_units", FactValue::Unsigned(allowed_units))
        .with(
            "cpu.available_total",
            FactValue::Unsigned(available.min(allowed_units)),
        )
        .with("cpu.occupied_units", FactValue::Unsigned(0))
        .with("cpu.quota", FactValue::Float(1.0))
        .with("cpu.cache_line_bytes", FactValue::Unsigned(isa.line_bytes))
        .with("memory.page_bytes", FactValue::Unsigned(isa.page_bytes))
        .with("memory.total_bytes", FactValue::Unsigned(memory_total))
        .with("memory.allowed_bytes", FactValue::Unsigned(memory_allowed))
        .with("memory.pressure", FactValue::Text("normal".into()))
        .with("memory.returns_to_system", FactValue::Bool(true))
        .with("power.low_power_mode", FactValue::Bool(false))
        .with("power.thermal_state", FactValue::Text("cool".into()))
        .with("host.caller_may_wait", FactValue::Bool(true))
        .with("device.class", FactValue::Text(device.into()))
        .with("clock.resolution_ns", FactValue::Unsigned(CLOCK_FINE_NS))
        .with("cpu.throttled", FactValue::Bool(false))
        .with(
            "audio.device.min_period_frames",
            FactValue::Unsigned(AUDIO_PERIODS[1]),
        )
        .with(
            "audio.device.default_period_frames",
            FactValue::Unsigned(AUDIO_DEFAULT_PERIOD),
        )
        .with(
            "audio.device.max_period_frames",
            FactValue::Unsigned(AUDIO_MAX_PERIOD),
        )
        .with("audio.device.sample_rate", FactValue::Unsigned(AUDIO_RATE))
        .with(
            "platform.a11y.text_scale",
            FactValue::Float(TEXT_SCALE_PLAIN),
        )
        .with("platform.a11y.high_contrast", FactValue::Bool(false))
        .with("platform.a11y.reduce_motion", FactValue::Bool(false))
        .with("platform.a11y.captions", FactValue::Bool(false))
}

/// One level of `cores` cores, all available.
fn one_level(cores: u32) -> Vec<CpuLevel> {
    levels(&[("cores", cores, cores, L1D_SMALL, L2_SMALL)])
}

/// The table of synthetic machines of `docs/design/reglages.md` §3.6, with the sound devices
/// of §3.18 and the facts of the third pass: each fact present and absent, each choice in
/// two of its values.
pub fn synthetic_machines() -> Vec<SyntheticMachine> {
    let reference_levels = || {
        levels(&[
            ("performance", 8, 8, L1D_LARGE, L2_LARGE),
            ("efficiency", 4, 4, L1D_SMALL, L2_SMALL),
        ])
    };
    let reference = || {
        machine(
            "macos",
            ARM_WIDE,
            reference_levels(),
            12,
            96 * GIB,
            96 * GIB,
            "laptop",
        )
    };
    let named = |name, facts| SyntheticMachine { name, facts };
    vec![
        named(
            "one core",
            machine("linux", X86_64, one_level(1), 1, GIB, GIB, "desktop").with(
                "audio.device.min_period_frames",
                FactValue::Unsigned(AUDIO_PERIODS[0]),
            ),
        ),
        named(
            "two cores",
            machine(
                "linux",
                X86_64,
                one_level(2),
                2,
                2 * GIB,
                2 * GIB,
                "desktop",
            ),
        ),
        named(
            "four cores, one level",
            machine(
                "windows",
                X86_64,
                one_level(4),
                4,
                4 * GIB,
                4 * GIB,
                "desktop",
            )
            .with(
                "audio.device.min_period_frames",
                FactValue::Unsigned(AUDIO_PERIODS[2]),
            ),
        ),
        named(
            "the machine of measure",
            reference()
                .with("memory.copy_saturation_threads", FactValue::Unsigned(4))
                .with("cpu.level_ratio", FactValue::Float(4.0)),
        ),
        named(
            "three levels",
            machine(
                "android",
                ARM,
                levels(&[
                    ("prime", 2, 2, L1D_LARGE, L2_LARGE),
                    ("performance", 4, 4, L1D_SMALL, L2_SMALL),
                    ("efficiency", 4, 4, L1D_SMALL, L2_SMALL),
                ]),
                10,
                8 * GIB,
                8 * GIB,
                "phone",
            )
            .with(
                "platform.a11y.text_scale",
                FactValue::Float(TEXT_SCALE_LARGE),
            )
            .with("platform.a11y.high_contrast", FactValue::Bool(true)),
        ),
        named(
            "64 cores",
            machine(
                "linux",
                X86_64,
                one_level(64),
                64,
                256 * GIB,
                256 * GIB,
                "desktop",
            ),
        ),
        named(
            "192 cores, two levels",
            machine(
                "linux",
                X86_64,
                levels(&[
                    ("performance", 128, 128, L1D_LARGE, L2_LARGE),
                    ("efficiency", 64, 64, L1D_SMALL, L2_SMALL),
                ]),
                192,
                1024 * GIB,
                1024 * GIB,
                "desktop",
            ),
        ),
        named(
            "little memory",
            machine(
                "linux",
                X86_64,
                one_level(4),
                4,
                512 * MIB,
                512 * MIB,
                "handheld",
            ),
        ),
        named(
            "narrow container",
            machine(
                "linux",
                X86_64,
                one_level(64),
                2,
                256 * GIB,
                512 * MIB,
                "desktop",
            )
            .with("cpu.quota", FactValue::Float(0.5)),
        ),
        named(
            "critical pressure",
            reference().with("memory.pressure", FactValue::Text("critical".into())),
        ),
        named(
            "low power",
            machine(
                "macos",
                ARM_WIDE,
                levels(&[
                    ("performance", 2, 8, L1D_LARGE, L2_LARGE),
                    ("efficiency", 4, 4, L1D_SMALL, L2_SMALL),
                ]),
                12,
                96 * GIB,
                96 * GIB,
                "laptop",
            )
            .with("power.low_power_mode", FactValue::Bool(true))
            .with("cpu.throttled", FactValue::Bool(true)),
        ),
        named(
            "overheat",
            reference().with("power.thermal_state", FactValue::Text("overheat".into())),
        ),
        named(
            "unknown chip",
            machine(
                "macos",
                ARM_WIDE,
                one_level(8),
                8,
                16 * GIB,
                16 * GIB,
                "desktop",
            )
            .with("cpu.model", FactValue::Text("a chip never seen".into())),
        ),
        named(
            "unknown system",
            FactSet::new()
                .with("os", FactValue::Text("a system never seen".into()))
                .with(
                    "cpu.levels",
                    FactValue::Levels(one_level(2).into_boxed_slice()),
                ),
        ),
        named(
            "empty level",
            machine(
                "linux",
                X86_64,
                levels(&[
                    ("performance", 0, 4, L1D_LARGE, L2_LARGE),
                    ("efficiency", 4, 4, L1D_SMALL, L2_SMALL),
                ]),
                4,
                4 * GIB,
                4 * GIB,
                "laptop",
            ),
        ),
        named(
            "browser",
            machine("web", X86_64, one_level(4), 4, 4 * GIB, 2 * GIB, "browser")
                .with("host.caller_may_wait", FactValue::Bool(false))
                .with("memory.returns_to_system", FactValue::Bool(false))
                .with("clock.resolution_ns", FactValue::Unsigned(CLOCK_COARSE_NS))
                .with("cpu.throttled", FactValue::Absent),
        ),
        named(
            "console",
            machine(
                "console",
                X86_64,
                one_level(8),
                7,
                16 * GIB,
                12 * GIB,
                "console",
            )
            .with("platform.a11y.reduce_motion", FactValue::Bool(true))
            .with("platform.a11y.captions", FactValue::Bool(true)),
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_table_covers_each_fact_present_and_absent() {
        let machines = synthetic_machines();
        let has = |name: &str, value: &dyn Fn(&FactValue) -> bool| {
            machines
                .iter()
                .any(|machine| value(machine.facts.get(name)))
        };
        for fact in [
            "memory.copy_saturation_threads",
            "cpu.throttled",
            "cpu.level_ratio",
            "device.class",
        ] {
            assert!(
                has(fact, &FactValue::is_present),
                "{fact} present somewhere"
            );
            assert!(
                has(fact, &|value| !value.is_present()),
                "{fact} absent somewhere"
            );
        }
        // Machine by machine, the processor and the memory hold together, as the system
        // has them: x86-64 with lines of 64 bytes and pages of 4 KiB for Windows, Linux, a
        // console and a browser; ARM for a phone and a laptop of the kind measures run on.
        for machine in &machines {
            let FactValue::Text(os) = machine.facts.get("os") else {
                panic!("{}: a system", machine.name);
            };
            let expected = match &**os {
                "windows" | "linux" | "console" | "web" => X86_64,
                "android" => ARM,
                "macos" => ARM_WIDE,
                _ => continue,
            };
            let triplet = (
                machine.facts.get("arch"),
                machine.facts.get("cpu.cache_line_bytes"),
                machine.facts.get("memory.page_bytes"),
            );
            assert_eq!(
                triplet,
                (
                    &FactValue::Text(expected.arch.into()),
                    &FactValue::Unsigned(expected.line_bytes),
                    &FactValue::Unsigned(expected.page_bytes),
                ),
                "{}",
                machine.name
            );
        }
        for isa in [ARM_WIDE, ARM, X86_64] {
            assert!(has("arch", &|value| *value == FactValue::Text(isa.arch.into())));
            assert!(has("cpu.cache_line_bytes", &|value| *value
                == FactValue::Unsigned(isa.line_bytes)));
            assert!(has("memory.page_bytes", &|value| *value
                == FactValue::Unsigned(isa.page_bytes)));
        }
        assert!(has("cpu.throttled", &|value| *value == FactValue::Bool(true)));
        assert!(has("cpu.throttled", &|value| *value == FactValue::Bool(false)));
        assert!(has("clock.resolution_ns", &|value| *value
            == FactValue::Unsigned(CLOCK_FINE_NS)));
        assert!(has("clock.resolution_ns", &|value| *value
            == FactValue::Unsigned(CLOCK_COARSE_NS)));
        assert!(has("host.caller_may_wait", &|value| *value
            == FactValue::Bool(false)));
        assert!(has("memory.returns_to_system", &|value| *value
            == FactValue::Bool(false)));
        for period in AUDIO_PERIODS {
            assert!(has("audio.device.min_period_frames", &|value| *value
                == FactValue::Unsigned(period)));
        }
        let names: Vec<_> = machines.iter().map(|machine| machine.name).collect();
        let mut sorted = names.clone();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted.len(), names.len(), "each machine named once");
    }
}
