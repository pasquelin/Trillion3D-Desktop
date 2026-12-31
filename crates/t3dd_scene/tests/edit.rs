//! The tests of the edits and of their undo (docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/006-editions-annulation-et-reglages-de-scene.md §3.14, §3.15, §12, the group
//! « annulation et clients »; lot scene-L5): an edit undone gives the bytes of before back, and
//! redone those of after; two calls are two steps; a gesture is one step and allocates
//! nothing; a new step of a field allocates its box only; the bound of the history is said; a
//! block kept read only refuses its edits; a conditional call checks its revisions; any
//! sequence of edits undone gives the document back (a property, on drawn sequences).

#![cfg(feature = "engine")]

#[path = "common/placement.rs"]
mod placement;
#[path = "common/prepared.rs"]
mod prepared;
#[path = "common/written.rs"]
mod written;

#[path = "edit/faithful.rs"]
mod faithful;
#[path = "edit/track.rs"]
mod track;
#[path = "edit/whole.rs"]
mod whole;

use std::num::NonZeroU32;
use std::sync::Arc;

use t3dd_base::test_support::{Outcome, allocations_of};
use t3dd_base::{FieldPath, HasErrorCode, IdSource, RawHandle, SessionSeed, StableId};
use t3dd_command::{
    Author, DocumentAccess, DocumentId, EditExpectations, GestureId, HistoryBounds, HistoryStore,
    InvocationId, OpenDocuments, StepGroup, StepScope, StepSink, UndoCall, UndoRequest,
};
use t3dd_ecs::test_support::types_of;
use t3dd_ecs::{Component, ComponentDecl, ComponentSet, EcsError, FrozenTypes, Role};
use t3dd_scene::document::{
    Document, DocumentKey, InstanceLink, OverrideAddress, OverrideEdit, codes as document_codes,
};
use t3dd_scene::edit::{
    Applied, ChangeKind, ChangeSet, Edit, EditedDocument, LeavingBlock, NewObject, WorldValue,
    codes,
};
use t3dd_scene::format::KeptReason;
use t3dd_scene::settings::SceneEditSettings;

use t3dd_scene::migrate::MigrationRegistry;

use placement::Placement;
use t3dd_scene::test_support::open_document;
use written::written;

/// A floor and two crates under it, and a lamp whose block is newer than the code.
const ROOM: &str = r#"format = "t3dd.scene.v1"
id = "1f2c4a1b7e3d5f60-0000000000000001"

[[object]]
id = "1f2c4a1b7e3d5f60-0000000000000007"
name = "Floor"
order = "a0"

[object."test.placement@1"]
position = [0.0, 0.0, 0.0]
rotation = [0.0, 0.0, 0.0, 1.0]
scale = [20.0, 1.0, 20.0]

[[object]]
id = "1f2c4a1b7e3d5f60-000000000000002a"
name = "Crate"
parent = "1f2c4a1b7e3d5f60-0000000000000007"
order = "a0V"

[object."test.crate@2"]
label = "Old crate"
mass = 2.0

[object."test.placement@1"]
position = [12.5, 0.0, -3.25]
rotation = [0.0, 0.0, 0.0, 1.0]
scale = [1.0, 1.0, 1.0]

[[object]]
id = "1f2c4a1b7e3d5f60-000000000000002b"
name = "Crate 2"
parent = "1f2c4a1b7e3d5f60-0000000000000007"
order = "a1"

[object."test.crate@2"]
label = "New crate"
mass = 0.5

[object."test.placement@1"]
position = [-4.0, 0.0, 8.0]
rotation = [0.0, 0.0, 0.0, 1.0]
scale = [1.0, 1.0, 1.0]

[[object]]
id = "1f2c4a1b7e3d5f60-000000000000002c"
name = "Lamp"
order = "a1"

[object."test.lamp@99"]
power = 5.0
"#;

/// A crate.
#[derive(Clone, Debug, PartialEq, Default, t3dd_reflect::Reflect)]
#[reflect(name = "test.crate", version = 2)]
struct Crate {
    label: String,
    mass: f32,
}

/// A lamp, at version 3: the file holds a block of version 99, kept read only.
#[derive(Clone, Debug, PartialEq, Default, t3dd_reflect::Reflect)]
#[reflect(name = "test.lamp", version = 3)]
struct Lamp {
    power: f32,
}

/// A value that names another object.
#[derive(Clone, Debug, PartialEq, Default, t3dd_reflect::Reflect)]
#[reflect(name = "test.pointer")]
struct Pointer {
    target: Option<RawHandle>,
}

impl Component for Pointer {
    const DECL: &'static ComponentDecl =
        &ComponentDecl::of_cloneable::<Pointer>().with_role(Role::Authored);
}

impl Component for Crate {
    const DECL: &'static ComponentDecl =
        &ComponentDecl::of_cloneable::<Crate>().with_role(Role::Authored);
}

impl Component for Lamp {
    const DECL: &'static ComponentDecl =
        &ComponentDecl::of_cloneable::<Lamp>().with_role(Role::Authored);
}

static EDIT_TYPES: ComponentSet = ComponentSet {
    module: "test",
    components: &[Crate::DECL, Lamp::DECL, Placement::DECL, Pointer::DECL],
};

/// The component types of the tests, frozen.
fn types() -> Result<FrozenTypes, EcsError> {
    types_of(&[&EDIT_TYPES])
}

const FLOOR: StableId = StableId::from_parts(0x1f2c_4a1b_7e3d_5f60, 0x7);
const CRATE: StableId = StableId::from_parts(0x1f2c_4a1b_7e3d_5f60, 0x2a);
const CRATE_2: StableId = StableId::from_parts(0x1f2c_4a1b_7e3d_5f60, 0x2b);
const LAMP: StableId = StableId::from_parts(0x1f2c_4a1b_7e3d_5f60, 0x2c);

/// The rank of `position` in a placement.
const POSITION: u32 = 0;
/// The rank of `label` in a crate.
const LABEL: u32 = 0;
/// The rank of `mass` in a crate.
const MASS: u32 = 1;

/// A path of one rank.
fn field(rank: u32) -> Outcome<FieldPath> {
    let mut path = FieldPath::EMPTY;
    path.push(rank)?;
    Ok(path)
}

/// The bounds of the histories of the tests: far above what they keep.
const BOUNDS: HistoryBounds = HistoryBounds {
    max_steps: 1_000,
    max_slices: t3dd_command::settings::defaults::HISTORY_MAX_SLICES,
    max_bytes: 64 << 20,
};

/// The room, open for edition, in the history of one track.
struct Bench {
    history: HistoryStore,
    documents: OpenDocuments,
    id: DocumentId,
    types: Arc<FrozenTypes>,
    changes: ChangeSet,
    ids: IdSource,
    next_call: u32,
}

/// The source of identities of the calls of the tests.
fn test_ids() -> Outcome<IdSource> {
    Ok(IdSource::new(SessionSeed(0x5eed), 1)?)
}

impl Bench {
    fn new(bounds: HistoryBounds) -> Outcome<Self> {
        let types = Arc::new(types()?);
        let (document, _) = open_document(ROOM, &types, &MigrationRegistry::new())?;
        Self::of(document, types, bounds)
    }

    fn of(document: Document, types: Arc<FrozenTypes>, bounds: HistoryBounds) -> Outcome<Self> {
        let id = DocumentId::from_raw(RawHandle::new(1, NonZeroU32::MIN));
        let mut documents = OpenDocuments::default();
        let edited = EditedDocument::new(document, types.clone(), &SceneEditSettings::default());
        documents.open(id, Box::new(edited));
        Ok(Self {
            history: HistoryStore::new(bounds),
            documents,
            id,
            types,
            changes: ChangeSet::new(),
            ids: test_ids()?,
            next_call: 1,
        })
    }

    fn standard() -> Outcome<Self> {
        Self::new(BOUNDS)
    }

    fn edited(&mut self) -> Outcome<&mut EditedDocument> {
        let access = self
            .documents
            .get_mut(self.id)
            .ok_or("the document is open")?;
        Ok(access
            .as_any_mut()
            .downcast_mut::<EditedDocument>()
            .ok_or("a scene document")?)
    }

    /// The document, the source of identities of the calls and the change set they fill, to
    /// write.
    fn edited_with_ids(&mut self) -> Outcome<(&mut EditedDocument, &mut IdSource, &mut ChangeSet)> {
        let access = self
            .documents
            .get_mut(self.id)
            .ok_or("the document is open")?;
        let edited = access
            .as_any_mut()
            .downcast_mut::<EditedDocument>()
            .ok_or("a scene document")?;
        Ok((edited, &mut self.ids, &mut self.changes))
    }

    fn text(&mut self) -> Outcome<String> {
        written(self.edited()?.document())
    }

    /// The scope of one call, in `group`.
    fn scope(&mut self, group: StepGroup) -> StepScope {
        let mut invocation = InvocationId::NONE;
        invocation.seq = self.next_call;
        self.next_call += 1;
        StepScope {
            invocation,
            group,
            label: "scene.test",
            author: Author::FIRST_PERSON,
        }
    }

    /// Applies `edit` as one call of `group`, and records its step: whether it made one.
    fn call(&mut self, edit: &Edit<'_>, group: StepGroup) -> Outcome<bool> {
        let scope = self.scope(group);
        let gesture = match group {
            StepGroup::Gesture(gesture) => Some(gesture),
            _ => None,
        };
        let (edited, ids, changes) = self.edited_with_ids()?;
        let applied = edited.apply(edit, "scene.test", gesture, ids, changes);
        let Some(entry) = applied?.into_entry() else {
            return Ok(false);
        };
        self.history.record(&scope, self.id, entry)?;
        Ok(true)
    }

    fn undo(&mut self) -> Outcome {
        self.history.undo(
            self.id,
            UndoRequest::Last,
            &mut self.documents,
            UndoCall::at(t3dd_base::TickIndex(0)),
        )?;
        Ok(())
    }

    fn redo(&mut self) -> Outcome {
        self.history.redo(
            self.id,
            &mut self.documents,
            UndoCall::at(t3dd_base::TickIndex(0)),
        )?;
        Ok(())
    }

    /// The key of the placements.
    fn placement_key(&self) -> Outcome<t3dd_ecs::ComponentKey> {
        Ok(self
            .types
            .key_of::<Placement>()
            .ok_or("a type of the tests")?)
    }

    fn placement(&mut self, object: StableId) -> Outcome<Placement> {
        let types = self.types.clone();
        let document = self.edited()?.document();
        let slot = document.find(object).ok_or("the object")?;
        let key = types.key_of::<Placement>().ok_or("a type of the tests")?;
        let value = document.component(slot, key).ok_or("a placement")?;
        Ok(t3dd_reflect::value_as::<Placement>(value)
            .ok_or("a placement")?
            .clone())
    }
}

/// An edit of the position of `object`.
fn move_to(
    object: StableId,
    position: &[f64; 3],
    key: t3dd_ecs::ComponentKey,
) -> Outcome<Edit<'_>> {
    Ok(Edit::SetField {
        object,
        component: key,
        field: field(POSITION)?,
        value: position,
    })
}

// ---- undo and redo ----

#[test]
fn field_edit_undo_redo_gives_same_bytes() -> Outcome {
    let mut bench = Bench::standard()?;
    let before = bench.text()?;
    let key = bench.placement_key()?;
    let position = [1.0, 2.0, 3.0];
    assert!(bench.call(&move_to(CRATE, &position, key)?, StepGroup::Call)?);
    let after = bench.text()?;
    assert_ne!(after, before);
    assert_eq!(bench.placement(CRATE)?.position, position);
    bench.undo()?;
    assert_eq!(bench.text()?, before, "undo gives the bytes of before back");
    bench.redo()?;
    assert_eq!(bench.text()?, after, "redo gives the bytes of after back");
    Ok(())
}

#[test]
fn every_kind_of_edit_undoes_and_redoes() -> Outcome {
    let mut bench = Bench::standard()?;
    let placement = bench.placement_key()?;
    let crate_key = bench.types.key_of::<Crate>().ok_or("a type of the tests")?;
    let mass = 7.5_f32;
    let made = Placement {
        position: [4.0, 0.0, 4.0],
        rotation: [0.0, 0.0, 0.0, 1.0],
        scale: [2.0, 2.0, 2.0],
    };
    let new_id = StableId::from_parts(0x1f2c_4a1b_7e3d_5f60, 0x99);
    let components: [&dyn t3dd_reflect::Reflect; 1] = [&made];
    let edits = [
        Edit::SetField {
            object: CRATE,
            component: crate_key,
            field: field(MASS)?,
            value: &mass,
        },
        Edit::SetComponent {
            object: CRATE_2,
            value: &made,
        },
        Edit::RemoveComponent {
            object: CRATE,
            component: placement,
        },
        Edit::Rename {
            object: CRATE_2,
            name: Some("Big crate"),
        },
        Edit::Move {
            object: CRATE_2,
            parent: None,
            after: None,
        },
        Edit::CreateObjects {
            parent: Some(FLOOR),
            after: Some(CRATE),
            objects: &[NewObject {
                id: new_id,
                name: Some("Made"),
                components: &components,
            }],
        },
        Edit::CreateObjects {
            parent: None,
            after: None,
            objects: &[
                NewObject {
                    id: StableId::from_parts(0x1f2c_4a1b_7e3d_5f60, 0x9a),
                    name: Some("First"),
                    components: &components,
                },
                NewObject {
                    id: StableId::from_parts(0x1f2c_4a1b_7e3d_5f60, 0x9b),
                    name: Some("Second"),
                    components: &[],
                },
            ],
        },
        Edit::CopyObjects {
            sources: &[FLOOR, CRATE],
            parent: None,
            after: Some(LAMP),
        },
        Edit::DestroyObject { object: FLOOR },
    ];
    let mut texts = vec![bench.text()?];
    for edit in &edits {
        assert!(bench.call(edit, StepGroup::Call)?);
        texts.push(bench.text()?);
    }
    for at in (0..edits.len()).rev() {
        bench.undo()?;
        assert_eq!(bench.text()?, texts[at], "undo of edit {at}");
    }
    for (at, text) in texts.iter().enumerate().skip(1) {
        bench.redo()?;
        assert_eq!(&bench.text()?, text, "redo of edit {}", at - 1);
    }
    Ok(())
}

#[test]
fn a_copy_draws_one_identity_per_object_and_undoes_whole() -> Outcome {
    let mut bench = Bench::standard()?;
    let before = bench.text()?;
    let copy = Edit::CopyObjects {
        // The crate lies under the floor: copied with it, once.
        sources: &[FLOOR, CRATE],
        parent: None,
        after: Some(LAMP),
    };
    let mut changes = ChangeSet::new();
    bench.edited()?.plan(&copy, &mut changes)?;
    assert_eq!(changes.objects(), 3, "the floor and its two crates");
    let remaining = bench.ids.remaining();
    assert!(bench.call(&copy, StepGroup::Call)?);
    assert_eq!(
        remaining - bench.ids.remaining(),
        3,
        "one identity per copy"
    );
    let after = bench.text()?;
    assert_eq!(after.matches("[[object]]").count(), 7);
    assert_eq!(after.matches("name = \"Crate 2\"").count(), 2);
    bench.undo()?;
    assert_eq!(bench.text()?, before, "the copies leave together");
    bench.redo()?;
    assert_eq!(bench.text()?, after, "and come back together");
    Ok(())
}

#[test]
fn two_calls_same_objects_two_steps() -> Outcome {
    let mut bench = Bench::standard()?;
    let key = bench.placement_key()?;
    let before = bench.text()?;
    bench.call(&move_to(CRATE, &[1.0, 0.0, 0.0], key)?, StepGroup::Call)?;
    let middle = bench.text()?;
    bench.call(&move_to(CRATE, &[2.0, 0.0, 0.0], key)?, StepGroup::Call)?;
    bench.undo()?;
    assert_eq!(bench.text()?, middle, "the second call is its own step");
    bench.undo()?;
    assert_eq!(bench.text()?, before);
    Ok(())
}

#[test]
fn an_edit_without_effect_pushes_nothing() -> Outcome {
    let mut bench = Bench::standard()?;
    let key = bench.placement_key()?;
    assert!(!bench.call(&move_to(CRATE, &[12.5, 0.0, -3.25], key)?, StepGroup::Call)?);
    assert!(!bench.call(
        &Edit::Rename {
            object: CRATE,
            name: Some("Crate"),
        },
        StepGroup::Call
    )?);
    assert!(bench.history.is_clean(bench.id));
    Ok(())
}

// ---- gestures ----

#[test]
fn a_gesture_is_one_step_with_the_first_old_and_the_last_new_value() -> Outcome {
    let mut bench = Bench::standard()?;
    let key = bench.placement_key()?;
    let crate_key = bench.types.key_of::<Crate>().ok_or("a type of the tests")?;
    let before = bench.text()?;
    let gesture = StepGroup::Gesture(GestureId(1));
    for step in 1..=10 {
        let x = f64::from(step);
        bench.call(&move_to(CRATE, &[x, 0.0, 0.0], key)?, gesture)?;
    }
    // A new field joins the same step.
    bench.call(
        &Edit::SetField {
            object: CRATE,
            component: crate_key,
            field: field(MASS)?,
            value: &9.0_f32,
        },
        gesture,
    )?;
    bench.call(&move_to(CRATE, &[11.0, 0.0, 0.0], key)?, gesture)?;
    let after = bench.text()?;
    bench.undo()?;
    assert_eq!(bench.text()?, before, "the whole gesture is one step");
    bench.redo()?;
    assert_eq!(bench.text()?, after, "its redo gives the last values");
    assert_eq!(bench.placement(CRATE)?.position, [11.0, 0.0, 0.0]);
    Ok(())
}

#[test]
fn gesture_edit_allocates_nothing() -> Outcome {
    let mut bench = Bench::standard()?;
    let key = bench.placement_key()?;
    let gesture = StepGroup::Gesture(GestureId(1));
    // The first value of the gesture makes its step; the second warms the buffers.
    bench.call(&move_to(CRATE, &[1.0, 0.0, 0.0], key)?, gesture)?;
    bench.call(&move_to(CRATE, &[2.0, 0.0, 0.0], key)?, gesture)?;
    let position = [3.0, 0.0, 0.0];
    let edit = move_to(CRATE, &position, key)?;
    let scope = bench.scope(gesture);
    let mut result = Ok(false);
    let counted = allocations_of!(|| {
        result = bench.gesture_goes_on(&edit, &scope);
    });
    assert!(result?, "the gesture went on");
    assert_eq!(counted, 0, "a gesture that goes on allocates nothing");
    assert_eq!(bench.placement(CRATE)?.position, position);
    Ok(())
}

#[test]
fn field_edit_allocates_one_step_box() -> Outcome {
    let mut bench = Bench::standard()?;
    let key = bench.placement_key()?;
    // Warm: the history (room for more steps than the test makes), the buffers of the
    // document and the copy of the component.
    for step in 0..8 {
        bench.call(
            &move_to(CRATE, &[f64::from(step), 0.0, 0.0], key)?,
            StepGroup::Call,
        )?;
    }
    for _ in 0..8 {
        bench.undo()?;
    }
    for step in 0..4 {
        bench.call(
            &move_to(CRATE, &[f64::from(step), 1.0, 0.0], key)?,
            StepGroup::Call,
        )?;
    }
    let position = [9.0, 9.0, 9.0];
    let edit = move_to(CRATE, &position, key)?;
    let scope = bench.scope(StepGroup::Call);
    let mut result = Ok(false);
    let counted = allocations_of!(|| {
        result = bench.gesture_goes_on(&edit, &scope);
    });
    assert!(!result?, "a new step");
    assert_eq!(counted, 1, "a new step of a field allocates its box only");
    Ok(())
}

#[test]
fn a_step_that_takes_unknown_fields_away_allocates_their_buffers() -> Outcome {
    // The second crate holds a field its type does not know: a removal of the component takes
    // it away with its block, and the step keeps it to give it back. Rare (a file written
    // by a newer or another tool), so admitted: the buffers it fills move into the step, and
    // the next such change makes them again (`004-identites-compositions-et-documents.md` A29).
    let text = ROOM.replace(
        "label = \"New crate\"\n",
        "label = \"New crate\"\ncolor = \"red\"\n",
    );
    let types = Arc::new(types()?);
    let (document, _) = open_document(&text, &types, &MigrationRegistry::new())?;
    let mut bench = Bench::of(document, types, BOUNDS)?;
    let before = bench.text()?;
    assert!(before.contains("color = \"red\""));
    let crate_key = bench.types.key_of::<Crate>().ok_or("a type of the tests")?;
    let removal = |object| Edit::RemoveComponent {
        object,
        component: crate_key,
    };
    // Warm, on the first crate, which holds no unknown field.
    for _ in 0..4 {
        bench.call(&removal(CRATE), StepGroup::Call)?;
        bench.undo()?;
    }
    let mut counts = [0; 2];
    for (count, object) in counts.iter_mut().zip([CRATE, CRATE_2]) {
        let scope = bench.scope(StepGroup::Call);
        let mut result = Ok(false);
        *count = allocations_of!(|| {
            result = bench.gesture_goes_on(&removal(object), &scope);
        });
        assert!(!result?, "a new step");
    }
    assert!(
        counts[1] > counts[0],
        "the buffers of what was taken away come with the step: {counts:?}"
    );
    assert!(!bench.text()?.contains("color"), "the unknown field went");
    bench.undo()?;
    bench.undo()?;
    assert_eq!(bench.text()?, before, "and comes back with the undo");
    Ok(())
}

impl Bench {
    /// Applies `edit` under `scope` and records it: whether the step was a gesture going on.
    fn gesture_goes_on(&mut self, edit: &Edit<'_>, scope: &StepScope) -> Outcome<bool> {
        let gesture = match scope.group {
            StepGroup::Gesture(gesture) => Some(gesture),
            _ => None,
        };
        let access = self.documents.get_mut(self.id).ok_or("open")?;
        let edited = access
            .as_any_mut()
            .downcast_mut::<EditedDocument>()
            .ok_or("a scene document")?;
        let applied = edited.apply(
            edit,
            "scene.test",
            gesture,
            &mut self.ids,
            &mut self.changes,
        )?;
        let goes_on = matches!(applied, Applied::GestureGoesOn);
        let entry = applied.into_entry().ok_or("a step")?;
        self.history.record(scope, self.id, entry)?;
        Ok(goes_on)
    }
}

// ---- bounds, clients, refusals ----

#[test]
fn history_trim_is_announced() -> Outcome {
    let mut bench = Bench::new(HistoryBounds {
        max_steps: 2,
        max_slices: t3dd_command::settings::defaults::HISTORY_MAX_SLICES,
        max_bytes: 64 << 20,
    })?;
    let key = bench.placement_key()?;
    let mut removed = 0;
    for step in 0..4 {
        let scope = bench.scope(StepGroup::Call);
        let position = [f64::from(step), 0.0, 0.0];
        let edit = move_to(CRATE, &position, key)?;
        let edited = bench.edited()?;
        let mut changes = ChangeSet::new();
        let entry = edited
            .apply(&edit, "scene.test", None, &mut test_ids()?, &mut changes)?
            .into_entry()
            .ok_or("a step")?;
        removed += bench.history.record(&scope, bench.id, entry)?.removed_steps;
    }
    assert_eq!(removed, 2, "each step past the bound is said removed");
    Ok(())
}

#[test]
fn conditional_edit_checks_revisions() -> Outcome {
    let mut bench = Bench::standard()?;
    let key = bench.placement_key()?;
    let edited = bench.edited()?;
    let revision = edited.revision();
    let crate_revision = {
        let document = edited.document();
        document
            .object_revision(document.find(CRATE).ok_or("the crate")?)
            .ok_or("its revision")?
    };
    let expect = EditExpectations {
        revision: Some(revision),
        objects: vec![(CRATE, crate_revision)],
    };
    edited.check_expectations(&expect)?;
    bench.call(&move_to(CRATE_2, &[1.0, 0.0, 0.0], key)?, StepGroup::Call)?;
    let edited = bench.edited()?;
    let refused = edited.check_expectations(&expect);
    assert_eq!(
        refused.map_err(|error| error.code()),
        Err(t3dd_command::codes::CONFLICT),
        "the document moved on"
    );
    // Another object changed: the crate itself did not.
    let objects_only = EditExpectations {
        revision: None,
        objects: vec![(CRATE, crate_revision)],
    };
    edited.check_expectations(&objects_only)?;
    Ok(())
}

#[test]
fn edit_refused_on_newer_block() -> Outcome {
    let mut bench = Bench::standard()?;
    let lamp = Lamp::default();
    let before = bench.text()?;
    let mut changes = ChangeSet::new();
    let refused = bench.edited()?.apply(
        &Edit::SetComponent {
            object: LAMP,
            value: &lamp,
        },
        "scene.test",
        None,
        &mut test_ids()?,
        &mut changes,
    );
    assert_eq!(
        refused.err().map(|error| error.code()),
        Some(codes::COMPONENT_READ_ONLY)
    );
    assert_eq!(bench.text()?, before, "nothing changed");
    Ok(())
}

/// A block of a version older than the code with no step of migration is kept read only: an
/// edit of that component of that object is refused, nothing changed (`004-point-de-service-et-publication.md` A21.12).
#[test]
fn edit_refused_on_block_without_migration() -> Outcome {
    // The lamp at version 1, the code at version 3, no step between them.
    let text = ROOM.replace("[object.\"test.lamp@99\"]", "[object.\"test.lamp@1\"]");
    let types = Arc::new(types()?);
    let (document, _) = open_document(&text, &types, &MigrationRegistry::new())?;
    let mut bench = Bench::of(document, types, BOUNDS)?;
    let before = bench.text()?;
    let mut changes = ChangeSet::new();
    bench
        .edited()?
        .plan(&Edit::DestroyObject { object: LAMP }, &mut changes)?;
    assert_eq!(
        changes
            .leaving_blocks()
            .map(|block| block.reason)
            .collect::<Vec<_>>(),
        vec![KeptReason::MigrationMissing]
    );
    let lamp_key = bench.types.key_of::<Lamp>().ok_or("a type of the tests")?;
    let lamp = Lamp::default();
    for edit in [
        Edit::SetComponent {
            object: LAMP,
            value: &lamp,
        },
        Edit::RemoveComponent {
            object: LAMP,
            component: lamp_key,
        },
    ] {
        let refused =
            bench
                .edited()?
                .apply(&edit, "scene.test", None, &mut test_ids()?, &mut changes);
        assert_eq!(
            refused.err().map(|error| error.code()),
            Some(codes::COMPONENT_READ_ONLY)
        );
    }
    assert_eq!(bench.text()?, before, "nothing changed");
    Ok(())
}

/// A removal takes away the blocks kept read only of its objects, at any depth: permitted,
/// explicit (its plan names them) and undone like any other (`004-point-de-service-et-publication.md` A21.12).
#[test]
fn destroy_lists_read_only_blocks() -> Outcome {
    // The lamp, whose block is newer than the code, under the floor.
    let text = ROOM.replace(
        "name = \"Lamp\"\norder = \"a1\"\n",
        "name = \"Lamp\"\nparent = \"1f2c4a1b7e3d5f60-0000000000000007\"\norder = \"a2\"\n",
    );
    let types = Arc::new(types()?);
    let (document, _) = open_document(&text, &types, &MigrationRegistry::new())?;
    let mut bench = Bench::of(document, types, BOUNDS)?;
    let before = bench.text()?;
    let mut changes = ChangeSet::new();
    bench
        .edited()?
        .plan(&Edit::DestroyObject { object: FLOOR }, &mut changes)?;
    assert_eq!(
        changes.leaving_blocks().collect::<Vec<_>>(),
        vec![LeavingBlock {
            object: LAMP,
            reason: KeptReason::TooNew,
            type_name: "test.lamp",
        }]
    );
    // A removal without such a block names none.
    bench
        .edited()?
        .plan(&Edit::DestroyObject { object: CRATE }, &mut changes)?;
    assert_eq!(changes.leaving_blocks().count(), 0);
    // A coming back to the file, the floor taken out of it, names them too, in its plan.
    let file =
        core::cell::RefCell::new(open_document(&text, &bench.types, &MigrationRegistry::new())?.0);
    {
        let mut without = file.borrow_mut();
        let floor = without.find(FLOOR).ok_or("the floor")?;
        let types = bench.types.clone();
        without.remove_subtree(floor, &types, &mut t3dd_scene::document::Removed::default())?;
    }
    bench
        .edited()?
        .plan(&Edit::RevertTo { file: &file }, &mut changes)?;
    assert_eq!(
        changes
            .leaving_blocks()
            .map(|block| block.object)
            .collect::<Vec<_>>(),
        vec![LAMP]
    );
    // Permitted, and undone with the block; the plan an application makes for itself walks
    // nothing for them.
    assert!(bench.call(&Edit::DestroyObject { object: FLOOR }, StepGroup::Call)?);
    assert_eq!(bench.changes.leaving_blocks().count(), 0);
    assert!(!bench.text()?.contains("test.lamp"));
    bench.undo()?;
    assert_eq!(bench.text()?, before);
    Ok(())
}

/// A structural change made inside a gesture joins the step of the gesture
/// (`006-editions-annulation-et-reglages-de-scene.md` A29.10 (e)):
/// a component taken off, a move, copies, a subtree removed, then new values; one undo
/// gives back the whole gesture, one redo all of it.
#[test]
fn a_structural_change_in_a_gesture_joins_its_step() -> Outcome {
    let mut bench = Bench::standard()?;
    let key = bench.placement_key()?;
    let crate_key = bench.types.key_of::<Crate>().ok_or("a type of the tests")?;
    let before = bench.text()?;
    let gesture = StepGroup::Gesture(GestureId(1));
    bench.call(&move_to(CRATE, &[1.0, 0.0, 0.0], key)?, gesture)?;
    bench.call(
        &Edit::RemoveComponent {
            object: CRATE,
            component: crate_key,
        },
        gesture,
    )?;
    bench.call(
        &Edit::Move {
            object: CRATE,
            parent: None,
            after: Some(FLOOR),
        },
        gesture,
    )?;
    bench.call(
        &Edit::CopyObjects {
            sources: &[CRATE_2],
            parent: Some(FLOOR),
            after: None,
        },
        gesture,
    )?;
    bench.call(&Edit::DestroyObject { object: CRATE_2 }, gesture)?;
    bench.call(&move_to(CRATE, &[2.0, 0.0, 0.0], key)?, gesture)?;
    let after = bench.text()?;
    assert_ne!(after, before);
    bench.undo()?;
    assert_eq!(bench.text()?, before, "the whole gesture is one step");
    bench.redo()?;
    assert_eq!(bench.text()?, after, "its redo gives all of it again");
    Ok(())
}

/// The same structural change made again and again in a gesture — a component set at each
/// frame, a move back and forth — keeps a step of bounded size: each one after the first that
/// took nothing away and renewed no key goes on over its key (`004-identites-compositions-et-documents.md` A29.31). One undo
/// gives back the state from before the gesture.
#[test]
fn a_structural_change_repeated_in_a_gesture_keeps_a_bounded_step() -> Outcome {
    let mut bench = Bench::standard()?;
    let before = bench.text()?;
    let gesture = StepGroup::Gesture(GestureId(1));
    let mut sizes = Vec::new();
    for frame in 0..600_u16 {
        let value = Crate {
            label: "Old crate".into(),
            mass: f32::from(frame),
        };
        bench.call(
            &Edit::SetComponent {
                object: CRATE,
                value: &value,
            },
            gesture,
        )?;
        let (parent, after) = if frame % 2 == 0 {
            (None, Some(FLOOR))
        } else {
            (Some(FLOOR), None)
        };
        bench.call(
            &Edit::Move {
                object: CRATE,
                parent,
                after,
            },
            gesture,
        )?;
        if frame == 9 || frame == 599 {
            sizes.push(bench.history.bytes(bench.id));
        }
    }
    assert_eq!(
        sizes.first(),
        sizes.last(),
        "the step does not grow: {sizes:?}"
    );
    bench.undo()?;
    assert_eq!(bench.text()?, before, "the whole gesture is one step");
    Ok(())
}

/// A move that goes on in a gesture, then undone and redone, lands where the gesture left it,
/// not at its first destination: the undo keeps the place it takes the object from.
#[test]
fn a_gesture_of_moves_redone_lands_at_its_last_place() -> Outcome {
    let mut bench = Bench::standard()?;
    let gesture = StepGroup::Gesture(GestureId(1));
    for (parent, after) in [(None, Some(FLOOR)), (Some(FLOOR), None), (None, Some(LAMP))] {
        bench.call(
            &Edit::Move {
                object: CRATE,
                parent,
                after,
            },
            gesture,
        )?;
    }
    let place = |bench: &mut Bench| -> Outcome<(Option<StableId>, Option<StableId>)> {
        let document = bench.edited()?.document();
        let slot = document.find(CRATE).ok_or("the crate")?;
        Ok((
            document.parent(slot).and_then(|parent| document.id(parent)),
            document
                .sibling_before(slot)
                .and_then(|sibling| document.id(sibling)),
        ))
    };
    let last = place(&mut bench)?;
    assert_eq!(last, (None, Some(LAMP)));
    bench.undo()?;
    assert_eq!(place(&mut bench)?, (Some(FLOOR), None));
    bench.redo()?;
    assert_eq!(place(&mut bench)?, last, "the last place of the gesture");
    Ok(())
}

/// A move, then an object made, then a move after that object, in one gesture: the second move
/// is no longer the last change of the step, so it joins the step after the object made; one
/// undo gives back the document of before, one redo the document of after, byte for byte.
#[test]
fn moves_around_an_object_made_in_a_gesture_redo_in_their_order() -> Outcome {
    let mut bench = Bench::standard()?;
    let before = bench.text()?;
    let gesture = StepGroup::Gesture(GestureId(1));
    let made = StableId::from_parts(0x1f2c_4a1b_7e3d_5f60, 0x9c);
    bench.call(
        &Edit::Move {
            object: CRATE,
            parent: None,
            after: Some(FLOOR),
        },
        gesture,
    )?;
    bench.call(
        &Edit::CreateObjects {
            parent: None,
            after: Some(LAMP),
            objects: &[NewObject {
                id: made,
                name: Some("Made"),
                components: &[],
            }],
        },
        gesture,
    )?;
    bench.call(
        &Edit::Move {
            object: CRATE,
            parent: None,
            after: Some(made),
        },
        gesture,
    )?;
    let after = bench.text()?;
    bench.undo()?;
    assert_eq!(bench.text()?, before, "the whole gesture undone");
    bench.redo()?;
    assert_eq!(bench.text()?, after, "redone in its order");
    Ok(())
}

/// A component holding a text, set at each frame of a gesture, allocates nothing once warm:
/// nothing of before is copied while the gesture goes on, and the text is written in place.
#[test]
fn a_component_with_a_text_set_in_a_gesture_allocates_nothing() -> Outcome {
    let mut bench = Bench::standard()?;
    let gesture = StepGroup::Gesture(GestureId(1));
    let crate_at = |mass: f32| Crate {
        label: "Old crate".into(),
        mass,
    };
    for frame in 0..4_u16 {
        bench.call(
            &Edit::SetComponent {
                object: CRATE,
                value: &crate_at(f32::from(frame)),
            },
            gesture,
        )?;
    }
    let value = crate_at(9.0);
    let edit = Edit::SetComponent {
        object: CRATE,
        value: &value,
    };
    let scope = bench.scope(gesture);
    let mut result = Ok(false);
    let counted = allocations_of!(|| {
        result = bench.gesture_goes_on(&edit, &scope);
    });
    assert!(result?, "the gesture went on");
    assert_eq!(
        counted, 0,
        "nothing of before copied, the text written in place"
    );
    Ok(())
}

#[test]
fn a_parent_under_the_object_is_refused() -> Outcome {
    let mut bench = Bench::standard()?;
    let mut changes = ChangeSet::new();
    let refused = bench.edited()?.plan(
        &Edit::Move {
            object: FLOOR,
            parent: Some(CRATE),
            after: None,
        },
        &mut changes,
    );
    assert_eq!(
        refused.err().map(|error| error.code()),
        Some(document_codes::HIERARCHY_CYCLE)
    );
    Ok(())
}

#[test]
fn the_plan_counts_without_changing() -> Outcome {
    let mut bench = Bench::standard()?;
    let before = bench.text()?;
    let mut changes = ChangeSet::new();
    bench
        .edited()?
        .plan(&Edit::DestroyObject { object: FLOOR }, &mut changes)?;
    assert_eq!(changes.count(ChangeKind::ObjectRemoved), 1);
    assert_eq!(changes.objects(), 3, "the floor and its two crates");
    assert_eq!(bench.text()?, before);
    Ok(())
}

// ---- a property: any sequence undone gives the document back ----

/// A generator of numbers, the same on every machine (a xorshift of 64 bits).
struct Draw(u64);

impl Draw {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, count: u64) -> u64 {
        self.next() % count
    }
}

#[test]
fn any_sequence_of_edits_undone_gives_the_document_back() -> Outcome {
    let names = ["A", "B", "C"];
    for seed in 1..=24_u64 {
        let mut bench = Bench::standard()?;
        let placement = bench.placement_key()?;
        let crate_key = bench.types.key_of::<Crate>().ok_or("a type of the tests")?;
        let mut draw = Draw(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
        let mut texts = vec![bench.text()?];
        let mut made = 0_u64;
        for _ in 0..12 {
            let position = [draw.below(100) as f64, 0.0, 0.0];
            let mass = draw.below(50) as f32;
            let new_id = StableId::from_parts(0x5eed, 0x1000 + made);
            let new_objects = [NewObject {
                id: new_id,
                name: None,
                components: &[],
            }];
            let object = [CRATE, CRATE_2][draw.below(2) as usize];
            let edit = match draw.below(5) {
                0 => move_to(object, &position, placement)?,
                1 => Edit::SetField {
                    object,
                    component: crate_key,
                    field: field(MASS)?,
                    value: &mass,
                },
                2 => Edit::Rename {
                    object,
                    name: Some(names[draw.below(3) as usize]),
                },
                3 => Edit::Move {
                    object,
                    parent: [None, Some(FLOOR)][draw.below(2) as usize],
                    after: None,
                },
                _ => {
                    made += 1;
                    Edit::CreateObjects {
                        parent: Some(FLOOR),
                        after: None,
                        objects: &new_objects,
                    }
                }
            };
            if bench.call(&edit, StepGroup::Call)? {
                texts.push(bench.text()?);
            }
        }
        for at in (0..texts.len() - 1).rev() {
            bench.undo()?;
            assert_eq!(bench.text()?, texts[at], "seed {seed}: undo to step {at}");
        }
        for (at, text) in texts.iter().enumerate().skip(1) {
            bench.redo()?;
            assert_eq!(&bench.text()?, text, "seed {seed}: redo of step {at}");
        }
    }
    Ok(())
}

/// A hall with an instance of furniture, its lamp moved under its shelf, and an object that is
/// no instance.
const HALL: &str = r#"format = "t3dd.scene.v1"
id = "1f2d000000000000-0000000000000001"

[[object]]
id = "1f2d000000000000-0000000000000010"
name = "Furniture"
order = "a0"
instance_of = { document = "5a5a000000000000-0000000000000001" }

[[object.override]]
target = "5a5a000000000000-0000000000000011"
parent = "5a5a000000000000-0000000000000012"

[[object]]
id = "1f2d000000000000-0000000000000020"
name = "Plain"
order = "a1"
"#;

const FURNITURE: StableId = StableId::from_parts(0x1f2d_0000_0000_0000, 0x10);
const PLAIN: StableId = StableId::from_parts(0x1f2d_0000_0000_0000, 0x20);

#[test]
fn override_edits_undo_and_redo() -> Outcome {
    let mut bench = hall()?;
    let set = Edit::SetOverride {
        object: FURNITURE,
        target: "5a5a000000000000-0000000000000010",
        component: Some("test.crate@2"),
        field: Some("mass"),
        change: OverrideEdit::Value("4.0"),
    };
    let remove = Edit::RemoveOverride {
        object: FURNITURE,
        selector: OverrideAddress::Matching {
            target: "5a5a000000000000-0000000000000011",
            component: None,
            field: None,
        },
    };
    // A new parent: the table itself under the shelf.
    let moved = Edit::SetOverride {
        object: FURNITURE,
        target: "5a5a000000000000-0000000000000010",
        component: None,
        field: None,
        change: OverrideEdit::Parent("5a5a000000000000-0000000000000012"),
    };
    let mut texts = vec![bench.text()?];
    let mut bytes = vec![bench.history.bytes(bench.id)];
    for edit in [&set, &remove, &moved] {
        assert!(bench.call(edit, StepGroup::Call)?);
        texts.push(bench.text()?);
        bytes.push(bench.history.bytes(bench.id));
    }
    assert!(texts[1].contains("value = 4.0"), "{}", texts[1]);
    assert!(
        !texts[2].contains("target = \"5a5a000000000000-0000000000000011\""),
        "{}",
        texts[2]
    );
    assert!(
        texts[3].contains(
            "target = \"5a5a000000000000-0000000000000010\"\nparent = \"5a5a000000000000-0000000000000012\""
        ),
        "{}",
        texts[3]
    );
    // Each step counts the keys of the instance it keeps, not only the texts of its edit.
    let instance_keys = "instance_of = { document = \"5a5a000000000000-0000000000000001\" }";
    for pair in bytes.windows(2) {
        let grown = usize::try_from(pair[1].saturating_sub(pair[0]))?;
        assert!(grown >= instance_keys.len(), "{grown} bytes");
    }
    // Nothing named: no step.
    assert!(!bench.call(&remove, StepGroup::Call)?);
    // An object that is no instance takes no override.
    let refused = Edit::SetOverride {
        object: PLAIN,
        target: "5a5a000000000000-0000000000000010",
        component: Some("test.crate@2"),
        field: Some("mass"),
        change: OverrideEdit::Value("4.0"),
    };
    let (edited, ids, changes) = bench.edited_with_ids()?;
    let answer = edited
        .apply(&refused, "scene.test", None, ids, changes)
        .map(drop);
    assert_eq!(
        answer.map_err(|error| error.code()),
        Err(t3dd_scene::compose::codes::NOT_AN_INSTANCE)
    );
    let mut plan = ChangeSet::new();
    bench.edited()?.plan(&set, &mut plan)?;
    assert_eq!(plan.count(ChangeKind::OverrideSet), 1);
    for at in (0..3).rev() {
        bench.undo()?;
        assert_eq!(bench.text()?, texts[at], "undo of edit {at}");
    }
    for (at, text) in texts.iter().enumerate().skip(1) {
        bench.redo()?;
        assert_eq!(&bench.text()?, text, "redo of edit {}", at - 1);
    }
    Ok(())
}

#[test]
fn several_new_objects_are_one_step_in_their_order() -> Outcome {
    let mut bench = Bench::standard()?;
    let ids = [0xa0_u64, 0xa1, 0xa2].map(|rank| StableId::from_parts(0x1f2c_4a1b_7e3d_5f60, rank));
    let objects = [
        NewObject {
            id: ids[0],
            name: Some("First"),
            components: &[],
        },
        NewObject {
            id: ids[1],
            name: Some("Second"),
            components: &[],
        },
        NewObject {
            id: ids[2],
            name: Some("Third"),
            components: &[],
        },
    ];
    let edit = Edit::CreateObjects {
        parent: Some(FLOOR),
        after: Some(CRATE),
        objects: &objects,
    };
    let before = bench.text()?;
    assert!(bench.call(&edit, StepGroup::Call)?);
    let after = bench.text()?;
    // In their order, between the crate and the second crate.
    let at = |name: &str| after.find(&format!("name = \"{name}\"")).ok_or("written");
    assert!(at("Crate")? < at("First")?);
    assert!(at("First")? < at("Second")? && at("Second")? < at("Third")?);
    assert!(at("Third")? < at("Crate 2")?);
    // One step: one undo takes all three away.
    bench.undo()?;
    assert_eq!(bench.text()?, before);
    bench.redo()?;
    assert_eq!(bench.text()?, after);
    // An identity given twice: refused, nothing made.
    bench.undo()?;
    let twice = [objects[0], objects[0]];
    let refused = Edit::CreateObjects {
        parent: None,
        after: None,
        objects: &twice,
    };
    let (edited, source, changes) = bench.edited_with_ids()?;
    let answer = edited
        .apply(&refused, "scene.test", None, source, changes)
        .map(drop);
    assert_eq!(
        answer.map_err(|error| error.code()),
        Err(t3dd_command::codes::ID_CONFLICT)
    );
    assert_eq!(bench.text()?, before);
    Ok(())
}

/// The hall, open for edition.
fn hall() -> Outcome<Bench> {
    let types = Arc::new(types()?);
    let (document, _) = open_document(HALL, &types, &MigrationRegistry::new())?;
    Bench::of(document, types, BOUNDS)
}

#[test]
fn instance_edits_undo_and_redo() -> Outcome {
    let mut bench = hall()?;
    let lamp = Placement {
        position: [1.0, 2.0, 3.0],
        rotation: [0.0, 0.0, 0.0, 1.0],
        scale: [1.0, 1.0, 1.0],
    };
    let components: [&dyn t3dd_reflect::Reflect; 1] = [&lamp];
    let source = InstanceLink {
        document: DocumentKey(StableId::from_parts(0x5a5a_0000_0000_0000, 1)),
        hint: Some("furniture.t3dd"),
    };
    let other = InstanceLink {
        document: DocumentKey(StableId::from_parts(0x5c5c_0000_0000_0000, 1)),
        hint: None,
    };
    let made = StableId::from_parts(0x1f2d_0000_0000_0000, 0x30);
    let edits = [
        Edit::CreateInstance {
            parent: None,
            after: Some(PLAIN),
            object: NewObject {
                id: made,
                name: Some("More furniture"),
                components: &components,
            },
            source,
            variant: Some("night"),
        },
        Edit::SetInstance {
            object: FURNITURE,
            source: None,
            variant: Some(Some("day")),
        },
        Edit::SetInstance {
            object: made,
            source: Some(other),
            variant: None,
        },
        Edit::SetInstance {
            object: made,
            source: None,
            variant: Some(None),
        },
    ];
    let mut texts = vec![bench.text()?];
    for edit in &edits {
        assert!(bench.call(edit, StepGroup::Call)?);
        texts.push(bench.text()?);
    }
    assert!(
        texts[1].contains(
            "instance_of = { document = \"5a5a000000000000-0000000000000001\", path = \"furniture.t3dd\" }\nvariant = \"night\""
        ),
        "{}",
        texts[1]
    );
    // The variant changes, the source and the overrides stay.
    assert!(texts[2].contains("variant = \"day\""), "{}", texts[2]);
    assert!(texts[2].contains("parent = \"5a5a000000000000-0000000000000012\""));
    // The source changes, the variant stays; then the variant goes.
    assert!(
        texts[3].contains(
            "instance_of = { document = \"5c5c000000000000-0000000000000001\" }\nvariant = \"night\""
        ),
        "{}",
        texts[3]
    );
    assert!(!texts[4].contains("variant = \"night\""), "{}", texts[4]);
    for at in (0..edits.len()).rev() {
        bench.undo()?;
        assert_eq!(bench.text()?, texts[at], "undo of edit {at}");
    }
    for (at, text) in texts.iter().enumerate().skip(1) {
        bench.redo()?;
        assert_eq!(&bench.text()?, text, "redo of edit {}", at - 1);
    }
    // Refused: an object that is no instance; an instance of the document itself.
    let itself = InstanceLink {
        document: DocumentKey(StableId::from_parts(0x1f2d_0000_0000_0000, 1)),
        hint: None,
    };
    let refused = [
        (
            Edit::SetInstance {
                object: PLAIN,
                source: None,
                variant: Some(None),
            },
            t3dd_scene::compose::codes::NOT_AN_INSTANCE,
        ),
        (
            Edit::SetInstance {
                object: FURNITURE,
                source: Some(itself),
                variant: None,
            },
            t3dd_scene::compose::codes::COMPOSITION_CYCLE,
        ),
    ];
    for (edit, code) in refused {
        let (edited, ids, changes) = bench.edited_with_ids()?;
        let answer = edited
            .apply(&edit, "scene.test", None, ids, changes)
            .map(drop);
        assert_eq!(answer.map_err(|error| error.code()), Err(code));
    }
    assert_eq!(bench.text()?, texts[edits.len()]);
    Ok(())
}

#[test]
fn an_import_from_the_world_is_one_step() -> Outcome {
    let mut bench = Bench::standard()?;
    let rested = Placement {
        position: [12.5, -0.25, -3.25],
        rotation: [0.0, 0.0, 0.0, 1.0],
        scale: [1.0, 1.0, 1.0],
    };
    let lit = Placement {
        position: [0.0, 4.0, 0.0],
        rotation: [0.0, 0.0, 0.0, 1.0],
        scale: [1.0, 1.0, 1.0],
    };
    let values = [
        WorldValue {
            object: CRATE,
            value: &rested,
        },
        WorldValue {
            object: LAMP,
            value: &lit,
        },
    ];
    let edit = Edit::ImportFromWorld { values: &values };
    let mut plan = ChangeSet::new();
    bench.edited()?.plan(&edit, &mut plan)?;
    assert_eq!(plan.count(ChangeKind::ComponentReplaced), 1);
    assert_eq!(plan.count(ChangeKind::ComponentAdded), 1);
    let before = bench.text()?;
    assert!(bench.call(&edit, StepGroup::Call)?);
    let after = bench.text()?;
    assert_eq!(bench.placement(CRATE)?, rested);
    assert_eq!(bench.placement(LAMP)?, lit);
    // One step: one undo gives both back.
    bench.undo()?;
    assert_eq!(bench.text()?, before);
    bench.redo()?;
    assert_eq!(bench.text()?, after);
    // Nothing to import: no step. An object the document lacks: refused, nothing changed.
    assert!(!bench.call(&Edit::ImportFromWorld { values: &[] }, StepGroup::Call)?);
    let missing = StableId::from_parts(0x1f2c_4a1b_7e3d_5f60, 0x77);
    let refused = [
        WorldValue {
            object: CRATE_2,
            value: &lit,
        },
        WorldValue {
            object: missing,
            value: &lit,
        },
    ];
    let (edited, ids, changes) = bench.edited_with_ids()?;
    let answer = edited
        .apply(
            &Edit::ImportFromWorld { values: &refused },
            "scene.test",
            None,
            ids,
            changes,
        )
        .map(drop);
    assert_eq!(
        answer.map_err(|error| error.code()),
        Err(codes::OBJECT_NOT_FOUND)
    );
    assert_eq!(bench.text()?, after);
    Ok(())
}
