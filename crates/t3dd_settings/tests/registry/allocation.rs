//! C-2: the settings task allocates nothing in a steady state (scalar writes, a clear, a
//! switch of profile, a color space a project names, files swapped in), and a world applies
//! its buffer at step 1c without allocating, a changed list included, with fake worlds; an
//! import of lists in the session allocates nothing either.

use t3dd_base::{ColorSpace, HostProfile, ModuleName, TickIndex, TrackId};
use t3dd_reflect::Reflect;
use t3dd_settings::PROJECT_FILE;
use t3dd_settings::{
    Address, ClearRequest, ClearWhat, CombinationError, EntryValue, FileLayer, ImposedValues,
    ParsedSettingsFile, ProfileDef, PublishTarget, PublishedCopies, SettingList, SettingRef,
    SettingSetValue, SettingTarget, SettingType, SettingValue, Settings, SettingsBatch,
    SettingsEntry, SettingsPublisher, SettingsRegistry, Source, SourceSnapshot, VersionOut,
    WriteRequest, prepare_source,
};

use crate::sets::{FRAME_SET, LEVEL_SET, SHADOW_SET, THROTTLE_SET};
use crate::{builder, entry, file, file_origin, freeze, key, names, position, under};
use t3dd_base::test_support::{allocations_of, name_key};
use t3dd_settings::test_support::{ChainSettings, frees_counted, interned, session_write};

/// A stride an authority imposes on a world, under a cap: a set with a check that the value
/// imposed passes each round.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "stride.settings", version = 1, default)]
#[settings(domain = "stride", group = none, check = stride_valid)]
pub struct StrideSettings {
    /// The stride, a value of the simulation.
    #[reflect(range(0..=64), unit = "none")]
    #[setting(default = 1, machine = none, origin = "reasoning: a test", scope = track,
              sources = "project, scene, session", writer = author, simulation)]
    pub rate: u32,
    /// The cap.
    #[reflect(range(0..=64), unit = "none")]
    #[setting(default = 8, machine = none, origin = "reasoning: a test", scope = track,
              sources = "project, scene, session", writer = player)]
    pub cap: u32,
}

/// The stride under the cap.
fn stride_valid(set: &dyn SettingSetValue) -> Result<(), CombinationError> {
    under(
        set.read(StrideSettings::RATE.field).as_unsigned(),
        set.read(StrideSettings::CAP.field).as_unsigned(),
        &["stride.rate", "stride.cap"],
    )
}

/// Applies `batch` in the settings task, then its version at step 1c of each world, the
/// buffers given back: what the task allocated and freed, and what step 1c allocated.
fn apply(
    registry: &mut SettingsRegistry,
    tracks: &[TrackId],
    worlds: &mut [PublishedCopies],
    batch: &mut SettingsBatch,
    out: &mut VersionOut,
) -> (allocation_counter::AllocationInfo, u64) {
    let mut version = None;
    let task = allocation_counter::measure(|| {
        version = registry.apply_batch(batch, out);
    });
    let step_1c = allocations_of!(|| {
        if let Some(mut version) = version.take() {
            for (track, world) in tracks.iter().zip(worlds.iter_mut()) {
                world.clear_changed();
                if let Some(mut delta) = version.take_delta(PublishTarget::Track(*track)) {
                    world.apply_delta(&mut delta);
                    batch.give_back(delta);
                }
            }
            batch.give_back_version(version);
        }
    });
    (task, step_1c)
}

/// Whether every answer of the batch says it was done, and its judgment refused nothing.
fn all_done(out: &VersionOut) -> bool {
    out.replies.iter().all(|reply| match &reply.outcome {
        t3dd_settings::ReplyOutcome::Written(outcome) => {
            outcome.as_ref().is_ok_and(|done| done.refused.is_empty())
        }
        t3dd_settings::ReplyOutcome::Cleared(outcome) => {
            outcome.as_ref().is_ok_and(|done| done.refused.is_empty())
        }
        t3dd_settings::ReplyOutcome::Swapped(swap) => {
            swap.errors.is_empty() && swap.refused.is_empty()
        }
        _ => false,
    })
}

#[test]
fn settings_task_allocates_nothing_in_steady_state() {
    // The project lists a platform and poses a slowdown of the throttle, a set with a check,
    // which the judgment accepts each round (`001-socle-du-moteur-et-reglages/197-reglages-decision-019-je-veux-pas-de-valeurs-en-dur.md`, point
    // 40 (g)); the profiles of the shadow budget give the cascades.
    let probe = names();
    // The project of a round of `parity`: another span and another slowdown each round, the
    // slowdown above the default release in every round.
    let project = |parity: u64| {
        let span = 200 + 50 * parity;
        let slowdown = 1.7 + 0.05 * parity as f64;
        let mut parsed = file(
            &probe,
            FileLayer::Project,
            PROJECT_FILE,
            &[
                ("frame.catchup_span_ms", SettingValue::Unsigned(span)),
                (
                    "task.throttle.slowdown_factor",
                    SettingValue::Float(slowdown),
                ),
            ],
        );
        parsed.platform_order = Some(vec![name_key("big")]);
        parsed
    };
    let platform = |scale: f64| {
        file(
            &probe,
            FileLayer::Platform(name_key("big")),
            "settings/platforms/big.toml",
            &[("frame.time_scale", SettingValue::Float(scale))],
        )
    };
    let user = |gain: f32| {
        file(
            &probe,
            FileLayer::User,
            "settings.json",
            &[("kit.gain", SettingValue::Vector([gain, 1.0, 1.0, 1.0]))],
        )
    };
    let mut profiles =
        ParsedSettingsFile::new(file_origin(FileLayer::EngineProfiles, "engine/shadow.toml"));
    profiles.profiles = ["low", "high"]
        .iter()
        .zip([2_u64, 3])
        .map(|(profile, cascades)| ProfileDef {
            selector: key(&probe, "render.shadow_budget"),
            name: name_key(profile),
            extends: None,
            after: Vec::new(),
            values: vec![entry(
                &probe,
                "shadow.cascades",
                SettingValue::Unsigned(cascades),
                0,
            )],
            at: position(0),
            inline: None,
        })
        .collect();
    let mut second = builder(HostProfile::Development);
    if let Err(error) = second.add_set(ModuleName("stride"), StrideSettings::DECL) {
        panic!("the stride is declared: {error}");
    }
    if let Err(error) = second.add_set(ModuleName("cx"), ChainSettings::DECL) {
        panic!("the chain is declared: {error}");
    }
    let stride = key(second.decl_index(), "stride.rate");
    for parsed in [project(1), platform(1.0), user(1.0), profiles] {
        second.add_source_file(parsed);
    }
    let mut registry = freeze(second);
    let mut compiler = registry.profile_compiler();
    let mut held = [
        prepare_source(&SourceSnapshot::default(), project(1)).snapshot,
        prepare_source(&SourceSnapshot::default(), platform(1.0)).snapshot,
        prepare_source(&SourceSnapshot::default(), user(1.0)).snapshot,
    ];
    let tracks = [TrackId::MAIN, TrackId::from_raw(1)];
    let mut worlds: Vec<PublishedCopies> = tracks
        .iter()
        .zip(["main", "preview"])
        .map(|(track, name)| registry.track_born(*track, Some(name_key(name)), None))
        .collect();
    let softness = SettingRef {
        set: &SHADOW_SET,
        field: t3dd_settings::FieldIndex(2),
    };
    let cascades = SettingRef {
        set: &SHADOW_SET,
        field: t3dd_settings::FieldIndex(1),
    };
    let workers = SettingRef {
        set: &THROTTLE_SET,
        field: t3dd_settings::FieldIndex(2),
    };
    let release = SettingRef {
        set: &THROTTLE_SET,
        field: t3dd_settings::FieldIndex(1),
    };
    let steps = SettingRef {
        set: &crate::kit::KIT_SET,
        field: t3dd_settings::FieldIndex(3),
    };
    let budget = SettingRef {
        set: &LEVEL_SET,
        field: t3dd_settings::FieldIndex(1),
    };
    let color_space = SettingRef {
        set: &FRAME_SET,
        field: t3dd_settings::FieldIndex(5),
    };
    let budgets = [
        SettingValue::Name(interned("low")),
        SettingValue::Name(interned("high")),
    ];
    let spaces = [
        ColorSpace::Named(name_key("studio")).to_value(),
        ColorSpace::Named(name_key("stage")).to_value(),
    ];
    let preview = Address::Track(t3dd_settings::TrackName::Named(name_key("preview")));
    let mut batch = SettingsBatch::new();
    let mut out = VersionOut::new();
    // One round: scalar writes, a switch of profile, a color space, a clear and three files,
    // the version applied by each world, its buffers given back; every other round, a list in
    // a batch of its own. The first rounds make the buffers; the later ones reuse them. The
    // task checks and resolves the list, which copies it; step 1c moves it into each world
    // without conversion.
    let mut round = |step: u64, batch: &mut SettingsBatch, out: &mut VersionOut, measured: bool| {
        let parity = step % 2;
        batch.push(
            step,
            session_write(
                softness,
                Address::Common,
                SettingValue::Float(0.25 + 0.25 * parity as f64),
            ),
        );
        batch.push(
            step,
            session_write(cascades, preview, SettingValue::Unsigned(2 + parity)),
        );
        batch.push(
            step,
            session_write(workers, Address::Common, SettingValue::Unsigned(3 + parity)),
        );
        // A dry run of a scalar in a set with a check, judged in place in the task
        // (`001-socle-du-moteur-et-reglages/197-reglages-decision-019-je-veux-pas-de-valeurs-en-dur.md`, point 57 (a)): under the slowdown, admitted.
        let SettingsEntry::Write(mut tried) = session_write(
            release,
            Address::Common,
            SettingValue::Float(1.3 + 0.05 * parity as f64),
        ) else {
            panic!("a write");
        };
        tried.dry_run = true;
        batch.push(step, SettingsEntry::Write(tried));
        // A dry run of a common value of a set with fields per world, judged in place in the
        // common context and in each world (point 58 (b)): over the strides, admitted.
        let SettingsEntry::Write(mut tried) = session_write(
            StrideSettings::CAP,
            Address::Common,
            SettingValue::Unsigned(10 + parity),
        ) else {
            panic!("a write");
        };
        tried.dry_run = true;
        batch.push(step, SettingsEntry::Write(tried));
        // A dry run of a setting two derived defaults of its set read, one through the other,
        // judged in place: both recomputed on the value tried, in a buffer the judgment keeps.
        let SettingsEntry::Write(mut tried) = session_write(
            ChainSettings::TOP,
            Address::Common,
            SettingValue::Unsigned(4 + parity),
        ) else {
            panic!("a write");
        };
        tried.dry_run = true;
        batch.push(step, SettingsEntry::Write(tried));
        // A switch of profile, a color space a project names, a clear by constant.
        let odd = usize::from(parity == 1);
        batch.push(
            step,
            session_write(budget, Address::Common, budgets[odd].clone()),
        );
        batch.push(
            step,
            session_write(color_space, Address::Common, spaces[odd].clone()),
        );
        batch.push(
            step,
            SettingsEntry::Clear(ClearRequest {
                what: ClearWhat::One(SettingTarget::Ref(workers, Address::Common)),
                source: Source::Session,
            }),
        );
        // The files of the project, of the platform and of the player, read again off the
        // frame and compiled there.
        let sources = [
            project(parity),
            platform(1.0 + parity as f64),
            user(1.0 + parity as f32),
        ];
        for (held, parsed) in held.iter_mut().zip(sources) {
            let mut prepared = prepare_source(held, parsed);
            compiler.compile(&mut prepared, registry.registry_settings());
            held.clone_from(&prepared.snapshot);
            batch.push(step, SettingsEntry::SwapSource(Box::new(prepared)));
        }
        // A stride its authority imposes on the main world, which the check of its set admits:
        // posed off the task, applied and judged in it (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/194-reglages-decision-019-2-reglages-amendement-19-suite-2.md`, amendment
        // 19, point 50 (a)).
        let mut imposed = ImposedValues::new(tracks[1]);
        imposed.push(stride, SettingValue::Unsigned(2 + parity));
        if let Err(error) = registry.impose(tracks[0], &imposed, TickIndex(step)) {
            panic!("imposed: {error}");
        }
        let (task, step_1c) = apply(&mut registry, &tracks, &mut worlds, batch, out);
        if measured {
            assert_eq!(
                (task.count_total, task.count_current),
                (0, 0),
                "round {step}: the task allocates and frees nothing for scalars, three dry runs \
                 (one that recomputes derived defaults), clears, profiles, color spaces, files \
                 and a value imposed"
            );
            assert_eq!(step_1c, 0, "round {step}: step 1c allocates nothing");
        }
        assert_eq!(out.replies.len(), 12);
        assert!(all_done(out), "{:?}", out.replies);
        // The profile chosen reached the main world: low gives two cascades, high three.
        let Some(shadow) = worlds[0].get(&SHADOW_SET) else {
            panic!("a copy of the shadows");
        };
        assert_eq!(
            shadow.read(t3dd_settings::FieldIndex(1)),
            SettingValue::Unsigned(2 + parity),
            "round {step}: the profile switched the cascades"
        );
        // The stride imposed is the one the main world runs.
        let Some(stride_copy) = worlds[0].get(StrideSettings::DECL) else {
            panic!("a copy of the stride");
        };
        assert_eq!(
            stride_copy.read(StrideSettings::RATE.field),
            SettingValue::Unsigned(2 + parity),
            "round {step}: the stride imposed holds in the main world"
        );
        // What the worlds gave back is freed off the frame, by the service batch.
        out.free_released();
        if parity == 1 {
            let items = [
                SettingValue::Unsigned(step % 8 + 1),
                SettingValue::Unsigned(9),
            ];
            batch.push(
                step,
                session_write(steps, Address::Common, SettingValue::List(Box::new(items))),
            );
            let (_, step_1c) = apply(&mut registry, &tracks, &mut worlds, batch, out);
            if measured {
                assert_eq!(
                    step_1c, 0,
                    "round {step}: step 1c allocates nothing for a list"
                );
            }
            assert_eq!(out.replies.len(), 1);
            assert!(all_done(out), "{:?}", out.replies);
            out.free_released();
        }
    };
    for step in 0..4 {
        round(step, &mut batch, &mut out, false);
    }
    for step in 4..64 {
        round(step, &mut batch, &mut out, true);
    }
    let Some(copy) = worlds[1].get(&SHADOW_SET) else {
        panic!("a copy of the shadows");
    };
    assert_eq!(
        copy.read(t3dd_settings::FieldIndex(1)),
        SettingValue::Unsigned(3)
    );
    // The last list reached both worlds.
    for world in &worlds {
        let Some(kit) = world.get(&crate::kit::KIT_SET) else {
            panic!("a copy of the kit");
        };
        assert_eq!(
            kit.read(t3dd_settings::FieldIndex(3)),
            SettingValue::List(Box::new([
                SettingValue::Unsigned(8),
                SettingValue::Unsigned(9)
            ]))
        );
    }
}

/// Four lists the session may pose, beside the steps of the kit: five lists of the session.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "trail.settings", version = 1, default)]
#[settings(domain = "trail", group = none)]
pub struct TrailSettings {
    /// The first marks.
    #[reflect(range(0..=9), unit = "none")]
    #[setting(default = SettingList::new(), machine = none, origin = "reasoning: a test",
              sources = "project, session", writer = player)]
    pub first: SettingList<u32>,
    /// The second marks.
    #[reflect(range(0..=9), unit = "none")]
    #[setting(default = SettingList::new(), machine = none, origin = "reasoning: a test",
              sources = "project, session", writer = player)]
    pub second: SettingList<u32>,
    /// The third marks.
    #[reflect(range(0..=9), unit = "none")]
    #[setting(default = SettingList::new(), machine = none, origin = "reasoning: a test",
              sources = "project, session", writer = player)]
    pub third: SettingList<u32>,
    /// The last marks.
    #[reflect(range(0..=9), unit = "none")]
    #[setting(default = SettingList::new(), machine = none, origin = "reasoning: a test",
              sources = "project, session", writer = player)]
    pub last: SettingList<u32>,
}

#[test]
fn a_session_import_of_a_list_allocates_nothing_in_the_task() {
    // Two files of the session imported by turns, as `setting.import {path}` swaps them in, each
    // prepared off the frame against the one before: four lists, the same each time. Each swap
    // moves the path of its file, prepared with the source, into the table of the files of the
    // lists of the session; the path it replaces leaves with the source, freed off the frame.
    // Then a fifth list comes, empty (its resolution copies nothing): its path takes a place the
    // freeze reserved, past the four a table grown on demand would hold. The first rounds make
    // the buffers; in the later ones the task allocates and frees nothing.
    let mut start = builder(HostProfile::Development);
    if let Err(error) = start.add_set(ModuleName("trail"), TrailSettings::DECL) {
        panic!("the trail is declared: {error}");
    }
    let probe = start.decl_index().clone();
    let mut registry = freeze(start);
    let marks = |mark: u64| SettingValue::List(Box::new([SettingValue::Unsigned(mark)]));
    // A gain beside the four lists: the buffers of a swap, one place per entry, are made for
    // more entries than four.
    let first_entries = [
        ("kit.steps", marks(1)),
        ("trail.first", marks(2)),
        ("trail.second", marks(3)),
        ("trail.third", marks(4)),
        ("kit.gain", SettingValue::Vector([0.5, 1.0, 1.0, 1.0])),
    ];
    let mut with_last = first_entries.to_vec();
    with_last.push(("trail.last", SettingValue::List(Box::new([]))));
    let imports = ["imports/first.json", "imports/second.json"];
    let mut held = SourceSnapshot::default();
    let mut batch = SettingsBatch::new();
    let mut out = VersionOut::new();
    for round in 0..16_u64 {
        let values = if round < 12 {
            &first_entries[..]
        } else {
            &with_last[..]
        };
        let path = imports[usize::from(round % 2 == 1)];
        let prepared = prepare_source(&held, file(&probe, FileLayer::Session, path, values));
        held.clone_from(&prepared.snapshot);
        batch.push(round, SettingsEntry::SwapSource(Box::new(prepared)));
        let mut version = None;
        let task = allocation_counter::measure(|| {
            version = registry.apply_batch(&mut batch, &mut out);
        });
        if let Some(version) = version {
            batch.give_back_version(version);
        }
        assert_eq!(out.replies.len(), 1);
        assert!(all_done(&out), "{:?}", out.replies);
        out.free_released();
        if round >= 4 {
            assert_eq!(
                (task.count_total, task.count_current),
                (0, 0),
                "round {round}: an import of lists allocates and frees nothing in the task"
            );
        }
    }
    assert_eq!(
        registry.effective(key(&probe, "trail.third"), Address::Common),
        Some(&marks(4))
    );
}

#[test]
fn nothing_changes_nothing_is_done() {
    let mut registry = freeze(builder(HostProfile::Development));
    registry.track_born(TrackId::MAIN, None, None);
    let mut batch = SettingsBatch::new();
    let mut out = VersionOut::new();
    for _ in 0..3 {
        let count = allocations_of!(|| {
            assert!(registry.apply_batch(&mut batch, &mut out).is_none());
        });
        assert_eq!(count, 0);
        assert!(out.replies.is_empty() && out.events.is_empty() && out.changed_sets.is_empty());
    }
}

/// A label of each world that a check refuses for one word: a text in a set with a check.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "label.settings", version = 1, default)]
#[settings(domain = "label", group = none, check = label_valid)]
pub struct LabelSettings {
    /// The label of each world.
    #[reflect(length(1..=64))]
    #[setting(default = String::from("kept"), machine = none, origin = "reasoning: a test",
              scope = track, sources = "project, scene, session", writer = player)]
    pub text: String,
}

/// The word the check of the label refuses.
const REFUSED_LABEL: &str = "refused";

/// The label is never the word refused; read in place, as a check reads a text, without a copy.
fn label_valid(set: &dyn SettingSetValue) -> Result<(), CombinationError> {
    match t3dd_reflect::value_as::<LabelSettings>(set) {
        Some(label) if label.text.as_str() == REFUSED_LABEL => Err(CombinationError {
            settings: &["label.text"],
            reason: "the label is not the word refused",
        }),
        _ => Ok(()),
    }
}

#[test]
fn a_dry_run_of_a_text_copies_only_what_it_resolves_and_frees_nothing_in_the_task() {
    // A dry run of a text of each world written in common, in a pass, that the check of its set
    // refuses in common, and one it admits, judged in common and then in a world born, by its
    // own resolution there. Each copies only what it resolves: the value it would read back, and
    // the one of the world; the check takes the value tried and gives it back, never copies
    // it. Neither frees anything in the task: what they copy leaves with the values released,
    // freed off the frame (`001-socle-du-moteur-et-reglages/197-reglages-decision-019-je-veux-pas-de-valeurs-en-dur.md`, points 57 (a) and 58 (d)).
    let mut start = builder(HostProfile::Development);
    if let Err(error) = start.add_set(ModuleName("label"), LabelSettings::DECL) {
        panic!("the label is declared: {error}");
    }
    let mut registry = freeze(start);
    let born = registry.track_born(TrackId::MAIN, Some(name_key("main")), None);
    assert!(born.refused().is_empty(), "{:?}", born.refused());
    let mut batch = SettingsBatch::new();
    let mut out = VersionOut::new();
    // What the task allocates and frees for a dry run of `text`, and whether it is refused.
    let mut counted = |round: u64, text: &str| {
        batch.push(
            round,
            SettingsEntry::Write(WriteRequest {
                target: SettingTarget::Ref(LabelSettings::TEXT, Address::Common),
                value: EntryValue::Value(SettingValue::Text(Box::from(text))),
                source: Source::Session,
                dry_run: true,
            }),
        );
        let task = allocation_counter::measure(|| {
            registry.apply_batch(&mut batch, &mut out);
        });
        let refused = match &out.replies[..] {
            [
                t3dd_settings::SettingsReply {
                    outcome: t3dd_settings::ReplyOutcome::Written(outcome),
                    ..
                },
            ] => outcome.is_err(),
            other => panic!("one dry run: {other:?}"),
        };
        out.free_released();
        let freed = frees_counted(task.count_total, task.count_current);
        (task.count_total, freed, refused)
    };
    // The first rounds make the buffers; the later ones reuse them.
    for round in 0..4 {
        let admitted = counted(round, "fine");
        let refused = counted(round, REFUSED_LABEL);
        assert_eq!((admitted.2, refused.2), (false, true));
        if round > 1 {
            assert_eq!(
                (admitted.0, refused.0),
                (2, 1),
                "round {round}: a dry run of a text copies its resolution in common, and in the \
                 world when it gets there, nothing else"
            );
            assert_eq!(
                (admitted.1, refused.1),
                (0, 0),
                "round {round}: a dry run of a text, admitted or refused, frees nothing in the task"
            );
        }
    }
}

/// A count whose rule gives a text, of another kind, when its switch is on: a fault of the
/// rule, whose value the registry refuses for the declared default.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "odd.settings", version = 1, default)]
#[settings(domain = "odd", group = none)]
pub struct OddSettings {
    /// The switch the rule reads.
    #[setting(default = false, machine = none, origin = "reasoning: a test",
              sources = "project, session", writer = player)]
    pub flip: bool,
    /// The count its rule derives.
    #[reflect(range(0..=64), unit = "none")]
    #[setting(default = derived(odd_count, reads = ["odd.flip"]), origin = "reasoning: a test",
              sources = "project, session", writer = player)]
    pub count: u32,
}

/// One when the switch is off; a text, of another kind, when it is on.
fn odd_count(view: &t3dd_settings::FactView<'_>) -> SettingValue {
    match view.setting("odd.flip") {
        Some(SettingValue::Bool(true)) => SettingValue::Text(Box::from("odd")),
        _ => SettingValue::Unsigned(1),
    }
}

#[test]
fn a_rule_of_another_kind_frees_nothing_in_the_task() {
    // Each round turns the switch, so the task derives the count again; on, its rule gives a
    // text the registry refuses for the declared default: the text leaves with the values
    // released, freed off the frame, never in the task.
    let mut start = builder(HostProfile::Development);
    if let Err(error) = start.add_set(ModuleName("odd"), OddSettings::DECL) {
        panic!("the set is declared: {error}");
    }
    let mut registry = freeze(start);
    let mut batch = SettingsBatch::new();
    let mut out = VersionOut::new();
    // The first rounds make the buffers; the later ones reuse them.
    for round in 0..6 {
        batch.push(
            round,
            session_write(
                OddSettings::FLIP,
                Address::Common,
                SettingValue::Bool(round % 2 == 0),
            ),
        );
        let task = allocation_counter::measure(|| {
            registry.apply_batch(&mut batch, &mut out);
        });
        out.free_released();
        if round > 2 {
            let freed = frees_counted(task.count_total, task.count_current);
            assert_eq!(freed, 0, "round {round}: nothing freed in the task");
        }
    }
}
