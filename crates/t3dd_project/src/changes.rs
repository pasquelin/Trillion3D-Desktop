//! The switch of the module window, and its mark (docs/design/core.md §3.2, §3.6, §9):
//! `project.module.add` takes a module (and what it requires), `project.module.remove`
//! leaves one (refused while a taken module requires it, unless `cascade`), and
//! `project.module.set` moves a taken module from one mark to another. Each edits the
//! manifest of the game and generates the list again; `dry_run` says what would change and
//! writes nothing.

use std::collections::{BTreeMap, BTreeSet};

use t3dd_base::{EngineError, MessageTemplate};

use crate::catalog::ModuleCatalog;
use crate::codes;
use crate::error::{fail, text, texts};
use crate::game_manifest::{GameManifest, TakenModule};
use crate::generate::GenerateReport;
use crate::only_in::OnlyIn;
use crate::order::start_order;
use crate::project::Project;
use crate::writer::ProjectWriter;

/// A module a change takes, leaves or marks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModuleChange {
    /// The module.
    pub module: String,
    /// Its mark: the new one, or the one it had when it is left.
    pub only_in: OnlyIn,
    /// For a module left: the features of the game that named it, which no longer do.
    pub named_by: Vec<String>,
}

/// What a change of the project's modules did, or would do in a dry run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChangeReport {
    /// Whether nothing was written.
    pub dry_run: bool,
    /// The modules taken, in start order.
    pub added: Vec<ModuleChange>,
    /// The modules left, in stop order.
    pub removed: Vec<ModuleChange>,
    /// The modules whose mark changed.
    pub marked: Vec<ModuleChange>,
    /// The list generated again; none in a dry run or when nothing changed.
    pub list: Option<GenerateReport>,
}

impl ChangeReport {
    fn new(dry_run: bool) -> Self {
        Self {
            dry_run,
            added: Vec::new(),
            removed: Vec::new(),
            marked: Vec::new(),
            list: None,
        }
    }

    /// Whether the change touched nothing.
    pub fn is_empty(&self) -> bool {
        self.added.is_empty() && self.removed.is_empty() && self.marked.is_empty()
    }
}

static WIDENS_TEMPLATE: MessageTemplate = MessageTemplate::checked(
    "the module {module}, marked `{mark}`, requires {required}, marked `{required_mark}`: it would be kept in an output without it",
    &["module", "mark", "required", "required_mark"],
    Some("give {required} a mark at least as wide as `{mark}`, or {module} a narrower one"),
    Some("project.module.set"),
);

/// `module`, of mark `mark`, requires `required`, of the narrower mark `required_mark`.
fn widens(module: &str, mark: OnlyIn, required: &str, required_mark: OnlyIn) -> EngineError {
    fail(
        codes::ONLY_IN_WIDENS,
        &WIDENS_TEMPLATE,
        vec![
            ("module", text(module)),
            ("mark", text(mark.as_str())),
            ("required", text(required)),
            ("required_mark", text(required_mark.as_str())),
        ],
    )
}

static OTHER_MARK_TEMPLATE: MessageTemplate = MessageTemplate::checked(
    "the project already takes {module}, marked `{mark}`",
    &["module", "mark"],
    Some("change its mark instead"),
    Some("project.module.set"),
);

static NOT_TAKEN_TEMPLATE: MessageTemplate = MessageTemplate::checked(
    "the project does not take the module {module}",
    &["module"],
    Some("take it first"),
    Some("project.module.add"),
);

static REQUIRED_TEMPLATE: MessageTemplate = MessageTemplate::checked(
    "the taken modules {by} require {module}",
    &["module", "by"],
    Some("remove them with it, with `cascade`"),
    Some("project.module.remove"),
);

/// The marks the modules of `wanted` take, with every module they require that the project
/// does not take yet: a required module takes the wider of its own default mark and the
/// mark of what requires it, so that no module is kept in an output without what it
/// requires. A required module the project takes already must have a mark wide enough.
pub(crate) fn plan_marks(
    wanted: &[(String, OnlyIn)],
    taken: &[TakenModule],
    catalog: &ModuleCatalog,
) -> Result<BTreeMap<String, OnlyIn>, EngineError> {
    let mut plan: BTreeMap<String, OnlyIn> = wanted.iter().cloned().collect();
    // The modules whose requirements are still to visit: each comes back only when its
    // mark widens.
    let mut pending: Vec<String> = plan.keys().cloned().collect();
    while let Some(name) = pending.pop() {
        let Some(&mark) = plan.get(&name) else {
            continue;
        };
        for required in &catalog.known(&name)?.requires {
            if let Some(kept) = taken.iter().find(|module| &module.name == required) {
                if !kept.only_in.covers(mark) {
                    return Err(widens(&name, mark, required, kept.only_in));
                }
                continue;
            }
            let needed = match plan.get(required) {
                Some(planned) => planned.wider(mark),
                None => catalog.known(required)?.default_only_in.wider(mark),
            };
            if plan.get(required) != Some(&needed) {
                plan.insert(required.clone(), needed);
                pending.push(required.clone());
            }
        }
    }
    Ok(plan)
}

/// Each pair of taken modules where the first, which requires the second, is kept in an
/// output without it: its mark is wider.
pub(crate) fn widenings<'t>(
    taken: &'t [TakenModule],
    catalog: &ModuleCatalog,
) -> Result<Vec<(&'t TakenModule, &'t TakenModule)>, EngineError> {
    let mut found = Vec::new();
    for kept in taken {
        for required in &catalog.known(&kept.name)?.requires {
            if let Some(below) = taken.iter().find(|other| &other.name == required)
                && !below.only_in.covers(kept.only_in)
            {
                found.push((kept, below));
            }
        }
    }
    Ok(found)
}

impl Project<'_> {
    /// Writes the manifest, then generates the list again.
    fn write_and_generate(
        &self,
        manifest: &GameManifest,
        writer: &mut dyn ProjectWriter,
    ) -> Result<GenerateReport, EngineError> {
        writer.replace_file(manifest.path(), manifest.to_text().as_bytes())?;
        self.generate(writer)
    }

    /// Adds to `manifest` a dependency on each module of `plan`, with its mark; gives them
    /// in start order.
    pub(crate) fn take_planned(
        &self,
        manifest: &mut GameManifest,
        plan: &BTreeMap<String, OnlyIn>,
    ) -> Result<Vec<(String, OnlyIn)>, EngineError> {
        for (planned, mark) in plan {
            let module = self.catalog.known(planned)?;
            manifest.add_dependency(
                &module.crate_name,
                &self.dependency_path(&module.path),
                *mark,
            )?;
        }
        let names: Vec<String> = plan.keys().cloned().collect();
        Ok(start_order(&names, self.catalog)?
            .into_iter()
            .map(|name| {
                let mark = plan.get(&name).copied().unwrap_or(OnlyIn::All);
                (name, mark)
            })
            .collect())
    }

    /// `project.module.add`: takes the module `name`, with the mark `only_in` or, when none
    /// is given, the one its manifest declares (`default-only-in`, else `all`); the modules
    /// it requires come with it.
    pub fn add_module(
        &self,
        name: &str,
        only_in: Option<OnlyIn>,
        dry_run: bool,
        writer: &mut dyn ProjectWriter,
    ) -> Result<ChangeReport, EngineError> {
        let module = self.catalog.known(name)?;
        let mark = only_in.unwrap_or(module.default_only_in);
        let mut manifest = self.manifest()?;
        let taken = manifest.taken(self.catalog);
        let mut report = ChangeReport::new(dry_run);
        if let Some(kept) = taken.iter().find(|kept| kept.name == name) {
            if kept.only_in == mark {
                return Ok(report);
            }
            return Err(fail(
                codes::MODULE_TAKEN_WITH_OTHER_MARK,
                &OTHER_MARK_TEMPLATE,
                vec![
                    ("module", text(name)),
                    ("mark", text(kept.only_in.as_str())),
                ],
            ));
        }
        let plan = plan_marks(&[(name.to_owned(), mark)], &taken, self.catalog)?;
        report.added = self
            .take_planned(&mut manifest, &plan)?
            .into_iter()
            .map(|(module, only_in)| ModuleChange {
                module,
                only_in,
                named_by: Vec::new(),
            })
            .collect();
        if !dry_run {
            report.list = Some(self.write_and_generate(&manifest, writer)?);
        }
        Ok(report)
    }

    /// `project.module.remove`: leaves the module `name`. Refused while taken modules
    /// require it; with `cascade`, they are left too, in stop order.
    pub fn remove_module(
        &self,
        name: &str,
        cascade: bool,
        dry_run: bool,
        writer: &mut dyn ProjectWriter,
    ) -> Result<ChangeReport, EngineError> {
        self.catalog.known(name)?;
        let mut manifest = self.manifest()?;
        let taken = manifest.taken(self.catalog);
        if !taken.iter().any(|kept| kept.name == name) {
            return Err(not_taken(name));
        }
        // Every taken module that requires `name`, directly or through others.
        let mut leaving = BTreeSet::from([name.to_owned()]);
        loop {
            let before = leaving.len();
            for kept in &taken {
                let module = self.catalog.known(&kept.name)?;
                if module
                    .requires
                    .iter()
                    .any(|required| leaving.contains(required))
                {
                    leaving.insert(kept.name.clone());
                }
            }
            if leaving.len() == before {
                break;
            }
        }
        let dependents: Vec<&String> = leaving.iter().filter(|left| *left != name).collect();
        if !dependents.is_empty() && !cascade {
            return Err(fail(
                codes::MODULE_REQUIRED,
                &REQUIRED_TEMPLATE,
                vec![("module", text(name)), ("by", texts(&dependents))],
            ));
        }
        let names: Vec<String> = leaving.into_iter().collect();
        let mut stop_order = start_order(&names, self.catalog)?;
        stop_order.reverse();
        let mut report = ChangeReport::new(dry_run);
        for left in stop_order {
            let Some(kept) = taken.iter().find(|kept| kept.name == left) else {
                continue;
            };
            let named_by = manifest.remove_dependency(&kept.key)?;
            report.removed.push(ModuleChange {
                module: left,
                only_in: kept.only_in,
                named_by,
            });
        }
        if !dry_run {
            report.list = Some(self.write_and_generate(&manifest, writer)?);
        }
        Ok(report)
    }

    /// `project.module.set`: gives the taken module `name` the mark `only_in`. Refused when
    /// a taken module that requires it would be kept in an output without it, or when it
    /// would be kept in an output without a module it requires.
    pub fn set_module_mark(
        &self,
        name: &str,
        only_in: OnlyIn,
        dry_run: bool,
        writer: &mut dyn ProjectWriter,
    ) -> Result<ChangeReport, EngineError> {
        self.catalog.known(name)?;
        let mut manifest = self.manifest()?;
        let mut taken = manifest.taken(self.catalog);
        let kept = taken
            .iter_mut()
            .find(|kept| kept.name == name)
            .ok_or_else(|| not_taken(name))?;
        let mut report = ChangeReport::new(dry_run);
        if kept.only_in == only_in {
            return Ok(report);
        }
        kept.only_in = only_in;
        let key = kept.key.clone();
        // Only a pair with this module is refused here; the others are `check`'s to say.
        if let Some((module, required)) = widenings(&taken, self.catalog)?
            .into_iter()
            .find(|(module, required)| module.name == name || required.name == name)
        {
            return Err(widens(
                &module.name,
                module.only_in,
                &required.name,
                required.only_in,
            ));
        }
        manifest.set_mark(&key, only_in)?;
        report.marked.push(ModuleChange {
            module: name.to_owned(),
            only_in,
            named_by: Vec::new(),
        });
        if !dry_run {
            report.list = Some(self.write_and_generate(&manifest, writer)?);
        }
        Ok(report)
    }
}

/// The project does not take `name`.
fn not_taken(name: &str) -> EngineError {
    fail(
        codes::MODULE_NOT_TAKEN,
        &NOT_TAKEN_TEMPLATE,
        vec![("module", text(name))],
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::tests::sample;

    #[test]
    fn required_modules_take_a_mark_wide_enough() -> Result<(), EngineError> {
        let catalog = sample();
        let plan = plan_marks(
            &[(String::from("inspector"), OnlyIn::Development)],
            &[],
            &catalog,
        )?;
        // The inspector requires the sky, which requires the renderer: both keep their own
        // wider default.
        assert_eq!(
            plan.into_iter().collect::<Vec<_>>(),
            [
                (String::from("inspector"), OnlyIn::Development),
                (String::from("renderer"), OnlyIn::All),
                (String::from("sky"), OnlyIn::All),
            ]
        );
        // A taken module of too narrow a mark is refused.
        let taken = [TakenModule {
            name: String::from("renderer"),
            key: String::from("t3dd_renderer"),
            only_in: OnlyIn::Test,
        }];
        assert_eq!(
            plan_marks(&[(String::from("sky"), OnlyIn::All)], &taken, &catalog)
                .map_err(|error| error.code),
            Err(codes::ONLY_IN_WIDENS)
        );
        assert_eq!(
            plan_marks(&[(String::from("gpu"), OnlyIn::All)], &[], &catalog)
                .map_err(|error| error.code),
            Err(codes::MODULE_UNKNOWN)
        );
        Ok(())
    }
}
