//! The edits that must leave no trace when they change nothing, and whose undo gives back
//! exactly what was: an edit without effect makes no step and keeps the revision, a refusal
//! keeps it too, a move among tied siblings comes back, a rename inside a gesture keeps its
//! old name, and the bounds of the history see what a step holds.

use std::sync::Arc;

use t3dd_base::test_support::Outcome;
use t3dd_command::{DocumentAccess, GestureId, StepGroup};
use t3dd_scene::edit::Edit;
use t3dd_scene::migrate::MigrationRegistry;

use super::{BOUNDS, Bench, CRATE, CRATE_2, Crate, FLOOR, LAMP, MASS, ROOM, field, types};
use t3dd_scene::test_support::open_document;

/// The room with `from` written `to`, open for edition.
fn room_with(from: &str, to: &str) -> Outcome<Bench> {
    assert!(ROOM.contains(from), "{from}");
    let types = Arc::new(types()?);
    let text = ROOM.replacen(from, to, 1);
    let (document, _) = open_document(&text, &types, &MigrationRegistry::new())?;
    Bench::of(document, types, BOUNDS)
}

/// The revision of the document.
fn revision(bench: &mut Bench) -> Outcome<u64> {
    Ok(bench.edited()?.revision().0)
}

#[test]
fn a_field_without_effect_is_bit_for_bit() -> Outcome {
    let mut bench = Bench::standard()?;
    let key = bench.placement_key()?;
    // `-0.0` is not `0.0`: the floor at the origin takes it, a step.
    let negative = Edit::SetField {
        object: FLOOR,
        component: key,
        field: field(0)?,
        value: &[-0.0_f64, 0.0, 0.0],
    };
    assert!(bench.call(&negative, StepGroup::Call)?);
    // Written again, the same bits: no step.
    let at = revision(&mut bench)?;
    assert!(!bench.call(&negative, StepGroup::Call)?);
    let crate_key = bench.types.key_of::<Crate>().ok_or("a type")?;
    // The mass the crate has.
    let same = Edit::SetField {
        object: CRATE_2,
        component: crate_key,
        field: field(MASS)?,
        value: &0.5_f32,
    };
    assert!(!bench.call(&same, StepGroup::Call)?);
    assert_eq!(
        revision(&mut bench)?,
        at,
        "nothing changed: the revision stays"
    );
    Ok(())
}

#[test]
fn edits_that_change_nothing_make_no_step() -> Outcome {
    let mut bench = Bench::standard()?;
    let at = revision(&mut bench)?;
    let nothing = [
        Edit::CreateObjects {
            parent: None,
            after: None,
            objects: &[],
        },
        Edit::CopyObjects {
            sources: &[],
            parent: None,
            after: None,
        },
        // Right after itself: where it is.
        Edit::Move {
            object: CRATE_2,
            parent: Some(FLOOR),
            after: Some(CRATE_2),
        },
        // Where it is already.
        Edit::Move {
            object: CRATE_2,
            parent: Some(FLOOR),
            after: Some(CRATE),
        },
        Edit::Rename {
            object: LAMP,
            name: Some("Lamp"),
        },
    ];
    for edit in &nothing {
        assert!(!bench.call(edit, StepGroup::Call)?);
    }
    assert!(bench.history.is_clean(bench.id));
    assert_eq!(revision(&mut bench)?, at);
    Ok(())
}

#[test]
fn a_refusal_after_the_plan_keeps_the_revision() -> Outcome {
    let mut bench = Bench::standard()?;
    let crate_key = bench.types.key_of::<Crate>().ok_or("a type")?;
    let at = revision(&mut bench)?;
    // A text where a mass lies: the plan passes (a scalar place), the write refuses.
    let refused = Edit::SetField {
        object: CRATE,
        component: crate_key,
        field: field(MASS)?,
        value: &String::from("heavy"),
    };
    assert!(bench.call(&refused, StepGroup::Call).is_err());
    assert_eq!(revision(&mut bench)?, at);
    Ok(())
}

#[test]
fn a_move_among_tied_siblings_comes_back() -> Outcome {
    // Three children of the floor of one key, in the order of their identities; the lamp
    // between the two crates renews their keys.
    let mut bench = room_with(r#"order = "a0V""#, r#"order = "a1""#)?;
    let text = bench.text()?.replacen(
        "name = \"Lamp\"\norder = \"a1\"",
        "name = \"Lamp\"\nparent = \"1f2c4a1b7e3d5f60-0000000000000007\"\norder = \"a1\"",
        1,
    );
    let types = bench.types.clone();
    let (document, _) = open_document(&text, &types, &MigrationRegistry::new())?;
    let mut bench = Bench::of(document, types, BOUNDS)?;
    let before = bench.text()?;
    let between = Edit::Move {
        object: LAMP,
        parent: Some(FLOOR),
        after: Some(CRATE),
    };
    assert!(bench.call(&between, StepGroup::Call)?);
    let after = bench.text()?;
    assert_ne!(after, before);
    bench.undo()?;
    assert_eq!(bench.text()?, before, "the keys and the place of before");
    bench.redo()?;
    assert_eq!(bench.text()?, after);
    Ok(())
}

#[test]
fn a_move_from_a_key_the_edits_would_not_write_comes_back() -> Outcome {
    // The lamp's key, from its file, lies outside the digits a new key takes.
    let mut bench = room_with(
        "name = \"Lamp\"\norder = \"a1\"",
        "name = \"Lamp\"\norder = \"a1-x\"",
    )?;
    let before = bench.text()?;
    let under = Edit::Move {
        object: LAMP,
        parent: Some(FLOOR),
        after: None,
    };
    assert!(bench.call(&under, StepGroup::Call)?);
    let after = bench.text()?;
    bench.undo()?;
    assert_eq!(
        bench.text()?,
        before,
        "its key of before, as the file wrote it"
    );
    bench.redo()?;
    assert_eq!(bench.text()?, after);
    Ok(())
}

#[test]
fn a_rename_inside_a_gesture_keeps_its_old_name() -> Outcome {
    let mut bench = Bench::standard()?;
    let before = bench.text()?;
    let gesture = StepGroup::Gesture(GestureId(7));
    let moved = Edit::Move {
        object: LAMP,
        parent: Some(FLOOR),
        after: None,
    };
    assert!(bench.call(&moved, gesture)?);
    let renamed = Edit::Rename {
        object: LAMP,
        name: Some("Light"),
    };
    assert!(bench.call(&renamed, gesture)?);
    bench.undo()?;
    if bench.text()? != before {
        // The rename is a step of its own: the move under it.
        bench.undo()?;
    }
    assert_eq!(bench.text()?, before, "the old name comes back");
    Ok(())
}

#[test]
fn the_history_counts_what_a_step_holds() -> Outcome {
    const LONG: usize = 64 << 10;
    let label = "x".repeat(LONG);
    let mut bench = room_with(r#"label = "Old crate""#, &format!(r#"label = "{label}""#))?;
    let start = bench.history.bytes(bench.id);
    // The floor goes, with the crate and its long label: the step holds it.
    assert!(bench.call(&Edit::DestroyObject { object: FLOOR }, StepGroup::Call)?);
    let removed = bench.history.bytes(bench.id) - start;
    assert!(
        removed >= LONG as u64,
        "{removed} bytes for a label of {LONG}"
    );
    Ok(())
}

#[test]
fn a_move_after_itself_under_another_parent_is_refused() -> Outcome {
    let mut bench = Bench::standard()?;
    let at = revision(&mut bench)?;
    // Right after itself, under its own parent: where it is, no step.
    let stays = Edit::Move {
        object: LAMP,
        parent: None,
        after: Some(LAMP),
    };
    assert!(!bench.call(&stays, StepGroup::Call)?);
    // Under the floor, after itself: it is no child of the floor, refused.
    let elsewhere = Edit::Move {
        object: LAMP,
        parent: Some(FLOOR),
        after: Some(LAMP),
    };
    assert!(bench.call(&elsewhere, StepGroup::Call).is_err());
    assert_eq!(revision(&mut bench)?, at);
    Ok(())
}
