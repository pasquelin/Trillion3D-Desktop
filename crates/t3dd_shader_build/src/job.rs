//! The build itself
//! (`docs/specs/P3-rendu-3d-editeur-et-personnages/013-shaders-et-pipelines/004-chaine-de-compilation-et-rechargement.md`
//! §3.11): one state that moves at the points of service of its host. Each job is one or several
//! compilers launched by `ToolRuns`, which returns at once; the end of one wakes the host, and
//! [`BuildJob::advance`] reads it. No thread waits for a compiler, and nothing is asked at
//! intervals.
//!
//! The jobs, in their order: the version of each program, which its identity needs; the structures,
//! read by the reflection; each program as a module of SPIR-V, whatever its API, because its bytes
//! alone say exactly which fields of the pushed data it reads; then its library of Metal. A job
//! whose key is in the cache launches nothing. One that fails leaves the others go on, and the
//! build then gives no package.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

use t3dd_base::{DiskForm, ErrorCode, in_disk_form};
use t3dd_collections::{ContentHash, ContentHasher};
use t3dd_command::ServiceWaker;
use t3dd_process_transport::{
    RunDeadline, RunOutputs, ToolLaunch, ToolRunEnd, ToolRunId, ToolRuns,
};
use t3dd_shader_package::format::{PackageApi, SIGNATURE_BYTES, Stage};

use crate::BuildError;
use crate::assemble;
use crate::bindings;
use crate::capabilities;
use crate::closure::{BINDING_FILE, BINDING_TEXT, Closure, hash_bytes, hash_text};
use crate::codes::{
    API_BLOCKED, CANCELLED, COMPILE_FAILED, JOB_TIMED_OUT, LANGUAGE_BLOCKED, MANIFEST_INVALID,
    STRUCTURE_SHAPE, TOOL_MISSING, UNKNOWN_VARIANT,
};
use crate::job_cache::{Files, JobCache};
use crate::manifest::{EntryDecl, Manifest};
use crate::metal_chain::{self, Argument, Command, Place, texts};
use crate::reflection::{Layout, Reflection};
use crate::request::{
    BlockedApi, BuildGoal, BuildProgress, BuildReport, BuildRequest, BuiltPackage,
    ExportedArtifact, GeneratedText, JobFailure, SourceReport,
};
use crate::settings::LanguageChoice;
use crate::spirv::{Module, PushReads};
use crate::tools::{KnownTool, Tool, past_deadline, without_version};
use crate::variants::{AxisUse, RecipePlan, axis_costs, check_budgets, pipeline_count, plan};

/// Fixed (format): the version of what a job gives: part of every key, so that a change of this
/// crate never reads the results of another.
const JOB_FORMAT: &str = "shader-job-2";

/// Fixed (structure): the files of a job, in its folder of work.
const MODULE_FILE: &str = "program.spv";
const REFLECTION_FILE: &str = "reflection.json";
const PROBE_FILE: &str = "probe.slang";

/// Fixed (structure): the entry point of the source that reads the structures.
const PROBE_ENTRY: &str = "t3dd_probe";

/// Fixed (standard): the setting of the deadline, which an end past it names.
pub(crate) const DEADLINE_SETTING: &str = "shader_build.job.deadline_ms";

/// Fixed (standard): the warning of `slangc` for the bindings the textures and the buffers share:
/// that is what one table of resources is.
const SHARED_BINDING_WARNING: &str = "39001";

/// A manifest of the build, with the closure of each of its sources.
struct Loaded {
    manifest: Manifest,
    closures: BTreeMap<String, Closure>,
    layouts: BTreeMap<String, Layout>,
}

/// A program to compile: an entry point, with the values its axes are developed at.
struct Program {
    manifest: usize,
    entry: EntryDecl,
    /// The definitions of its axes.
    defines: Vec<String>,
    /// What it is said by.
    said: String,
    result: Option<Compiled>,
}

/// What a program gave.
pub(crate) struct Compiled {
    /// Its module, for Vulkan.
    pub(crate) module: Vec<u8>,
    /// Its library, for Metal.
    pub(crate) library: Vec<u8>,
    /// The needs of each, by API.
    pub(crate) vulkan_needs: Vec<String>,
    pub(crate) metal_needs: Vec<String>,
    /// The fields of its block of pushed data it reads.
    pub(crate) reads: PushReads,
    /// The layout of that block as this program was compiled.
    push: Option<Layout>,
}

impl Compiled {
    /// Its bytes and its needs for `api`.
    pub(crate) fn artifact(&self, api: PackageApi) -> (&[u8], &[String]) {
        if api == PackageApi::Vulkan {
            (&self.module, &self.vulkan_needs)
        } else {
            (&self.library, &self.metal_needs)
        }
    }
}

/// A recipe of the build: its variants, and the programs each takes.
pub(crate) struct Use {
    /// The rank of its manifest.
    pub(crate) manifest: usize,
    /// Its rank in its manifest.
    pub(crate) recipe: usize,
    /// Its variants.
    pub(crate) plan: RecipePlan,
    /// The ranks of the programs of each variant, in the order of the entries of the recipe.
    pub(crate) variants: Vec<Vec<usize>>,
}

impl Use {
    /// Whether one of its variants takes the program `rank`.
    fn takes(&self, rank: usize) -> bool {
        self.variants.iter().any(|stages| stages.contains(&rank))
    }
}

/// A job.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Work {
    /// The version of a program of the chain.
    Version(Tool),
    /// The layouts of the structures of a manifest's source: the ranks of both.
    Probe(usize, usize),
    /// The module and the reflection of a program.
    Module(usize),
    /// The library of Metal of a program.
    Library(usize),
}

/// A folder of work, removed when its job ends, however it ends. The runs of a build are dropped
/// before its jobs (the order of [`BuildJob`]): no compiler still writes in it, but under Windows in
/// a build let go by its own wake (`ToolRuns`), whose folder may then stay for the trim of the cache.
struct WorkFolder(PathBuf);

impl core::ops::Deref for WorkFolder {
    type Target = Path;

    fn deref(&self) -> &Path {
        &self.0
    }
}

impl Drop for WorkFolder {
    fn drop(&mut self) {
        remove(&self.0);
    }
}

/// A job whose compilers run.
struct Running {
    run: ToolRunId,
    job: Begun,
}

/// A job begun.
struct Begun {
    work: Work,
    /// The key its result is published under; none for the version of a program.
    key: Option<ContentHash>,
    folder: WorkFolder,
    /// The launches to come.
    next: VecDeque<Command>,
    began: Instant,
    /// What the cache held, which the result must be: only a check compiles again what it has.
    expected: Option<Files>,
}

/// A build in progress.
pub struct BuildJob {
    request: BuildRequest,
    loaded: Vec<Loaded>,
    /// The sources of each manifest that declare a structure.
    probed: Vec<Vec<String>>,
    programs: Vec<Program>,
    uses: Vec<Use>,
    runs: ToolRuns,
    cache: JobCache,
    engine_folder: PathBuf,
    paths: BTreeMap<Tool, PathBuf>,
    known: BTreeMap<Tool, KnownTool>,
    waiting: VecDeque<Work>,
    running: Vec<Running>,
    ends: Vec<(ToolRunId, ToolRunEnd)>,
    rows: BTreeMap<String, SourceReport>,
    failures: Vec<JobFailure>,
    /// The APIs left out.
    blocked: Vec<BlockedApi>,
    /// What stops the whole build.
    stopped: Option<BuildError>,
    /// Whether the end was given.
    given: bool,
    done: u32,
    total: u32,
    #[cfg(feature = "signing")]
    key: Option<crate::signing::KeyPair>,
}

impl BuildJob {
    /// Starts the build `request`, whose host is woken by `waker` at each end of a compiler: reads
    /// the manifests and the sources, reckons the budgets, finds the programs, then launches the
    /// first ones and returns.
    ///
    /// # Errors
    ///
    /// What is known before anything is compiled: a manifest or a source that does not read, a
    /// budget passed, a program missing, an API or a language that is blocked, no key.
    pub fn start(request: &BuildRequest, waker: Box<dyn ServiceWaker>) -> Result<Self, BuildError> {
        let _zone = t3dd_profiling::cpu_zone!("shader_build.start");
        let request = request.clone();
        check_apis(&request)?;
        #[cfg(feature = "signing")]
        let key = key_of(&request)?;
        #[cfg(not(feature = "signing"))]
        if request.goal == BuildGoal::Packages {
            return Err(BuildError::new(
                crate::codes::SIGNING_ABSENT,
                "this program holds no key: a package is sealed by the tool `t3dd`",
            ));
        }
        let loaded = load(&request)?;
        let rows_known = |shown: &String| {
            loaded.iter().any(|loaded| {
                let mut sources = loaded.closures.keys();
                sources.any(|source| *shown == loaded.manifest.shown_source(source))
            })
        };
        if let Some(unknown) = request.first.iter().find(|shown| !rows_known(shown)) {
            return Err(BuildError::new(
                UNKNOWN_VARIANT,
                format!("no manifest names the source `{unknown}`"),
            ));
        }
        let mut paths = BTreeMap::new();
        for tool in tools_of(&request) {
            paths.insert(
                tool,
                tool.find(&request.options.root, &request.options.tools)?,
            );
        }
        let cache = JobCache::new(
            request.options.cache_dir.clone(),
            request.options.shared_cache_dir.clone(),
        );
        let engine_folder = cache.engine_file(BINDING_FILE, BINDING_TEXT)?;
        let probed: Vec<Vec<String>> = loaded.iter().map(probed_sources).collect();
        let (programs, uses) = programs_of(&request, &loaded)?;
        let rows = rows_of(&loaded, &programs);
        let waiting: VecDeque<Work> = paths.keys().copied().map(Work::Version).collect();
        let mut job = Self {
            runs: ToolRuns::new(request.options.max_processes, waker),
            total: count(waiting.len()),
            request,
            loaded,
            probed,
            programs,
            uses,
            cache,
            engine_folder,
            paths,
            known: BTreeMap::new(),
            waiting,
            running: Vec::new(),
            ends: Vec::new(),
            rows,
            failures: Vec::new(),
            blocked: Vec::new(),
            stopped: None,
            given: false,
            done: 0,
            #[cfg(feature = "signing")]
            key,
        };
        job.launch_waiting();
        Ok(job)
    }

    /// Reads the ends since the last call, launches what they let go on, and says where the build
    /// is. To call at a point of service after a wake, and once after [`Self::cancel`]. The end is
    /// given once; after it, the build is said running with every job done.
    pub fn advance(&mut self) -> BuildProgress {
        let _zone = t3dd_profiling::cpu_zone!("shader_build.advance");
        let mut ends = core::mem::take(&mut self.ends);
        self.runs.take_ended(&mut ends);
        for (run, end) in ends.drain(..) {
            if let Some(place) = self.running.iter().position(|running| running.run == run) {
                let running = self.running.swap_remove(place);
                self.ended(running.job, end);
            }
        }
        self.ends = ends;
        self.launch_waiting();
        if !self.running.is_empty() || self.given {
            return BuildProgress::Running {
                done: self.done,
                total: self.total,
            };
        }
        self.given = true;
        match self.stopped.take() {
            Some(error) => BuildProgress::Failed(error),
            None => match self.report() {
                Ok(report) => BuildProgress::Finished(report),
                Err(error) => BuildProgress::Failed(error),
            },
        }
    }

    /// The jobs ended, and those known so far.
    pub fn counts(&self) -> (u32, u32) {
        (self.done, self.total)
    }

    /// Stops the build: every compiler in flight with its whole tree, and the jobs that wait. The
    /// end comes at the next [`Self::advance`] after they are stopped, as a failure
    /// `shader_build.cancelled`.
    pub fn cancel(&mut self) {
        if !self.given {
            self.stop(BuildError::new(CANCELLED, "the build was cancelled"));
        }
    }

    /// Makes the deadline of every compiler in flight pass now.
    #[cfg(all(test, unix, feature = "signing"))]
    pub(crate) fn pass_deadlines(&self) {
        self.runs.pass_deadlines();
    }

    /// Stops everything for `error`; the first one said stays.
    fn stop(&mut self, error: BuildError) {
        self.stopped.get_or_insert(error);
        self.waiting.clear();
        for running in &self.running {
            self.runs.cancel(running.run);
        }
    }

    fn launch_waiting(&mut self) {
        let most = usize::try_from(self.request.options.max_processes.get()).unwrap_or(usize::MAX);
        while self.stopped.is_none() && self.running.len() < most {
            let Some(work) = self.waiting.pop_front() else {
                return;
            };
            if let Err(error) = self.begin(work) {
                self.fail(work, error);
            }
        }
    }

    /// Begins `work`: its result is taken from the cache, or its first compiler is launched.
    fn begin(&mut self, work: Work) -> Result<(), BuildError> {
        let mut commands: VecDeque<Command> = self.commands(work).into();
        let key = match work {
            Work::Version(_) => None,
            _ => Some(self.key(work, commands.make_contiguous())),
        };
        let mut expected = key.and_then(|key| self.cache.get(key));
        if !self.compiles_again()
            && let Some(files) = expected.take()
        {
            if let Some(row) = self.row(work) {
                row.cache_hits += 1;
            }
            return self.complete(work, files);
        }
        let folder = WorkFolder(self.cache.work_folder()?);
        if let Work::Probe(manifest, rank) = work {
            let path = folder.join(PROBE_FILE);
            fs::write(&path, self.probe_text(manifest, rank)).map_err(|error| {
                BuildError::new(
                    crate::codes::CACHE_FAILED,
                    format!("cannot write {}: {error}", path.display()),
                )
            })?;
        }
        self.launch(Begun {
            work,
            key,
            folder,
            next: commands,
            began: Instant::now(),
            expected,
        })
    }

    /// Whether a job in the cache is compiled again, to compare: a check proves that the same
    /// sources give the same bytes, what a debugger reads included: it names no place.
    fn compiles_again(&self) -> bool {
        self.request.goal == BuildGoal::Check
    }

    /// Launches the next compiler of `job`, its outputs in new files of its folder.
    fn launch(&mut self, mut job: Begun) -> Result<(), BuildError> {
        let command = job
            .next
            .pop_front()
            .ok_or_else(|| BuildError::new(COMPILE_FAILED, "a job launches nothing"))?;
        let program = self.paths.get(&command.tool).cloned().ok_or_else(|| {
            BuildError::new(TOOL_MISSING, format!("`{}`", command.tool.program()))
        })?;
        let folder_of = |place| self.folder_at(place, job.work, &job.folder);
        let args: Vec<OsString> = command
            .args
            .iter()
            .map(|argument| argument.placed(&folder_of))
            .collect();
        let (out, err) = stream_files(&job.folder, job.next.len());
        let run = self
            .runs
            .start(ToolLaunch {
                program,
                folder: self
                    .folder_of(job.work)
                    .unwrap_or(&job.folder)
                    .to_path_buf(),
                args,
                env: Vec::new(),
                outputs: RunOutputs::Files {
                    stdout: out,
                    stderr: err,
                },
                deadline: Some(RunDeadline {
                    after: self.request.options.deadline,
                    setting: DEADLINE_SETTING,
                }),
            })
            .map_err(|refused| BuildError::new(COMPILE_FAILED, refused.to_string()))?;
        self.running.push(Running { run, job });
        Ok(())
    }

    /// Reads the end of a compiler: the next one of its job, or its result, or its failure.
    fn ended(&mut self, job: Begun, end: ToolRunEnd) {
        let work = job.work;
        let (key, began) = (job.key, job.began);
        let (out, err) = stream_files(&job.folder, job.next.len());
        let outcome = match end {
            // The build says why it stopped, once.
            ToolRunEnd::Cancelled => return,
            ToolRunEnd::TimedOut { waited_ms, setting } => Err(without_answer(
                work,
                JOB_TIMED_OUT,
                past_deadline(waited_ms, setting),
            )),
            ToolRunEnd::NotLaunched { reason } => Err(without_answer(work, TOOL_MISSING, reason)),
            ToolRunEnd::Exited { status } if !status.success() => Err(self.refusal(
                work,
                &format!("{}{}", text_of(&err), text_of(&out)),
                &status,
            )),
            // It ended as the build was stopped: its next compiler is not launched.
            ToolRunEnd::Exited { .. } if self.stopped.is_some() => return,
            ToolRunEnd::Exited { .. } if !job.next.is_empty() => match self.launch(job) {
                Ok(()) => return,
                Err(error) => Err(error),
            },
            ToolRunEnd::Exited { .. } => {
                self.result_of(work, &job.folder, &out, &err)
                    .and_then(|files| match job.expected {
                        Some(expected) if expected != files => Err(BuildError::new(
                            COMPILE_FAILED,
                            "two compilations of the same sources gave different bytes: the cache \
                         holds the first",
                        )),
                        _ => Ok(files),
                    })
            }
        };
        if let Some(row) = self.row(work) {
            row.compiled += 1;
            row.duration += began.elapsed();
        }
        let completed = outcome.and_then(|files| {
            if let Some(key) = key {
                self.cache.put(key, &files)?;
            }
            self.complete(work, files)
        });
        if let Err(error) = completed {
            self.fail(work, error);
        }
    }

    /// The folder `place` of `work`, whose folder of work is `folder`.
    fn folder_at<'a>(&'a self, place: Place, work: Work, folder: &'a Path) -> &'a Path {
        match place {
            Place::Work => folder,
            Place::Engine => &self.engine_folder,
            Place::Shaders => self.folder_of(work).unwrap_or(folder),
            Place::Tools => self
                .paths
                .get(&Tool::Slangc)
                .and_then(|slangc| slangc.parent())
                .unwrap_or(folder),
        }
    }

    /// The folders of `work` as a compiler writes them, given and without a link, `\` doubled or not
    /// or written `/`, each with its name in what the build gives.
    fn places(&self, work: Work, folder: &Path) -> Vec<(String, &'static str)> {
        let mut places = Vec::new();
        for place in [Place::Work, Place::Engine, Place::Shaders, Place::Tools] {
            let given = self.folder_at(place, work, folder);
            // Without a link, Windows writes a disk in its long form: a compiler writes the short one.
            let real = fs::canonicalize(given).map(|path| in_disk_form(&path, DiskForm::Short));
            for path in [Some(given.to_path_buf()), real.ok()]
                .into_iter()
                .flatten()
                .filter(|path| path.is_absolute())
            {
                let path = path.to_string_lossy();
                for written in [
                    path.to_string(),
                    path.replace('\\', r"\\"),
                    path.replace('\\', "/"),
                ] {
                    places.push((written, place.name()));
                }
            }
        }
        places
    }

    /// The files `work` gives, read from its folder.
    fn result_of(
        &self,
        work: Work,
        folder: &Path,
        out: &Path,
        err: &Path,
    ) -> Result<Files, BuildError> {
        let read = |path: PathBuf| {
            fs::read(&path).map_err(|error| {
                BuildError::new(
                    COMPILE_FAILED,
                    format!("the compiler gave no {}: {error}", path.display()),
                )
            })
        };
        match work {
            Work::Version(_) => Ok(vec![read(out.to_path_buf())?, read(err.to_path_buf())?]),
            Work::Probe(..) => Ok(vec![read(folder.join(REFLECTION_FILE))?]),
            Work::Module(_) => Ok(vec![
                Module::read(&read(folder.join(MODULE_FILE))?, &self.said(work))?
                    .without_places(&self.places(work, folder))?,
                read(folder.join(REFLECTION_FILE))?,
            ]),
            Work::Library(_) => Ok(vec![read(folder.join(metal_chain::LIBRARY_FILE))?]),
        }
    }

    /// Takes the result `files` of `work`, and adds the jobs it lets begin.
    fn complete(&mut self, work: Work, files: Files) -> Result<(), BuildError> {
        let mut files = files.into_iter();
        let mut next = || files.next().unwrap_or_default();
        match work {
            Work::Version(tool) => {
                let (out, err) = (next(), next());
                let Some(path) = self.paths.get(&tool).cloned() else {
                    // Its API was left out meanwhile.
                    self.done += 1;
                    return Ok(());
                };
                let known = KnownTool::new(
                    tool,
                    path,
                    &String::from_utf8_lossy(&out),
                    &String::from_utf8_lossy(&err),
                )?;
                if tool == Tool::Slangc {
                    self.check_slang_version(&known)?;
                }
                self.known.insert(tool, known);
                self.done += 1;
                self.compile_once_known();
                return Ok(());
            }
            Work::Probe(manifest, rank) => {
                let reflection = Reflection::read(&next(), &self.said(work))?;
                let names = self.structures_of(manifest, rank);
                for (place, name) in names.into_iter().enumerate() {
                    let layout = reflection.element_of(&probe_name(place))?;
                    self.loaded[manifest].layouts.insert(name, layout);
                }
            }
            Work::Module(rank) => {
                let (module, reflection) = (next(), next());
                let compiled = self.read_module(rank, module, &reflection)?;
                self.programs[rank].result = Some(compiled);
                if self.request.apis.contains(&PackageApi::Metal) {
                    self.waiting.push_back(Work::Library(rank));
                    self.total += 1;
                }
            }
            Work::Library(rank) => {
                if let Some(compiled) = &mut self.programs[rank].result {
                    compiled.library = next();
                }
            }
        }
        self.done += 1;
        Ok(())
    }

    /// Refuses a `slangc` of another version than the one the project names.
    fn check_slang_version(&self, known: &KnownTool) -> Result<(), BuildError> {
        let asked = &self.request.options.slang_version;
        if crate::signing::version_numbers(asked) == crate::signing::version_numbers(&known.version)
        {
            return Ok(());
        }
        Err(BuildError::new(
            TOOL_MISSING,
            format!(
                "`slangc` ({}) is of the version {}, and `shader_build.slang_version` asks {asked}: \
                 install that one, or name the version of the project",
                known.path.display(),
                known.version
            ),
        ))
    }

    /// Adds the jobs that compile when the last program of the chain is known.
    fn compile_once_known(&mut self) {
        if self.known.len() == self.paths.len() {
            self.add_compilations();
        }
    }

    /// Leaves out the one API whose chain takes `tool`, which `error` says does not answer, when the
    /// build may go on without it: `error` given back when it may not.
    fn leave_api_of(&mut self, tool: Tool, error: BuildError) -> Result<(), BuildError> {
        if !self.paths.contains_key(&tool) {
            // Its API is left out already.
            return Ok(());
        }
        let Some(api) = tool.api().filter(|_| self.request.leaves_apis) else {
            return Err(error);
        };
        let mut others = self.request.apis.clone();
        others.retain(|asked| *asked != api);
        if others.is_empty() {
            return Err(error);
        }
        self.blocked.push(BlockedApi {
            api,
            why: error.to_string(),
        });
        self.request.apis = others;
        let kept = tools_of(&self.request);
        self.paths.retain(|tool, _| kept.contains(tool));
        self.known.retain(|tool, _| kept.contains(tool));
        self.compile_once_known();
        Ok(())
    }

    /// The jobs that compile, once every program of the chain is known.
    fn add_compilations(&mut self) {
        let one_variant = matches!(self.request.goal, BuildGoal::Variant { .. });
        if !one_variant {
            for (manifest, sources) in self.probed.iter().enumerate() {
                self.waiting
                    .extend((0..sources.len()).map(|rank| Work::Probe(manifest, rank)));
            }
        }
        if self.request.goal != BuildGoal::Bindings {
            let asked_first = |rank: &usize| {
                let program = &self.programs[*rank];
                let manifest = &self.loaded[program.manifest].manifest;
                let shown = manifest.shown_source(&program.entry.source);
                self.request.first.contains(&shown)
            };
            let (first, others): (Vec<usize>, Vec<usize>) =
                (0..self.programs.len()).partition(asked_first);
            let modules: Vec<Work> = first.into_iter().chain(others).map(Work::Module).collect();
            self.waiting.extend(modules);
        }
        self.total += count(self.waiting.len());
    }

    /// Reads what the module of the program `rank` says, and refuses one that is not what its
    /// recipe or the convention says.
    fn read_module(
        &self,
        rank: usize,
        bytes: Vec<u8>,
        reflection: &[u8],
    ) -> Result<Compiled, BuildError> {
        let program = &self.programs[rank];
        let loaded = &self.loaded[program.manifest];
        let module = Module::read(&bytes, &program.said)?;
        let reflection = Reflection::read(reflection, &program.said)?;
        reflection.check_bindings()?;
        let push = reflection.push_block()?;
        if let Some(push) = &push {
            push.check_push_shape()?;
        }
        self.check_recipes(rank, push.as_ref(), &reflection)?;
        let closure = loaded.closures.get(&program.entry.source).ok_or_else(|| {
            BuildError::new(COMPILE_FAILED, format!("`{}` was not read", program.said))
        })?;
        let needs = |api| {
            if self.request.apis.contains(&api) {
                capabilities::needs(&program.said, api, program.entry.stage, &module, closure)
            } else {
                Ok(Vec::new())
            }
        };
        Ok(Compiled {
            vulkan_needs: needs(PackageApi::Vulkan)?,
            metal_needs: needs(PackageApi::Metal)?,
            reads: module.push_reads(),
            module: bytes,
            library: Vec::new(),
            push,
        })
    }

    /// Refuses the program `rank` when a recipe that takes it says another block of pushed data or
    /// another group of threads.
    fn check_recipes(
        &self,
        rank: usize,
        push: Option<&Layout>,
        reflection: &Reflection,
    ) -> Result<(), BuildError> {
        for used in self.uses.iter().filter(|used| used.takes(rank)) {
            let manifest = &self.loaded[used.manifest].manifest;
            let recipe = &manifest.recipes[used.recipe];
            let refuse = |what: String| {
                Err(BuildError::new(MANIFEST_INVALID, what).at(&*manifest.shown, recipe.line))
            };
            if let Some(push) = push
                && recipe.push.as_deref() != Some(&*push.name)
            {
                return refuse(format!(
                    "`{}` pushes `{}`, and the recipe `{}` does not say it in `push`",
                    self.programs[rank].said, push.name, recipe.name
                ));
            }
            let group = reflection.group_of(&self.programs[rank].entry.name);
            if self.programs[rank].entry.stage == Stage::Compute
                && group.is_some_and(|group| {
                    !group
                        .iter()
                        .copied()
                        .eq(recipe.group.iter().copied().map(u64::from))
                })
            {
                return refuse(format!(
                    "the `group` of `{}` is not that of `{}`",
                    recipe.name, self.programs[rank].said
                ));
            }
        }
        Ok(())
    }

    /// Refuses two layouts of one structure: a package and the game know it by its name and by one
    /// hash. Two manifests may declare it apart; a program may lay its block out by its axes.
    fn check_layouts(&self) -> Result<(), BuildError> {
        for (rank, loaded) in self.loaded.iter().enumerate() {
            for (name, layout) in &loaded.layouts {
                let mut before = self.loaded[..rank].iter();
                if let Some(other) =
                    before.find(|other| other.layouts.get(name).is_some_and(|held| held != layout))
                {
                    return Err(BuildError::new(
                        STRUCTURE_SHAPE,
                        format!(
                            "`{name}` has other fields in {}: name one of them otherwise",
                            other.manifest.shown
                        ),
                    )
                    .at(&*loaded.manifest.shown, 0));
                }
            }
        }
        for program in &self.programs {
            let push = program.result.as_ref().and_then(|made| made.push.as_ref());
            if let Some(push) = push
                && let Some(declared) = self.loaded[program.manifest].layouts.get(&push.name)
                && declared.fields != push.fields
            {
                return Err(BuildError::new(
                    crate::codes::PUSH_BLOCK_SHAPE,
                    format!(
                        "`{}` lays the pushed data `{}` out otherwise than its source alone: a \
                         field may not depend on an axis",
                        program.said, push.name
                    ),
                ));
            }
        }
        Ok(())
    }

    /// Notes the failure of `work`. That of a program of the chain stops the whole build, or leaves
    /// out its API.
    fn fail(&mut self, work: Work, error: BuildError) {
        self.done += 1;
        if let Work::Version(tool) = work {
            if let Err(error) = self.leave_api_of(tool, error) {
                self.stop(error);
            }
            return;
        }
        self.failures.push(JobFailure {
            job: self.said(work),
            error,
        });
    }

    /// The refusal of a compiler that ended by `status`, which wrote `text`.
    fn refusal(&self, work: Work, text: &str, status: &std::process::ExitStatus) -> BuildError {
        let text = text.trim();
        let what = if text.is_empty() {
            format!("the compiler ended without a word ({status})")
        } else {
            let most = self.request.options.message_characters;
            text.chars()
                .take(usize::try_from(most).unwrap_or(usize::MAX))
                .collect()
        };
        if let Work::Version(tool) = work {
            return BuildError::new(TOOL_MISSING, without_version(tool.program(), &what));
        }
        let error = BuildError::new(COMPILE_FAILED, what);
        match (first_place(text), self.manifest_of(work)) {
            (Some((file, line)), Some(manifest)) if Path::new(file).is_relative() => {
                error.at(manifest.shown_source(file), line)
            }
            (Some((file, line)), _) => error.at(file, line),
            (None, _) => error,
        }
    }

    fn manifest_of(&self, work: Work) -> Option<&Manifest> {
        let rank = match work {
            Work::Version(_) => return None,
            Work::Probe(manifest, _) => manifest,
            Work::Module(rank) | Work::Library(rank) => self.programs[rank].manifest,
        };
        Some(&self.loaded[rank].manifest)
    }

    /// The folder the compilers of `work` run in: that of its shaders.
    fn folder_of(&self, work: Work) -> Option<&Path> {
        self.manifest_of(work)
            .map(|manifest| manifest.folder.as_path())
    }

    /// What `work` is said by.
    fn said(&self, work: Work) -> String {
        match work {
            Work::Version(tool) => tool.program().to_owned(),
            Work::Probe(manifest, rank) => format!(
                "{} (structures)",
                self.loaded[manifest]
                    .manifest
                    .shown_source(&self.probed[manifest][rank])
            ),
            Work::Module(rank) => self.programs[rank].said.clone(),
            Work::Library(rank) => format!("{} (metal)", self.programs[rank].said),
        }
    }

    /// The row of the report of the source of `work`.
    fn row(&mut self, work: Work) -> Option<&mut SourceReport> {
        let source = match work {
            Work::Version(_) => return None,
            Work::Probe(manifest, rank) => &self.probed[manifest][rank],
            Work::Module(rank) | Work::Library(rank) => &self.programs[rank].entry.source,
        };
        let shown = self.manifest_of(work)?.shown_source(source);
        self.rows.get_mut(&shown)
    }

    /// The structures the source `rank` of the manifest `manifest` declares.
    fn structures_of(&self, manifest: usize, rank: usize) -> Vec<String> {
        let source = &self.probed[manifest][rank];
        self.loaded[manifest]
            .manifest
            .structures
            .iter()
            .filter(|structure| structure.source == *source)
            .map(|structure| structure.name.clone())
            .collect()
    }

    /// The source that makes `slangc` say the layouts of the structures of a source: a buffer of
    /// each, and an empty entry point.
    fn probe_text(&self, manifest: usize, rank: usize) -> String {
        let mut text = format!("#include \"{}\"\n", self.probed[manifest][rank]);
        for (place, name) in self.structures_of(manifest, rank).iter().enumerate() {
            text.push_str(&format!(
                "[[vk::binding({place}, 1)]] StructuredBuffer<{name}> {};\n",
                probe_name(place)
            ));
        }
        text.push_str(&format!(
            "[shader(\"compute\")] [numthreads(1, 1, 1)] void {PROBE_ENTRY}() {{}}\n"
        ));
        text
    }

    /// The axes a source that is probed may name, those of the recipes that take it, each at its
    /// first value: the probe runs none of its entry points, and yet compiles them.
    fn probe_axes(&self, manifest: usize, rank: usize) -> impl Iterator<Item = Argument> {
        let source = &self.probed[manifest][rank];
        let names: BTreeSet<&str> = self.loaded[manifest]
            .manifest
            .recipes
            .iter()
            .filter(|recipe| recipe.takes(source))
            .flat_map(|recipe| recipe.axes.iter().map(|axis| &*axis.name))
            .collect();
        names
            .into_iter()
            .map(|name| Argument::from(&*axis_define(name, "0")))
    }

    /// The arguments of `slangc` every compilation of the source `source` takes.
    fn slangc_args(&self, source: Argument, entry: &str, stage: Stage) -> Vec<Argument> {
        let options = &self.request.options;
        let profile = self.request.profile;
        [source]
            .into_iter()
            .chain(texts([
                "-entry",
                entry,
                "-stage",
                slangc_stage(stage),
                "-matrix-layout-column-major",
                "-warnings-disable",
                SHARED_BINDING_WARNING,
                metal_chain::slangc_level(options.optimization),
            ]))
            .chain(
                options
                    .debug_info_for(profile)
                    .then(|| Argument::from("-g")),
            )
            .chain(texts(["-I"]))
            .chain([Argument::EngineFolder])
            // The folder of the shaders, where a compiler runs: what `closure` finds there too.
            .chain(texts(["-I", "."]))
            .collect()
    }

    /// The launches of `work`.
    fn commands(&self, work: Work) -> Vec<Command> {
        let to_module = |mut args: Vec<Argument>| {
            args.extend(texts([
                "-target",
                "spirv",
                "-capability",
                "spirv_1_6",
                "-fvk-use-scalar-layout",
                "-fvk-use-entrypoint-name",
                "-reflection-json",
            ]));
            args.push(Argument::Work(REFLECTION_FILE));
            args.push("-o".into());
            args.push(Argument::Work(MODULE_FILE));
            Command {
                tool: Tool::Slangc,
                args,
            }
        };
        match work {
            Work::Version(tool) => vec![Command {
                tool,
                args: tool
                    .version_args()
                    .iter()
                    .copied()
                    .map(Argument::from)
                    .collect(),
            }],
            Work::Probe(manifest, rank) => {
                let mut args =
                    self.slangc_args(Argument::Work(PROBE_FILE), PROBE_ENTRY, Stage::Compute);
                args.extend(self.probe_axes(manifest, rank));
                vec![to_module(args)]
            }
            Work::Module(rank) => {
                let mut commands = vec![to_module(self.program_args(rank))];
                if self.request.apis.contains(&PackageApi::Vulkan) {
                    commands.push(Command {
                        tool: Tool::SpirvVal,
                        args: texts(["--target-env", "vulkan1.3", "--scalar-block-layout"])
                            .chain([Argument::Work(MODULE_FILE)])
                            .collect(),
                    });
                }
                commands
            }
            Work::Library(rank) => {
                let options = &self.request.options;
                let program = &self.programs[rank];
                metal_chain::commands(
                    options.metal_route,
                    metal_chain::Program {
                        slangc: &self.program_args(rank),
                        entry: &program.entry.name,
                        spirv_cross_stage: spirv_cross_stage(program.entry.stage),
                        level: options.optimization,
                        debug_info: options.debug_info_for(self.request.profile),
                        math: program.entry.math,
                    },
                )
            }
        }
    }

    fn program_args(&self, rank: usize) -> Vec<Argument> {
        let program = &self.programs[rank];
        let mut args = self.slangc_args(
            Argument::from(&*program.entry.source),
            &program.entry.name,
            program.entry.stage,
        );
        args.extend(
            program
                .entry
                .math
                .slangc_args()
                .iter()
                .copied()
                .map(Argument::from),
        );
        args.extend(
            program
                .defines
                .iter()
                .map(|define| Argument::from(&**define)),
        );
        args
    }

    /// The key of `work`, whose launches are `commands`: everything that makes its result, and
    /// neither a date nor a path of this machine.
    fn key(&self, work: Work, commands: &[Command]) -> ContentHash {
        let mut hasher = ContentHasher::new();
        hash_text(&mut hasher, JOB_FORMAT);
        let mut tools: Vec<Tool> = commands.iter().map(|command| command.tool).collect();
        if let Work::Library(_) = work {
            // `slangc` launches the compiler of Metal by itself on one of the ways.
            tools.extend(self.request.options.metal_route.tools());
        }
        tools.sort_unstable();
        tools.dedup();
        for tool in tools {
            if let Some(known) = self.known.get(&tool) {
                hasher.update(&known.identity.0);
            }
        }
        for command in commands {
            hash_text(&mut hasher, command.tool.program());
            for argument in &command.args {
                match argument {
                    Argument::Text(text) => {
                        hasher.update(b"t");
                        hash_bytes(&mut hasher, text.as_encoded_bytes());
                    }
                    Argument::Work(file) => {
                        hasher.update(b"w");
                        hash_text(&mut hasher, file);
                    }
                    Argument::EngineFolder => hasher.update(b"e"),
                    Argument::Unplaced(place) => {
                        hasher.update(b"u");
                        hash_text(&mut hasher, place.name());
                    }
                }
            }
        }
        let closure = match work {
            Work::Version(_) => None,
            Work::Probe(manifest, rank) => {
                hash_text(&mut hasher, &self.probe_text(manifest, rank));
                self.loaded[manifest]
                    .closures
                    .get(&self.probed[manifest][rank])
            }
            Work::Module(rank) | Work::Library(rank) => {
                let program = &self.programs[rank];
                self.loaded[program.manifest]
                    .closures
                    .get(&program.entry.source)
            }
        };
        if let Some(closure) = closure {
            hasher.update(&closure.hash().0);
        }
        hasher.finish()
    }

    /// The report of a build whose jobs all ended.
    fn report(&mut self) -> Result<BuildReport, BuildError> {
        let mut report = BuildReport {
            sources: core::mem::take(&mut self.rows).into_values().collect(),
            axes: self
                .loaded
                .iter()
                .flat_map(|loaded| &loaded.manifest.recipes)
                .flat_map(|recipe| {
                    let last = self.request.last_axes.get(&recipe.name);
                    axis_costs(recipe, last.map(Vec::as_slice))
                })
                .collect(),
            failures: core::mem::take(&mut self.failures),
            blocked: core::mem::take(&mut self.blocked),
            ..BuildReport::default()
        };
        if !report.failures.is_empty() {
            return Ok(report);
        }
        if let BuildGoal::Variant { .. } = self.request.goal {
            report.artifacts = self.exported();
            return Ok(report);
        }
        self.check_layouts()?;
        for loaded in &self.loaded {
            let Some(path) = loaded.manifest.generated_file() else {
                continue;
            };
            let text = bindings::generate(&loaded.manifest, &loaded.layouts)?;
            report.generated.push(GeneratedText {
                current: fs::read_to_string(&path).is_ok_and(|held| held == text),
                shown: format!(
                    "{}/{}",
                    loaded
                        .manifest
                        .shown_folder()
                        .rsplit_once('/')
                        .map_or(".", |(folder, _)| folder),
                    crate::manifest::GENERATED_FILE
                ),
                path,
                text,
            });
        }
        match self.request.goal {
            BuildGoal::Packages =>
            {
                #[cfg(feature = "signing")]
                if let Some(key) = &self.key {
                    report.packages = self.packages(&|table| *crate::signing::sign(key, table))?;
                }
            }
            // Written whole and dropped: what the packages would refuse is said by the check too.
            BuildGoal::Check => {
                self.packages(&|_| [0; SIGNATURE_BYTES])?;
            }
            BuildGoal::Bindings | BuildGoal::Variant { .. } => {}
        }
        Ok(report)
    }

    /// The package of each API, its table signed by `sign`.
    fn packages(&self, sign: assemble::Sign<'_>) -> Result<Vec<BuiltPackage>, BuildError> {
        let _zone = t3dd_profiling::cpu_zone!("shader_build.assemble");
        let compiler = self
            .known
            .get(&Tool::Slangc)
            .map_or("", |known| &known.version);
        let sources: Vec<assemble::Source<'_>> = self
            .loaded
            .iter()
            .map(|loaded| assemble::Source {
                manifest: &loaded.manifest,
                layouts: &loaded.layouts,
            })
            .collect();
        let programs: Vec<Option<&Compiled>> = self
            .programs
            .iter()
            .map(|program| program.result.as_ref())
            .collect();
        self.request
            .apis
            .iter()
            .map(|api| assemble::package(*api, compiler, &sources, &self.uses, &programs, sign))
            .collect()
    }

    /// The bytes of the one variant asked, for each API.
    fn exported(&self) -> Vec<ExportedArtifact> {
        self.request
            .apis
            .iter()
            .flat_map(|api| {
                self.programs.iter().filter_map(|program| {
                    let (bytes, _) = program.result.as_ref()?.artifact(*api);
                    Some(ExportedArtifact {
                        api: *api,
                        entry: program.entry.name.clone(),
                        bytes: bytes.to_vec(),
                    })
                })
            })
            .collect()
    }
}

/// The key that seals the packages of `request`, `None` when it makes none: the key of development
/// of the machine, or the key of delivery, which the key of development never replaces.
///
/// # Errors
///
/// `shader_build.release_key_missing`, `shader_build.key_unreadable`.
#[cfg(feature = "signing")]
fn key_of(request: &BuildRequest) -> Result<Option<crate::signing::KeyPair>, BuildError> {
    if request.goal != BuildGoal::Packages {
        return Ok(None);
    }
    let options = &request.options;
    let key = match (request.profile, &options.release_seed) {
        (crate::request::BuildProfile::Dev, _) => {
            crate::signing::machine_key(options.user_data.as_deref())
        }
        (crate::request::BuildProfile::Release, Some(seed)) => {
            crate::signing::release_key(&options.root.join(seed))
        }
        (crate::request::BuildProfile::Release, None) => {
            return Err(BuildError::new(
                crate::codes::RELEASE_KEY_MISSING,
                "a delivery is sealed by its own key: name the file of its seed with \
                 `shader_build.key.release_seed`",
            ));
        }
    };
    key.map(Some)
        .map_err(|error| BuildError::new(crate::codes::KEY_UNREADABLE, error.to_string()))
}

/// Refuses an API whose chain waits.
pub(crate) fn check_apis(request: &BuildRequest) -> Result<(), BuildError> {
    for api in &request.apis {
        let why = match api {
            PackageApi::Metal | PackageApi::Vulkan => continue,
            PackageApi::Direct3d12 => {
                "waits for the choice of its compiler, which no license of the engine admits yet"
            }
            PackageApi::WebGpu => "is made by the export to the web",
        };
        return Err(BuildError::new(
            API_BLOCKED,
            format!("the chain of `{}` {why}", api.as_str()),
        ));
    }
    Ok(())
}

/// The error of `code` of a compiler that ended `work` without an answer, as `what` says: a program
/// asked its version is named, and is as good as missing.
fn without_answer(work: Work, code: ErrorCode, what: String) -> BuildError {
    match work {
        Work::Version(tool) => {
            BuildError::new(TOOL_MISSING, without_version(tool.program(), &what))
        }
        _ => BuildError::new(code, what),
    }
}

/// The programs of the chain `request` launches.
pub(crate) fn tools_of(request: &BuildRequest) -> Vec<Tool> {
    let mut tools = vec![Tool::Slangc];
    if request.goal != BuildGoal::Bindings {
        if request.apis.contains(&PackageApi::Vulkan) {
            tools.push(Tool::SpirvVal);
        }
        if request.apis.contains(&PackageApi::Metal) {
            tools.extend(request.options.metal_route.tools());
        }
    }
    tools
}

/// Reads the manifests of `request` and their sources, and refuses what is known before anything is
/// compiled.
fn load(request: &BuildRequest) -> Result<Vec<Loaded>, BuildError> {
    let mut loaded: Vec<Loaded> = Vec::with_capacity(request.manifests.len());
    for file in &request.manifests {
        let manifest = Manifest::read(&file.path, &file.shown)?;
        check_budgets(&manifest, request.options.budgets)?;
        for before in &loaded {
            if let Some(recipe) = manifest.recipes.iter().find(|recipe| {
                let mut held = before.manifest.recipes.iter();
                held.any(|held| held.name == recipe.name)
            }) {
                return Err(BuildError::new(
                    MANIFEST_INVALID,
                    format!(
                        "the recipe `{}` is declared by {} too",
                        recipe.name, before.manifest.shown
                    ),
                )
                .at(&*file.shown, recipe.line));
            }
        }
        let mut closures = BTreeMap::new();
        for source in manifest.sources() {
            if closures.contains_key(source) {
                continue;
            }
            check_language(request, &manifest, source)?;
            let closure = Closure::read(&manifest.folder, manifest.shown_folder(), [source])?;
            closures.insert(source.to_owned(), closure);
        }
        for structure in &manifest.structures {
            let row_major = closures
                .get(&structure.source)
                .is_some_and(|closure| closure.texts().any(says_row_major));
            if row_major {
                return Err(BuildError::new(
                    STRUCTURE_SHAPE,
                    format!(
                        "`{}` takes in a `row_major` matrix, whose order the reflection does not \
                         say: write its rows as vectors",
                        structure.source
                    ),
                )
                .at(&*file.shown, structure.line));
            }
        }
        loaded.push(Loaded {
            manifest,
            closures,
            layouts: BTreeMap::new(),
        });
    }
    Ok(loaded)
}

fn says_row_major(text: &str) -> bool {
    crate::closure::without_comments(text)
        .split(|character: char| !character.is_ascii_alphanumeric() && character != '_')
        .any(|word| word == "row_major")
}

/// Refuses a source whose language is not compiled yet.
fn check_language(
    request: &BuildRequest,
    manifest: &Manifest,
    source: &str,
) -> Result<(), BuildError> {
    let shown = manifest.shown_source(source);
    match request.options.language.of(&shown) {
        Ok(LanguageChoice::Slang) => Ok(()),
        Ok(LanguageChoice::Rust) => Err(BuildError::new(
            LANGUAGE_BLOCKED,
            "a source in Rust waits for its compiler: set `shader_build.language.default` or its \
             line of `shader_build.language.per_source` to `slang`",
        )
        .at(shown, 0)),
        Err(line) => Err(BuildError::new(
            LANGUAGE_BLOCKED,
            format!(
                "`{line}` of `shader_build.language.per_source` is not a path, a tab, then `slang` \
                 or `rust`"
            ),
        )),
    }
}

/// The sources of `loaded` that declare a structure, each once.
fn probed_sources(loaded: &Loaded) -> Vec<String> {
    let mut sources: Vec<String> = loaded
        .manifest
        .structures
        .iter()
        .map(|structure| structure.source.clone())
        .collect();
    sources.sort_unstable();
    sources.dedup();
    sources
}

/// The programs `request` compiles, each once, and which of them each variant takes.
fn programs_of(
    request: &BuildRequest,
    loaded: &[Loaded],
) -> Result<(Vec<Program>, Vec<Use>), BuildError> {
    let mut programs: Vec<Program> = Vec::new();
    let mut known: BTreeMap<(usize, String, String, Vec<String>), usize> = BTreeMap::new();
    let mut uses = Vec::new();
    for (manifest_rank, loaded) in loaded.iter().enumerate() {
        for (recipe_rank, recipe) in loaded.manifest.recipes.iter().enumerate() {
            let mut plan = plan(recipe, &loaded.manifest.shown)?;
            if let BuildGoal::Variant {
                manifest,
                recipe,
                values,
            } = request.goal
            {
                if (manifest, recipe) != (manifest_rank, recipe_rank) {
                    continue;
                }
                plan.variants.retain(|variant| variant.values == values);
                plan.branching = 0;
            }
            let mut variants = Vec::with_capacity(plan.variants.len());
            for variant in &plan.variants {
                let defines: Vec<String> = recipe
                    .axes
                    .iter()
                    .zip(&variant.axes)
                    .map(|(axis, given)| {
                        let value = match given {
                            AxisUse::Value(value) => value.to_string(),
                            AxisUse::Runtime => format!("(push.{})", axis.name),
                        };
                        axis_define(&axis.name, &value)
                    })
                    .collect();
                let mut stages = Vec::with_capacity(recipe.entries.len());
                for entry in &recipe.entries {
                    let identity = (
                        manifest_rank,
                        entry.source.clone(),
                        format!("{:?} {} {:?}", entry.stage, entry.name, entry.math),
                        defines.clone(),
                    );
                    let rank = *known.entry(identity).or_insert_with(|| {
                        programs.push(Program {
                            manifest: manifest_rank,
                            entry: entry.clone(),
                            said: said_program(&loaded.manifest, entry, &defines),
                            defines: defines.clone(),
                            result: None,
                        });
                        programs.len() - 1
                    });
                    stages.push(rank);
                }
                variants.push(stages);
            }
            uses.push(Use {
                manifest: manifest_rank,
                recipe: recipe_rank,
                plan,
                variants,
            });
        }
    }
    if let BuildGoal::Variant { values, .. } = request.goal
        && programs.is_empty()
    {
        return Err(BuildError::new(
            UNKNOWN_VARIANT,
            format!("no variant of the recipe has the values {values}"),
        ));
    }
    Ok((programs, uses))
}

/// What a program is said by: its source, its entry point, its values.
fn said_program(manifest: &Manifest, entry: &EntryDecl, defines: &[String]) -> String {
    let mut said = format!("{} {}", manifest.shown_source(&entry.source), entry.name);
    for define in defines {
        said.push(' ');
        said.push_str(define.trim_start_matches(AXIS_DEFINE));
    }
    said
}

/// The rows of the report, one per source.
fn rows_of(loaded: &[Loaded], programs: &[Program]) -> BTreeMap<String, SourceReport> {
    let mut rows = BTreeMap::new();
    for (rank, loaded) in loaded.iter().enumerate() {
        for source in loaded.closures.keys() {
            let shown = loaded.manifest.shown_source(source);
            let owned = programs
                .iter()
                .filter(|program| program.manifest == rank && program.entry.source == *source);
            let pipelines = loaded
                .manifest
                .recipes
                .iter()
                .filter(|recipe| recipe.takes(source))
                .fold(0, |sum: u64, recipe| {
                    sum.saturating_add(pipeline_count(&recipe.axes))
                });
            rows.insert(
                shown.clone(),
                SourceReport {
                    source: shown,
                    programs: count(owned.count()),
                    pipelines: u32::try_from(pipelines).unwrap_or(u32::MAX),
                    ..SourceReport::default()
                },
            );
        }
    }
    rows
}

/// The name of the buffer of the structure of rank `place` in a source that reads structures.
fn probe_name(place: usize) -> String {
    format!("t3dd_probe_{place}")
}

/// The word of `slangc` for a stage. A stage of a tile is a kernel: under Metal, one that reads the
/// memory of the tile.
const fn slangc_stage(stage: Stage) -> &'static str {
    match stage {
        Stage::Vertex => "vertex",
        Stage::Task => "amplification",
        Stage::Mesh => "mesh",
        Stage::Fragment => "fragment",
        Stage::Compute | Stage::Tile => "compute",
    }
}

/// The word of `spirv-cross` for a stage.
const fn spirv_cross_stage(stage: Stage) -> &'static str {
    match stage {
        Stage::Vertex => "vert",
        Stage::Task => "task",
        Stage::Mesh => "mesh",
        Stage::Fragment => "frag",
        Stage::Compute | Stage::Tile => "comp",
    }
}

/// The files of the two streams of the launch `launch` of `folder`: a number each launch of the
/// folder has alone.
pub(crate) fn stream_files(folder: &Path, launch: usize) -> (PathBuf, PathBuf) {
    (
        folder.join(format!("out-{launch}")),
        folder.join(format!("err-{launch}")),
    )
}

/// The text of the file of a stream; empty when it does not read.
pub(crate) fn text_of(path: &Path) -> String {
    fs::read(path)
        .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
        .unwrap_or_default()
}

/// Removes a folder of work. One that cannot be removed now is swept by the trimming.
fn remove(folder: &Path) {
    let _removed = fs::remove_dir_all(folder).is_ok();
}

fn count(length: usize) -> u32 {
    t3dd_base::saturated_u32(length)
}

/// Fixed (format): the start of the option that gives an axis its value.
const AXIS_DEFINE: &str = "-DT3DD_AXIS_";

/// The option of `slangc` that gives the axis `name` the text `value`.
fn axis_define(name: &str, value: &str) -> String {
    format!("{AXIS_DEFINE}{}={value}", name.to_ascii_uppercase())
}

/// The first place a compiler names in `text`: `--> file:line:column` of `slangc`, or
/// `file:line:column:` of the compiler of Metal.
fn first_place(text: &str) -> Option<(&str, u32)> {
    text.lines().find_map(|line| {
        let line = line.trim_start();
        let place = line.strip_prefix("--> ").unwrap_or(line);
        // From the right: a path of Windows has a `:` of its own.
        let place = place.split(": ").next()?.trim_end_matches(':');
        let (rest, column) = place.rsplit_once(':')?;
        column.parse::<u32>().ok()?;
        let (file, line) = rest.rsplit_once(':')?;
        Some((file, line.parse().ok()?)).filter(|(file, _)| !file.is_empty())
    })
}
