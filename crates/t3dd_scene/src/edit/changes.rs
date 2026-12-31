//! The edits, as data, and the set of changes an edit makes: what the plan gives, what the
//! dry run shows, what the projection of the other worlds follows.

use t3dd_base::{FieldPath, Fnv, StableId};
use t3dd_command::ChangeKey;
use t3dd_ecs::ComponentKey;
use t3dd_reflect::Reflect;

use core::cell::RefCell;

use crate::document::{Document, DocumentKey, InstanceLink, OverrideAddress, OverrideEdit};
use crate::format::KeptReason;
use crate::format::syntax::value::stored;

/// One edit of a document (docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/006-editions-annulation-et-reglages-de-scene.md §3.14, §4). The objects are named by their
/// identity: the command resolves the reference it receives (an identity, a path, a handle)
/// before it builds the edit. The values are borrowed from the caller: building an edit
/// allocates nothing.
#[derive(Clone, Copy)]
pub enum Edit<'a> {
    /// Writes `value` into the field `field` of the component `component` of `object`.
    SetField {
        /// The object.
        object: StableId,
        /// The type of the component.
        component: ComponentKey,
        /// The path of the field in the component; empty, the whole component.
        field: FieldPath,
        /// The value, of the type of the field.
        value: &'a dyn Reflect,
    },
    /// Gives `object` the component `value`: added, or in place of the one it has.
    SetComponent {
        /// The object.
        object: StableId,
        /// The value of the component, of a type of the world.
        value: &'a dyn Reflect,
    },
    /// Takes the component `component` off `object`.
    RemoveComponent {
        /// The object.
        object: StableId,
        /// The type of the component.
        component: ComponentKey,
    },
    /// Names `object` `name` (`None`: no name).
    Rename {
        /// The object.
        object: StableId,
        /// The new name.
        name: Option<&'a str>,
    },
    /// Moves `object` under `parent` (`None`: a root), right after its sibling `after`
    /// (`None`: first).
    Move {
        /// The object.
        object: StableId,
        /// The new parent.
        parent: Option<StableId>,
        /// The sibling it comes after.
        after: Option<StableId>,
    },
    /// Adds `objects` under `parent`, right after `after`, in their order, each right after
    /// the one before it (`scene.object.create`). All or nothing.
    CreateObjects {
        /// Their parent.
        parent: Option<StableId>,
        /// The sibling the first comes after.
        after: Option<StableId>,
        /// The objects.
        objects: &'a [NewObject<'a>],
    },
    /// Copies `sources`, with every object under them, under `parent` right after `after`, in
    /// their order (`scene.object.create {copy_of}`): the copies take identities drawn from the
    /// source of the call (the same on replay, §3.8); a reference inside a copy names the copy,
    /// one outside it stays; a source under another source is copied with it, once.
    CopyObjects {
        /// The objects copied.
        sources: &'a [StableId],
        /// The parent of the copies.
        parent: Option<StableId>,
        /// The sibling they come after.
        after: Option<StableId>,
    },
    /// Writes into the document the values its world holds (`scene.world.import`): what
    /// the simulation did, kept. The command reads them from the world (`read_reflected`, the
    /// authored types the call names); each replaces or adds the component of its type on its
    /// object. One step for them all; all or nothing.
    ImportFromWorld {
        /// The values, each with its object.
        values: &'a [WorldValue<'a>],
    },
    /// Removes `object` and every object under it.
    DestroyObject {
        /// The object.
        object: StableId,
    },
    /// Adds `object` under `parent`, right after `after`, an instance of `source` choosing
    /// `variant` (`scene.instance.create`; its placement among its components).
    CreateInstance {
        /// Its parent.
        parent: Option<StableId>,
        /// The sibling it comes after.
        after: Option<StableId>,
        /// The object.
        object: NewObject<'a>,
        /// The document it is an instance of.
        source: InstanceLink<'a>,
        /// The variant it chooses.
        variant: Option<&'a str>,
    },
    /// Changes what the instance `object` is an instance of (`source`), or the variant it
    /// chooses (`variant`: `Some(None)`, none); `None` keeps it (`scene.instance.set`). Its
    /// overrides stay.
    SetInstance {
        /// The instance.
        object: StableId,
        /// Its new source.
        source: Option<InstanceLink<'a>>,
        /// Its new variant.
        variant: Option<Option<&'a str>>,
    },
    /// Gives the instance `object` the override of `target`, `component` and `field` that
    /// `change` says, in place of the one of the same three it had (`scene.override.set`). The
    /// texts are canonical TOML, as the document writes them.
    SetOverride {
        /// The instance.
        object: StableId,
        /// The chain of the target, from the instance.
        target: &'a str,
        /// The component, as written (`<type>@<version>`).
        component: Option<&'a str>,
        /// The field.
        field: Option<&'a str>,
        /// What it changes.
        change: OverrideEdit<'a>,
    },
    /// Takes away the overrides of the instance `object` that `selector` names
    /// (`scene.override.remove`).
    RemoveOverride {
        /// The instance.
        object: StableId,
        /// Which.
        selector: OverrideAddress<'a>,
    },
    /// Includes the document `document`, its file last at `hint`, when `present`, after the
    /// inclusions there are; takes its inclusion away otherwise (`scene.include.add`,
    /// `scene.include.remove`).
    SetInclude {
        /// The document included.
        document: DocumentKey,
        /// The path of its file, a hint.
        hint: Option<&'a str>,
        /// Whether it is included.
        present: bool,
    },
    /// Gives the scene setting `name` the value `value` in the table of the scene
    /// (`[settings.values]`); `None` takes it away (`scene.setting.set`,
    /// `scene.setting.clear`). The value is canonical TOML, as the document writes it.
    SetSetting {
        /// The name of the setting.
        name: &'a str,
        /// Its value.
        value: Option<&'a str>,
    },
    /// Gives new identities, drawn from the source of the call (the same on replay, §3.8;
    /// `scene.identity.set`).
    SetIdentity {
        /// To what.
        scope: IdentityScope,
    },
    /// Comes back to the content of `file`, the document as its file holds it, read with the
    /// types of the world (`scene.changes.clear`; `014-decoupage-en-lots.md` A20.5 and 6 (a)): each
    /// record that differs, header included, is replaced whole by the one of the file. The
    /// objects brought move out of `file`, which is spent.
    RevertTo {
        /// The document read from its file.
        file: &'a RefCell<Document>,
    },
}

/// What new identities are given to (`Edit::SetIdentity`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum IdentityScope {
    /// The document and every object of it, a file copied by hand: every reference inside
    /// the document follows, those to other documents stay.
    Document,
    /// The `occurrence`-th object (from 1, in the order of the document) of the identity
    /// `object`, which the document holds more than once: it, and the other one when only one
    /// is left, can change again; the references keep naming the first.
    Occurrence {
        /// The identity held more than once.
        object: StableId,
        /// Which of its objects.
        occurrence: u32,
    },
}

/// An object an edit adds: its identity, its name, its components.
#[derive(Clone, Copy)]
pub struct NewObject<'a> {
    /// Its identity, drawn by the caller from the source of its call (the same on replay,
    /// §3.8).
    pub id: StableId,
    /// Its name.
    pub name: Option<&'a str>,
    /// Its components.
    pub components: &'a [&'a dyn Reflect],
}

/// A value of a component an object holds in a world.
#[derive(Clone, Copy)]
pub struct WorldValue<'a> {
    /// The object.
    pub object: StableId,
    /// The value, of a type of the world.
    pub value: &'a dyn Reflect,
}

/// What a change does.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ChangeKind {
    /// A field written.
    FieldSet,
    /// A component added.
    ComponentAdded,
    /// A component replaced whole.
    ComponentReplaced,
    /// A component taken off.
    ComponentRemoved,
    /// An object named again.
    ObjectRenamed,
    /// An object moved.
    ObjectMoved,
    /// An object added.
    ObjectCreated,
    /// An object removed, with the objects under it.
    ObjectRemoved,
    /// An override of an instance set.
    OverrideSet,
    /// Overrides of an instance taken away.
    OverrideRemoved,
    /// What an instance is an instance of, or its variant, changed.
    InstanceSet,
    /// The header of the document written: an inclusion, a scene setting, the blocks outside
    /// any object.
    HeadSet,
    /// Identities given again: as many as its `objects`, drawn from the source of the call.
    IdentitySet,
}

/// The count of kinds of change, the length of `ChangeCounts`: each kind counts at its rank
/// among them (`kind as usize`).
const KINDS: usize = ChangeKind::IdentitySet as usize + 1;

/// One change, with what it touches.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Change {
    /// What it does.
    pub kind: ChangeKind,
    /// The object, the component and the field it touches.
    pub key: ChangeKey,
    /// The type of the component, for a change of a component or of a field.
    pub component: Option<ComponentKey>,
    /// The objects it adds or removes, the object itself included: the count of descendants
    /// of the object plus one, read without walking them (§3.14); for identities given
    /// again, the identities drawn.
    pub objects: u32,
}

/// A block kept read only that a removal takes away with its object (`004-point-de-service-et-publication.md` A21.12):
/// the edit is permitted, explicit and undone like any other, and its plan names them.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct LeavingBlock<'s> {
    /// The object that holds it.
    pub object: StableId,
    /// Why it is read only: newer than the code, or older without a step of migration.
    pub reason: KeptReason,
    /// The stable name of its type.
    pub type_name: &'s str,
}

/// A block kept read only of a removal, as the set holds it: its type name a range of `texts`.
#[derive(Clone, Copy, Debug)]
struct Leaving {
    object: StableId,
    reason: KeptReason,
    type_name: (u32, u32),
}

/// The changes of one edit, in order, with their counts per kind (docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/006-editions-annulation-et-reglages-de-scene.md §3.14),
/// and the blocks kept read only a removal takes away. Its buffers keep their capacity from
/// one edit to the next.
#[derive(Clone, Debug, Default)]
pub struct ChangeSet {
    changes: Vec<Change>,
    counts: [u32; KINDS],
    leaving: Vec<Leaving>,
    texts: String,
}

impl ChangeSet {
    /// An empty set.
    pub fn new() -> Self {
        Self::default()
    }

    /// Empties the set, its capacity kept.
    pub fn clear(&mut self) {
        self.changes.clear();
        self.counts = [0; KINDS];
        self.leaving.clear();
        self.texts.clear();
    }

    /// The blocks kept read only that a removal of the edit takes away with their objects, in
    /// the order of the objects (parents first).
    pub fn leaving_blocks(&self) -> impl Iterator<Item = LeavingBlock<'_>> + '_ {
        self.leaving.iter().map(|leaving| LeavingBlock {
            object: leaving.object,
            reason: leaving.reason,
            type_name: self
                .texts
                .get(leaving.type_name.0 as usize..leaving.type_name.1 as usize)
                .unwrap_or_default(),
        })
    }

    /// Notes that the removal takes away the block kept read only `type_name` of `object`.
    pub(crate) fn push_leaving(&mut self, object: StableId, reason: KeptReason, type_name: &str) {
        self.leaving.push(Leaving {
            object,
            reason,
            type_name: stored(&mut self.texts, type_name),
        });
    }

    /// The changes, in order.
    pub fn changes(&self) -> &[Change] {
        &self.changes
    }

    /// Whether the edit changes nothing.
    pub fn is_empty(&self) -> bool {
        self.changes.is_empty()
    }

    /// How many changes of `kind`.
    pub fn count(&self, kind: ChangeKind) -> u32 {
        self.counts[kind as usize]
    }

    /// The objects the edit adds or removes, every object under them counted.
    pub fn objects(&self) -> u64 {
        self.changes
            .iter()
            .filter(|change| {
                matches!(
                    change.kind,
                    ChangeKind::ObjectCreated | ChangeKind::ObjectRemoved
                )
            })
            .map(|change| u64::from(change.objects))
            .sum()
    }

    /// The identities the edit draws from the source of its call: those of its copies, and
    /// those given again.
    pub(crate) fn drawn(&self) -> u64 {
        self.changes
            .iter()
            .filter(|change| {
                matches!(
                    change.kind,
                    ChangeKind::ObjectCreated | ChangeKind::IdentitySet
                )
            })
            .map(|change| u64::from(change.objects))
            .sum()
    }

    pub(crate) fn push(&mut self, change: Change) {
        self.counts[change.kind as usize] = self.counts[change.kind as usize].saturating_add(1);
        self.changes.push(change);
    }
}

/// The key of what a change touches: the object, the fingerprint of the stable name of the
/// type, the fingerprint of the path of the field (`t3dd_base::Fnv`, folded on 32 bits); a
/// change of the whole object or component leaves the finer parts at zero.
pub(crate) fn change_key(
    object: StableId,
    type_name: Option<&str>,
    field: Option<&FieldPath>,
) -> ChangeKey {
    let component = type_name.map_or(0, |name| folded(Fnv::start().bytes(name.as_bytes())));
    let field = field.filter(|path| !path.is_empty()).map_or(0, |path| {
        let mut hash = Fnv::start();
        for rank in path.steps() {
            hash = hash.whole(u64::from(rank));
        }
        folded(hash)
    });
    ChangeKey {
        object,
        component,
        field,
    }
}

/// A fingerprint of 64 bits folded on 32, by exclusive or of its halves.
fn folded(hash: Fnv) -> u32 {
    let hash = hash.value();
    t3dd_base::high_half(hash) ^ t3dd_base::low_half(hash)
}
