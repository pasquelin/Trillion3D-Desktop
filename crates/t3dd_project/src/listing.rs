//! `project.module.list` and `project.module.describe`: the list the module window of the
//! editor shows (docs/design/core.md §9, « Dans l'éditeur »), read from the catalogue and
//! the manifest of the game, without running Cargo.

use core::fmt;

use t3dd_base::{EngineError, HostKind, MessageTemplate};

use crate::codes;
use crate::error::{fail, text};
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

impl Project<'_> {
    /// The lines of the module list, for every module of the catalogue.
    fn rows(&self) -> Result<Vec<ModuleRow>, EngineError> {
        let taken = self.manifest()?.taken(self.catalog);
        Ok(self
            .catalog
            .modules
            .iter()
            .map(|module| {
                let required_by = taken
                    .iter()
                    .filter(|kept| {
                        self.catalog
                            .module(&kept.name)
                            .is_some_and(|other| other.requires.contains(&module.name))
                    })
                    .map(|kept| kept.name.clone())
                    .collect();
                ModuleRow {
                    name: module.name.clone(),
                    description: module.description.clone(),
                    only_in: taken
                        .iter()
                        .find(|kept| kept.name == module.name)
                        .map(|kept| kept.only_in),
                    required_by,
                    default_in_new_project: module.active_by_default
                        && module.hosts.contains(&HostKind::Game),
                    hosts: module.hosts.clone(),
                    platforms: module.platforms.clone(),
                    chantier: module.chantier.clone(),
                }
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
        let rows = self.rows()?;
        let advised: Vec<String> = if filter == ListFilter::Suggested {
            self.file_suggestions(scenes)?
                .suggestions
                .iter()
                .map(|suggestion| advised_module(suggestion).to_owned())
                .collect()
        } else {
            Vec::new()
        };
        Ok(rows
            .into_iter()
            .filter(|row| match filter {
                ListFilter::All => true,
                ListFilter::Taken => row.is_taken(),
                ListFilter::NotTaken => !row.is_taken(),
                ListFilter::Default => row.default_in_new_project,
                ListFilter::Suggested => advised.contains(&row.name),
            })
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
        let row = self
            .rows()?
            .into_iter()
            .find(|row| row.name == name)
            .ok_or_else(|| crate::catalog::unknown_module(name))?;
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
