//! The sections of the check, one file each, and the pass that serves them
//! (`docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md`, `014-ce-que-le-code-de-lt4-conformite-en-rust-precise.md`, point 9): one pass over the files of the
//! repository, on as many threads as the machine has cores, each file read once, given to every
//! section that reads it, then let go. No section keeps the files: the sections that need a
//! view of the whole (the gate, the clean code, the points cited) keep only what they draw from
//! them, and conclude once the pass is done. The two small lists they need before it, the table of
//! the crates and the list of the boundary crates, are read first and served to the pass from
//! there.

mod cited_points;
mod clean_code;
mod documentation;
mod gate;
mod languages;
mod provenance;
mod structure;
mod vocabulary;

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use crate::crate_map::CRATE_TABLE;
use crate::repository::{Content, Repository};
use crate::words::Words;
use crate::{CHECK_DEFECT, FileFingerprint, Finding, Section, Settings, Severity};

/// What the pass found: the findings, by section, then in the order of the files; and the
/// fingerprints of the files asked for, in the order of their paths.
pub struct Outcome {
    pub findings: Vec<Finding>,
    pub fingerprints: Vec<FileFingerprint>,
    /// How many threads read the files.
    pub threads: usize,
}

/// What the sections set up before the pass.
struct Setup {
    /// The sections chosen, in their order.
    chosen: Vec<Section>,
    /// Which files have their fingerprint taken.
    fingerprinted: fn(&str) -> bool,
    /// The settings of the check, read once for the pass.
    settings: Settings,
    /// The gate, when chosen and the table of the crates is there.
    gate: Option<gate::Setup>,
    /// The clean code, when chosen.
    clean_code: Option<clean_code::Setup>,
    /// The files read before the pass, by their place in the list: served from here.
    prepared: Vec<(usize, Option<Content>)>,
    /// The file on which a test makes the sections stop on a defect.
    #[cfg(test)]
    panics_on: Option<String>,
}

/// What one batch of files gave.
#[derive(Default)]
struct Gathered {
    found: Vec<Finding>,
    gate: gate::Gathered,
    clean_code: clean_code::Gathered,
    cited_points: cited_points::Gathered,
    fingerprints: Vec<FileFingerprint>,
}

/// Runs the sections `chosen`, given in their order and each once, over `repository`, and
/// takes the fingerprint of each file `fingerprinted` chooses.
pub fn run(
    repository: &Repository,
    chosen: &[Section],
    settings: &Settings,
    fingerprinted: fn(&str) -> bool,
) -> Outcome {
    let mut found = Found::new();
    let setup = set_up(repository, chosen, settings, fingerprinted, &mut found);
    finish(repository, &setup, found)
}

/// The pass and the conclusions of the sections set up as `setup`, after the findings of their
/// setup, `found`.
fn finish(repository: &Repository, setup: &Setup, mut found: Found) -> Outcome {
    let (mut gathered, threads) = pass(repository, setup, &mut found);
    found.list.append(&mut gathered.found);
    for section in &setup.chosen {
        found.section = *section;
        match section {
            Section::Provenance => provenance::conclude(repository, &mut found),
            Section::Gate => {
                if let Some(gate) = &setup.gate {
                    gate::conclude(gate, &gathered.gate, &mut found);
                }
            }
            Section::CleanCode => {
                if let Some(clean_code) = &setup.clean_code {
                    clean_code::conclude(clean_code, repository, &gathered.clean_code, &mut found);
                }
            }
            Section::Documentation => {
                cited_points::conclude(repository, &gathered.cited_points, &mut found);
            }
            Section::Languages | Section::Structure | Section::Vocabulary => {}
        }
    }
    // Each section's findings stay in the order they were found: those of its setup, those of
    // the files in their order, then those of its conclusion.
    found.list.sort_by_key(|finding| finding.section);
    gathered
        .fingerprints
        .sort_by(|first, second| first.path.cmp(&second.path));
    Outcome {
        findings: found.list,
        fingerprints: gathered.fingerprints,
        threads,
    }
}

/// Reads what the sections need before the pass, and sets them up.
fn set_up(
    repository: &Repository,
    chosen: &[Section],
    settings: &Settings,
    fingerprinted: fn(&str) -> bool,
    found: &mut Found,
) -> Setup {
    let chosen = chosen.to_vec();
    let mut prepared: Vec<(usize, Option<Content>)> = Vec::new();
    let mut prepare = |path: &str| {
        let place = repository.place(path)?;
        let content = repository
            .files
            .get(place)
            .and_then(|file| repository.read(file, fingerprinted(&file.path)));
        prepared.push((place, content));
        Some(place)
    };
    let table = chosen
        .contains(&Section::Gate)
        .then(|| prepare(CRATE_TABLE))
        .flatten();
    let boundary_list = chosen
        .contains(&Section::CleanCode)
        .then(|| prepare(clean_code::BOUNDARY_LIST))
        .flatten();
    let text_at = |place: Option<usize>| {
        let place = place?;
        prepared
            .iter()
            .find(|(at, _)| *at == place)
            .and_then(|(_, content)| content.as_ref())
            .map(|content| content.text.as_str())
    };
    let gate = chosen.contains(&Section::Gate).then(|| {
        found.section = Section::Gate;
        gate::set_up(text_at(table), found)
    });
    let clean_code = chosen.contains(&Section::CleanCode).then(|| {
        found.section = Section::CleanCode;
        clean_code::set_up(repository, text_at(boundary_list), found)
    });
    Setup {
        chosen,
        fingerprinted,
        settings: *settings,
        gate: gate.flatten(),
        clean_code,
        prepared,
        #[cfg(test)]
        panics_on: None,
    }
}

/// The pass: each thread takes the next batch of files until none is left; the batches are put
/// back in the order of the files. Gives what the files gave, and how many threads read them.
fn pass(repository: &Repository, setup: &Setup, found: &mut Found) -> (Gathered, usize) {
    let batch_files = setup.settings.files_per_batch.get();
    let batches = repository.files.len().div_ceil(batch_files);
    // The setting, or at 0 the cores of the machine, read where it runs; one when the system
    // does not say; never more than those cores, so that a count set beyond reason asks the
    // system for no more threads than it runs at once. The pass runs on threads of its own even
    // with one core: what it reads keeps nothing on the thread of its caller.
    let cores = std::thread::available_parallelism().map_or(1, std::num::NonZeroUsize::get);
    let asked = match setup.settings.threads {
        0 => cores,
        asked => asked.min(cores),
    };
    let threads = asked.min(batches).max(1);
    let next = AtomicUsize::new(0);
    let finished: Vec<Option<Vec<(usize, Gathered)>>> = std::thread::scope(|scope| {
        let running: Vec<_> = (0..threads)
            .map(|_| {
                let next = &next;
                scope.spawn(move || {
                    let mut done = Vec::new();
                    // The buffers the vocabulary cuts lines into, kept for the thread.
                    let mut words = Words::default();
                    loop {
                        let batch = next.fetch_add(1, Ordering::Relaxed);
                        if batch >= batches {
                            break;
                        }
                        let mut gathered = Gathered::default();
                        let mut found = Found::new();
                        let start = batch * batch_files;
                        let end = (start + batch_files).min(repository.files.len());
                        for place in start..end {
                            one_file(
                                repository,
                                setup,
                                place,
                                &mut found,
                                &mut gathered,
                                &mut words,
                            );
                        }
                        gathered.found = found.list;
                        done.push((batch, gathered));
                    }
                    done
                })
            })
            .collect();
        running
            .into_iter()
            .map(|handle| handle.join().ok())
            .collect()
    });
    let mut batches: Vec<(usize, Gathered)> = Vec::new();
    for done in finished {
        match done {
            Some(done) => batches.extend(done),
            // A thread that stopped outside a section (each section is kept from stopping the
            // pass) is a defect of the tool: said as an error of each section, the files it
            // read left unchecked.
            None => {
                for section in &setup.chosen {
                    found.section = *section;
                    found.error(
                        CHECK_DEFECT,
                        "",
                        0,
                        "the check stopped on a defect of the tool: files are left unchecked"
                            .to_owned(),
                    );
                }
            }
        }
    }
    batches.sort_by_key(|(batch, _)| *batch);
    let mut all = Gathered::default();
    for (_, mut gathered) in batches {
        all.found.append(&mut gathered.found);
        all.gate.merge(gathered.gate);
        all.clean_code.merge(gathered.clean_code);
        all.cited_points.merge(gathered.cited_points);
        all.fingerprints.append(&mut gathered.fingerprints);
    }
    (all, threads)
}

/// Reads the file at `place` once, if a section reads it or its fingerprint is asked for, and
/// gives it to each section; then lets it go.
fn one_file(
    repository: &Repository,
    setup: &Setup,
    place: usize,
    found: &mut Found,
    gathered: &mut Gathered,
    words: &mut Words,
) {
    let Some(file) = repository.files.get(place) else {
        return;
    };
    let reads = |section: Section| match section {
        Section::Provenance => false,
        Section::Languages => languages::reads(file),
        Section::Documentation | Section::Vocabulary => true,
        Section::Structure => structure::reads(file),
        Section::Gate => setup.gate.as_ref().is_some_and(|gate| gate.reads(file)),
        Section::CleanCode => setup
            .clean_code
            .as_ref()
            .is_some_and(|clean_code| clean_code.reads(file)),
    };
    let fingerprinted = (setup.fingerprinted)(&file.path);
    let prepared = setup
        .prepared
        .iter()
        .find(|(at, _)| *at == place)
        .map(|(_, content)| content.as_ref());
    let read;
    let content = match prepared {
        Some(content) => content,
        None if fingerprinted || setup.chosen.iter().any(|section| reads(*section)) => {
            read = repository.read(file, fingerprinted);
            read.as_ref()
        }
        None => None,
    };
    if fingerprinted {
        gathered.fingerprints.push(FileFingerprint {
            path: file.path.clone(),
            fingerprint: content.and_then(|content| content.fingerprint),
        });
    }
    for section in &setup.chosen {
        found.section = *section;
        let text = content
            .filter(|_| reads(*section))
            .map(|content| content.text.as_str());
        // A section that stops on a defect of the tool, on this file, leaves it unchecked by
        // itself and says so; the other sections and the other files go on. What it had found
        // in the file stays: a defect is an error all the same.
        let checked = catch_unwind(AssertUnwindSafe(|| {
            #[cfg(test)]
            if setup.panics_on.as_deref() == Some(file.path.as_str()) {
                panic!("a defect a test makes, on {}", file.path);
            }
            match section {
                Section::Provenance => provenance::file(file, found),
                Section::Languages => languages::file(file, text, found),
                Section::Documentation => {
                    let header_stem_chars = setup.settings.header_stem_chars;
                    let cited = &mut gathered.cited_points;
                    documentation::file(repository, file, text, header_stem_chars, found, cited);
                }
                Section::Structure => structure::file(file, text, found),
                Section::Gate => {
                    if let Some(gate) = &setup.gate {
                        gate.file(file, text, &mut gathered.gate);
                    }
                }
                Section::Vocabulary => vocabulary::file(file, text, found, words),
                Section::CleanCode => {
                    if let Some(clean_code) = &setup.clean_code {
                        clean_code.file(repository, file, text, found, &mut gathered.clean_code);
                    }
                }
            }
        }));
        if checked.is_err() {
            found.error(
                CHECK_DEFECT,
                &file.path,
                0,
                "the section stopped on a defect of the tool on this file: it leaves the file \
                 unchecked"
                    .to_owned(),
            );
        }
    }
}

/// The findings of the sections, each said by the section being run.
pub struct Found {
    section: Section,
    list: Vec<Finding>,
}

impl Found {
    /// No finding yet; the section that runs is set before it runs.
    fn new() -> Self {
        Self {
            section: Section::Provenance,
            list: Vec::new(),
        }
    }

    /// An error of `kind` in `file` (empty: none), at `line` (0: none).
    pub fn error(&mut self, kind: &'static str, file: &str, line: u32, message: String) {
        self.push(Severity::Error, kind, file, line, message);
    }

    /// A warning of `kind` in `file`, at `line`.
    pub fn warning(&mut self, kind: &'static str, file: &str, line: u32, message: String) {
        self.push(Severity::Warning, kind, file, line, message);
    }

    fn push(
        &mut self,
        severity: Severity,
        kind: &'static str,
        file: &str,
        line: u32,
        message: String,
    ) {
        self.list.push(Finding {
            section: self.section,
            severity,
            kind,
            file: file.to_owned(),
            line,
            message,
        });
    }
}

/// Whether `extension` is one of `list`, case left aside.
pub fn extension_in(extension: Option<&str>, list: &[&str]) -> bool {
    extension.is_some_and(|extension| {
        list.iter()
            .any(|listed| listed.eq_ignore_ascii_case(extension))
    })
}

/// Whether a file named `name` is a manifest of Cargo: `Cargo.toml`, case left aside (a disk
/// that ignores case reads `cargo.toml` as the manifest).
pub fn is_manifest(name: &str) -> bool {
    name.eq_ignore_ascii_case(MANIFEST)
}

/// The name of a manifest of Cargo.
pub use crate::layout::MANIFEST;

/// The folder of the results of the benches, under a project of `bench/`: data, not code.
pub fn in_bench_results(path: &str) -> bool {
    path.strip_prefix("bench/")
        .is_some_and(|rest| rest.contains("/resultats/"))
}

/// The folder of the documentation.
pub const DOCS: &str = "docs";

/// The folder of the crates.
pub const CRATES: &str = "crates";

/// The extensions of Rust and Slang, written in lower case: the files that hold code.
pub const OWN_EXTENSIONS: &[&str] = &[
    crate::layout::RUST_EXTENSION,
    crate::layout::SLANG_EXTENSION,
];

/// The crate a file under `crates/` belongs to, the folder right under it, with the path of
/// the file in that folder.
pub fn in_crate(path: &str) -> Option<(&str, &str)> {
    path.strip_prefix(CRATES)?
        .strip_prefix('/')?
        .split_once('/')
}

/// The path, relative to the root, of `target` written in the file at `path`; none outside the
/// repository.
pub fn beside(path: &str, target: &str) -> Option<String> {
    let folder = Path::new(path).parent().unwrap_or(Path::new(""));
    let mut plain = PathBuf::new();
    for component in folder.join(target).components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                if !plain.pop() {
                    return None;
                }
            }
            Component::Normal(part) => plain.push(part),
            Component::RootDir | Component::Prefix(_) => return None,
        }
    }
    Some(
        plain
            .components()
            .map(|component| component.as_os_str().to_string_lossy())
            .collect::<Vec<_>>()
            .join("/"),
    )
}

#[cfg(test)]
mod tests {

    use super::*;

    /// One pass over the repository this package lies in, every section run: each file is read
    /// from the disk once, the two read before the pass included.
    #[test]
    fn each_file_is_read_once() -> Result<(), String> {
        let repository = Repository::open(bench_runner::test_support::repository_root())
            .map_err(|error| error.to_string())?;
        let outcome = run(&repository, Section::ALL, &Settings::default(), |path| {
            path.starts_with("tools/conformity/")
        });
        // The documentation reads every file: each is read, and no file twice.
        assert_eq!(repository.readings(), repository.files.len());
        assert!(!outcome.fingerprints.is_empty());
        Ok(())
    }

    /// A section that stops on a defect of the tool, on one file, leaves that file unchecked by
    /// it and says so, naming it; the pass goes on, and the other files and their fingerprints
    /// are all there (second review of LT4, M1).
    #[test]
    fn a_defect_on_one_file_is_said_and_the_pass_goes_on() -> Result<(), String> {
        let repository = Repository::open(bench_runner::test_support::repository_root())
            .map_err(|error| error.to_string())?;
        let fingerprinted = |path: &str| path.starts_with("tools/conformity/");
        let whole = run(
            &repository,
            &[Section::Provenance],
            &Settings::default(),
            fingerprinted,
        );
        let broken = "tools/conformity/src/lib.rs";
        let mut found = Found::new();
        let mut setup = set_up(
            &repository,
            &[Section::Provenance],
            &Settings::default(),
            fingerprinted,
            &mut found,
        );
        setup.panics_on = Some(broken.to_owned());
        let outcome = finish(&repository, &setup, found);
        let defects: Vec<(&str, &str)> = outcome
            .findings
            .iter()
            .filter(|finding| finding.kind == CHECK_DEFECT)
            .map(|finding| (finding.kind, finding.file.as_str()))
            .collect();
        assert_eq!(defects, [("check-defect", broken)]);
        assert_eq!(outcome.fingerprints, whole.fingerprints);
        Ok(())
    }

    /// The setting `dev.conformity.threads` at 1 reads the files on one thread, at 0 on one
    /// thread per core, never more than the batches of files; the setting
    /// `dev.conformity.files_per_batch` sets the batches, so that batches of the whole list
    /// leave one thread; the check says the same every way. The section of the provenance,
    /// which reads no text, and the fingerprints of the package keep the passes short
    /// (docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/005-workspace-lot-outillage-p1.md §15.7).
    #[test]
    fn the_threads_and_the_batches_give_the_same_report() -> Result<(), String> {
        let repository = Repository::open(bench_runner::test_support::repository_root())
            .map_err(|error| error.to_string())?;
        let fingerprinted = |path: &str| path.starts_with("tools/conformity/");
        let sections = [Section::Provenance];
        let per_core = run(&repository, &sections, &Settings::default(), fingerprinted);
        let with = |threads: usize, files_per_batch: usize| Settings {
            threads,
            files_per_batch: std::num::NonZeroUsize::new(files_per_batch)
                .unwrap_or(std::num::NonZeroUsize::MIN),
            ..Settings::default()
        };
        let one = run(
            &repository,
            &sections,
            &with(1, crate::DEFAULT_FILES_PER_BATCH.get()),
            fingerprinted,
        );
        assert_eq!(one.threads, 1);
        let cores = std::thread::available_parallelism().map_or(1, std::num::NonZeroUsize::get);
        let batches = repository
            .files
            .len()
            .div_ceil(crate::DEFAULT_FILES_PER_BATCH.get());
        assert_eq!(per_core.threads, cores.min(batches).max(1));
        let one_batch = run(
            &repository,
            &sections,
            &with(crate::DEFAULT_THREADS, repository.files.len()),
            fingerprinted,
        );
        assert_eq!(one_batch.threads, 1);
        // A count beyond reason reads on the cores of the machine, never on more threads.
        let beyond = run(
            &repository,
            &sections,
            &with(usize::MAX, crate::DEFAULT_FILES_PER_BATCH.get()),
            fingerprinted,
        );
        assert_eq!(beyond.threads, per_core.threads);
        for other in [&one, &one_batch, &beyond] {
            assert_eq!(other.findings, per_core.findings);
            assert_eq!(other.fingerprints, per_core.fingerprints);
        }
        assert!(!one.fingerprints.is_empty());
        Ok(())
    }

    #[test]
    fn a_path_is_read_beside_the_file_that_writes_it() {
        assert_eq!(beside("a/b/c.rs", "../d.rs").as_deref(), Some("a/d.rs"));
        assert_eq!(beside("c.rs", "../d.rs"), None);
    }
}
