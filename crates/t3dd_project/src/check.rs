//! `project.module.check` and `project.module.check_presence` (docs/design/core.md §3.2,
//! §3.6, §3.12, §12).
//!
//! The first says whether the generated list still matches the game: its manifest, its
//! graph for each set of features, its toolchain and the catalogue; that no module is kept
//! in more outputs than a module it requires; and that each domain of commands belongs to
//! one module. Before each build of a game, and after a merge, it says to generate the list
//! again rather than to solve a conflict by hand.
//!
//! The second reads a shipped binary as bytes, without running it: it finds the build mark,
//! resolves again the graph of the game for the features and the target the mark names,
//! and refuses when the hash of that graph or its modules differ from the mark.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use t3dd_base::{BuiltDetail, EngineError, MessageTemplate};

use crate::build_mark::BuildMarkText;
use crate::changes::widenings;
use crate::codes;
use crate::error::{fail, path, read_optional_bytes, text, texts};
use crate::graph::{PackageIndex, ResolvedGraph};
use crate::programs::{MetadataRequest, target_name};
use crate::project::Project;
use crate::suggest::listed_in;

/// A module kept in more outputs than a module it requires.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MarkWidening {
    /// The module.
    pub module: String,
    /// The module it requires, kept in fewer outputs.
    pub required: String,
}

/// What `project.module.check` found.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct CheckReport {
    /// Whether the generated list is the one the game needs now.
    pub list_up_to_date: bool,
    /// The modules the game links that the list does not hold: added by hand.
    pub not_listed: Vec<String>,
    /// The modules the list holds that the game no longer links.
    pub no_longer_linked: Vec<String>,
    /// The modules kept in more outputs than a module they require.
    pub widenings: Vec<MarkWidening>,
    /// Each domain of commands that several modules of the catalogue own, with them.
    pub domains_owned_twice: Vec<(String, Vec<String>)>,
}

/// What `project.module.check_presence` read and found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PresenceReport {
    /// The build mark of the binary.
    pub mark: BuildMarkText,
    /// The modules of the engine the binary links, in the order of their names.
    pub present: Vec<String>,
    /// The modules of the engine it does not link.
    pub absent: Vec<String>,
}

static STALE_TEMPLATE: MessageTemplate = MessageTemplate::checked(
    "the generated module list no longer matches the game: {reasons}",
    &["reasons"],
    Some("generate it again"),
    Some("project.module.generate"),
);

static WIDENS_TEMPLATE: MessageTemplate = MessageTemplate::checked(
    "modules are kept in more outputs than modules they require: {pairs}",
    &["pairs"],
    Some("give the required modules a wider mark"),
    Some("project.module.set"),
);

static DOMAINS_TEMPLATE: MessageTemplate = MessageTemplate::checked(
    "domains of commands are owned by several modules: {domains}",
    &["domains"],
    Some("export the catalogue again from a repository whose crate graph passes its checks"),
    Some("project.module.export_catalog"),
);

static UNGENERATED_TEMPLATE: MessageTemplate = MessageTemplate::checked(
    "the binary {path} was built with features the module list had no variant for, for {target}",
    &["path", "target"],
    Some("generate the module list again, then build again"),
    Some("project.module.generate"),
);

static MISMATCH_TEMPLATE: MessageTemplate = MessageTemplate::checked(
    "the binary {path} does not match the graph Cargo resolves for its build mark: {reasons}",
    &["path", "reasons"],
    Some("generate the module list again, then build again"),
    Some("project.module.generate"),
);

impl Project<'_> {
    /// `project.module.check`: refused, with what is wrong, unless the generated list is
    /// the one the game needs now, every mark is wide enough, and each domain has one owner.
    pub fn check(&self) -> Result<CheckReport, EngineError> {
        let mut report = CheckReport::default();

        let taken = self.manifest()?.taken(self.catalog);
        report.widenings = widenings(&taken, self.catalog)?
            .into_iter()
            .map(|(module, required)| MarkWidening {
                module: module.name.clone(),
                required: required.name.clone(),
            })
            .collect();

        let mut owners: BTreeMap<&str, Vec<String>> = BTreeMap::new();
        for module in self.catalog.modules() {
            for domain in module.domains() {
                owners.entry(domain).or_default().push(module.name.clone());
            }
        }
        report.domains_owned_twice = owners
            .into_iter()
            .filter(|(_, modules)| modules.len() > 1)
            .map(|(domain, modules)| (domain.to_owned(), modules))
            .collect();

        let fresh = self.generated_list()?;
        let path = self.engine_modules_path();
        let current = read_optional_bytes(&path)?;
        report.list_up_to_date = current.as_deref() == Some(fresh.text.as_bytes());
        let listed = current.as_deref().map(listed_in).unwrap_or_default();
        let linked: BTreeSet<String> = fresh
            .modules
            .iter()
            .map(|module| module.name.clone())
            .collect();
        report.not_listed = linked.difference(&listed).cloned().collect();
        report.no_longer_linked = listed.difference(&linked).cloned().collect();

        if !report.list_up_to_date {
            let mut reasons = Vec::new();
            if current.is_none() {
                reasons.push(format!("{} is missing", path.display()));
            }
            if !report.not_listed.is_empty() {
                reasons.push(format!(
                    "it lacks the modules {}, whose dependencies were added without generating it",
                    report.not_listed.join(", ")
                ));
            }
            if !report.no_longer_linked.is_empty() {
                reasons.push(format!(
                    "it holds the modules {}, which the game no longer links",
                    report.no_longer_linked.join(", ")
                ));
            }
            if reasons.is_empty() {
                reasons.push(String::from(
                    "the graph, the toolchain, the target or the catalogue changed",
                ));
            }
            return Err(fail(
                codes::LIST_STALE,
                &STALE_TEMPLATE,
                vec![
                    ("reasons", text(reasons.join("; "))),
                    ("not_listed", texts(&report.not_listed)),
                    ("no_longer_linked", texts(&report.no_longer_linked)),
                ],
            ));
        }
        if !report.widenings.is_empty() {
            let pairs: Vec<String> = report
                .widenings
                .iter()
                .map(|widening| format!("{} requires {}", widening.module, widening.required))
                .collect();
            return Err(fail(
                codes::ONLY_IN_WIDENS,
                &WIDENS_TEMPLATE,
                vec![("pairs", texts(&pairs))],
            ));
        }
        if !report.domains_owned_twice.is_empty() {
            let domains: Vec<String> = report
                .domains_owned_twice
                .iter()
                .map(|(domain, modules)| format!("{domain} ({})", modules.join(", ")))
                .collect();
            return Err(fail(
                codes::DOMAIN_OWNED_TWICE,
                &DOMAINS_TEMPLATE,
                vec![("domains", texts(&domains))],
            ));
        }
        Ok(report)
    }

    /// `project.module.check_presence`: proves, on the binary at `binary`, which modules it
    /// links and with which options, against the graph Cargo resolves for its build mark.
    pub fn check_presence(&self, binary: &Path) -> Result<PresenceReport, EngineError> {
        let mark = BuildMarkText::find_in_file(binary)?;
        let Some(graph_hash) = mark.graph.filter(|_| mark.output.is_some()) else {
            return Err(fail(
                codes::MARK_UNGENERATED,
                &UNGENERATED_TEMPLATE,
                vec![
                    ("path", path(binary)),
                    ("target", text(mark.target.as_str())),
                ],
            ));
        };
        // The mark names its target; a target given by a file of specification is named
        // without its path, which the project's own target gives back.
        let target = if target_name(&self.target) == mark.target {
            self.target.as_str()
        } else {
            mark.target.as_str()
        };
        let manifest = self.manifest_path();
        // The description of the packages and the tree of the build are independent: the
        // two runs of Cargo go side by side.
        let (index, tree) = std::thread::scope(|scope| {
            let tree = scope.spawn(|| self.tools.tree(&manifest, &mark.features, target));
            let index = self
                .tools
                .metadata(
                    &manifest,
                    MetadataRequest {
                        no_deps: false,
                        target: Some(target),
                    },
                )
                .and_then(|description| {
                    PackageIndex::from_metadata(&description, &self.tools.cargo)
                });
            let tree = tree
                .join()
                .unwrap_or_else(|payload| std::panic::resume_unwind(payload));
            (index, tree)
        });
        let (index, tree) = (index?, tree?);
        let graph = ResolvedGraph::from_tree(&tree, &index, &self.tools.cargo)?;
        let linked: BTreeSet<&str> = graph.modules().map(|(name, _)| name).collect();
        let marked: BTreeSet<&str> = mark.modules.iter().map(String::as_str).collect();
        let mut reasons = Vec::new();
        if graph.hash != graph_hash {
            reasons.push(String::from("the hash of the graph differs"));
        }
        let missing: Vec<String> = marked
            .difference(&linked)
            .map(|name| (*name).to_owned())
            .collect();
        if !missing.is_empty() {
            reasons.push(format!(
                "the mark names {}, which the graph does not link",
                missing.join(", ")
            ));
        }
        let intruders: Vec<String> = linked
            .difference(&marked)
            .map(|name| (*name).to_owned())
            .collect();
        if !intruders.is_empty() {
            reasons.push(format!(
                "the graph links {}, which the mark does not name",
                intruders.join(", ")
            ));
        }
        let options_differ: Vec<String> = mark
            .options
            .iter()
            .filter(|(option, on)| graph.socle_option_on(option) != *on)
            .map(|(option, _)| option.clone())
            .collect();
        if !options_differ.is_empty() {
            reasons.push(format!("the options {} differ", options_differ.join(", ")));
        }
        if !reasons.is_empty() {
            return Err(fail(
                codes::PRESENCE_MISMATCH,
                &MISMATCH_TEMPLATE,
                vec![
                    ("path", path(binary)),
                    ("reasons", text(reasons.join("; "))),
                    ("missing", BuiltDetail::Texts(missing)),
                    ("intruders", BuiltDetail::Texts(intruders)),
                ],
            ));
        }
        let absent = self
            .catalog
            .modules()
            .iter()
            .filter(|module| !marked.contains(module.name.as_str()))
            .map(|module| module.name.clone())
            .collect();
        let present = marked.into_iter().map(str::to_owned).collect();
        Ok(PresenceReport {
            present,
            absent,
            mark,
        })
    }
}
