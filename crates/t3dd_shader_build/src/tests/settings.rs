//! The settings of the build: what a value changes, and what refuses a wrong one.

use t3dd_base::{HostKind, Nanos};
use t3dd_settings::test_support::{named_write, registry_of_sets};
use t3dd_settings::{
    EntryValue, FactSet, ReplyOutcome, SettingList, SettingType, SettingValue, SettingsBatch,
    SettingsRegistry, Source, VersionOut,
};
use t3dd_shader_package::format::PackageApi;

use super::Outcome;
use crate::settings::{
    ApiChoice, JobCacheSettings, JobSettings, MESSAGE_CHARACTERS_LEAST, MESSAGE_CHARACTERS_MOST,
    ShaderBuildSettings, WORK_KEEP_S_LEAST, WORK_KEEP_S_MOST,
};

/// The APIs a package is made for.
const APIS: [PackageApi; 3] = [
    PackageApi::Metal,
    PackageApi::Vulkan,
    PackageApi::Direct3d12,
];

/// Whether `registry` takes `value` for the setting `name`, written in the file of the user.
fn taken(registry: &mut SettingsRegistry, name: &str, value: SettingValue) -> Outcome<bool> {
    let mut batch = SettingsBatch::new();
    batch.now = Nanos(0);
    batch.push(1, named_write(Source::User, name, EntryValue::Value(value)));
    let mut out = VersionOut::new();
    registry.apply_batch(&mut batch, &mut out);
    match out.replies.first().map(|reply| &reply.outcome) {
        Some(ReplyOutcome::Written(outcome)) => Ok(outcome.is_ok()),
        other => Err(format!("a write answers a write: {other:?}").into()),
    }
}

/// A build whose call names no API writes for those of `shader_build.apis`: all by default, the
/// one the project names alone otherwise. Fault: the list written in the code.
#[test]
fn a_build_is_made_for_the_apis_of_the_project() {
    let mut settings = ShaderBuildSettings::default();
    let made = |settings: &ShaderBuildSettings| APIS.map(|api| settings.builds_for(api));
    assert_eq!(made(&settings), [true; 3]);
    settings.apis = SettingList::of(&[ApiChoice::Vulkan]);
    assert_eq!(made(&settings), [false, true, false]);
}

/// A value out of its bounds is refused, and one within them is taken: the message of a compiler,
/// the time of a folder of work, the APIs, of which there is one at least.
#[test]
fn a_value_out_of_its_bounds_is_refused() -> Outcome {
    let mut registry = registry_of_sets(
        HostKind::Tool,
        &[
            ("shader_build", ShaderBuildSettings::DECL),
            ("shader_build", JobSettings::DECL),
            ("shader_build", JobCacheSettings::DECL),
        ],
        FactSet::new(),
        None,
    )?;
    let numbers = [
        (
            "shader_build.job.message_characters",
            MESSAGE_CHARACTERS_LEAST,
            MESSAGE_CHARACTERS_MOST,
        ),
        (
            "shader_build.job_cache.work_keep_s",
            WORK_KEEP_S_LEAST,
            WORK_KEEP_S_MOST,
        ),
    ];
    for (name, least, most) in numbers {
        for (value, admitted) in [
            (least - 1, false),
            (least, true),
            (most, true),
            (most + 1, false),
        ] {
            let took = taken(&mut registry, name, value.to_value())?;
            assert_eq!(took, admitted, "{name} at {value}");
        }
    }
    let apis = "shader_build.apis";
    let none = SettingList::<ApiChoice>::new().to_value();
    assert!(!taken(&mut registry, apis, none)?, "no API at all");
    let one = SettingList::of(&[ApiChoice::Metal]).to_value();
    assert!(taken(&mut registry, apis, one)?, "one API");
    Ok(())
}
