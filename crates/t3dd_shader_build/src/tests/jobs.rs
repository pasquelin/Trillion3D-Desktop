//! The jobs of the build, with the compiler of the tests: what is launched, what the cache holds,
//! and what a compiler that crashes or never ends leaves.

use core::num::NonZeroU32;
use core::time::Duration;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};

use t3dd_base::test_support::{TEST_WAIT_LIMIT, TestFolder, printed, until_within, write_file};
use t3dd_command::ServiceWaker;
use t3dd_shader_package::format::PackageApi;

use super::{Outcome, module_of};
use crate::codes::{CANCELLED, COMPILE_FAILED};
use crate::job_cache::JobCache;
use crate::metal_chain::MetalRoute;
use crate::request::{
    BuildGoal, BuildOptions, BuildProfile, BuildProgress, BuildReport, BuildRequest, ManifestFile,
    ToolPaths,
};
use crate::settings::BuildSettings;
use crate::variants::Budgets;
use crate::{BuildError, BuildJob};

/// Fixed (test): the pause between two looks at a process.
const PAUSE: Duration = Duration::from_millis(5);

/// The wake of a test: the thread of the test waits for it, and asks nothing at intervals.
struct Wake(Sender<()>);

impl ServiceWaker for Wake {
    fn wake(&self) {
        // The test ended first: nobody waits.
        let _told = self.0.send(()).is_ok();
    }
}

/// A build started, and its wakes.
struct Driven {
    job: BuildJob,
    wakes: Receiver<()>,
}

impl Driven {
    /// Starts the build `request`.
    fn start(request: &BuildRequest) -> Result<Self, BuildError> {
        let (sender, wakes) = channel();
        BuildJob::start(request, Box::new(Wake(sender))).map(|job| Self { job, wakes })
    }

    /// Reads the ends until the build ends.
    fn end(&mut self) -> Outcome<Result<BuildReport, BuildError>> {
        loop {
            match self.job.advance() {
                BuildProgress::Finished(report) => return Ok(Ok(report)),
                BuildProgress::Failed(error) => return Ok(Err(error)),
                BuildProgress::Running { .. } => self.wakes.recv_timeout(TEST_WAIT_LIMIT)?,
            }
        }
    }
}

/// The report of the build `request`.
pub(crate) fn built(request: &BuildRequest) -> Outcome<BuildReport> {
    Ok(Driven::start(request)?.end()??)
}

/// The build of the shaders of `folder` for `apis`, everything it writes under `kept`.
pub(crate) fn request_of(folder: &Path, kept: &Path, apis: &[PackageApi]) -> BuildRequest {
    let settings = BuildSettings::default();
    BuildRequest {
        manifests: vec![ManifestFile {
            path: folder.join("manifest.toml"),
            shown: "shaders/manifest.toml".to_owned(),
        }],
        apis: apis.to_vec(),
        profile: BuildProfile::Dev,
        first: Vec::new(),
        last_axes: BTreeMap::new(),
        goal: BuildGoal::Packages,
        options: BuildOptions {
            language: settings.language,
            budgets: Budgets {
                programs_per_source: settings.budget.programs_per_source,
                pipelines_per_recipe: settings.budget.pipelines_per_recipe,
            },
            optimization: None,
            debug_info: Some(false),
            metal_route: MetalRoute::default(),
            cache_dir: kept.join("cache"),
            shared_cache_dir: None,
            max_processes: NonZeroU32::MIN.saturating_add(3),
            deadline: TEST_WAIT_LIMIT,
            tools: ToolPaths::default(),
            slang_version: settings.build.slang_version,
            root: kept.to_path_buf(),
            user_data: Some(kept.join("data")),
            release_seed: None,
        },
    }
}

/// Fixed (test): the values of the axis of the recipes of the tests.
const VALUES: u32 = 4;

/// Writes in `folder` the shaders of the tests: one recipe per name of `entries`, its axis of
/// [`VALUES`] values.
fn shaders(folder: &Path, entries: &[&str]) -> Outcome {
    let mut manifest = String::new();
    for entry in entries {
        write_file(&folder.join(format!("{entry}.slang")), "// A source.\n");
        manifest.push_str(&format!(
            "[[recipe]]\nname = \"one.{entry}\"\nsort = \"compute\"\ngroup = [8, 8, 1]\n\
             entries = [{{ stage = \"compute\", source = \"{entry}.slang\", name = \"{entry}\" }}]\n\
             axes = [{{ name = \"size\", values = {VALUES}, changes_interface = true }}]\n"
        ));
    }
    write_file(&folder.join("manifest.toml"), &manifest);
    write_file(&folder.join("reflection.json"), "{\"parameters\": []}");
    for value in 0..VALUES {
        std::fs::write(
            folder.join(format!("module-{value}.spv")),
            module_of(value + 1, &[1]),
        )?;
    }
    Ok(())
}

/// Fixed (test): the compiler and the validation of the tests of the build, a script of the shell: it
/// writes a module of SPIR-V and a reflection it finds in the folder it runs in, and fails or never
/// ends when its entry point says so.
const COMPILER: &str = r#"#!/bin/sh
case "$1" in
-v | --version)
    echo "2026.24"
    exit 0
    ;;
esac
out=
reflection=
entry=
value=0
said="$*"
while [ $# -gt 0 ]; do
    case "$1" in
    -o)
        out=$2
        shift
        ;;
    -reflection-json)
        reflection=$2
        shift
        ;;
    -entry)
        entry=$2
        shift
        ;;
    -DT3DD_AXIS_*) value=${1##*=} ;;
    esac
    shift
done
# The validation is given a module, and writes nothing.
[ -n "$out" ] || exit 0
echo "$said" >>launches.log
case "$entry" in
crash)
    # As slangc 2026.24 says it.
    printf 'error[E30015]: undefined identifier\n --> crash.slang:3:20\n' >&2
    kill -KILL $$
    ;;
hang)
    sleep 600 &
    echo "$$ $!" >>processes.log
    wait
    ;;
esac
cp "module-$value.spv" "$out" && cp reflection.json "$reflection"
"#;

/// Writes [`COMPILER`] in `folder`, once. A child writes it, never this process: a file open here
/// for writing would be inherited by a program another thread launches, and the system refuses to
/// run a script still open so.
fn compiler(folder: &Path) -> String {
    let script = folder.join("compiler");
    if !script.exists() {
        let written = std::process::Command::new("sh")
            .args(["-c", "printf %s \"$2\" > \"$1\" && chmod 755 \"$1\"", "sh"])
            .arg(&script)
            .arg(COMPILER)
            .status();
        assert!(written.is_ok_and(|status| status.success()));
    }
    script.to_string_lossy().into_owned()
}

/// The build of those shaders for Vulkan, by the compiler of the tests.
fn request(folder: &Path, kept: &Path) -> BuildRequest {
    let mut request = request_of(folder, kept, &[PackageApi::Vulkan]);
    let compiler = compiler(folder);
    request.options.tools.slangc.clone_from(&compiler);
    request.options.tools.spirv_val = compiler;
    request
}

/// The lines of the file `name` of `folder`.
fn lines(folder: &Path, name: &str) -> Vec<String> {
    std::fs::read_to_string(folder.join(name))
        .unwrap_or_default()
        .lines()
        .map(str::to_owned)
        .collect()
}

/// The processes the compilers that never end wrote: each its own, and the one it launched.
fn processes(folder: &Path) -> Vec<String> {
    lines(folder, "processes.log")
        .iter()
        .flat_map(|line| line.split(' ').map(str::to_owned).collect::<Vec<_>>())
        .collect()
}

/// Whether the process `process` lives.
fn lives(process: &str) -> bool {
    printed("kill", &["-0", process]).is_some()
}

/// Waits until none of `processes` lives.
fn all_ended(processes: &[String]) {
    let ended = until_within(TEST_WAIT_LIMIT, PAUSE, &mut || {
        !processes.iter().any(|process| lives(process))
    });
    assert!(ended, "a process lives: {processes:?}");
}

/// A folder of a test with its shaders: the folder, that of the shaders, that of what is kept.
fn place(label: &str, entries: &[&str]) -> Outcome<(TestFolder, PathBuf, PathBuf)> {
    let folder = TestFolder::new(label);
    let shaders_folder = folder.path().join("shaders");
    shaders(&shaders_folder, entries)?;
    let kept = folder.path().join("kept");
    Ok((folder, shaders_folder, kept))
}

/// The same sources give the same bytes of package, in another folder, from an empty cache, and
/// whatever number of compilers runs at once. Faults: a date or a path in the package; the programs
/// in the order of their ends.
#[test]
fn same_sources_same_package_bytes() -> Outcome {
    let (folder, first, kept) = place("same-bytes", &["fill", "blur"])?;
    let second = folder.path().join("elsewhere/shaders");
    shaders(&second, &["fill", "blur"])?;
    let one = built(&request(&first, &kept))?;
    let mut again = request(&second, &kept);
    again.options.cache_dir = kept.join("other-cache");
    again.options.max_processes = NonZeroU32::MIN;
    let two = built(&again)?;
    assert_eq!(one.packages.len(), 1);
    assert!(one.packages == two.packages, "the bytes of the packages");
    Ok(())
}

/// A second build launches no compilation: every result is in the cache, and the package is the
/// same; a source changed compiles its own programs alone. Faults: the cache never read; the hash
/// of the source left out of the key.
#[test]
fn job_cache_hit_compiles_nothing() -> Outcome {
    let (_folder, folder, kept) = place("cache-hit", &["fill", "blur"])?;
    let request = request(&folder, &kept);
    let first = built(&request)?;
    let programs = usize::try_from(2 * VALUES)?;
    assert_eq!(lines(&folder, "launches.log").len(), programs);
    let second = built(&request)?;
    assert_eq!(
        lines(&folder, "launches.log").len(),
        programs,
        "nothing is compiled again"
    );
    assert!(first.packages == second.packages);
    assert!(
        second
            .sources
            .iter()
            .all(|row| (row.cache_hits, row.compiled) == (VALUES, 0)),
        "{:?}",
        second.sources
    );
    write_file(&folder.join("fill.slang"), "// Another source.\n");
    let third = built(&request)?;
    let compiled: Vec<(&str, u32)> = third
        .sources
        .iter()
        .map(|row| (&*row.source, row.compiled))
        .collect();
    assert_eq!(
        compiled,
        [("shaders/blur.slang", 0), ("shaders/fill.slang", VALUES)]
    );
    Ok(())
}

/// The precise mode of an entry point makes another key, and its option reaches the compiler. Fault:
/// the mode left out of the launch, the second build takes the fast programs from the cache.
#[test]
fn two_modes_of_the_real_numbers_are_two_keys() -> Outcome {
    let (_folder, folder, kept) = place("math-mode", &["fill"])?;
    let request = request(&folder, &kept);
    built(&request)?;
    let fast = lines(&folder, "launches.log");
    assert!(!fast.iter().any(|launch| launch.contains("-fp-mode")));
    let path = folder.join("manifest.toml");
    let said = std::fs::read_to_string(&path)?;
    write_file(
        &path,
        &said.replace("name = \"fill\" }", "name = \"fill\", math = \"precise\" }"),
    );
    let precise = built(&request)?;
    assert_eq!(
        precise.sources[0].compiled, VALUES,
        "nothing from the cache"
    );
    let launches = lines(&folder, "launches.log");
    assert!(
        launches[fast.len()..]
            .iter()
            .all(|launch| launch.contains("-fp-mode precise")),
        "{launches:?}"
    );
    Ok(())
}

/// The sources an author names are compiled before the others. Fault: the order of the manifest
/// kept.
#[test]
fn the_sources_named_are_compiled_first() -> Outcome {
    let (_folder, folder, kept) = place("named-first", &["fill", "blur"])?;
    let mut request = request(&folder, &kept);
    request.options.max_processes = NonZeroU32::MIN;
    request.first = vec!["shaders/blur.slang".to_owned()];
    built(&request)?;
    let launches = lines(&folder, "launches.log");
    let (first, others) = launches.split_at(usize::try_from(VALUES)?);
    assert!(first.iter().all(|launch| launch.starts_with("blur.slang")));
    assert!(others.iter().all(|launch| launch.starts_with("fill.slang")));
    Ok(())
}

/// A compiler that dies fails its own job, with what it said, its file and its line; the others end
/// and stay in the cache, and no package is made. Faults: the whole build stopped; a package made
/// without the program.
#[test]
fn compiler_crash_fails_one_job() -> Outcome {
    let (_folder, folder, kept) = place("crash", &["crash", "fill"])?;
    let report = built(&request(&folder, &kept))?;
    assert!(report.packages.is_empty());
    assert_eq!(report.failures.len(), usize::try_from(VALUES)?);
    for failure in &report.failures {
        assert_eq!(failure.error.code(), COMPILE_FAILED);
        let said = failure.error.to_string();
        assert!(said.starts_with("shaders/crash.slang:3: "), "{said}");
    }
    let kept_results = JobCache::new(kept.join("cache"), None).size().entries;
    assert_eq!(kept_results, u64::from(VALUES), "the others are kept");
    Ok(())
}

/// A compiler past its deadline is stopped with what it launched, and its job alone fails. Faults:
/// the deadline not given to the launch; the leader alone stopped. No speed of the machine changes
/// it: the test makes the deadlines pass once only the compilers that hang are left, each with what
/// it launched. Under Unix, as the compiler of the tests, a script of the shell.
#[cfg(unix)]
#[test]
fn hung_compiler_tree_stopped_at_deadline() -> Outcome {
    let (_folder, folder, kept) = place("deadline", &["hang", "fill"])?;
    let mut request = request(&folder, &kept);
    request.options.max_processes = NonZeroU32::MIN.saturating_add(VALUES);
    let mut driven = Driven::start(&request)?;
    let hanging = usize::try_from(VALUES)?;
    until_hanging(&mut driven, &folder, hanging, &|done, total| {
        done + VALUES == total
    });
    driven.job.pass_deadlines();
    let report = driven.end()??;
    assert_eq!(report.failures.len(), usize::try_from(VALUES)?);
    assert_eq!(report.timed_out().count(), report.failures.len());
    for failure in &report.failures {
        assert_eq!(failure.error.code(), crate::codes::JOB_TIMED_OUT);
        assert!(
            failure
                .error
                .to_string()
                .contains("shader_build.job.deadline_ms")
        );
    }
    let left = processes(&folder);
    assert_eq!(left.len(), usize::try_from(2 * VALUES)?);
    all_ended(&left);
    Ok(())
}

/// A cancellation stops every compiler in flight with what it launched, launches no other, and gives
/// one end. Faults: the jobs that wait launched all the same; the trees left.
#[test]
fn cancel_stops_every_compiler_tree() -> Outcome {
    let (_folder, folder, kept) = place("cancel", &["hang"])?;
    let mut request = request(&folder, &kept);
    request.options.max_processes = NonZeroU32::MIN.saturating_add(1);
    let mut driven = Driven::start(&request)?;
    until_two_hang(&mut driven, &folder);
    driven.job.cancel();
    let Err(error) = driven.end()? else {
        panic!("a cancelled build ends well");
    };
    assert_eq!(error.code(), CANCELLED);
    let left = processes(&folder);
    assert_eq!(left.len(), 4, "two compilers, each with what it launched");
    all_ended(&left);
    drop(driven);
    assert_eq!(work_folders(&kept), 0, "their folders are removed");
    Ok(())
}

/// The folders of work left in the cache of the place `kept`.
fn work_folders(kept: &Path) -> usize {
    std::fs::read_dir(kept.join("cache/work")).map_or(0, Iterator::count)
}

/// Moves the build of `driven` until `hanging` compilers of `folder` hang and its jobs, ended and
/// known, are as `jobs` says.
fn until_hanging(
    driven: &mut Driven,
    folder: &Path,
    hanging: usize,
    jobs: &dyn Fn(u32, u32) -> bool,
) {
    let came = until_within(TEST_WAIT_LIMIT, PAUSE, &mut || {
        let BuildProgress::Running { done, total } = driven.job.advance() else {
            panic!("the build ended while its compilers hang");
        };
        jobs(done, total) && lines(folder, "processes.log").len() == hanging
    });
    assert!(came, "{hanging} compilers hang");
}

/// Moves the build of `driven` until its two compilers of `folder` hang.
fn until_two_hang(driven: &mut Driven, folder: &Path) {
    until_hanging(driven, folder, 2, &|_, _| true);
}

/// The start of a build and each of its steps return while its compilers run: no thread of the
/// caller waits for one. Fault: a launch that waits for the end, the test never comes back.
#[test]
fn no_worker_waits_on_a_process() -> Outcome {
    let (_folder, folder, kept) = place("no-wait", &["hang"])?;
    let mut request = request(&folder, &kept);
    request.options.max_processes = NonZeroU32::MIN.saturating_add(1);
    let mut driven = Driven::start(&request)?;
    until_two_hang(&mut driven, &folder);
    let step = driven.job.advance();
    assert!(matches!(step, BuildProgress::Running { .. }), "{step:?}");
    let running = processes(&folder);
    assert!(running.iter().all(|process| lives(process)));
    // The build dropped leaves none.
    drop(driven);
    all_ended(&running);
    assert_eq!(work_folders(&kept), 0, "nor a folder of work");
    Ok(())
}
