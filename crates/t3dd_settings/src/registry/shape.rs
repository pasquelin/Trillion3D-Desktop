//! The shape of the files, compiled off the frame (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/165-reglages-architecture.md` §3.4, §6,
//! `001-socle-du-moteur-et-reglages/181-reglages-decision-006-reglages-amendement-6.md`): the task that reads the files holds a compiler, a copy of what the registry
//! knows of its declarations and of the files of its shape (profiles, platforms). A file of
//! profiles or of platform that changes its shape, or whose lines move, gives a compiled shape
//! (the profiles flattened and checked, the order of the platforms, their notes) that the
//! settings task swaps for the former one, handed back to be freed off the frame.

use t3dd_base::NameKey;

use crate::own::RegistrySettings;
use crate::registry::profiles::ProfileBook;
use crate::registry::types::Note;
use crate::registry::{PlatformState, SettingsRegistry};
use crate::source::{FileLayer, PreparedSource};

/// The shape of the files once compiled: the profiles, the rank of each platform in the order
/// of the project, the notes of the compilation.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct CompiledShape {
    pub(crate) book: ProfileBook,
    /// The rank of each platform, by name, sorted by name.
    pub(crate) ranks: Vec<(NameKey, Option<u16>)>,
    pub(crate) notes: Vec<Note>,
}

impl CompiledShape {
    /// What the compilation said: profiles refused or replaced, platforms not listed.
    pub fn notes(&self) -> &[Note] {
        &self.notes
    }

    /// The rank of the platform `name`, when the project lists it.
    pub(crate) fn rank_of(&self, name: NameKey) -> Option<u16> {
        self.ranks
            .binary_search_by(|(held, _)| held.as_str().cmp(name.as_str()))
            .ok()
            .and_then(|at| self.ranks.get(at))
            .and_then(|(_, rank)| *rank)
    }
}

/// Compiles the shape of the files off the frame, in the task that reads them. Made from the
/// registry once frozen; every file of its shape goes through it, in the order the registry
/// receives them, so that its copy of the files is the registry's.
pub struct ProfileCompiler {
    /// A registry with the declarations, the references, the settings of the registry and
    /// the files of the shape, and nothing live: what the compilation reads.
    shadow: SettingsRegistry,
}

impl ProfileCompiler {
    /// Gives `prepared` its compiled shape when it is a file of the shape (the project, a
    /// platform, profiles) that changed its shape, moved its lines or comes in for the first
    /// time. Off the frame: it allocates and frees as it needs.
    ///
    /// `own` is the settings of the registry as they are now (the depth of the profiles, the
    /// caps of texts and lists): given at each compilation, never kept to grow old.
    pub fn compile(&mut self, prepared: &mut PreparedSource, own: &RegistrySettings) {
        let shadow = &mut self.shadow;
        // The file is copied only where it is a file of the shape.
        let new = match prepared.layer {
            FileLayer::Project => {
                shadow.project.clone_from(&prepared.snapshot);
                false
            }
            FileLayer::Platform(name) => {
                match shadow
                    .platforms
                    .binary_search_by(|held| held.name.as_str().cmp(name.as_str()))
                {
                    Ok(at) => {
                        shadow.platforms[at].snapshot.clone_from(&prepared.snapshot);
                        false
                    }
                    Err(at) => {
                        shadow.platforms.insert(
                            at,
                            PlatformState {
                                name,
                                snapshot: prepared.snapshot.clone(),
                                rank: None,
                                applies: false,
                            },
                        );
                        true
                    }
                }
            }
            layer @ (FileLayer::EngineProfiles | FileLayer::ProjectProfiles) => {
                let path = prepared.snapshot.origin.as_ref().map(|origin| &origin.path);
                let held = shadow.profile_files.iter().position(|(held, file)| {
                    *held == layer && file.origin.as_ref().map(|origin| &origin.path) == path
                });
                match held {
                    Some(at) => {
                        shadow.profile_files[at].1.clone_from(&prepared.snapshot);
                        false
                    }
                    None => {
                        shadow
                            .profile_files
                            .push((layer, prepared.snapshot.clone()));
                        true
                    }
                }
            }
            // Values and choices only: no shape (`001-socle-du-moteur-et-reglages/205-reglages-decision-026-global.md`).
            FileLayer::AllProjects
            | FileLayer::User
            | FileLayer::UserProfile(_)
            | FileLayer::Scene(_)
            | FileLayer::Session => {
                return;
            }
        };
        if !(new || prepared.shape_changed || prepared.moved) {
            return;
        }
        prepared.shape = Some(Box::new(self.recompile(own)));
    }

    /// Compiles again the shape of the files it holds, as they are, no file taken in, with the
    /// settings of the registry `own` as they are now: off the frame, without a copy of a file.
    pub fn recompile(&mut self, own: &RegistrySettings) -> CompiledShape {
        self.shadow.own.clone_from(own);
        self.compile_held()
    }

    /// Takes `own`, the settings of the registry, for its next compilation: moved in, never
    /// copied again (a compiler made for one compilation, off the frame).
    pub(crate) fn hold_own(&mut self, own: RegistrySettings) {
        self.shadow.own = own;
    }

    /// Compiles again the shape of the files it holds, with the settings of the registry it
    /// holds.
    pub(crate) fn compile_held(&mut self) -> CompiledShape {
        let shadow = &mut self.shadow;
        let mut notes = shadow.compile_profiles();
        notes.extend(shadow.rank_platforms());
        let ranks = shadow
            .platforms
            .iter()
            .map(|platform| (platform.name, platform.rank))
            .collect();
        let shape = CompiledShape {
            book: core::mem::take(&mut shadow.book),
            ranks,
            notes,
        };
        shadow.leaving.clear();
        shape
    }
}

impl SettingsRegistry {
    /// The compiler of the shape of the files, for the task that reads them: a copy of the
    /// declarations, of the references and of the files of the shape as they are now.
    pub fn profile_compiler(&self) -> ProfileCompiler {
        let mut shadow = SettingsRegistry::empty(self.profile, self.index.clone());
        shadow.settings = self.settings.clone();
        shadow.sets = self.sets.clone();
        shadow.set_addresses = self.set_addresses.clone();
        shadow.own_rank = self.own_rank;
        shadow.project = self.project.clone();
        shadow.profile_files = self.profile_files.clone();
        shadow.platforms = self.platforms.clone();
        ProfileCompiler { shadow }
    }

    /// The settings of the registry itself as they run (`setting.*`): what the façade gives
    /// the compiler of the shape at each compilation.
    pub fn registry_settings(&self) -> &RegistrySettings {
        &self.own
    }
}
