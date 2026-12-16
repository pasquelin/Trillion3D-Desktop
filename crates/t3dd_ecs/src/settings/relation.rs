//! The setting of the links between entities (`ecs.relation.*`, docs/design/ecs.md amendment
//! 52 point 4, amendment 79 point 1): what becomes of a link when its target is destroyed, one
//! key per type of link declared by the socle and the modules present, the hierarchy apart.
//!
//! The set is inscribed only with its keys (`declare_relation_settings`): a set with keys whose
//! keys are not declared is refused by the registry. A world reads its copy at the boundary and
//! keeps a table of one byte per type (`RelationRules`), which the plan, the destruction at
//! once, the extraction and the dry run of `entity.destroy` read the same way.

use core::fmt;
use core::sync::atomic::{AtomicU8, Ordering};

use t3dd_base::{ModuleName, NameKey};
use t3dd_reflect::Reflect;
use t3dd_settings::{
    DeclaredKey, KeyDefault, KeyedSetting, SettingSetDecl, SettingType, Settings, SettingsBuilder,
};

use crate::entity::world::World;
use crate::registry::ComponentKey;
use crate::registry::decl::{ComponentDecl, ComponentSet, OnTargetDestroyed};
use crate::registry::error::EcsError;
use crate::registry::frozen::FrozenTypes;
use crate::spatial::{PARENT_LINK_NAME, ParentLink};

/// The name of the set of keys of `ecs.relation.on_target_destroyed.*`: one key per type of
/// link the host knows, the hierarchy apart.
pub const RELATION_KEYS: &str = "relation_types";

/// Fixed (format): what a stable name becomes in a key of the setting: each `.` made `_`.
const KEY_SEPARATOR: (char, char) = ('.', '_');

/// The settings of the domain `ecs.relation`: the rule of each type of link.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "ecs.relation_settings", version = 1, default)]
#[settings(domain = "ecs.relation", group = none)]
pub struct EcsRelationSettings {
    /// What becomes of a link when its target is destroyed, per type of link: the link removed,
    /// its source destroyed with the target, or the link kept, its target dangling. The
    /// hierarchy has no key: what becomes of the children of an entity destroyed is said by the
    /// destruction itself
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
    /// The key of a type is not a name of one segment of 31 bytes at most.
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
                "the type of link {ty} gives the key `{key}` to the setting ecs.relation.on_target_destroyed.*, which is not a name of one segment of 31 bytes at most: give it another with `#[component(relation(setting_key = \"…\"))]`"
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
        None => NameKey::new(&ty.replace(KEY_SEPARATOR.0, &KEY_SEPARATOR.1.to_string())),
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
        let rule = decl.relation.map_or(OnTargetDestroyed::Remove, |relation| {
            relation.on_target_destroyed
        });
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

/// Declares the keys of the setting of the links for the types of `sets` (the socle's and those
/// of each module present), then inscribes its set under the module of the world: the set is
/// never inscribed without its keys. Called by the facade and, through it, by the host of the
/// editor, before the freeze. A key refused stops the start, the types named; a set refused by
/// the builder is said by it.
pub fn declare_relation_settings(
    builder: &mut SettingsBuilder,
    sets: &[&'static ComponentSet],
) -> Result<(), RelationSettingsRefusal> {
    let keys = relation_keys(sets).map_err(RelationSettingsRefusal::Keys)?;
    builder.declare_keys(RELATION_KEYS, &keys);
    builder
        .add_set(crate::MODULE_NAME, EcsRelationSettings::DECL)
        .map_err(RelationSettingsRefusal::Set)
}

/// Why the setting of the links was not inscribed.
#[derive(Debug)]
pub enum RelationSettingsRefusal {
    /// Its keys.
    Keys(RelationKeyRefusal),
    /// Its set, refused by the builder.
    Set(t3dd_settings::SettingsError),
}

impl fmt::Display for RelationSettingsRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Keys(refused) => refused.fmt(f),
            Self::Set(refused) => write!(f, "{refused}"),
        }
    }
}

/// The set of the setting of the links, which a host inscribes with its keys: the one list the
/// editor reads beside `inscribed_sets`.
pub const RELATION_SETS: &[&SettingSetDecl] = &[EcsRelationSettings::DECL];

/// Fixed (format): the byte of each rule in `RelationRules`.
const RULE_BYTES: [OnTargetDestroyed; 3] = [
    OnTargetDestroyed::Remove,
    OnTargetDestroyed::DestroySource,
    OnTargetDestroyed::KeepDangling,
];

/// The byte of `rule`: its rank in `RULE_BYTES`.
fn byte_of(rule: OnTargetDestroyed) -> u8 {
    RULE_BYTES
        .iter()
        .position(|&held| held == rule)
        .and_then(|rank| u8::try_from(rank).ok())
        .unwrap_or_default()
}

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
            .map(|key| Ok(AtomicU8::new(byte_of(declared_rule(types, key)?))))
            .collect::<Result<_, EcsError>>()
            .map(Self)
    }

    /// The rule of the type of link `key`: one load.
    pub(crate) fn of(&self, key: ComponentKey) -> OnTargetDestroyed {
        self.0
            .get(key.index())
            .and_then(|byte| RULE_BYTES.get(usize::from(byte.load(Ordering::Relaxed))))
            .copied()
            .unwrap_or_default()
    }

    /// Writes the rule of `key`, only when it changes.
    fn set(&self, key: ComponentKey, rule: OnTargetDestroyed) {
        if let Some(byte) = self.0.get(key.index()) {
            let rule = byte_of(rule);
            if byte.load(Ordering::Relaxed) != rule {
                byte.store(rule, Ordering::Relaxed);
            }
        }
    }
}

/// The rule the type of `key` declares; `Remove` for a type that is no link.
fn declared_rule(types: &FrozenTypes, key: ComponentKey) -> Result<OnTargetDestroyed, EcsError> {
    Ok(types
        .decl(key)?
        .relation
        .map_or(OnTargetDestroyed::Remove, |relation| {
            relation.on_target_destroyed
        }))
}

impl World {
    /// Takes the rules of the links from the copy of `ecs.relation.*` the world holds: each type
    /// of link, the hierarchy apart, reads its key, in the order of their stable names, which is
    /// the order of the keys; without a copy, or with a copy whose keys are not the links of the
    /// world (said in the journal), each takes the rule its type declares. At the boundary
    /// (`StepOpen` inside a step), when the copies are installed or a version changes the set,
    /// and after the types took new keys: from the step that follows, the plan and the
    /// destruction at once read it. Nothing allocated; a byte written only when it changes.
    pub(crate) fn take_relation_rules(&self) -> Result<(), EcsError> {
        if self.step.is_some() {
            return Err(EcsError::StepOpen);
        }
        let cells = &self.cells;
        let parent = cells.types.key_of::<ParentLink>();
        let keyed = cells
            .relations_by_name
            .iter()
            .filter(|&&key| Some(key) != parent)
            .count();
        let mut outcome = Ok(());
        let mut apply = |given: Option<&[OnTargetDestroyed]>| {
            let mut rank = 0;
            for &relation in cells.relations_by_name.iter() {
                let declared = match declared_rule(&cells.types, relation) {
                    Ok(rule) => rule,
                    Err(refused) => {
                        outcome = Err(refused);
                        return;
                    }
                };
                let rule = if Some(relation) == parent {
                    declared
                } else {
                    let rule = given.and_then(|rules| rules.get(rank)).copied();
                    rank += 1;
                    rule.unwrap_or(declared)
                };
                cells.relation_rules.set(relation, rule);
            }
        };
        let held = self.with_settings(EcsRelationSettings::DECL, &mut |copy, _| {
            let given = t3dd_reflect::value_as::<EcsRelationSettings>(copy)
                .map(|settings| settings.on_target_destroyed.as_slice());
            match given {
                Some(rules) if rules.len() == keyed => apply(Some(rules)),
                _ => {
                    t3dd_journal::journal!(
                        warn,
                        crate::CHANNEL,
                        "ecs.relation.on_target_destroyed.*: the keys of the copy are not the {} types of link of the world: each takes the rule its type declares",
                        keyed
                    );
                    apply(None);
                }
            }
        })?;
        if !held {
            apply(None);
        }
        outcome
    }
}
