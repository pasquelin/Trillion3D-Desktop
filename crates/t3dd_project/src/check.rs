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
use std::io::Read;
use std::path::Path;

use t3dd_base::{BuiltDetail, EngineError, MessageTemplate};

use crate::build_mark::BuildMarkText;
use crate::catalog::strs;
use crate::changes::widenings;
use crate::codes;
use crate::error::{fail, io_failed, path, read_optional_bytes, text, texts, with_detail};
use crate::generate::joined;
use crate::graph::{PackageIndex, ResolvedGraph};
use crate::programs::{MetadataRequest, target_name};
use crate::project::Project;
use crate::suggest::listed_in;

/// What `project.module.check_presence` read and found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PresenceReport {
    /// The build mark of the binary.
    pub mark: BuildMarkText,
    /// The modules the binary links, the game's own among them, in the order of their names.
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
    "the marks of the game do not hold together: {reasons}",
    &["reasons"],
    Some("give the required modules a wider mark"),
    Some("project.module.set"),
);

static DOMAINS_TEMPLATE: MessageTemplate = MessageTemplate::checked(
    "the catalogue does not hold together: {reasons}",
    &["reasons"],
    Some("export the catalogue again from a repository whose crate graph passes its checks"),
    Some("project.module.export_catalog"),
);

static UNGENERATED_TEMPLATE: MessageTemplate = MessageTemplate::checked(
    "the binary {path} was built with features the module list had no variant for, for {target}",
    &["path", "target"],
    Some("generate the module list again, then build again"),
    Some("project.module.generate"),
);

static OTHER_TARGET_TEMPLATE: MessageTemplate = MessageTemplate::checked(
    "the binary {path} was built for {mark_target}, a target given by a file of specification that is not the project's ({target}): its file cannot be found from its name",
    &["path", "mark_target", "target"],
    Some("check it with the project built for that file of target specification"),
    None,
);

static MISMATCH_TEMPLATE: MessageTemplate = MessageTemplate::checked(
    "the binary {path} does not match the graph Cargo resolves for its build mark: {reasons}",
    &["path", "reasons"],
    Some("generate the module list again, then build again"),
    Some("project.module.generate"),
);

impl Project<'_> {
    /// `project.module.check`: refused, with everything that is wrong (the modules the list
    /// lacks or holds in excess, the entries the feature `t3dd-test` lacks to turn on the
    /// explanations of the commands, the marks too wide, the domains owned twice) in the text
    /// and the details of one error, unless the generated list is the one the game needs
    /// now, every mark is wide enough, and each domain has one owner. Its code is the one
    /// of the first fix to make: the list, then the marks, then the catalogue. The tool and
    /// the checks of a build refuse on it: nothing to read when all is well
    /// (docs/design/core.md §9).
    pub fn check(&self) -> Result<(), EngineError> {
        let manifest = self.manifest()?;
        // The module the game declares in its own manifest is seen as any module, kept in
        // every output; when its reading is refused, the list cannot be made, and says why.
        let ((game, catalog, taken), refused) = self.game_and_taken_or_engine(&manifest);
        let widenings: Vec<String> = widenings(&taken, &catalog)?
            .into_iter()
            .map(|(module, required)| format!("{} requires {}", module.name, required.name))
            .collect();

        let mut owners: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
        for module in catalog.modules() {
            for domain in module.domains() {
                owners.entry(domain).or_default().push(module.name.as_str());
            }
        }
        let domains_owned_twice: Vec<String> = owners
            .into_iter()
            .filter(|(_, modules)| modules.len() > 1)
            .map(|(domain, modules)| format!("{domain} ({})", modules.join(", ")))
            .collect();

        // The marks and the domains are said even when the list cannot be made.
        let made = match refused {
            Some(error) => Err(error),
            None => self.generated_list_from(game.as_ref(), &catalog),
        };
        let fresh = match made {
            Ok(fresh) => fresh,
            Err(error) => {
                return Err(with_detail(
                    with_detail(error, "pairs", texts(&widenings)),
                    "domains",
                    texts(&domains_owned_twice),
                ));
            }
        };
        let path = self.engine_modules_path();
        let current = read_optional_bytes(&path)?;
        let mut reasons = Vec::new();
        let mut not_listed: Vec<String> = Vec::new();
        let mut no_longer_linked: Vec<String> = Vec::new();
        let stale = current.as_deref() != Some(fresh.text.as_bytes());
        if stale {
            let listed = current.as_deref().map(listed_in).unwrap_or_default();
            let linked: BTreeSet<String> = fresh
                .modules
                .iter()
                .map(|module| module.name.clone())
                .collect();
            not_listed = linked.difference(&listed).cloned().collect();
            no_longer_linked = listed.difference(&linked).cloned().collect();
            if current.is_none() {
                reasons.push(format!("{} is missing", path.display()));
            }
            if !not_listed.is_empty() {
                reasons.push(format!(
                    "it lacks the modules {}, whose dependencies were added without generating it",
                    not_listed.join(", ")
                ));
            }
            if !no_longer_linked.is_empty() {
                reasons.push(format!(
                    "it holds the modules {}, which the game no longer links",
                    no_longer_linked.join(", ")
                ));
            }
            if reasons.is_empty() {
                reasons.push(String::from(
                    "the graph, the toolchain, the target or the catalogue changed",
                ));
            }
        }
        // A game made before a dependency offered the explanations of the commands:
        // `project.module.generate` writes what its feature `t3dd-test` lacks.
        let descriptions_missing = fresh.descriptions_missing();
        if !descriptions_missing.is_empty() {
            reasons.push(format!(
                "the feature t3dd-test does not turn on the explanations of the commands: it \
                 lacks {}",
                descriptions_missing.join(", ")
            ));
        }
        if !widenings.is_empty() {
            reasons.push(format!(
                "modules are kept in more outputs than modules they require: {}",
                widenings.join(", ")
            ));
        }
        if !domains_owned_twice.is_empty() {
            reasons.push(format!(
                "domains of commands are owned by several modules: {}",
                domains_owned_twice.join(", ")
            ));
        }
        let (code, template) = if stale || !descriptions_missing.is_empty() {
            (codes::LIST_STALE, &STALE_TEMPLATE)
        } else if !widenings.is_empty() {
            (codes::ONLY_IN_WIDENS, &WIDENS_TEMPLATE)
        } else if !domains_owned_twice.is_empty() {
            (codes::DOMAIN_OWNED_TWICE, &DOMAINS_TEMPLATE)
        } else {
            return Ok(());
        };
        Err(fail(
            code,
            template,
            vec![
                ("reasons", text(reasons.join("; "))),
                ("not_listed", texts(&not_listed)),
                ("no_longer_linked", texts(&no_longer_linked)),
                ("descriptions_missing", texts(&descriptions_missing)),
                ("pairs", texts(&widenings)),
                ("domains", texts(&domains_owned_twice)),
            ],
        ))
    }

    /// `project.module.check_presence`: proves, on the binary at `binary`, which modules it
    /// links and with which options, against the graph Cargo resolves for its build mark.
    pub fn check_presence(&self, binary: &Path) -> Result<PresenceReport, EngineError> {
        // The binary is closed once its mark is read, before any program runs.
        let mark = {
            let mut file =
                std::fs::File::open(binary).map_err(|error| io_failed("read", binary, &error))?;
            self.read_mark(binary, &mut file)?
        };
        self.check_presence_of_mark(binary, mark)
    }

    /// The one build mark of the binary at `binary`, read from `reader` by the blocks of
    /// `project.presence.read_block_bytes`.
    fn read_mark(
        &self,
        binary: &Path,
        reader: &mut dyn Read,
    ) -> Result<BuildMarkText, EngineError> {
        BuildMarkText::find_in_reader(reader, binary, self.read_block_bytes())
    }

    /// [`Project::check_presence`], from `mark`, the build mark read in the binary at
    /// `binary`.
    fn check_presence_of_mark(
        &self,
        binary: &Path,
        mark: BuildMarkText,
    ) -> Result<PresenceReport, EngineError> {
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
        // The graph is resolved for the target the mark names. A target given by its triple
        // is asked again as it is; one given by a file of specification is named without its
        // path, which only the project's own target gives back.
        let other;
        let project = if target_name(self.target()) == mark.target {
            self
        } else {
            // Only a target the compiler does not know by its triple is another file of
            // specification; an error of the compiler itself is given as it is.
            if !self
                .tools
                .knows_target(&mark.target, self.program_directory())?
            {
                return Err(fail(
                    codes::MARK_OTHER_TARGET,
                    &OTHER_TARGET_TEMPLATE,
                    vec![
                        ("path", path(binary)),
                        ("mark_target", text(mark.target.as_str())),
                        ("target", text(target_name(self.target()))),
                    ],
                ));
            }
            other = self.with_target(&mark.target)?;
            &other
        };
        project.prove(binary, mark, graph_hash)
    }

    /// Proves `mark`, found in `binary`, against the graph Cargo resolves for this project
    /// and the features of the mark.
    fn prove(
        &self,
        binary: &Path,
        mark: BuildMarkText,
        graph_hash: t3dd_collections::ContentHash,
    ) -> Result<PresenceReport, EngineError> {
        let target = self.target();
        let from = self.program_directory();
        // The module the game declares in its own manifest is in every build of the game;
        // refused before any program runs when its reading is.
        let game = self.manifest()?.game_module(self.catalog)?;
        let manifest = self.manifest_path();
        // The description of the packages and the tree of the build are independent: the
        // two runs of Cargo go side by side.
        let (index, tree) = std::thread::scope(|scope| {
            let tree = scope.spawn(|| self.tools.tree(&manifest, from, &mark.features, target));
            let index = self
                .tools
                .metadata(
                    &manifest,
                    MetadataRequest {
                        no_deps: false,
                        target: Some(target),
                        from: Some(from),
                    },
                )
                .and_then(|description| {
                    PackageIndex::from_metadata(&description, &self.tools.cargo)
                });
            (index, joined(tree))
        });
        let (index, tree) = (index?, tree?);
        let graph = ResolvedGraph::from_tree(&tree, &index, &self.tools.cargo)?;
        let linked: BTreeSet<&str> = graph
            .modules_reached(&|_| false)
            .into_iter()
            .chain(game.as_ref().map(|game| game.module.name.as_str()))
            .collect();
        let marked: BTreeSet<&str> = strs(&mark.modules).collect();
        let mut reasons = Vec::new();
        if graph.hash != graph_hash {
            reasons.push(String::from("the hash of the graph differs"));
        }
        let missing: Vec<String> = marked
            .difference(&linked)
            .map(|name| (*name).to_owned())
            .collect();
        // A name of the mark that neither the catalogue nor the game's manifest holds now was
        // the game's own module, taken out of its manifest, or a module the engine no longer
        // has: both are said, the manifest named, not the graph.
        let (engine_missing, unknown_missing): (Vec<&str>, Vec<&str>) = missing
            .iter()
            .map(String::as_str)
            .partition(|name| self.catalog.module(name).is_some());
        if !engine_missing.is_empty() {
            reasons.push(format!(
                "the mark names {}, which the graph does not link",
                engine_missing.join(", ")
            ));
        }
        if !unknown_missing.is_empty() {
            reasons.push(format!(
                "the mark names {}, which neither the manifest {} of the game declares nor the catalogue of the engine holds: a module of the game taken out of its manifest, or a module the engine no longer has",
                unknown_missing.join(", "),
                manifest.display()
            ));
        }
        let intruders: Vec<String> = linked
            .difference(&marked)
            .map(|name| (*name).to_owned())
            .collect();
        // The game's own module comes from its manifest, not from the graph: said apart, the
        // manifest named.
        let own = game.as_ref().map(|game| game.module.name.as_str());
        let (game_intruders, engine_intruders): (Vec<&str>, Vec<&str>) = intruders
            .iter()
            .map(String::as_str)
            .partition(|name| Some(*name) == own);
        if !engine_intruders.is_empty() {
            reasons.push(format!(
                "the graph links {}, which the mark does not name",
                engine_intruders.join(", ")
            ));
        }
        if let Some(name) = game_intruders.first() {
            reasons.push(format!(
                "the manifest {} of the game declares its module {name}, which the mark does not name",
                manifest.display()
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
        if graph.descriptions_on() != mark.command_texts {
            reasons.push(String::from(
                "the explanations of the commands differ from those of the mark",
            ));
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

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::programs::RustTools;
    use crate::settings::{PresenceSettings, ProjectSettings};
    use crate::test_support::NotingReader;

    #[test]
    fn the_blocks_of_the_setting_are_those_check_presence_reads() -> Result<(), EngineError> {
        let catalog = crate::catalog::tests::sample();
        let tools = RustTools::default();
        let least = crate::build_mark::LEAST_READ_BLOCK_BYTES;
        let least_bytes = usize::try_from(least).unwrap_or(usize::MAX);
        // A binary of several blocks without a mark: refused once it is read whole.
        let binary = vec![0_u8; least_bytes * 8];
        let mut largest = Vec::new();
        for read_block_bytes in [least, least * 4] {
            let settings = ProjectSettings {
                presence: PresenceSettings { read_block_bytes },
                ..ProjectSettings::default()
            };
            let project = Project::new(
                PathBuf::from("game"),
                PathBuf::from("engine"),
                &catalog,
                &tools,
                "aarch64-apple-darwin",
                &settings,
            )?;
            let mut reader = NotingReader {
                bytes: &binary,
                largest: 0,
            };
            let refused = project.read_mark(Path::new("binary"), &mut reader).err();
            assert_eq!(refused.map(|error| error.code), Some(codes::MARK_ABSENT));
            // Never more read at once than a block of the setting.
            let block = usize::try_from(read_block_bytes).unwrap_or(usize::MAX);
            assert!(reader.largest <= block, "{} past {block}", reader.largest);
            largest.push(reader.largest);
        }
        // A larger block of the setting is read by larger reads.
        assert!(largest[1] > largest[0], "{largest:?}");
        Ok(())
    }
}
