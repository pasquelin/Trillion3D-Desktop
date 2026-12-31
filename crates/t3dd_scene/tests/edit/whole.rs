//! The edits of the document as a whole (`004-identites-compositions-et-documents.md` A29.26): its header (an
//! inclusion, a scene setting), new identities for the whole document or for one occurrence
//! of an identity held twice, and the coming back to the content of its file. Each is one
//! step: its undo gives the bytes of before back, its redo those of after.

use core::cell::RefCell;

use t3dd_base::test_support::Outcome;
use t3dd_base::{HasErrorCode, StableId};
use t3dd_command::StepGroup;
use t3dd_scene::document::{
    DocumentError, DocumentKey, HeadReplaced, KeysReplaced, codes as document_codes,
};
use t3dd_scene::edit::{ChangeKind, Edit, IdentityScope, codes};
use t3dd_scene::migrate::MigrationRegistry;

use super::written::written;
use super::{BOUNDS, Bench, CRATE, CRATE_2, FLOOR, LAMP, ROOM, move_to, types};
use t3dd_scene::test_support::open_document;

/// Applies `edit`, then checks that its undo gives `before` back and its redo the bytes it
/// made; those bytes.
fn undone_and_redone(bench: &mut Bench, edit: &Edit<'_>) -> Outcome<String> {
    let before = bench.text()?;
    assert!(bench.call(edit, StepGroup::Call)?, "one step");
    let after = bench.text()?;
    assert_ne!(after, before);
    bench.undo()?;
    assert_eq!(bench.text()?, before, "undo gives the bytes of before back");
    bench.redo()?;
    assert_eq!(bench.text()?, after, "redo gives the bytes of after back");
    Ok(after)
}

#[test]
fn header_edits_undo_and_redo() -> Outcome {
    let mut bench = Bench::standard()?;
    let terrain = DocumentKey(StableId::from_parts(0x77aa_00bb_11cc_22dd, 3));
    let include = Edit::SetInclude {
        document: terrain,
        hint: Some("scenes/terrain.scene.toml"),
        present: true,
    };
    let written = undone_and_redone(&mut bench, &include)?;
    assert!(written.contains(
        "[[include]]\ndocument = \"77aa00bb11cc22dd-0000000000000003\"\npath = \"scenes/terrain.scene.toml\"\n"
    ));
    assert!(
        !bench.call(&include, StepGroup::Call)?,
        "already included: no step"
    );
    let removal = Edit::SetInclude {
        document: terrain,
        hint: None,
        present: false,
    };
    let written = undone_and_redone(&mut bench, &removal)?;
    assert!(!written.contains("[[include]]"));

    // A setting added, replaced, then taken away with its table.
    let rate = "frame.sim.rate_hz";
    let added = undone_and_redone(
        &mut bench,
        &Edit::SetSetting {
            name: rate,
            value: Some("60"),
        },
    )?;
    assert!(added.contains("[settings.values]\n\"frame.sim.rate_hz\" = 60\n"));
    let replaced = undone_and_redone(
        &mut bench,
        &Edit::SetSetting {
            name: rate,
            value: Some("120"),
        },
    )?;
    assert!(replaced.contains("\"frame.sim.rate_hz\" = 120\n"));
    assert_eq!(bench.edited()?.document().scene_setting(rate), Some("120"));
    let cleared = undone_and_redone(
        &mut bench,
        &Edit::SetSetting {
            name: rate,
            value: None,
        },
    )?;
    assert!(!cleared.contains("settings"));

    // A document that would include itself.
    let key = bench
        .edited()?
        .document()
        .key()
        .ok_or("the room is named")?;
    let (edited, ids, changes) = bench.edited_with_ids()?;
    let refused = edited.apply(
        &Edit::SetInclude {
            document: key,
            hint: None,
            present: true,
        },
        "scene.test",
        None,
        ids,
        changes,
    );
    let Err(error) = refused else {
        return Err("a document does not include itself".into());
    };
    assert_eq!(error.code(), t3dd_scene::compose::codes::COMPOSITION_CYCLE);
    Ok(())
}

#[test]
fn new_identities_for_the_whole_document_undo_and_redo() -> Outcome {
    let mut bench = Bench::standard()?;
    let edit = Edit::SetIdentity {
        scope: IdentityScope::Document,
    };
    let (edited, _, changes) = bench.edited_with_ids()?;
    edited.plan(&edit, changes)?;
    assert_eq!(changes.count(ChangeKind::IdentitySet), 1);
    assert_eq!(
        changes.changes().first().map(|change| change.objects),
        Some(5),
        "four objects and the document"
    );
    let key = bench.edited()?.document().key();
    let written = undone_and_redone(&mut bench, &edit)?;
    let document = bench.edited()?.document();
    assert_ne!(document.key(), key, "the document is named again");
    for old in [FLOOR, CRATE, CRATE_2, LAMP] {
        assert!(document.find(old).is_none(), "{old} named again");
        assert!(!written.contains(&old.to_string()));
    }
    assert_eq!(document.len(), 4);
    // The parent of each crate follows the floor.
    let floor = document
        .children(None)
        .find(|&slot| document.name(slot) == Some("Floor"))
        .ok_or("the floor")?;
    assert_eq!(document.children(Some(floor)).count(), 2);
    Ok(())
}

#[test]
fn an_identity_given_twice_is_refused() -> Outcome {
    let types = types()?;
    let (mut document, _) = open_document(ROOM, &types, &MigrationRegistry::new())?;
    let before = super::written::written(&document)?;
    let twice = StableId::from_parts(0x1f2c_4a1b_7e3d_5f60, 0x99);
    let refused = document.reidentify(
        &[(FLOOR, twice), (CRATE, twice)],
        None,
        &mut KeysReplaced::default(),
        &mut HeadReplaced::default(),
    );
    assert!(matches!(refused, Err(DocumentError::IdTaken(id)) if id == twice));
    assert_eq!(
        super::written::written(&document)?,
        before,
        "nothing changed"
    );
    Ok(())
}

/// A document holding an identity twice, as a text copied by hand leaves it.
const TWINS: &str = r#"format = "t3dd.scene.v1"
id = "1f2e000000000000-0000000000000001"

[[object]]
id = "1f2e000000000000-0000000000000010"
name = "Twin"
order = "a0"

[[object]]
id = "1f2e000000000000-0000000000000010"
name = "Twin copy"
order = "a1"

[[object]]
id = "1f2e000000000000-0000000000000020"
name = "Alone"
order = "a2"
"#;

const TWIN: StableId = StableId::from_parts(0x1f2e_0000_0000_0000, 0x10);

#[test]
fn an_occurrence_of_an_identity_held_twice_undoes_and_redoes() -> Outcome {
    let types = std::sync::Arc::new(types()?);
    let (document, _) = open_document(TWINS, &types, &MigrationRegistry::new())?;
    let mut bench = Bench::of(document, types, super::BOUNDS)?;
    assert_eq!(bench.edited()?.document().occurrences(TWIN), 2);
    let rename = Edit::Rename {
        object: TWIN,
        name: Some("Renamed"),
    };
    let (edited, ids, changes) = bench.edited_with_ids()?;
    let Err(error) = edited.apply(&rename, "scene.test", None, ids, changes) else {
        return Err("an identity held twice is read only".into());
    };
    assert_eq!(error.code(), document_codes::READ_ONLY);

    // No third occurrence.
    let (edited, ids, changes) = bench.edited_with_ids()?;
    let third = Edit::SetIdentity {
        scope: IdentityScope::Occurrence {
            object: TWIN,
            occurrence: 3,
        },
    };
    let Err(error) = edited.apply(&third, "scene.test", None, ids, changes) else {
        return Err("no third occurrence".into());
    };
    assert_eq!(error.code(), codes::OBJECT_NOT_FOUND);

    let second = Edit::SetIdentity {
        scope: IdentityScope::Occurrence {
            object: TWIN,
            occurrence: 2,
        },
    };
    undone_and_redone(&mut bench, &second)?;
    let document = bench.edited()?.document();
    assert_eq!(document.occurrences(TWIN), 1);
    assert_eq!(document.len(), 3);
    let first = document.find(TWIN).ok_or("the first twin")?;
    assert_eq!(
        document.name(first),
        Some("Twin"),
        "the first keeps the identity"
    );
    assert!(
        bench.call(&rename, StepGroup::Call)?,
        "both can change again"
    );
    bench.undo()?;
    bench.undo()?;
    assert_eq!(bench.edited()?.document().occurrences(TWIN), 2);
    let (edited, ids, changes) = bench.edited_with_ids()?;
    assert!(
        edited
            .apply(&rename, "scene.test", None, ids, changes)
            .is_err(),
        "read only again once undone"
    );
    Ok(())
}

#[test]
fn coming_back_to_the_file_undoes_and_redoes() -> Outcome {
    let mut bench = Bench::standard()?;
    let key = bench.placement_key()?;
    let position = [1.0, 2.0, 3.0];
    let made = StableId::from_parts(0x1f2c_4a1b_7e3d_5f60, 0x40);
    let new = [t3dd_scene::edit::NewObject {
        id: made,
        name: Some("Made"),
        components: &[],
    }];
    let edits = [
        move_to(CRATE, &position, key)?,
        Edit::Rename {
            object: CRATE_2,
            name: Some("Renamed"),
        },
        Edit::Move {
            object: CRATE_2,
            parent: None,
            after: Some(FLOOR),
        },
        Edit::DestroyObject { object: FLOOR },
        Edit::CreateObjects {
            parent: None,
            after: None,
            objects: &new,
        },
        Edit::SetSetting {
            name: "frame.sim.rate_hz",
            value: Some("60"),
        },
    ];
    for edit in &edits {
        assert!(bench.call(edit, StepGroup::Call)?);
    }
    let edited = bench.text()?;
    // The file holds a block outside any object and a comment that ends it, the document none.
    let file_text =
        format!("{ROOM}\n[[object]]\nid = \"not an identity\"\nname = \"Lost\"\n\n# The end.\n");
    let saved = written(&open_document(&file_text, &bench.types, &MigrationRegistry::new())?.0)?;
    assert!(saved.contains("not an identity") && saved.contains("# The end."));
    let file = RefCell::new(open_document(&file_text, &bench.types, &MigrationRegistry::new())?.0);
    let revert = Edit::RevertTo { file: &file };
    let (document, _, changes) = bench.edited_with_ids()?;
    document.plan(&revert, changes)?;
    assert_eq!(
        changes.count(ChangeKind::HeadSet),
        2,
        "the setting, and the blocks outside any object"
    );
    assert!(
        changes.count(ChangeKind::ObjectRemoved) >= 1,
        "what was made goes"
    );
    assert!(
        changes.count(ChangeKind::ObjectCreated) >= 1,
        "the floor comes back"
    );
    assert!(bench.call(&revert, StepGroup::Call)?, "one step");
    assert_eq!(
        bench.text()?,
        saved,
        "the document writes what its file holds"
    );
    for _ in 0..4 {
        bench.undo()?;
        assert_eq!(bench.text()?, edited, "undo gives the edits back");
        bench.redo()?;
        assert_eq!(bench.text()?, saved, "redo comes back to the file again");
    }
    // Nothing differs any more: no step.
    let again = RefCell::new(open_document(&file_text, &bench.types, &MigrationRegistry::new())?.0);
    assert!(!bench.call(&Edit::RevertTo { file: &again }, StepGroup::Call)?);
    Ok(())
}

#[test]
fn new_identities_follow_a_reference_of_a_value_and_the_target_of_a_track() -> Outcome {
    // The second crate points at the first; the floor has a track of the first's mass.
    let crate_id = CRATE.to_string();
    let text = ROOM
        .replacen(
            "[object.\"test.crate@2\"]\nlabel = \"New crate\"",
            &format!(
                "[object.\"test.pointer@1\"]\ntarget = \"{crate_id}\"\n\n[object.\"test.crate@2\"]\nlabel = \"New crate\""
            ),
            1,
        )
        .replacen(
            "scale = [20.0, 1.0, 20.0]\n",
            &format!(
                "scale = [20.0, 1.0, 20.0]\n\n[[object.track]]\ntarget = \"{crate_id}\"\ncomponent = \"test.crate@2\"\nfield = \"mass\"\ncurve = {{ kind = \"linear\", rate = \"30000/1001\", keys = [{{ t = 0, v = 0.0 }}, {{ t = 1001, v = 1.0 }}] }}\n"
            ),
            1,
        );
    let types = std::sync::Arc::new(types()?);
    let (document, _) = open_document(&text, &types, &MigrationRegistry::new())?;
    let mut bench = Bench::of(document, types, BOUNDS)?;
    let before = bench.text()?;
    assert_eq!(
        before.matches(&format!("target = \"{crate_id}\"")).count(),
        2
    );
    let edit = Edit::SetIdentity {
        scope: IdentityScope::Document,
    };
    let written = undone_and_redone(&mut bench, &edit)?;
    let document = bench.edited()?.document();
    let renamed = document
        .children(document.children(None).next())
        .find(|&slot| document.name(slot) == Some("Crate"))
        .and_then(|slot| document.id(slot))
        .ok_or("the first crate")?;
    assert!(!written.contains(&crate_id), "{written}");
    assert_eq!(
        written.matches(&format!("target = \"{renamed}\"")).count(),
        2,
        "{written}"
    );
    Ok(())
}
