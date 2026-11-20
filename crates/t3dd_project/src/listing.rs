//! `project.module.list` and `project.module.describe`: the list the module window of the
//! editor shows (docs/design/core.md §9, « Dans l'éditeur »), read from the catalogue and
//! the manifest of the game, without running Cargo.

use core::fmt;

use t3dd_base::{EngineError, HostKind, MessageTemplate};

use crate::catalog::CatalogModule;
use crate::codes;
use crate::error::{fail, text};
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
    /// Every filter.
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
            "unknown filter {filter}: expected `all`, `taken`, `not_taken`, `default` or `suggested`",
            &["filter"],
            None,
            None,
        );
        Self::ALL
            .into_iter()
            .find(|filter| filter.as_str() == written)
            .ok_or_else(|| {
                fail(
                    codes::FILTER_INVALID,
                    &TEMPLATE,
                    vec![("filter", text(format!("`{written}`")))],
                )
            })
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
    pub chantier: String,
}

impl ModuleRow {
    /// Whether the project takes it.
    pub fn is_taken(&self) -> bool {
        self.only_in.is_some()
    }
}

/// What `project.module.describe` says of one module.
#[derive(Clone, Debug, PartialEq, Eq)]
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
}

/// The module a piece of advice names.
fn advised_module(suggestion: &Suggestion) -> &str {
    match suggestion {
        Suggestion::Unused { module, .. }
        | Suggestion::Missing { module, .. }
        | Suggestion::NotGenerated { module }
        | Suggestion::DefaultAbsent { module } => module,
    }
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

/// Whether a new project takes `module`.
fn default_in_new_project(module: &CatalogModule) -> bool {
    module.active_by_default && module.hosts.contains(&HostKind::Game)
}

/// The line of the list of `module`, given the modules the project takes.
fn row(module: &CatalogModule, taken: &[TakenRow<'_>]) -> ModuleRow {
    ModuleRow {
        name: module.name.clone(),
        description: module.description.clone(),
        only_in: mark_of(taken, &module.name),
        required_by: taken
            .iter()
            .filter(|row| row.requires.contains(&module.name))
            .map(|row| row.kept.name.clone())
            .collect(),
        default_in_new_project: default_in_new_project(module),
        hosts: module.hosts.clone(),
        platforms: module.platforms.clone(),
        chantier: module.chantier.clone(),
    }
}

impl Project<'_> {
    /// The modules the project takes, in the order of their names, each with what it
    /// requires: read once for the whole list.
    fn taken_rows(&self) -> Result<Vec<TakenRow<'_>>, EngineError> {
        Ok(self
            .manifest()?
            .taken(self.catalog)
            .into_iter()
            .map(|kept| TakenRow {
                requires: self
                    .catalog
                    .module(&kept.name)
                    .map_or(&[][..], |module| module.requires.as_slice()),
                kept,
            })
            .collect())
    }

    /// `project.module.list`: every module of the engine that `filter` keeps, in the order
    /// of their names. `scenes` reads the scenes for the advice of the `suggested` filter.
    pub fn list_modules(
        &self,
        filter: ListFilter,
        scenes: Option<&dyn SceneTypeScanner>,
    ) -> Result<Vec<ModuleRow>, EngineError> {
        let taken = self.taken_rows()?;
        let advice = if filter == ListFilter::Suggested {
            self.file_suggestions(scenes)?.suggestions
        } else {
            Vec::new()
        };
        Ok(self
            .catalog
            .modules
            .iter()
            .filter(|module| match filter {
                ListFilter::All => true,
                ListFilter::Taken => mark_of(&taken, &module.name).is_some(),
                ListFilter::NotTaken => mark_of(&taken, &module.name).is_none(),
                ListFilter::Default => default_in_new_project(module),
                ListFilter::Suggested => advice
                    .iter()
                    .any(|suggestion| advised_module(suggestion) == module.name),
            })
            .map(|module| row(module, &taken))
            .collect())
    }

    /// `project.module.describe`: the line of the module `name`, what it requires and
    /// provides, its domains, and the advice that names it.
    pub fn describe_module(
        &self,
        name: &str,
        scenes: Option<&dyn SceneTypeScanner>,
    ) -> Result<ModuleDescription, EngineError> {
        let module = self.catalog.known(name)?;
        let row = row(module, &self.taken_rows()?);
        let suggestions = self
            .file_suggestions(scenes)?
            .suggestions
            .into_iter()
            .filter(|suggestion| advised_module(suggestion) == name)
            .collect();
        Ok(ModuleDescription {
            row,
            requires: module.requires.clone(),
            provides: module.provides.clone(),
            domains: module.domains().map(str::to_owned).collect(),
            needs: module.needs.clone(),
            suggestions,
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
