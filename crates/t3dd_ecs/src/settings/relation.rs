//! The setting of the links between entities (`ecs.relation.*`, docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/013-surface-de-commande.md precision 52 point 4,
//! precision 79 point 1): what becomes of a link when its target is destroyed, one
//! key per type of link declared by the socle and the modules present, the hierarchy apart.
//!
//! The host declares its keys (`relation_keys`, under `RELATION_KEYS`) then inscribes its set
//! (`RELATION_SETS`), as for any setting per key: a set with keys whose keys are not declared is
//! refused by the registry. A world learns once where the key of each of its types of link sits
//! in the copy, by its name, when its copies are installed (`World::install_settings`), reads
//! its copy at the boundary and keeps a table of one byte per type (`RelationRules`), which the
//! plan, the destruction at once, the extraction and the dry run of `entity.destroy` read the
//! same way.

use core::fmt;
use core::sync::atomic::{AtomicU8, Ordering};

use t3dd_base::{ModuleName, NameKey};
use t3dd_reflect::Reflect;
use t3dd_settings::{
    DeclIndex, DeclaredKey, KeyDefault, KeyedSetting, Lookup, SettingSetDecl, SettingSetValue,
    SettingType, Settings,
};

use crate::entity::world::{World, WorldCells};
use crate::registry::ComponentKey;
use crate::registry::decl::{ComponentDecl, ComponentSet, OnTargetDestroyed};
use crate::registry::error::EcsError;
use crate::registry::frozen::FrozenTypes;
use crate::spatial::{PARENT_LINK_NAME, ParentLink};

/// The name of the set of keys of `ecs.relation.on_target_destroyed.*`: one key per type of
/// link the host knows, the hierarchy apart.
pub const RELATION_KEYS: &str = "relation_types";

/// Fixed (format): what a stable name becomes in a key of the setting: each `.` made `_`.
const KEY_SEPARATOR: (char, &str) = ('.', "_");

/// The settings of the domain `ecs.relation`: the rule of each type of link.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "ecs.relation_settings", version = 1, default)]
#[settings(domain = "ecs.relation", group = none)]
pub struct EcsRelationSettings {
    /// What becomes of a link when its target is destroyed, per type of link: the link removed,
    /// its source destroyed with the target, or the link kept, its target dangling. The
    /// hierarchy has no key: what becomes of the children of an entity destroyed is said by the
    /// destruction itself.
    #[setting(default = OnTargetDestroyed::Remove, machine = none,
              origin = "reasoning: the author of a type of link knows what the death of its target means; each type gives the default of its key, the rule it declares",
              scope = track, simulation, sources = "project, scene, session", writer = author,
              keys = "relation_types", name = "ecs.relation.on_target_destroyed.*",
              takes_effect = next_boundary)]
    pub on_target_destroyed: KeyedSetting<OnTargetDestroyed>,
}

/// Why the keys of the setting of the links cannot be made: the start stops, the types named.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RelationKeyRefusal {
    /// The key of a type is not a name of one segment of at most
    /// [`t3dd_base::NAME_KEY_MAX_BYTES`] bytes.
    NotAName {
        /// The stable name of the type.
        ty: &'static str,
        /// The text of its key.
        key: &'static str,
    },
    /// Two types give the same key.
    Twice {
        /// The stable name of the first type.
        first: &'static str,
        /// The stable name of the second.
        second: &'static str,
    },
}

impl fmt::Display for RelationKeyRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotAName { ty, key } => write!(
                f,
                "the type of link {ty} gives the key `{key}` to the setting ecs.relation.on_target_destroyed.*, which is not a name of one segment of {most} bytes at most: give it another with `#[component(relation(setting_key = \"…\"))]`",
                most = t3dd_base::NAME_KEY_MAX_BYTES
            ),
            Self::Twice { first, second } => write!(
                f,
                "the types of link {first} and {second} give the same key to the setting ecs.relation.on_target_destroyed.*: give one of them another with `#[component(relation(setting_key = \"…\"))]`"
            ),
        }
    }
}

/// The types of link of `sets` that have a key, the hierarchy apart, in the order of their
/// stable names (the order in which a world ranges its links), each with its module.
fn keyed_links(sets: &[&'static ComponentSet]) -> Vec<(&'static ComponentDecl, &'static str)> {
    let mut links: Vec<_> = sets
        .iter()
        .flat_map(|set| set.components.iter().map(|decl| (*decl, set.module)))
        .filter(|(decl, _)| decl.relation.is_some() && decl.desc.stable_name != PARENT_LINK_NAME)
        .collect();
    links.sort_unstable_by_key(|(decl, _)| decl.desc.stable_name);
    links.dedup_by_key(|(decl, _)| decl.desc.stable_name);
    links
}

/// The key of the type of link `decl`: the one it gives, or its stable name, each `.` made `_`.
fn key_of(decl: &'static ComponentDecl) -> Result<NameKey, RelationKeyRefusal> {
    let ty = decl.desc.stable_name;
    let given = decl.relation.and_then(|relation| relation.setting_key);
    let made = match given {
        Some(key) => NameKey::new(key),
        None => NameKey::new(&ty.replace(KEY_SEPARATOR.0, KEY_SEPARATOR.1)),
    };
    made.map_err(|_| RelationKeyRefusal::NotAName {
        ty,
        key: given.unwrap_or(ty),
    })
}

/// The keys of `ecs.relation.on_target_destroyed.*` for the types of `sets`: one per type of
/// link, the hierarchy apart, each with the rule its type declares as its default, in the order
/// of their stable names. A key that is not a name, or given by two types, is refused, the
/// types named.
pub fn relation_keys(
    sets: &[&'static ComponentSet],
) -> Result<Vec<DeclaredKey>, RelationKeyRefusal> {
    let links = keyed_links(sets);
    let mut keys: Vec<DeclaredKey> = Vec::with_capacity(links.len());
    for &(decl, module) in &links {
        let key = key_of(decl)?;
        if let Some(at) = keys.iter().position(|held| held.key == key) {
            let first = links.get(at).map_or("", |(held, _)| held.desc.stable_name);
            return Err(RelationKeyRefusal::Twice {
                first,
                second: decl.desc.stable_name,
            });
        }
        let rule = rule_of(decl);
        keys.push(DeclaredKey::with_default(
            key,
            KeyDefault {
                value: rule.to_value(),
                module: ModuleName(module),
                text: decl.desc.stable_name,
            },
        ));
    }
    Ok(keys)
}

/// The set of the setting of the links, which a host inscribes once it declared its keys
/// (`relation_keys` under `RELATION_KEYS`), as `t3dd_frame` does for its families: the one list
/// of it, which the facade and the editor read beside `inscribed_sets`.
pub const RELATION_SETS: &[&SettingSetDecl] = &[EcsRelationSettings::DECL];

/// What becomes of a link when its target is destroyed, by the key of its type: one byte per
/// type of the world, written at the boundary only (relaxed: no task runs then), read by the
/// plan, the destruction at once, the extraction and the dry run of `entity.destroy`, on the
/// world as on a share.
#[derive(Debug, Default)]
pub(crate) struct RelationRules(Box<[AtomicU8]>);

impl RelationRules {
    /// The rules the types of `types` declare.
    pub(crate) fn declared(types: &FrozenTypes) -> Result<Self, EcsError> {
        types
            .keys()
            .map(|key| Ok(AtomicU8::new(declared_rule(types, key)?.byte())))
            .collect::<Result<_, EcsError>>()
            .map(Self)
    }

    /// The rule of the type of link `key`: one load.
    pub(crate) fn of(&self, key: ComponentKey) -> OnTargetDestroyed {
        self.0
            .get(key.index())
            .and_then(|byte| OnTargetDestroyed::from_byte(byte.load(Ordering::Relaxed)))
            .unwrap_or_default()
    }

    /// Writes the rule of `key`, only when it changes.
    fn set(&self, key: ComponentKey, rule: OnTargetDestroyed) {
        if let Some(byte) = self.0.get(key.index()) {
            let rule = rule.byte();
            if byte.load(Ordering::Relaxed) != rule {
                byte.store(rule, Ordering::Relaxed);
            }
        }
    }
}

/// The rule the type of `key` declares; `Remove` for a type that is no link.
fn declared_rule(types: &FrozenTypes, key: ComponentKey) -> Result<OnTargetDestroyed, EcsError> {
    Ok(rule_of(types.decl(key)?))
}

/// The rule `decl` declares; `Remove` for a type that is no link.
fn rule_of(decl: &ComponentDecl) -> OnTargetDestroyed {
    decl.relation.map_or(OnTargetDestroyed::Remove, |relation| {
        relation.on_target_destroyed
    })
}

/// Where the key of each type of link of a world sits in its copy of `ecs.relation.*`: the
/// stable name of the type and the rank of its key, in the order of the stable names, the order
/// of `relations_by_name`. Made once from the names of the registry (`World::install_settings`);
/// a type of link without an entry (none named yet, its key unknown to the registry, a type
/// renamed since) keeps the rule it declares.
#[derive(Debug, Default)]
pub(crate) struct RelationSlots(Vec<(&'static str, usize)>);

impl World {
    /// Where the key of each type of link of the world sits in its copy of `ecs.relation.*`, by
    /// the name of its setting in `index` (the registry the copies come from): the key of the
    /// type (`setting_key`, or its stable name), never its rank among the links. Changes
    /// nothing: `install_settings`, which every world given copies passes through, so that none
    /// forgets it, keeps them once nothing can refuse any more. Reads the declaration of every
    /// type of link, the hierarchy too, so that taking their rules after it refuses nothing;
    /// allocates the list once.
    pub(crate) fn name_relation_keys(&self, index: &DeclIndex) -> Result<RelationSlots, EcsError> {
        let (head, tail) =
            t3dd_settings::key_template_parts(EcsRelationSettings::ON_TARGET_DESTROYED_NAME);
        let cells = &self.cells;
        let parent = cells.types.key_of::<ParentLink>();
        let mut slots = Vec::with_capacity(cells.relations_by_name.len());
        let mut name = String::new();
        for &relation in cells.relations_by_name.iter() {
            let decl = cells.types.decl(relation)?;
            if Some(relation) == parent {
                continue;
            }
            let Ok(key) = key_of(decl) else {
                continue;
            };
            name.clear();
            name.push_str(head);
            name.push_str(key.as_str());
            name.push_str(tail);
            let slot = match index.lookup(&name) {
                Lookup::Found { key, .. } => index.key_slot(key),
                Lookup::ModuleAbsent(_) | Lookup::Unknown => None,
            };
            if let Some(slot) = slot.and_then(|slot| usize::try_from(slot).ok()) {
                slots.push((decl.desc.stable_name, slot));
            }
        }
        Ok(RelationSlots(slots))
    }

    /// Learns again where the key of each type of link sits in the copy of `ecs.relation.*`, by
    /// its name in `index`, the registry the copies come from, then takes their rules
    /// (`take_relation_rules`): what the service does once `apply_rekey` gave the world its new
    /// keys, so that a type of link added by the reload takes the rule of its setting, never the
    /// one it declares
    /// (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/013-surface-de-commande.md
    /// precision 79 point 1 (b)). Out of a step (`StepOpen`); refused, the keys known before stay.
    pub fn follow_relation_keys(&mut self, index: &DeclIndex) -> Result<(), EcsError> {
        if self.step.is_some() {
            return Err(EcsError::StepOpen);
        }
        self.relation_slots = self.name_relation_keys(index)?;
        self.take_relation_rules()
    }

    /// Takes the rules of the links from the copy of `ecs.relation.*` the world holds: each type
    /// of link whose key the world named (`name_relation_keys`) reads the value of its key, the
    /// others, and all of them without a copy, the rule their type declares. At the boundary
    /// (`StepOpen` inside a step), when the copies are installed or a version changes the set,
    /// and after the types took new keys: from the step that follows, the plan and the
    /// destruction at once read it. One walk of the links beside the list of the keys, both in
    /// the order of the stable names; nothing allocated; a byte written only when it changes.
    pub(crate) fn take_relation_rules(&self) -> Result<(), EcsError> {
        if self.step.is_some() {
            return Err(EcsError::StepOpen);
        }
        let (cells, slots) = (&self.cells, &self.relation_slots);
        let mut outcome = Ok(());
        let held = self.with_settings(EcsRelationSettings::DECL, &mut |copy, _| {
            outcome = slots.set_rules(cells, Some(copy));
        })?;
        if !held {
            outcome = slots.set_rules(cells, None);
        }
        outcome
    }
}

impl RelationSlots {
    /// Sets the rule of each type of link of `cells` from `copy`, the copy of `ecs.relation.*`:
    /// the value of its key for each type these name, the rule its type declares for the others
    /// and for all of them without a copy. The one writing of the rules of the links, for a
    /// version that changes the set and for copies installed; refuses only a type of link whose
    /// declaration is not read, which `World::name_relation_keys` read before.
    pub(crate) fn set_rules(
        &self,
        cells: &WorldCells,
        copy: Option<&dyn SettingSetValue>,
    ) -> Result<(), EcsError> {
        let given = copy
            .and_then(|copy| t3dd_reflect::value_as::<EcsRelationSettings>(copy))
            .map(|settings| settings.on_target_destroyed.as_slice());
        let slots = &self.0;
        let mut next = 0;
        for &relation in cells.relations_by_name.iter() {
            let decl = cells.types.decl(relation)?;
            let name = decl.desc.stable_name;
            // Both lists in the order of the stable names: the entry of `name`, if any, is at or
            // past `next`.
            while slots.get(next).is_some_and(|(held, _)| *held < name) {
                next += 1;
            }
            let slot = slots
                .get(next)
                .filter(|(held, _)| *held == name)
                .map(|&(_, slot)| slot);
            let given = given.zip(slot).and_then(|(rules, slot)| rules.get(slot));
            cells
                .relation_rules
                .set(relation, given.copied().unwrap_or_else(|| rule_of(decl)));
        }
        Ok(())
    }
}
