//! `project.module.list` and `project.module.describe`: the list the module window of the
//! editor shows (docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/014-core-surface-de-commande.md §9, « Dans l'éditeur »), read from the catalogue and
//! the manifest of the game, without running Cargo.

use core::fmt;

use t3dd_base::{EngineError, HostKind, MessageTemplate};

use crate::catalog::{CatalogModule, ModuleCatalog};
use crate::codes;
use crate::create::in_new_project;
use crate::error::word_among;
use crate::game_manifest::TakenModule;
use crate::only_in::OnlyIn;
use crate::project::Project;
use crate::suggest::{SceneTypeScanner, Suggestion};

/// Which modules `project.module.list` gives.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ListFilter {
    /// Every module of the engine.
    All,
    /// The modules the project takes.
    Taken,
    /// The modules it does not take.
    NotTaken,
    /// The modules a new project takes.
    Default,
    /// The modules a piece of advice names.
    Suggested,
}

impl ListFilter {
    /// Fixed (structure): every filter, each variant of the enumeration once.
    pub const ALL: [ListFilter; 5] = [
        Self::All,
        Self::Taken,
        Self::NotTaken,
        Self::Default,
        Self::Suggested,
    ];

    /// The text form.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Taken => "taken",
            Self::NotTaken => "not_taken",
            Self::Default => "default",
            Self::Suggested => "suggested",
        }
    }

    /// Reads the text form.
    pub fn parse(written: &str) -> Result<Self, EngineError> {
        static TEMPLATE: MessageTemplate = MessageTemplate::checked(
            "unknown filter {filter}: expected \"all\", \"taken\", \"not_taken\", \"default\" or \"suggested\"",
            &["filter"],
            None,
            None,
        );
        word_among(
            &Self::ALL,
            Self::as_str,
            written,
            (codes::FILTER_INVALID, &TEMPLATE, "filter"),
        )
    }
}

impl fmt::Display for ListFilter {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// One line of the module list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModuleRow {
    /// The module.
    pub name: String,
    /// What it does.
    pub description: String,
    /// Its mark, when the project takes it.
    pub only_in: Option<OnlyIn>,
    /// The taken modules that require it.
    pub required_by: Vec<String>,
    /// Whether a new project takes it.
    pub default_in_new_project: bool,
    /// The hosts it may live in.
    pub hosts: Vec<HostKind>,
    /// The systems it runs on; every system when empty.
    pub platforms: Vec<String>,
    /// The work package that delivers it.
    pub work_package: String,
}

impl ModuleRow {
    /// Whether the project takes it.
    pub fn is_taken(&self) -> bool {
        self.only_in.is_some()
    }
}

/// What `project.module.list` gives.
#[derive(Clone, Debug, PartialEq)]
pub struct ModuleList {
    /// The lines, in the order of the names of their modules.
    pub rows: Vec<ModuleRow>,
    /// The refusal of the module table of the game's manifest, when it is wrong: the lines
    /// are then those of the engine's modules alone, which a wrong table never hides.
    pub game_refused: Option<EngineError>,
}

/// What `project.module.describe` says of one module.
#[derive(Clone, Debug, PartialEq)]
pub struct ModuleDescription {
    /// Its line of the list.
    pub row: ModuleRow,
    /// The modules it requires.
    pub requires: Vec<String>,
    /// The types a scene may name from it.
    pub provides: Vec<String>,
    /// The domains of commands it owns.
    pub domains: Vec<String>,
    /// The facts without which it is blocked.
    pub needs: Vec<String>,
    /// The advice that names it.
    pub suggestions: Vec<Suggestion>,
    /// The refusal of the module table of the game's manifest, when it is wrong: a module of
    /// the engine is still described.
    pub game_refused: Option<EngineError>,
}

/// A module the project takes, with its mark and the modules it requires.
struct TakenRow<'c> {
    /// The module and its mark.
    kept: TakenModule,
    /// The modules it requires, from the catalogue.
    requires: &'c [String],
}

/// The mark of the module `name` among `taken`, which is in the order of the names; none
/// when the project does not take it.
fn mark_of(taken: &[TakenRow<'_>], name: &str) -> Option<OnlyIn> {
    taken
        .binary_search_by(|row| row.kept.name.as_str().cmp(name))
        .ok()
        .and_then(|at| taken.get(at))
        .map(|row| row.kept.only_in)
}

/// The line of the list of `module`, given the modules the project takes and the system of
/// its target.
fn row(module: &CatalogModule, taken: &[TakenRow<'_>], platform: &str) -> ModuleRow {
    ModuleRow {
        name: module.name.clone(),
        description: module.description.clone(),
        only_in: mark_of(taken, &module.name),
        required_by: taken
            .iter()
            .filter(|row| row.requires.contains(&module.name))
            .map(|row| row.kept.name.clone())
            .collect(),
        default_in_new_project: in_new_project(module, HostKind::Game, platform),
        hosts: module.hosts.clone(),
        platforms: module.platforms.clone(),
        work_package: module.work_package.clone(),
    }
}

/// The modules `taken`, in the order of their names, each with what it requires in
/// `catalog`: read once for the whole list.
fn taken_rows(catalog: &ModuleCatalog, taken: Vec<TakenModule>) -> Vec<TakenRow<'_>> {
    taken
        .into_iter()
        .map(|kept| TakenRow {
            requires: catalog
                .module(&kept.name)
                .map_or(&[][..], |module| module.requires.as_slice()),
            kept,
        })
        .collect()
}

impl Project<'_> {
    /// `project.module.list`: every module of the engine that `filter` keeps, and the module
    /// the game declares in its own manifest, taken in every output, in the order of their
    /// names. `scenes` reads the scenes for the advice of the `suggested` filter. A wrong
    /// module table of the game's manifest does not hide the engine's modules: its refusal is
    /// given beside them.
    pub fn list_modules(
        &self,
        filter: ListFilter,
        scenes: Option<&dyn SceneTypeScanner>,
    ) -> Result<ModuleList, EngineError> {
        let manifest = self.manifest()?;
        let ((_, catalog, taken), game_refused) = self.game_and_taken_or_engine(&manifest);
        let platform = self.target_facts()?.os.as_str();
        let advice = if filter == ListFilter::Suggested {
            self.suggestions_for(&taken, &catalog, scenes, platform)?
                .suggestions
        } else {
            Vec::new()
        };
        let taken = taken_rows(&catalog, taken);
        let rows = catalog
            .modules()
            .iter()
            .filter(|module| match filter {
                ListFilter::All => true,
                ListFilter::Taken => mark_of(&taken, &module.name).is_some(),
                ListFilter::NotTaken => mark_of(&taken, &module.name).is_none(),
                ListFilter::Default => in_new_project(module, HostKind::Game, platform),
                ListFilter::Suggested => advice
                    .iter()
                    .any(|suggestion| suggestion.module() == module.name),
            })
            .map(|module| row(module, &taken, platform))
            .collect();
        Ok(ModuleList { rows, game_refused })
    }

    /// `project.module.describe`: the line of the module `name`, what it requires and
    /// provides, its domains, and the advice that names it. A wrong module table of the
    /// game's manifest does not keep a module of the engine from being described: its refusal
    /// is given beside.
    pub fn describe_module(
        &self,
        name: &str,
        scenes: Option<&dyn SceneTypeScanner>,
    ) -> Result<ModuleDescription, EngineError> {
        let manifest = self.manifest()?;
        let ((_, catalog, taken), game_refused) = self.game_and_taken_or_engine(&manifest);
        // A name the catalogue does not hold may be the game's own module, whose table is
        // refused: that refusal says more than an unknown module. Any other name is unknown.
        let module = match catalog.known(name) {
            Ok(module) => module,
            Err(unknown) => {
                return Err(game_refused
                    .filter(|_| manifest.may_name_game_module(name))
                    .unwrap_or(unknown));
            }
        };
        let platform = self.target_facts()?.os.as_str();
        let suggestions = self
            .suggestions_for(&taken, &catalog, scenes, platform)?
            .suggestions
            .into_iter()
            .filter(|suggestion| suggestion.module() == name)
            .collect();
        let row = row(module, &taken_rows(&catalog, taken), platform);
        Ok(ModuleDescription {
            row,
            requires: module.requires.clone(),
            provides: module.provides.clone(),
            domains: module.domains().map(str::to_owned).collect(),
            needs: module.needs.clone(),
            suggestions,
            game_refused,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filter_texts_stable() {
        for filter in ListFilter::ALL {
            assert_eq!(ListFilter::parse(filter.as_str()), Ok(filter));
            assert_eq!(filter.to_string(), filter.as_str());
        }
        assert_eq!(
            ListFilter::parse("chosen").map_err(|error| error.code),
            Err(codes::FILTER_INVALID)
        );
    }
}
