//! C-2: the settings task allocates nothing for scalar writes in a steady state, and a world
//! applies its buffer at step 1c without allocating, a changed list included, with fake
//! worlds.

use t3dd_base::{HostProfile, TrackId};
use t3dd_settings::{
    Address, EntryValue, PublishTarget, PublishedCopies, SettingRef, SettingTarget, SettingValue,
    SettingsBatch, SettingsEntry, SettingsPublisher, Source, VersionOut, WriteRequest,
};

use crate::sets::{SHADOW_SET, THROTTLE_SET, key as name_key};
use crate::{builder, freeze};

/// A write of the session by constant: no name to read, no text.
fn scalar_write(reference: SettingRef, address: Address, value: SettingValue) -> SettingsEntry {
    SettingsEntry::Write(WriteRequest {
        target: SettingTarget::Ref(reference, address),
        value: EntryValue::Value(value),
        source: Source::Session,
        dry_run: false,
    })
}

#[test]
fn settings_task_allocates_nothing_in_steady_state() {
    let mut registry = freeze(builder(HostProfile::Development));
    let tracks = [TrackId::from_raw(0), TrackId::from_raw(1)];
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
    let steps = SettingRef {
        set: &crate::kit::KIT_SET,
        field: t3dd_settings::FieldIndex(3),
    };
    let preview = Address::Track(t3dd_settings::TrackName::Named(name_key("preview")));
    let mut batch = SettingsBatch::new();
    let mut out = VersionOut::new();
    // One round: three scalar writes, and every other round a list per world, the version
    // applied by each world, its buffers given back. The first rounds make the buffers; the
    // later ones reuse them. The task checks and resolves the list, which copies it; step 1c
    // moves it into each world without conversion.
    let mut round = |step: u64, batch: &mut SettingsBatch, out: &mut VersionOut, measured: bool| {
        let parity = step % 2;
        batch.push(
            step,
            scalar_write(
                softness,
                Address::Common,
                SettingValue::Float(0.25 + 0.25 * parity as f64),
            ),
        );
        batch.push(
            step,
            scalar_write(cascades, preview, SettingValue::Unsigned(2 + parity)),
        );
        batch.push(
            step,
            scalar_write(workers, Address::Common, SettingValue::Unsigned(3 + parity)),
        );
        let list = parity == 1;
        if list {
            let items = [
                SettingValue::Unsigned(step % 8 + 1),
                SettingValue::Unsigned(9),
            ];
            batch.push(
                step,
                scalar_write(steps, Address::Common, SettingValue::List(Box::new(items))),
            );
        }
        let mut version = None;
        let task = allocation_counter::measure(|| {
            version = registry.apply_batch(batch, out);
        })
        .count_total;
        let step_1c = allocation_counter::measure(|| {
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
        })
        .count_total;
        if measured {
            if !list {
                assert_eq!(
                    task, 0,
                    "round {step}: the task allocates nothing for scalars"
                );
            }
            assert_eq!(
                step_1c, 0,
                "round {step}: step 1c allocates nothing, a list included"
            );
        }
        assert_eq!(out.replies.len(), 3 + usize::from(list));
        // The former lists the worlds gave back are freed off the frame, by the service batch.
        out.released_values.clear();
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

#[test]
fn nothing_changes_nothing_is_done() {
    let mut registry = freeze(builder(HostProfile::Development));
    registry.track_born(TrackId::from_raw(0), None, None);
    let mut batch = SettingsBatch::new();
    let mut out = VersionOut::new();
    for _ in 0..3 {
        let count = allocation_counter::measure(|| {
            assert!(registry.apply_batch(&mut batch, &mut out).is_none());
        })
        .count_total;
        assert_eq!(count, 0);
        assert!(out.replies.is_empty() && out.events.is_empty() && out.changed_sets.is_empty());
    }
}
