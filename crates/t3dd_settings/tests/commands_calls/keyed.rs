//! A setting per key whose keys may each have a default of their own, given by a module
//! (`001-socle-du-moteur-et-reglages/198-reglages-decision-020-validation.md`): resolved and explained key by key, refused at
//! the freeze when it breaks a rule, kept by a registry made again for another machine, named
//! for the check of the constants, and free after the freeze.

use serde_json::json;
use t3dd_base::test_support::Outcome;
use t3dd_base::test_support::name_key;
use t3dd_base::{HostKind, HostProfile};
use t3dd_command::Status;
use t3dd_reflect::{Reflect, Reflected};
use t3dd_settings::PROJECT_FILE;
use t3dd_settings::commands::forms::{CoverageResult, Description, GetResult, ProvenanceResult};
use t3dd_settings::commands::{SettingsCatalog, SettingsSearch, settings_manual};
use t3dd_settings::test_support::{file_origin, named_write};
use t3dd_settings::{
    ClearRequest, ClearWhat, CommandLineSetting, DeclaredKey, DefaultRule, EntryValue, FactView,
    FileLayer, FileLimit, FilePosition, KeyDefault, KeySetFault, Lookup, ParsedSettingsFile,
    SettingChoice, SettingDecl, SettingSetDecl, SettingTarget, SettingType, SettingValue, Settings,
    SettingsBatch, SettingsBuilder, SettingsEntry, SettingsError, SettingsRegistry, Source,
    VersionOut, codes,
};

use crate::host::{
    FAST_LANE_WEIGHT, Host, LANE_KINDS, LANE_MODULE, LANE_SET, LaneSettings, SWIFT_MODULE, Start,
    lane_keys, value,
};
use t3dd_settings::commands::commands::{
    ClearCommand, CoverageCheckCommand, DescribeCommand, GetCommand, SetCommand, SourceListCommand,
};

/// The name of the fast lane, whose default the module `swift` gives.
const FAST: &str = "lane.fast.weight";

/// The name of the slow lane, which takes the default of the declaration.
const SLOW: &str = "lane.slow.weight";

/// A host with the lanes.
fn keyed_host() -> Host {
    Host::new(Start {
        keyed: true,
        ..Start::default()
    })
}

/// The default `value` the module `swift` gives a key.
fn swift(value: SettingValue) -> KeyDefault {
    KeyDefault {
        value,
        module: SWIFT_MODULE,
        text: "FAST_LANE_WEIGHT",
    }
}

/// A registry of the lanes: each list of keys declared in turn under [`LANE_KINDS`], then
/// `sets`, each of the module of the lanes.
fn freeze_lanes(
    keys: &[&[DeclaredKey]],
    sets: &[&'static SettingSetDecl],
) -> Result<SettingsRegistry, SettingsError> {
    launch_lanes(keys, sets, &Launch::default())
}

/// What a launch of the lanes gives besides their declarations, each by the name of its
/// setting: values of the command line, in the order of the arguments, and the greatest
/// values a platform file that applies allows the device.
#[derive(Default)]
struct Launch<'a> {
    command_line: &'a [(&'a str, SettingValue)],
    device_max: &'a [(&'a str, SettingValue)],
}

/// The registry of the lanes as [`freeze_lanes`] makes it, with what `launch` gives.
fn launch_lanes(
    keys: &[&[DeclaredKey]],
    sets: &[&'static SettingSetDecl],
    launch: &Launch<'_>,
) -> Result<SettingsRegistry, SettingsError> {
    let mut builder = SettingsBuilder::new(&[], HostKind::Game, HostProfile::Development);
    for keys in keys {
        builder.declare_keys(LANE_KINDS, keys);
    }
    for set in sets {
        builder.add_set(LANE_MODULE, set)?;
    }
    if !launch.device_max.is_empty() {
        // The project lists the platform of the device, which applies on every machine.
        let device = name_key("device");
        let mut project = ParsedSettingsFile::new(file_origin(FileLayer::Project, PROJECT_FILE));
        project.platform_order = Some(vec![device]);
        let mut platform = ParsedSettingsFile::new(file_origin(
            FileLayer::Platform(device),
            crate::host::settings_file!(platform "device"),
        ));
        for (name, max) in launch.device_max {
            let Lookup::Found { key, .. } = builder.decl_index().lookup(name) else {
                panic!("{name} is declared");
            };
            platform.limits.push(FileLimit {
                key,
                min: None,
                max: Some(max.clone()),
                at: FilePosition::default(),
            });
        }
        builder.add_source_file(project);
        builder.add_source_file(platform);
    }
    let arguments: Vec<CommandLineSetting> = launch
        .command_line
        .iter()
        .zip(1..)
        .map(|((target, value), argument)| CommandLineSetting {
            target: Box::from(*target),
            value: EntryValue::Value(value.clone()),
            argument,
        })
        .collect();
    builder.add_command_line(&arguments);
    builder.freeze().map(|(registry, _)| registry)
}

/// The default of `name`, the module that gives it and its origin, as `setting.describe` says
/// them.
fn described(host: &mut Host, name: &str) -> Outcome<(String, String, String)> {
    let envelope = host.run(DescribeCommand::NAME, &json!({ "name": name }).to_string());
    let description = envelope.result_as::<Description>().ok_or("a description")?;
    Ok((
        description.default.clone(),
        description.default_module.clone(),
        description.default_origin.clone(),
    ))
}

/// The origin of the default of `name` and its kind, as the schema of the catalogue says them,
/// then the reason the manual drawn from that schema gives.
fn schema_and_manual_origin(host: &mut Host, name: &str) -> Outcome<(String, String, String)> {
    let catalog = SettingsCatalog::freeze(host.lent.0.registry());
    let schema: serde_json::Value = serde_json::from_slice(&catalog.schema().full)?;
    let def = schema
        .get("$defs")
        .and_then(|defs| defs.get(name))
        .ok_or("its schema")?;
    let said = |field: &str| {
        def.get(field)
            .and_then(serde_json::Value::as_str)
            .map(String::from)
            .ok_or("its annotation")
    };
    let manual = settings_manual(&catalog);
    let head = format!("- `{name}`:");
    let note = manual
        .lines()
        .find(|line| line.starts_with(&head))
        .ok_or("its note in the manual")?;
    let (_, why) = note
        .split_once("Why this default: ")
        .ok_or("the reason of its default")?;
    Ok((
        said("x-t3dd-default-origin")?,
        said("x-t3dd-default-origin-kind")?,
        String::from(why),
    ))
}

/// The value and the origin of the position of the default of `name`, as
/// `setting.source.list` gives it for the common value.
fn default_row(host: &mut Host, name: &str) -> Outcome<(String, String)> {
    let envelope = host.run(
        SourceListCommand::NAME,
        &json!({ "name": name }).to_string(),
    );
    let provenance = envelope
        .result_as::<ProvenanceResult>()
        .ok_or("a provenance")?;
    let row = provenance.rows.first().ok_or("the common row")?;
    let default = row
        .candidates
        .iter()
        .find(|candidate| candidate.position == "default")
        .ok_or("the position of the default")?;
    Ok((default.value.clone(), default.origin.clone()))
}

#[test]
fn keyed_default_per_key_is_explained() -> Outcome {
    let mut host = keyed_host();
    let fast = FAST_LANE_WEIGHT.to_string();
    let declared = LaneSettings::WEIGHT_DEFAULT.to_string();
    // Each key runs its own default: the module's, or the declaration's.
    assert_eq!(value(&mut host, FAST)?, fast);
    assert_eq!(value(&mut host, SLOW)?, declared);
    // The description says the default of the key, the module that gave it and, for its
    // origin, the constant that gives it; the other key keeps the reason of the declaration.
    let constant = String::from("crate::host::FAST_LANE_WEIGHT");
    let reason = String::from("a test.");
    assert_eq!(
        described(&mut host, FAST)?,
        (fast.clone(), String::from("swift"), constant.clone())
    );
    assert_eq!(
        described(&mut host, SLOW)?,
        (declared.clone(), String::new(), reason.clone())
    );
    // The schema and the manual drawn from it say the same origin, with its kind.
    assert_eq!(
        schema_and_manual_origin(&mut host, FAST)?,
        (constant.clone(), String::from("constant"), constant)
    );
    assert_eq!(
        schema_and_manual_origin(&mut host, SLOW)?,
        (reason.clone(), String::from("reasoning"), reason)
    );
    // The provenance says where the default comes from.
    assert_eq!(
        default_row(&mut host, FAST)?,
        (fast.clone(), String::from("module swift"))
    );
    assert_eq!(
        default_row(&mut host, SLOW)?,
        (declared, String::from("code"))
    );
    // Written, then cleared: the key comes back to its own default.
    let set = host.run(
        SetCommand::NAME,
        &json!({ "name": FAST, "value": "20" }).to_string(),
    );
    assert_eq!(set.status, Status::Done, "{set:?}");
    assert_eq!(value(&mut host, FAST)?, "20");
    let cleared = host.run(ClearCommand::NAME, &json!({ "names": [FAST] }).to_string());
    assert_eq!(cleared.status, Status::Done, "{cleared:?}");
    assert_eq!(value(&mut host, FAST)?, fast);
    Ok(())
}

/// The rounds that make the buffers of the task, before the rounds measured.
const WARM_ROUNDS: u64 = 4;

/// The rounds measured.
const MEASURED_ROUNDS: u64 = 8;

#[test]
fn keyed_default_costs_nothing_after_the_freeze() -> Outcome {
    let mut registry = freeze_lanes(&[&lane_keys()], &[&LANE_SET])?;
    let mut batch = SettingsBatch::new();
    let mut out = VersionOut::new();
    let fast = || SettingTarget::Name(Box::from(FAST));
    for step in 0..WARM_ROUNDS + MEASURED_ROUNDS {
        // A write of the key, then its clear: back to the default its module gives.
        batch.push(
            step,
            named_write(
                Source::Session,
                FAST,
                EntryValue::Value(SettingValue::Unsigned(
                    u64::from(FAST_LANE_WEIGHT) + 1 + step % 2,
                )),
            ),
        );
        batch.push(
            step,
            SettingsEntry::Clear(ClearRequest {
                what: ClearWhat::One(fast()),
                source: Source::Session,
            }),
        );
        let mut version = None;
        let counted = allocation_counter::measure(|| {
            version = registry.apply_batch(&mut batch, &mut out);
        });
        // What the task released, the names read included, is freed off the frame, as the
        // service batch does between two batches.
        if let Some(version) = version {
            batch.give_back_version(version);
        }
        out.free_released();
        if step >= WARM_ROUNDS {
            assert_eq!(
                (counted.count_total, counted.count_current),
                (0, 0),
                "round {step}: a write and a clear of a key allocate and free nothing"
            );
        }
        let lanes = registry.current(&LANE_SET, None).ok_or("the lanes")?;
        assert_eq!(
            lanes.read_keyed(LaneSettings::WEIGHT.field, 0),
            SettingValue::Unsigned(u64::from(FAST_LANE_WEIGHT)),
            "round {step}: the clear gives back the default of the key"
        );
    }
    Ok(())
}

/// How a lane is walked: a closed choice.
#[derive(Clone, Copy, PartialEq, Eq, Debug, SettingChoice, Reflect)]
#[reflect(name = "gait.pace")]
enum Pace {
    /// At a walk.
    Walk,
    /// At a run.
    Run,
}

/// The pace of each lane: a choice per key of the lanes.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "gait.settings", version = 1, default)]
#[settings(domain = "gait", group = none)]
struct GaitSettings {
    /// The pace of a lane.
    #[setting(default = Pace::Walk, machine = none, origin = "reasoning: a test",
              sources = "project, session", writer = player, keys = "lane_kinds")]
    pace: t3dd_settings::KeyedSetting<Pace>,
}

#[test]
fn keyed_default_out_of_bounds_is_refused_at_freeze() {
    // Every refusal of the freeze says what the setting admits, by the text of the commands.
    // A default of a key past its bounds, of another kind or past the choices of its setting:
    // refused with the key and the module that gave it.
    let past = SettingValue::Unsigned(u64::from(*LaneSettings::WEIGHT_RANGE.end()) + 1);
    // A rank past the choices of the pace: as many as it has variants.
    let past_choices =
        SettingValue::Choice(t3dd_base::saturated_u16(Pace::TYPE_DESC.variants.len()));
    let refusals = [
        (
            &LANE_SET,
            past.clone(),
            codes::OUT_OF_RANGE,
            "the default the module `swift` gives the key `fast` of `lane.*.weight` is refused: \
             setting.out_of_range: out of its bounds; it admits 1 to 50",
        ),
        (
            &LANE_SET,
            SettingValue::Bool(true),
            codes::WRONG_TYPE,
            "the default the module `swift` gives the key `fast` of `lane.*.weight` is refused: \
             setting.wrong_type: a value of another kind; it holds u32, never converted",
        ),
        (
            GaitSettings::DECL,
            past_choices,
            codes::NOT_IN_CHOICES,
            "the default the module `swift` gives the key `fast` of `gait.pace.*` is refused: \
             setting.not_in_choices: not one of its choices; setting.describe lists them",
        ),
    ];
    for (set, given, code, said) in refusals {
        let keys = [DeclaredKey::with_default(
            name_key("fast"),
            swift(given.clone()),
        )];
        let Err(error) = freeze_lanes(&[&keys], &[set]) else {
            panic!("{given:?} is refused");
        };
        let declared = set.settings.first().map(|setting| setting.name);
        assert!(
            matches!(
                &error,
                SettingsError::KeyDefaultRefused { setting, key: refused, module, .. }
                    if Some(*setting) == declared
                        && *refused == name_key("fast")
                        && *module == SWIFT_MODULE
            ),
            "{error:?}"
        );
        assert_eq!(error.code(), Some(code), "{error}");
        assert_eq!(error.to_string(), said);
    }
    // A value of the command line past its bounds, or beyond the limit a platform file gives
    // the device: the greatest value the device allows, one under the end of the bounds, and
    // the end of the bounds past it; or a value of a name no setting has, with the names close
    // to it.
    let device_most = u64::from(*LaneSettings::WEIGHT_RANGE.end()) - 1;
    let refusals = [
        (
            launch_lanes(
                &[&lane_keys()],
                &[&LANE_SET],
                &Launch {
                    command_line: &[(SLOW, past)],
                    ..Launch::default()
                },
            ),
            String::from(
                "argument 1 refused: setting.out_of_range: out of its bounds; it admits 1 to 50",
            ),
        ),
        (
            launch_lanes(
                &[&lane_keys()],
                &[&LANE_SET],
                &Launch {
                    command_line: &[(SLOW, SettingValue::Unsigned(device_most + 1))],
                    device_max: &[(SLOW, SettingValue::Unsigned(device_most))],
                },
            ),
            format!(
                "argument 1 refused: setting.beyond_device_limit: {past} is past what this \
                 machine allows: the platform of rank 0, line 0 sets it; it admits 1 to \
                 {device_most} (setting.platform.list)",
                past = device_most + 1,
            ),
        ),
        (
            launch_lanes(
                &[&lane_keys()],
                &[&LANE_SET],
                &Launch {
                    command_line: &[("lane.slow.weigth", SettingValue::Unsigned(device_most))],
                    ..Launch::default()
                },
            ),
            String::from(
                "argument 1 refused: setting.unknown: no setting of this name; close names: \
                 lane.slow.weight",
            ),
        ),
    ];
    for (frozen, said) in refusals {
        assert_eq!(frozen.err().map(|error| error.to_string()), Some(said));
    }
}

#[test]
fn key_given_twice_is_refused() {
    let other = KeyDefault {
        module: LANE_MODULE,
        ..swift(SettingValue::Unsigned(u64::from(FAST_LANE_WEIGHT)))
    };
    let given = swift(SettingValue::Unsigned(u64::from(FAST_LANE_WEIGHT)));
    let cases = [
        // Two modules, two defaults.
        (
            [
                DeclaredKey::with_default(name_key("fast"), given.clone()),
                DeclaredKey::with_default(name_key("fast"), other),
            ],
            (Some(SWIFT_MODULE), Some(LANE_MODULE)),
            "the set of keys `lane_kinds`: the key `fast` is given twice, with a default of \
             the module `swift`, then of the module `lane`",
        ),
        // Once with a default, once without.
        (
            [
                DeclaredKey::with_default(name_key("fast"), given.clone()),
                DeclaredKey::plain(name_key("fast")),
            ],
            (Some(SWIFT_MODULE), None),
            "the set of keys `lane_kinds`: the key `fast` is given twice, first with a default \
             of the module `swift`, then without",
        ),
        // Once without a default, once with.
        (
            [
                DeclaredKey::plain(name_key("fast")),
                DeclaredKey::with_default(name_key("fast"), given),
            ],
            (None, Some(SWIFT_MODULE)),
            "the set of keys `lane_kinds`: the key `fast` is given twice, first without a \
             default, then with one of the module `swift`",
        ),
        // Twice without a default.
        (
            [
                DeclaredKey::plain(name_key("fast")),
                DeclaredKey::plain(name_key("fast")),
            ],
            (None, None),
            "the set of keys `lane_kinds`: the key `fast` is given twice",
        ),
    ];
    for (keys, (first, second), said) in cases {
        let error = freeze_lanes(&[&keys], &[&LANE_SET]).err();
        assert_eq!(
            error,
            Some(SettingsError::BadKeySet {
                keys: LANE_KINDS,
                fault: KeySetFault::KeyTwice {
                    key: name_key("fast"),
                    first,
                    second,
                },
            })
        );
        assert_eq!(error.map(|error| error.to_string()).as_deref(), Some(said));
    }
}

#[test]
fn key_set_declared_again_differently_is_refused() -> Outcome {
    let keys = lane_keys();
    // The same keys twice: nothing changes.
    let registry = freeze_lanes(&[&keys, &keys], &[&LANE_SET])?;
    let lanes = registry.current(&LANE_SET, None).ok_or("the lanes")?;
    assert_eq!(
        lanes.read_keyed(LaneSettings::WEIGHT.field, 0),
        SettingValue::Unsigned(u64::from(FAST_LANE_WEIGHT))
    );
    // Another default the second time: refused.
    let other = [
        DeclaredKey::plain(name_key("fast")),
        DeclaredKey::plain(name_key("slow")),
    ];
    assert_eq!(
        freeze_lanes(&[&keys, &other], &[&LANE_SET]).err(),
        Some(SettingsError::BadKeySet {
            keys: LANE_KINDS,
            fault: KeySetFault::DeclaredTwiceDifferently,
        })
    );
    Ok(())
}

/// The weight of a lane by a rule on the machine: the fast weight wherever it runs.
fn fast_weight(_: &FactView<'_>) -> SettingValue {
    SettingValue::Unsigned(u64::from(FAST_LANE_WEIGHT))
}

/// The weight of the lanes, its default by a rule.
static RULED_WEIGHT: [SettingDecl; 1] = [SettingDecl {
    name: "lane.*.weight",
    default: DefaultRule::Derived {
        rule: fast_weight,
        reads: &[],
    },
    ..LaneSettings::DECL.settings[0]
}];

/// The lanes whose weight follows a rule.
static RULED_SET: SettingSetDecl = SettingSetDecl {
    settings: &RULED_WEIGHT,
    ..*LaneSettings::DECL
};

#[test]
fn keyed_default_on_a_rule_is_refused() {
    assert_eq!(
        freeze_lanes(&[&lane_keys()], &[&RULED_SET]).err(),
        Some(SettingsError::BadKeySet {
            keys: LANE_KINDS,
            fault: KeySetFault::DefaultOnRule {
                setting: "lane.*.weight",
                key: name_key("fast"),
            },
        })
    );
}

#[test]
fn keyed_defaults_serve_one_setting() {
    // Two settings per key of the lanes: `lane.*.weight` and `lane.weight.*`.
    let both: [&'static SettingSetDecl; 2] = [&LANE_SET, LaneSettings::DECL];
    assert_eq!(
        freeze_lanes(&[&lane_keys()], &both).err(),
        Some(SettingsError::BadKeySet {
            keys: LANE_KINDS,
            fault: KeySetFault::DefaultsShared {
                first: "lane.*.weight",
                second: "lane.weight.*",
            },
        })
    );
    // Keys without defaults of their own serve both, as before.
    let plain = lane_keys().map(|declared| DeclaredKey::plain(declared.key));
    assert!(freeze_lanes(&[&plain], &both).is_ok());
}

#[test]
fn machine_check_keeps_keyed_defaults() -> Outcome {
    let mut host = keyed_host();
    // A preview on another machine makes a registry again from the declarations: the lanes,
    // named with their key in the middle, with the default the module gives the fast one.
    let preview = host.run(
        GetCommand::NAME,
        &json!({
            "names": [FAST, SLOW],
            "facts": [{"name": t3dd_settings::fact_names::CPU_ALLOWED_UNITS, "value": "16"}],
        })
        .to_string(),
    );
    assert_eq!(preview.status, Status::Done, "{preview:?}");
    let states = &preview
        .result_as::<GetResult>()
        .ok_or("the preview")?
        .states;
    let values: Vec<(&str, &str)> = states
        .iter()
        .map(|state| (state.name.as_str(), state.value.as_str()))
        .collect();
    let fast = FAST_LANE_WEIGHT.to_string();
    let declared = LaneSettings::WEIGHT_DEFAULT.to_string();
    assert_eq!(values, [(FAST, fast.as_str()), (SLOW, declared.as_str())]);
    Ok(())
}

#[test]
fn keyed_default_constant_is_named() -> Outcome {
    let mut host = keyed_host();
    let coverage = host.run(CoverageCheckCommand::NAME, "{}");
    let named = &coverage
        .result_as::<CoverageResult>()
        .ok_or("the coverage")?
        .named_constants;
    // The path of the constant, as written, under the full name of the key; the key without
    // a default of its own names none.
    assert!(
        named
            .iter()
            .any(|line| line == "lane.fast.weight (default) <- crate::host::FAST_LANE_WEIGHT"),
        "{named:?}"
    );
    assert!(
        !named.iter().any(|line| line.starts_with(SLOW)),
        "{named:?}"
    );
    // The line of a declaration reads its own default, even when every key has one of its
    // own: a default of the declaration out of its bounds is still said.
    let own = swift(SettingValue::Unsigned(u64::from(FAST_LANE_WEIGHT)));
    let registry = freeze_lanes(
        &[&[DeclaredKey::with_default(name_key("fast"), own)]],
        &[WideSettings::DECL],
    )?;
    let coverage = SettingsSearch::coverage_of(&registry);
    assert!(
        coverage
            .incomplete
            .iter()
            .any(|row| row.name == "wide.weight.*"
                && row
                    .lacks
                    .iter()
                    .any(|lack| lack == "a default within its bounds")),
        "{:?}",
        coverage.incomplete
    );
    Ok(())
}

/// A weight per lane whose declaration gives a default out of its bounds.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "wide.settings", version = 1, default)]
#[settings(domain = "wide", group = none)]
struct WideSettings {
    /// The weight of a lane.
    #[reflect(range(1..=50), unit = "none")]
    #[setting(default = 99, machine = none, origin = "reasoning: a test",
              sources = "project, session", writer = player, keys = "lane_kinds")]
    weight: t3dd_settings::KeyedSetting<u32>,
}

#[test]
fn declaration_out_of_bounds_does_not_accuse_a_module() -> Outcome {
    // The slow lane, first, keeps the default of its declaration, out of its bounds; the fast
    // one, after it, gets a valid default of its module: the check of the fast one reads its
    // own cell only, whatever the size of the list when it is checked. What the coverage says
    // of that default of the declaration is `keyed_default_constant_is_named`'s.
    let own = swift(SettingValue::Unsigned(u64::from(FAST_LANE_WEIGHT)));
    let keys = [
        DeclaredKey::plain(name_key("slow")),
        DeclaredKey::with_default(name_key("fast"), own),
    ];
    let registry = freeze_lanes(&[&keys], &[WideSettings::DECL])?;
    let lanes = registry
        .current(WideSettings::DECL, None)
        .ok_or("the lanes")?;
    let fast = keys
        .iter()
        .position(|declared| declared.key == name_key("fast"))
        .ok_or("the rank of the fast lane")?;
    assert_eq!(
        lanes.read_keyed(WideSettings::WEIGHT.field, fast),
        SettingValue::Unsigned(u64::from(FAST_LANE_WEIGHT))
    );
    Ok(())
}

std::thread_local! {
    /// The cells of [`Counted`] a walk read on this thread: one per check of its bounds.
    static CELLS_READ: core::cell::Cell<usize> = const { core::cell::Cell::new(0) };
}

/// A weight that counts each time a walk reads it, as a check of its bounds does.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Counted(u32);

/// The bits of a [`Counted`], as a walk gives them.
const COUNTED_BITS: u8 = 32;

impl Reflected for Counted {
    const VALUE_KIND: t3dd_reflect::ValueKind = t3dd_reflect::ValueKind::Int {
        bits: COUNTED_BITS,
        signed: false,
    };
    const TYPE_DESC: &'static t3dd_reflect::TypeDesc = &t3dd_reflect::TypeDesc::opaque(
        core::any::TypeId::of::<Self>(),
        "tally.counted",
        Self::VALUE_KIND,
        None,
    );
}

impl Reflect for Counted {
    fn type_desc(&self) -> &'static t3dd_reflect::TypeDesc {
        Self::TYPE_DESC
    }

    fn field(&self, _index: usize) -> Option<&dyn Reflect> {
        None
    }

    fn field_mut(&mut self, _index: usize) -> Option<&mut dyn Reflect> {
        None
    }

    fn set_from(&mut self, other: &dyn Reflect) -> Result<(), t3dd_reflect::ReflectError> {
        let other = t3dd_reflect::value_as::<Self>(other)
            .ok_or(t3dd_reflect::ReflectError::TypeMismatch)?;
        *self = *other;
        Ok(())
    }

    fn visit(&self, visitor: &mut dyn t3dd_reflect::ValueVisitor) {
        CELLS_READ.with(|read| read.set(read.get() + 1));
        visitor.unsigned(u64::from(self.0), COUNTED_BITS);
    }
}

impl SettingType for Counted {
    fn to_value(&self) -> SettingValue {
        self.0.to_value()
    }

    fn from_value(value: &SettingValue) -> Result<Self, t3dd_settings::KindMismatch> {
        u32::from_value(value).map(Self)
    }
}

/// A weight per lane that counts the cells a check reads.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "tally.settings", version = 1, default)]
#[settings(domain = "tally", group = none)]
struct TallySettings {
    /// The weight of a lane.
    #[reflect(range(1..=50), unit = "none")]
    #[setting(default = Counted(5), machine = none, origin = "reasoning: a test",
              sources = "project, session", writer = player, keys = "lane_kinds")]
    weight: t3dd_settings::KeyedSetting<Counted>,
}

/// The lanes of the count.
const COUNTED_LANES: usize = 24;

/// The cells a freeze of the counted lanes reads, each key with a default of its own or not.
fn cells_read_at_freeze(with_defaults: bool) -> Result<usize, SettingsError> {
    let keys: Vec<DeclaredKey> = (0..COUNTED_LANES)
        .map(|rank| {
            let key = name_key(&format!("lane_{rank}"));
            if with_defaults {
                DeclaredKey::with_default(
                    key,
                    swift(SettingValue::Unsigned(u64::from(FAST_LANE_WEIGHT))),
                )
            } else {
                DeclaredKey::plain(key)
            }
        })
        .collect();
    CELLS_READ.with(|read| read.set(0));
    freeze_lanes(&[&keys], &[TallySettings::DECL])?;
    Ok(CELLS_READ.with(core::cell::Cell::get))
}

#[test]
fn keyed_freeze_checks_each_cell_once() -> Outcome {
    // What the defaults of the keys add to a freeze: one cell read per key, never the cells
    // of the other keys.
    let added = cells_read_at_freeze(true)? - cells_read_at_freeze(false)?;
    assert_eq!(added, COUNTED_LANES);
    Ok(())
}
