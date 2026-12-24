//! The shaders of the bench built by each way, with the build of the engine itself.

use std::collections::BTreeMap;
use std::num::NonZeroU32;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Sender, channel};
use std::time::Duration;

use t3dd_command::ServiceWaker;
use t3dd_shader_build::settings::BuildSettings;
use t3dd_shader_build::variants::Budgets;
use t3dd_shader_build::{
    BuildGoal, BuildJob, BuildOptions, BuildProfile, BuildProgress, BuildRequest, ManifestFile,
    MetalRoute, Optimization, ToolPaths,
};
use t3dd_shader_package::PackageBytes;
use t3dd_shader_package::format::PackageApi;

/// The wake of a build: the thread that asked it waits for it.
struct Wake(Sender<()>);

impl ServiceWaker for Wake {
    fn wake(&self) {
        // The build ended first: nobody waits.
        let _told = self.0.send(()).is_ok();
    }
}

/// Where the shaders are built.
pub struct Place {
    /// The root of the repository.
    pub root: PathBuf,
    /// The folder of what is made.
    pub work: PathBuf,
    /// The most a compiler lasts.
    pub deadline: Duration,
}

/// The build of the shader `case` for Metal by `route`, at the level of a delivery and without
/// what a debugger reads, sealed by the key of development of the machine.
fn request(place: &Place, case: &str, route: MetalRoute) -> BuildRequest {
    let settings = BuildSettings::default();
    let shaders = Path::new(env!("CARGO_MANIFEST_DIR")).join("shaders");
    BuildRequest {
        manifests: vec![ManifestFile {
            path: shaders.join(format!("{case}.toml")),
            shown: format!("shaders/{case}.toml"),
        }],
        apis: vec![PackageApi::Metal],
        leaves_apis: false,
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
            optimization: Some(Optimization::Speed),
            debug_info: Some(false),
            metal_route: route,
            cache_dir: place.work.join("cache"),
            shared_cache_dir: None,
            max_processes: NonZeroU32::MIN,
            deadline: place.deadline,
            message_characters: settings.job.message_characters,
            tools: ToolPaths {
                slangc_variable: std::env::var_os(t3dd_shader_build::signing::SLANGC_VARIABLE),
                search: std::env::var_os("PATH"),
                ..ToolPaths::default()
            },
            slang_version: settings.build.slang_version,
            root: place.root.clone(),
            user_data: t3dd_user_folders::read_user_folders().data,
            release_seed: None,
        },
    }
}

/// What a way gives of a shader: its sealed package, or why it refuses the shader.
pub type Made = Result<PackageBytes, String>;

/// Builds the shader `case` by `route`. The error is one of the machine (a program missing, a
/// folder that cannot be written): it ends the launch, and accuses no way.
pub fn built(place: &Place, case: &str, route: MetalRoute) -> Result<Made, String> {
    let request = request(place, case, route);
    let (sender, wakes) = channel();
    let mut job =
        BuildJob::start(&request, Box::new(Wake(sender))).map_err(|error| error.to_string())?;
    let report = loop {
        match job.advance() {
            BuildProgress::Finished(report) => break report,
            BuildProgress::Failed(error) => return Err(error.to_string()),
            BuildProgress::Running { .. } => wakes
                .recv_timeout(place.deadline)
                .map_err(|error| format!("{case}, {}: {error}", route.as_str()))?,
        }
    };
    if let Some(failure) = report.failures.first() {
        return Ok(Err(failure.error.to_string()));
    }
    let [package] = report.packages.as_slice() else {
        return Err(format!("{case}, {}: no package", route.as_str()));
    };
    let file = place
        .work
        .join(format!("{case}-{}.t3dshaders", route.as_str()));
    std::fs::write(&file, &package.bytes).map_err(|error| error.to_string())?;
    PackageBytes::read_file(&file, u64::MAX)
        .map(Ok)
        .map_err(|error| error.to_string())
}
