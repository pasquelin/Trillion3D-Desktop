//! The profiles, compiled when their files are read: each one flattened over its parents,
//! checked against the group of its selector, its values sorted by setting
//! (`docs/design/reglages.md` §3.5). A switch of profile then costs the size of the two
//! profiles, never the count of the settings.

use t3dd_base::NameKey;
use t3dd_collections::{NameId, intern};

use crate::codes;
use crate::decl::{GroupName, Selects, Source};
use crate::index::SettingKey;
use crate::registry::engine::{JudgedLine, JudgedLines, JudgedPlace, written_at};
use crate::registry::types::{Note, Position};
use crate::registry::{Ctx, SettingsRegistry, sorted_get};
use crate::source::{EntryValue, FileLayer, ProfileDef, ValueOrigin};

/// A value of a profile.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ProfileEntry {
    pub(crate) value: EntryValue,
    pub(crate) origin: ValueOrigin,
}

/// A profile, flattened over its parents.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct CompiledProfile {
    pub(crate) selector: SettingKey,
    pub(crate) name: NameKey,
    pub(crate) id: Option<NameId>,
    pub(crate) values: Vec<(SettingKey, ProfileEntry)>,
}

impl CompiledProfile {
    /// The value it gives `key`.
    pub(crate) fn get(&self, key: SettingKey) -> Option<&ProfileEntry> {
        sorted_get(&self.values, key)
    }

    /// The settings it sets.
    pub(crate) fn keys(&self) -> impl Iterator<Item = SettingKey> + '_ {
        self.values.iter().map(|(key, _)| *key)
    }
}

/// Every profile, by selector and name.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct ProfileBook {
    profiles: Vec<CompiledProfile>,
    /// The selectors of the free profiles, the strongest first.
    pub(crate) free_order: Vec<SettingKey>,
}

impl ProfileBook {
    /// The profile `name` of the group selector `selector`.
    pub(crate) fn find(&self, selector: SettingKey, name: NameId) -> Option<&CompiledProfile> {
        self.profiles
            .binary_search_by(|profile| (profile.selector, profile.id).cmp(&(selector, Some(name))))
            .ok()
            .and_then(|at| self.profiles.get(at))
    }

    /// The profile of the free selector `selector`.
    pub(crate) fn free(&self, selector: SettingKey) -> Option<&CompiledProfile> {
        self.profiles
            .binary_search_by(|profile| (profile.selector, profile.id).cmp(&(selector, None)))
            .ok()
            .and_then(|at| self.profiles.get(at))
    }
}

/// A profile as read, with whether it ships with the engine: borrowed from its file, never
/// copied.
struct Written<'d> {
    def: &'d ProfileDef,
    engine: bool,
}

impl SettingsRegistry {
    /// Compiles every profile of every file of the author; the notes say what was refused.
    pub(crate) fn compile_profiles(&mut self) -> Vec<Note> {
        // The definitions are read where they are: the files are set aside while the values
        // are checked, which needs the registry, and put back after.
        let project = core::mem::take(&mut self.project.profiles);
        let files = core::mem::take(&mut self.profile_files);
        let notes = self.compile_from(&project, &files);
        self.project.profiles = project;
        self.profile_files = files;
        notes
    }

    /// Compiles the profiles of `project` and of `files`.
    fn compile_from(
        &mut self,
        project: &[ProfileDef],
        files: &[(FileLayer, crate::source::SourceSnapshot)],
    ) -> Vec<Note> {
        let mut notes = Vec::new();
        let mut written: Vec<Written<'_>> = project
            .iter()
            .map(|def| Written { def, engine: false })
            .collect();
        for (layer, snapshot) in files {
            let engine = *layer == FileLayer::EngineProfiles;
            written.extend(snapshot.profiles.iter().map(|def| Written { def, engine }));
        }
        // One profile per selector and name: the project's replaces the engine's; two of one
        // layer keep the first written.
        written.sort_by(|a, b| {
            (a.def.selector, a.def.name.as_str(), !a.engine, a.def.at).cmp(&(
                b.def.selector,
                b.def.name.as_str(),
                !b.engine,
                b.def.at,
            ))
        });
        let mut chosen: Vec<Written<'_>> = Vec::with_capacity(written.len());
        for profile in written {
            match chosen.last_mut() {
                Some(last)
                    if last.def.selector == profile.def.selector
                        && last.def.name == profile.def.name =>
                {
                    if last.engine && !profile.engine {
                        notes.push(note(
                            codes::warnings::PROFILE_REPLACED,
                            profile.def.selector,
                            &profile.def.name,
                        ));
                        *last = profile;
                    } else {
                        notes.push(note(
                            codes::PROFILE_EXISTS,
                            profile.def.selector,
                            &profile.def.name,
                        ));
                    }
                }
                _ => chosen.push(profile),
            }
        }
        let max_depth = usize::try_from(self.own.max_profile_depth).unwrap_or(usize::MAX);
        let mut compiled = Vec::with_capacity(chosen.len());
        for profile in &chosen {
            if let Some(profile) = self.compile_one(profile.def, &chosen, max_depth, &mut notes) {
                compiled.push(profile);
            }
        }
        let free_order = free_order(&chosen, &mut compiled, &mut notes, self);
        // Sorted by selector and name: a lookup by the choice of a selector is a search.
        compiled.sort_by_key(|profile| (profile.selector, profile.id));
        self.book = ProfileBook {
            profiles: compiled,
            free_order,
        };
        notes
    }

    /// Flattens and checks one profile.
    fn compile_one(
        &mut self,
        def: &ProfileDef,
        chosen: &[Written<'_>],
        max_depth: usize,
        notes: &mut Vec<Note>,
    ) -> Option<CompiledProfile> {
        let selects = self.info(def.selector).and_then(|info| info.decl.selects);
        let group = match selects {
            Some(Selects::Group(group)) => Some(group),
            Some(Selects::Free(name)) if name == def.name.as_str() => None,
            _ => {
                notes.push(note(codes::PROFILE_UNKNOWN, def.selector, &def.name));
                return None;
            }
        };
        // The chain, from the profile up to its root.
        let mut chain: Vec<&ProfileDef> = vec![def];
        let mut parent = def.extends;
        while let Some(name) = parent {
            let Some(found) = chosen
                .iter()
                .map(|written| written.def)
                .find(|candidate| candidate.selector == def.selector && candidate.name == name)
            else {
                notes.push(note(codes::PROFILE_UNKNOWN, def.selector, &name));
                return None;
            };
            if chain.iter().any(|held| held.name == found.name) {
                notes.push(note(codes::PROFILE_CYCLE, def.selector, &def.name));
                return None;
            }
            chain.push(found);
            if chain.len() > max_depth.saturating_add(1) {
                notes.push(note(codes::PROFILE_TOO_DEEP, def.selector, &def.name));
                return None;
            }
            parent = found.extends;
        }
        // From the root down: a child's value replaces its parent's.
        let mut values: Vec<(SettingKey, ProfileEntry)> = Vec::new();
        for link in chain.iter().rev() {
            for entry in &link.values {
                let held = ProfileEntry {
                    value: entry.value.clone(),
                    origin: ValueOrigin::File(entry.at),
                };
                match values.binary_search_by_key(&entry.key, |(key, _)| *key) {
                    Ok(at) => values[at].1 = held,
                    Err(at) => values.insert(at, (entry.key, held)),
                }
            }
        }
        values.retain_mut(|(key, entry)| {
            let refusal = self.check_profile_value(*key, group, &mut entry.value);
            if let Some(code) = refusal {
                notes.push(note(code, *key, &def.name));
            }
            refusal.is_none()
        });
        let id = match group {
            Some(_) => match intern(def.name.as_str()) {
                Ok(id) => Some(id),
                Err(_) => {
                    notes.push(note(codes::PROFILE_UNKNOWN, def.selector, &def.name));
                    return None;
                }
            },
            None => None,
        };
        Some(CompiledProfile {
            selector: def.selector,
            name: def.name,
            id,
            values,
        })
    }

    /// Judges each profile of the book with a value in a set with a check, on the structure
    /// it gives where its selector chooses it (`docs/design/reglages.md` §3.8, step 7;
    /// amendment 19, point 38): its values posed together in the place of the profile its
    /// selector holds now, whichever that is; while the check refuses, its last value written
    /// leaves, said at its place. Run on the registry once the book is in place, at the freeze
    /// and when a shape compiled off the frame is swapped in: whether a value left.
    pub(crate) fn judge_profiles(&mut self, notes: &mut Vec<Note>) -> bool {
        if !self.judges() {
            return false;
        }
        let mut any = false;
        for at in 0..self.book.profiles.len() {
            let Some(profile) = self.book.profiles.get(at) else {
                continue;
            };
            let (selector, name) = (profile.selector, profile.name);
            if !profile
                .values
                .iter()
                .any(|(key, _)| self.in_checked_set(*key))
            {
                continue;
            }
            // Out of the book while it is judged: its values judged take its place.
            let mut values = self
                .book
                .profiles
                .get_mut(at)
                .map(|profile| core::mem::take(&mut profile.values))
                .unwrap_or_default();
            let source = self
                .resolved_at(selector, Ctx::Common)
                .map_or(Source::Declared, |held| held.position.source());
            let place = JudgedPlace {
                position: Position::Profile { source, selector },
                ctx: Ctx::Common,
                replaces: true,
            };
            // The values in the order they were written.
            let mut order = core::mem::take(&mut self.judging.order);
            order.clear();
            order.extend(0..values.len());
            // Unstable, with the rank as the tie-break: the same order, and no buffer allocated.
            order.sort_unstable_by_key(|&rank| {
                let written = values.get(rank).map(|(_, entry)| written_at(entry.origin));
                (written, rank)
            });
            let mut refused = core::mem::take(&mut self.judging.refused);
            refused.clear();
            self.judge_sets(
                place,
                &ProfileLines {
                    values: &values,
                    order: &order,
                },
                &mut refused,
            );
            // The values refused, by their rank in the profile, the last first.
            for line in &mut refused {
                *line = order.get(*line).copied().unwrap_or(usize::MAX);
            }
            refused.sort_unstable();
            refused.dedup();
            for &rank in refused.iter().rev() {
                if rank >= values.len() {
                    continue;
                }
                let (key, entry) = values.remove(rank);
                let place = match entry.origin {
                    ValueOrigin::File(place) => {
                        format!(" (line {}, column {})", place.line, place.column)
                    }
                    _ => String::new(),
                };
                notes.push(Note {
                    code: codes::INVALID_COMBINATION,
                    key: Some(key),
                    message: format!("{}{place}", name.as_str()).into_boxed_str(),
                });
                if let EntryValue::Value(value) = entry.value
                    && !value.is_scalar()
                {
                    self.leaving.push(value);
                }
            }
            any |= refused.iter().any(|&rank| rank != usize::MAX);
            self.judging.refused = refused;
            self.judging.order = order;
            if let Some(profile) = self.book.profiles.get_mut(at) {
                profile.values = values;
            }
        }
        any
    }

    /// Why a value of a profile is refused, if it is: outside the group of its selector, a
    /// selector set by a free profile, or a value its setting does not admit.
    fn check_profile_value(
        &mut self,
        key: SettingKey,
        group: Option<&'static str>,
        value: &mut EntryValue,
    ) -> Option<t3dd_base::ErrorCode> {
        let info = self.info(key)?;
        match group {
            Some(group) if info.group != GroupName::Named(group) => {
                return Some(codes::PROFILE_OUTSIDE_GROUP);
            }
            None if info.decl.selects.is_some() => return Some(codes::PROFILE_OUTSIDE_GROUP),
            _ => {}
        }
        self.check_entry_value(key, value)
    }
}

/// A note about a profile.
fn note(code: t3dd_base::ErrorCode, key: SettingKey, profile: &NameKey) -> Note {
    Note {
        code,
        key: Some(key),
        message: Box::from(profile.as_str()),
    }
}

/// The free selectors, the strongest first: a profile that says it comes after another wins
/// over it on the settings both set; two that overlap without saying so are refused, the
/// later by name dropped.
fn free_order(
    chosen: &[Written<'_>],
    compiled: &mut Vec<CompiledProfile>,
    notes: &mut Vec<Note>,
    registry: &SettingsRegistry,
) -> Vec<SettingKey> {
    let after_of = |profile: &CompiledProfile| -> &[NameKey] {
        chosen
            .iter()
            .find(|written| {
                written.def.selector == profile.selector && written.def.name == profile.name
            })
            .map_or(&[], |written| written.def.after.as_slice())
    };
    let is_free = |profile: &CompiledProfile| {
        matches!(
            registry
                .info(profile.selector)
                .and_then(|info| info.decl.selects),
            Some(Selects::Free(_))
        )
    };
    let mut free: Vec<usize> = (0..compiled.len())
        .filter(|at| is_free(&compiled[*at]))
        .collect();
    free.sort_by(|a, b| compiled[*a].name.as_str().cmp(compiled[*b].name.as_str()));
    // Overlaps without an order: the later by name is refused.
    let mut dropped: Vec<usize> = Vec::new();
    for (rank, &a) in free.iter().enumerate() {
        for &b in &free[rank + 1..] {
            if dropped.contains(&a) || dropped.contains(&b) {
                continue;
            }
            let overlap = compiled[a].keys().any(|key| compiled[b].get(key).is_some());
            let ordered = after_of(&compiled[a]).contains(&compiled[b].name)
                || after_of(&compiled[b]).contains(&compiled[a].name);
            if overlap && !ordered {
                notes.push(note(
                    codes::PROFILE_OVERLAP,
                    compiled[b].selector,
                    &compiled[b].name,
                ));
                dropped.push(b);
            }
        }
    }
    free.retain(|at| !dropped.contains(at));
    // The strongest first: a profile goes before every profile it comes after.
    let mut order: Vec<usize> = Vec::with_capacity(free.len());
    let mut left = free.clone();
    while !left.is_empty() {
        let next = left
            .iter()
            .position(|&candidate| {
                !left.iter().any(|&other| {
                    other != candidate
                        && after_of(&compiled[other]).contains(&compiled[candidate].name)
                })
            })
            .unwrap_or_default();
        order.push(left.remove(next));
    }
    let selectors = order.iter().map(|at| compiled[*at].selector).collect();
    let mut rank = 0;
    compiled.retain(|_| {
        let keep = !dropped.contains(&rank);
        rank += 1;
        keep
    });
    selectors
}

/// The values of a profile judged, in the order `order` gives: their ranks, as written.
struct ProfileLines<'a> {
    values: &'a [(SettingKey, ProfileEntry)],
    order: &'a [usize],
}

impl JudgedLines for ProfileLines<'_> {
    fn count(&self) -> usize {
        self.order.len()
    }

    fn line(&self, at: usize) -> Option<JudgedLine<'_>> {
        let (key, entry) = self.values.get(*self.order.get(at)?)?;
        Some(JudgedLine {
            key: *key,
            value: &entry.value,
            origin: entry.origin,
            removable: true,
        })
    }
}
