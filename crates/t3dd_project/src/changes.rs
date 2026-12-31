//! The switch of the module window, and its mark (docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/003-core-architecture.md §3.2, §3.6, §9):
//! `project.module.add` takes a module (and what it requires), `project.module.remove`
//! leaves one (refused while a taken module requires it, unless `cascade`), and
//! `project.module.set` moves a taken module from one mark to another. Each edits the
//! manifest of the game, its feature `t3dd-test` turning on the explanations of the commands
//! of each dependency that offers them, and generates the list again; `dry_run` says what
//! would change and writes nothing.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use t3dd_base::{EngineError, MessageTemplate};

use crate::catalog::{CatalogModule, ModuleCatalog};
use crate::codes;
use crate::error::{fail, read_optional_bytes, text, texts, with_detail};
use crate::game_manifest::{GameManifest, GameModule, LOCK_FILE, TakenModule};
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
    /// The list generated again, also when nothing else changed, so that a stale list is
    /// mended; none in a dry run.
    pub list: Option<GenerateReport>,
    /// Whether the change was judged to keep, in every build it touches, what the game's own
    /// module requires: true when it was, and when there was nothing to judge (no module of
    /// the game, a module that requires nothing, a change that takes nothing away); false
    /// only in a dry run of a narrowed mark on a dependency that an option of the game also
    /// turns on, whose builds no output tells apart. The change written is always judged, by
    /// the list it generates.
    pub builds_judged: bool,
}

impl ChangeReport {
    fn new(dry_run: bool) -> Self {
        Self {
            dry_run,
            added: Vec::new(),
            removed: Vec::new(),
            marked: Vec::new(),
            list: None,
            builds_judged: true,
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

static REQUIRED_BY_GAME_TEMPLATE: MessageTemplate = MessageTemplate::checked(
    "the module {game} of the game requires {module}: its `requires` lists {listed}",
    &["module", "game", "listed"],
    Some(
        "take {listed} out of `requires` in `[package.metadata.t3dd.module]` of the game's manifest first",
    ),
    None,
);

static GAME_OWN_TEMPLATE: MessageTemplate = MessageTemplate::checked(
    "the module {module} is the game's own, which is in every output of the game: no command takes it, leaves it or marks it",
    &["module"],
    Some("change it in `[package.metadata.t3dd.module]` of the game's manifest"),
    None,
);

/// The module of the engine `name` that a command changes: refused, with what to do instead,
/// when it is `game`, the module the game declares in its own manifest.
fn engine_module<'c>(
    catalog: &'c ModuleCatalog,
    name: &str,
    game: Option<&GameModule>,
) -> Result<&'c CatalogModule, EngineError> {
    if game.is_some_and(|game| game.module.name == name) {
        return Err(fail(
            codes::GAME_MODULE_FIXED,
            &GAME_OWN_TEMPLATE,
            vec![("module", text(name))],
        ));
    }
    catalog.known(name)
}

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
    /// Writes the manifest, then generates the list again. When the list cannot be made,
    /// the manifest and the lock file of the game's workspace, which Cargo may have written
    /// again in between, are given back their bytes, each only if they changed: a change is
    /// whole or not at all. When even that fails, the error of the generation is given, each
    /// failure of the giving back joined to it.
    fn write_and_generate(
        &self,
        manifest: &GameManifest,
        writer: &mut dyn ProjectWriter,
    ) -> Result<GenerateReport, EngineError> {
        let before = self.files_before(manifest.path())?;
        writer.replace_file(manifest.path(), manifest.to_text().as_bytes())?;
        self.generate(writer)
            .map_err(|error| before.give_back(error, writer))
    }

    /// The manifest at `manifest` and the lock file of the game's workspace, as they are
    /// before a command writes the manifest. The lock file is the workspace's: beside the
    /// game when it is its own workspace, at the root of the one that lists it otherwise.
    pub(crate) fn files_before(&self, manifest: &Path) -> Result<FilesBefore, EngineError> {
        let lock = self
            .tools
            .workspace_manifest(manifest)
            .ok()
            .and_then(|workspace| workspace.parent().map(|root| root.join(LOCK_FILE)))
            .unwrap_or_else(|| self.root.join(LOCK_FILE));
        Ok(FilesBefore {
            manifest_bytes: read_optional_bytes(manifest)?,
            manifest: manifest.to_path_buf(),
            lock_bytes: read_optional_bytes(&lock)?,
            lock,
        })
    }
}

/// The manifest of a game and the lock file of its workspace, as they were before a command
/// wrote the manifest: given back when what follows fails, so that a change is whole or not
/// at all.
pub(crate) struct FilesBefore {
    manifest: PathBuf,
    manifest_bytes: Option<Vec<u8>>,
    lock: PathBuf,
    lock_bytes: Option<Vec<u8>>,
}

impl FilesBefore {
    /// Gives back their bytes to the manifest and the lock file, which Cargo may have written
    /// again in between, each only if it changed; gives `error`, each failure of the giving
    /// back joined to it.
    pub(crate) fn give_back(
        self,
        mut error: EngineError,
        writer: &mut dyn ProjectWriter,
    ) -> EngineError {
        for (path, before, detail) in [
            (
                self.manifest,
                self.manifest_bytes,
                "manifest_not_given_back",
            ),
            (self.lock, self.lock_bytes, "lock_not_given_back"),
        ] {
            // A lock file Cargo made where there was none is left: it holds no choice of
            // the project, and Cargo makes it again.
            let Some(bytes) = before else {
                continue;
            };
            let given_back = match read_optional_bytes(&path) {
                Ok(Some(now)) if now == bytes => Ok(()),
                _ => writer.replace_file(&path, &bytes),
            };
            if let Err(failed) = given_back {
                error = with_detail(error, detail, text(failed.to_string()));
            }
        }
        error
    }
}

impl Project<'_> {
    /// Generates the list again unless in a dry run: a change that changes nothing still
    /// mends a stale list.
    fn mend(
        &self,
        dry_run: bool,
        writer: &mut dyn ProjectWriter,
    ) -> Result<Option<GenerateReport>, EngineError> {
        if dry_run {
            Ok(None)
        } else {
            self.generate(writer).map(Some)
        }
    }

    /// Adds to `manifest` a dependency on each module of `plan`, with its mark; gives them
    /// in start order, each with its mark and the key of its dependency.
    pub(crate) fn take_planned(
        &self,
        manifest: &mut GameManifest,
        plan: &BTreeMap<String, OnlyIn>,
    ) -> Result<Vec<TakenModule>, EngineError> {
        self.take_planned_with(manifest, plan, &|crate_path| {
            self.dependency_path(crate_path)
        })
    }

    /// [`Project::take_planned`], the path of each crate written by `path_of`.
    pub(crate) fn take_planned_with(
        &self,
        manifest: &mut GameManifest,
        plan: &BTreeMap<String, OnlyIn>,
        path_of: &dyn Fn(&str) -> String,
    ) -> Result<Vec<TakenModule>, EngineError> {
        let mut taken = Vec::with_capacity(plan.len());
        for (planned, mark) in plan {
            let module = self.catalog.known(planned)?;
            let key = manifest.add_dependency(&module.crate_name, &path_of(&module.path), *mark)?;
            taken.push(TakenModule {
                name: planned.clone(),
                key,
                only_in: *mark,
            });
        }
        let names: Vec<&String> = plan.keys().collect();
        let rank: BTreeMap<String, usize> = start_order(&names, self.catalog)?
            .into_iter()
            .enumerate()
            .map(|(at, name)| (name, at))
            .collect();
        taken.sort_by_key(|module| rank.get(&module.name).copied());
        Ok(taken)
    }

    /// `project.module.add`: takes the module `name`, with the mark `only_in` or, when none
    /// is given, the one its manifest declares (`default-only-in`, else `all`); the modules
    /// it requires come with it. A module already taken is left as it is, unless another
    /// mark is asked: that is `project.module.set`'s.
    pub fn add_module(
        &self,
        name: &str,
        only_in: Option<OnlyIn>,
        dry_run: bool,
        writer: &mut dyn ProjectWriter,
    ) -> Result<ChangeReport, EngineError> {
        let mut manifest = self.manifest()?;
        // The game's own module, kept in every output, is among the modules taken.
        let (game, catalog, taken) = self.game_and_taken(&manifest)?;
        let module = engine_module(self.catalog, name, game.as_ref())?;
        let mark = only_in.unwrap_or(module.default_only_in);
        let mut report = ChangeReport::new(dry_run);
        if let Some(kept) = taken.iter().find(|kept| kept.name == name) {
            if only_in.is_some_and(|asked| asked != kept.only_in) {
                return Err(fail(
                    codes::MODULE_TAKEN_WITH_OTHER_MARK,
                    &OTHER_MARK_TEMPLATE,
                    vec![
                        ("module", text(name)),
                        ("mark", text(kept.only_in.as_str())),
                    ],
                ));
            }
            report.list = self.mend(dry_run, writer)?;
            return Ok(report);
        }
        let plan = plan_marks(&[(name.to_owned(), mark)], &taken, &catalog)?;
        let added = self.take_planned(&mut manifest, &plan)?;
        manifest.turn_on_descriptions(self.catalog)?;
        // A taken module that requires one of those added is kept in no output without it.
        let mut after = taken;
        after.extend(added.iter().cloned());
        if let Some((module, required)) = widenings(&after, &catalog)?
            .into_iter()
            .find(|(_, required)| plan.contains_key(&required.name))
        {
            return Err(widens(
                &module.name,
                module.only_in,
                &required.name,
                required.only_in,
            ));
        }
        report.added = added
            .into_iter()
            .map(|module| ModuleChange {
                module: module.name,
                only_in: module.only_in,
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
        let mut manifest = self.manifest()?;
        // The game's own module, kept in every output, is among the modules taken.
        let (game, catalog, taken) = self.game_and_taken(&manifest)?;
        engine_module(self.catalog, name, game.as_ref())?;
        let Some(named) = taken.iter().find(|kept| kept.name == name) else {
            return Err(not_taken(name));
        };
        // Every taken module that requires `name`, directly or through others.
        let mut leaving: Vec<&TakenModule> = vec![named];
        loop {
            let before_count = leaving.len();
            for kept in &taken {
                if leaving.iter().any(|left| left.name == kept.name) {
                    continue;
                }
                let module = catalog.known(&kept.name)?;
                if module
                    .requires
                    .iter()
                    .any(|required| leaving.iter().any(|left| left.name == *required))
                {
                    leaving.push(kept);
                }
            }
            if leaving.len() == before_count {
                break;
            }
        }
        // `cascade` first: the modules of the engine that require `name` leave only with it.
        let game_name = game.as_ref().map(|game| game.module.name.as_str());
        let mut dependents: Vec<&str> = leaving[1..]
            .iter()
            .map(|left| left.name.as_str())
            .filter(|left| Some(*left) != game_name)
            .collect();
        if !dependents.is_empty() && !cascade {
            dependents.sort_unstable();
            return Err(fail(
                codes::MODULE_REQUIRED,
                &REQUIRED_TEMPLATE,
                vec![("module", text(name)), ("by", texts(&dependents))],
            ));
        }
        // The game's own module is no dependency a command takes out: no `cascade` leaves it.
        // The remedy names what its `requires` lists first on the way to `name`.
        if let Some(game) = game.as_ref()
            && let Some(listed) = game
                .module
                .requires
                .iter()
                .find(|required| leaving.iter().any(|left| left.name == **required))
        {
            return Err(fail(
                codes::MODULE_REQUIRED,
                &REQUIRED_BY_GAME_TEMPLATE,
                vec![
                    ("module", text(name)),
                    ("game", text(game.module.name.as_str())),
                    ("listed", text(listed.as_str())),
                ],
            ));
        }
        // What the game's own module requires may come to a build only through a module that
        // leaves: a dry run judges it on the builds Cargo resolves, the game's dependencies on
        // the crates that leave taken away, in the builds of the outputs they were kept in;
        // the change written, on the list it generates.
        if dry_run && let Some(game) = game.as_ref() {
            let crates: Vec<&str> = leaving
                .iter()
                .filter_map(|left| self.catalog.module(&left.name))
                .map(|module| module.crate_name.as_str())
                .collect();
            self.requirements_kept_without(
                game,
                &|output| {
                    output
                        .is_none_or(|output| leaving.iter().any(|left| left.only_in.keeps(output)))
                },
                &|package| crates.contains(&package.name.as_str()),
            )?;
        }
        let names: Vec<String> = leaving.iter().map(|left| left.name.clone()).collect();
        let order = start_order(&names, self.catalog)?;
        // Stop order: the reverse of the start order.
        leaving.sort_by_key(|left| {
            core::cmp::Reverse(order.iter().position(|name| *name == left.name))
        });
        let mut report = ChangeReport::new(dry_run);
        for left in leaving {
            let named_by = manifest.remove_dependency(&left.key)?;
            report.removed.push(ModuleChange {
                module: left.name.clone(),
                only_in: left.only_in,
                named_by,
            });
        }
        manifest.turn_on_descriptions(self.catalog)?;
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
        let mut manifest = self.manifest()?;
        // The game's own module, kept in every output, is among the modules taken.
        let (game, catalog, mut taken) = self.game_and_taken(&manifest)?;
        engine_module(self.catalog, name, game.as_ref())?;
        let kept = taken
            .iter_mut()
            .find(|kept| kept.name == name)
            .ok_or_else(|| not_taken(name))?;
        let mut report = ChangeReport::new(dry_run);
        if kept.only_in == only_in {
            report.list = self.mend(dry_run, writer)?;
            return Ok(report);
        }
        let before = std::mem::replace(&mut kept.only_in, only_in);
        let key = kept.key.clone();
        // Only a pair with this module is refused here; the others are `check`'s to say.
        if let Some((module, required)) = widenings(&taken, &catalog)?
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
        // What the game's own module requires may come to a build only through the module
        // marked: a dry run judges it on the builds Cargo resolves, the game's dependency on
        // its crate taken away from the builds of the outputs the old mark kept and the new
        // one leaves out, those alone; the change written, on the list it generates. A mark
        // that keeps all the old one kept takes nothing away: nothing to judge, Cargo is not
        // asked. An option of the game that also turns the dependency on keeps it in builds
        // no output tells apart: such a dry run does not judge, and says so.
        if dry_run
            && !only_in.covers(before)
            && let Some(game) = game
                .as_ref()
                .filter(|game| !game.module.requires.is_empty())
        {
            if manifest.option_turns_on(&key) {
                report.builds_judged = false;
            } else {
                let crate_name = engine_module(self.catalog, name, None)?.crate_name.as_str();
                self.requirements_kept_without(
                    game,
                    &|output| {
                        output.is_none_or(|output| before.keeps(output) && !only_in.keeps(output))
                    },
                    &|package| package.name == crate_name,
                )?;
            }
        }
        manifest.set_mark(&key, only_in)?;
        manifest.turn_on_descriptions(self.catalog)?;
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
