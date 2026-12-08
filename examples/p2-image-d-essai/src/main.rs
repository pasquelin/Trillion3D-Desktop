//! The first image of the engine, written to a PNG file without a window, or shown in a window.
//!
//! The module `gpu` opens its device on the reference backend (`gpu.backend = reference`,
//! `gpu.headless = offscreen`), or on Metal (`--backend metal`). A test pattern is sent through a
//! background region of the upload ring and copied into a texture; a part of it is cleared in a
//! render pass and copied in; the texture is then written to a file by the command
//! `gpu.texture.export`, called through the registry as any client calls it.
//!
//! The example is a tool, and no thread of an image exists: its main thread serves the host of
//! the modules itself, on a scheduler it starts, and plays node S2 of the registry. It reaches
//! the device through `t3dd_gpu::module_device`, a weak reference it upgrades for one step of its
//! work and lets go before every service point it serves and before the stop of the host.
//!
//! With `--window <ms>`, on Metal only, the test pattern is drawn at the size of a window and
//! shown in it for that long, by the path `copy`, from a thread of presentation that follows the
//! display link of the screen, never the main thread (`window.rs`); nothing is written then.
//!
//! ```text
//! cargo run -p p2-image-d-essai -- [--project <dir>] [--file <path>] [--size <w>x<h>]
//!                                  [--wait-ms <ms>] [--backend reference|metal]
//!                                  [--window <ms> [--minimize-at-ms <ms>] [--minimized-ms <ms>]
//!                                                 [--fallback-rate-hz <hz>]]
//! ```
//!
//! The answer of `gpu.texture.export` is written on the standard output; what the example says
//! otherwise goes to the standard error.

use core::any::{Any, TypeId};
use core::num::{NonZeroU32, NonZeroUsize};
use core::time::Duration;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::{Arc, Weak};
use std::time::Instant;

use t3dd_alloc::settings::DEFAULT_UNREAD_TOTAL_BYTES;
use t3dd_alloc::{
    CACHE_ALIGNMENT_BYTES, MachineMemoryFacts, declare_account, read_machine_memory_facts,
};
use t3dd_base::{
    HostKind, HostProfile, HostSet, KnownModule, ModuleName, NanoDuration, SessionSeed, TickIndex,
};
use t3dd_command::{
    BoundaryBudget, BoundaryInput, BoundaryReads, CallRequest, CallSource, CallTicket,
    Capabilities, CommandSettingsValues, Envelope, GlobalCommands, Grants, HistoryBounds,
    HistoryStore, HostFacts, MAIN_TRACK, NativeFiles, PlayLimits, Registry, RegistryBuilder,
    ShippedOutput, Status, StorageRoot, TrackCommands, WorldAccess, WorldRead,
};
use t3dd_ecs::{EcsFacts, EcsRules, TypeRegistry, World};
use t3dd_gpu::{
    AccessMask, BackendChoice, BackgroundSubmit, BufferTexels, ColorAttachment, DeviceObject,
    GpuDevice, GpuError, GpuSettings, HeadlessChoice, LoadAction, MemoryKind, PassHeader,
    PassRegion, QueueRole, RenderPassDesc, StageMask, StoreAction, SyncCut, TextureCopy,
    TextureDesc, TextureFormat, TextureId, TextureRegion, TextureUsage, WatchOptions,
    module_device,
};
use t3dd_module::{
    ChangeCause, InitialState, LoadFingerprint, ModuleHost, ModuleHostValues, ModuleStateSettings,
    PrepareInputs, PresentModule, ServeLent, ServiceContext,
};
use t3dd_settings::fact_names::HOST_PROFILE;
use t3dd_settings::{FactSet, FactValue};
use t3dd_tasks::{NativeThreads, Scheduler, SchedulerConfig, TaskSettings};
use t3dd_topology::read_topology;

/// What the example gives back: a failure is said by its message.
type Outcome<T = ()> = Result<T, Box<dyn std::error::Error>>;

/// Fixed (format): the bytes of a texel of `rgba8_unorm`.
const TEXEL_BYTES: u32 = 4;
/// Fixed (format): the colour the cleared part of the test pattern takes, linear.
const CLEAR_COLOUR: [f32; 4] = [0.0, 0.0, 0.0, 1.0];
/// Fixed (format): the side of a cell of the checker of the blue channel, in texels.
const CHECKER_CELL: u32 = 8;
/// Fixed (structure): the cleared part is the middle of the image, a half of each side.
const CLEARED_SHARE: u32 = 2;
/// Fixed (math): the margins around a part centred on a side, one on each end.
const CENTRED_MARGINS: u32 = 2;
/// Fixed (structure): the colours the checker of the blue channel alternates.
const CHECKER_COLOURS: u32 = 2;
/// Fixed (format): the place of the red in a texel of `rgba8_unorm`, the first.
const RED_AT: usize = 0;
/// Fixed (format): the place of the blue in a texel of `rgba8_unorm`, which `bgra8_unorm` swaps
/// with the red.
const BLUE_AT: usize = 2;
/// Fixed (structure): the sides of an image, its width then its height.
const SIDES: usize = 2;
/// The width and the height of an image, in texels.
pub(crate) type Extent = [u32; SIDES];

/// A place in an image, in texels from its top left corner: a type of its own, so that a size
/// never passes for a place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Corner {
    /// Texels from the left side.
    x: u32,
    /// Texels from the top side.
    y: u32,
}

impl Corner {
    /// The top left corner of an image.
    const ORIGIN: Self = Self { x: 0, y: 0 };
}
/// Fixed (structure): the number of the pass that sends the test pattern into the image, the
/// first of the passes of the example.
const UPLOAD_PASS: u32 = 1;
/// Fixed (structure): the number of the pass that clears a part, after the upload.
const CLEAR_PASS: u32 = 2;
/// Fixed (structure): the number of the pass that copies the cleared part into the image, the
/// last.
const COPY_PASS: u32 = 3;

/// Setting default (p2_image_d_essai.size): the default of `--size`, the width and the height of
/// the test pattern, in texels.
pub const DEFAULT_SIZE: Extent = [256, 256];
/// Setting default (p2_image_d_essai.file): the default of `--file`, the path of the file, in
/// the project.
pub const DEFAULT_FILE: &str = "captures/test-pattern.png";
/// Setting default (p2_image_d_essai.project): the default of `--project`, the folder of the
/// project, in the temporary folder of the system,
/// followed by the name of the person: launched from the repository, the example leaves nothing
/// in it; each launch of a person writes over the same folder, and two people sharing the
/// temporary folder never write into the same one.
pub const DEFAULT_PROJECT: &str = "p2-image-d-essai-capture";
/// Fixed (format): the variables of the environment that name the person who launches the
/// example, read in this order: the one of the systems of the Unix family, then the one of
/// Windows.
const PERSON_VARIABLES: [&str; 2] = ["USER", "USERNAME"];
/// Setting default (p2_image_d_essai.wait_ms): the default of `--wait-ms`, the bound of each
/// wait, in milliseconds, under the default of `gpu.wait.max_ms`.
pub const DEFAULT_WAIT_MS: u64 = 5_000;
/// Setting default (p2_image_d_essai.lease_attempts): the default of `--lease-attempts`, how
/// many times a lease refused because every background region is busy is asked again, a service
/// point served between two.
pub const DEFAULT_LEASE_ATTEMPTS: u32 = 8;
/// Setting default (p2_image_d_essai.look_pause_ms): the default of `--look-pause-ms`, the
/// sleep between two looks of a wait of the example, a tool that nothing wakes on an answer or
/// on the end of a closing: a millisecond, never a spin of a core.
pub const DEFAULT_LOOK_PAUSE_MS: u64 = 1;
/// Setting default (p2_image_d_essai.prepare_warn_ms): the default of `--prepare-warn-ms`, past
/// which a preparation is said slow in the journal, a tenth of a second, as the tests of the
/// module say it.
pub const DEFAULT_PREPARE_WARN_MS: u64 = 100;

/// The directory of the example: no module beyond the one present.
static DIRECTORY: &[KnownModule] = &[];
/// Fixed (structure): the steps a second the registry and the world are told; the example plays
/// none.
const STEPS_PER_SECOND: u32 = 60;
/// Fixed (structure): the backlog of steps the world is told; the example plays none.
const MAX_BACKLOG_TICKS: u32 = 1;
/// Fixed (structure): the seed of the identities of the session; the example records nothing to
/// replay.
const SESSION_SEED: u64 = 0x7e57;
/// Fixed (structure): the person who calls the commands of the example: the interface, number
/// one.
const CALLER: u32 = 1;
/// Fixed (math): the nanoseconds of a second.
const NANOS_PER_SECOND: u64 = 1_000_000_000;
/// Fixed (structure): the changes of state of the module the host of the example keeps: its one
/// module starts once and stops once.
const HISTORY_RECORDS: NonZeroUsize = NonZeroUsize::MIN.saturating_add(15);
/// Fixed (structure): the share of a service lot the installation and the stop take; the
/// example has no image, so the whole lot.
const INSTALL_BUDGET_FRACTION: f64 = 1.0;

/// Fixed (structure): a copy that reads what a render pass wrote waits for its colour output.
const CLEARED_THEN_COPIED: SyncCut = SyncCut::Stages {
    before: StageMask::COLOR_OUTPUT,
    after: StageMask::COPY,
    before_access: AccessMask::COLOR_WRITE,
    after_access: AccessMask::COPY_READ,
};

/// Fixed (structure): a copy that writes where a copy wrote waits for it.
const COPIED_THEN_COPIED: SyncCut = SyncCut::Stages {
    before: StageMask::COPY,
    after: StageMask::COPY,
    before_access: AccessMask::COPY_WRITE,
    after_access: AccessMask::COPY_WRITE,
};

/// Fixed (structure): the module `gpu`, as the generated list of a tool names it, never reloaded.
static GPU: PresentModule = PresentModule {
    name: ModuleName("gpu"),
    extra_domains: &[],
    requires: &[],
    hosts: HostSet::of(&[HostKind::Tool]),
    switch_needs_admin: false,
    needs: &[],
    initial_state: InitialState {
        development: true,
        shipped: true,
    },
    module: &t3dd_gpu_module::MODULE,
    reloadable: false,
    fingerprint: LoadFingerprint {
        toolchain: [0; t3dd_module::FINGERPRINT_PART_BYTES],
        build_options: [0; t3dd_module::FINGERPRINT_PART_BYTES],
        api_catalog: [0; t3dd_module::FINGERPRINT_PART_BYTES],
    },
};

/// What the command line asks.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Options {
    /// The folder of the project, where the file is written.
    project: PathBuf,
    /// The path of the file, in the project.
    file: String,
    /// The width and the height of the test pattern, in texels.
    size: Extent,
    /// The bound of each wait, in milliseconds.
    wait_ms: u64,
    /// How many times a lease refused because every background region is busy is asked again.
    lease_attempts: u32,
    /// The sleep between two looks of a wait, in milliseconds.
    look_pause_ms: u64,
    /// Past this, in milliseconds, a preparation is said slow in the journal.
    prepare_warn_ms: u64,
    /// The backend the module `gpu` opens its device on.
    backend: BackendChoice,
    /// What the window shows, when one is asked.
    window: Option<WindowRun>,
}

/// What `--window` asks: how long the window shows the test pattern, and when it is made small
/// and shown again, in milliseconds since it was first shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct WindowRun {
    /// How long the window is shown.
    shown_ms: u64,
    /// When the window is made small, if it is; it is shown again `minimized_ms` later.
    minimize_at_ms: Option<u64>,
    /// How long it stays small.
    minimized_ms: u64,
    /// The rate asked of the display link when the screen of the window gives none, in hertz.
    fallback_rate_hz: u32,
}

/// Setting default (p2_image_d_essai.minimized_ms): how long a window made small stays small,
/// in milliseconds.
pub const DEFAULT_MINIMIZED_MS: u64 = 1_000;

/// Setting default (p2_image_d_essai.fallback_rate_hz): the rate asked of the display link when
/// the screen of the window gives none, in hertz: the rate of most screens.
pub const DEFAULT_FALLBACK_RATE_HZ: u32 = 60;

/// Fixed (format): what `--help` says.
const USAGE: &str = "p2-image-d-essai: writes the test pattern of the engine to a PNG file, \
without a window, on the reference backend or on Metal; or, under Metal, shows it in a window.\n\
options:\n  --project <dir>   the folder of the project (default: p2-image-d-essai-capture-<your \
name on the system> in the temporary folder of the system, p2-image-d-essai-capture without a \
name it can use; each launch writes over it)\n  \
--file <path>     the path of the file in the project (default: captures/test-pattern.png)\n  \
--size <w>x<h>    the size of the test pattern, in texels (default: 256x256)\n  \
--wait-ms <ms>    the bound of each wait, at most the default of gpu.wait.max_ms (default: 5000)\n  \
--lease-attempts <n>     how many times a background region all busy is asked again, at least 1 \
(default: 8)\n  \
--look-pause-ms <ms>     the sleep between two looks of a wait, at least 1 (default: 1)\n  \
--prepare-warn-ms <ms>   past this, a preparation is said slow in the journal (default: 100)\n  \
--backend <name>  reference or metal (default: reference)\n  \
--window <ms>     under Metal, shows the test pattern in a window for that long instead of \
writing it; the size is the window's, --size its size in pixels\n  \
--minimize-at-ms <ms>    with --window, makes the window small at that time, then shows it \
again\n  \
--minimized-ms <ms>      with --minimize-at-ms, how long it stays small (default: 1000)\n  \
--fallback-rate-hz <hz>  with --window, the rate asked of the display link when the screen \
gives none, at least 1 (default: 60)";

/// The folder of the project when `--project` is not given: the one of the person who launches
/// the example, as the system names them.
fn default_project() -> PathBuf {
    let person = PERSON_VARIABLES
        .iter()
        .find_map(|variable| std::env::var(variable).ok().filter(|name| !name.is_empty()));
    project_of(person.as_deref())
}

/// The folder of the project of `person`, in the temporary folder of the system: the default
/// name followed by theirs, or the default name alone when theirs is missing or would not be one
/// name of a folder.
fn project_of(person: Option<&str>) -> PathBuf {
    let folder = match person {
        Some(name)
            if !name.is_empty()
                && name.chars().all(|letter| {
                    letter.is_alphanumeric() || matches!(letter, '-' | '_' | '.')
                }) =>
        {
            format!("{DEFAULT_PROJECT}-{name}")
        }
        _ => DEFAULT_PROJECT.to_owned(),
    };
    std::env::temp_dir().join(folder)
}

/// `value`, the number `option` takes, read.
fn number_of<T: core::str::FromStr>(option: &str, value: &str) -> Result<T, String> {
    value
        .parse()
        .map_err(|_| format!("{option} takes a number, not {value}"))
}

impl Options {
    /// The options `arguments` give; `None` for `--help`.
    fn parse(arguments: impl IntoIterator<Item = String>) -> Result<Option<Self>, String> {
        let mut options = Self {
            project: default_project(),
            file: DEFAULT_FILE.to_owned(),
            size: DEFAULT_SIZE,
            wait_ms: DEFAULT_WAIT_MS,
            lease_attempts: DEFAULT_LEASE_ATTEMPTS,
            look_pause_ms: DEFAULT_LOOK_PAUSE_MS,
            prepare_warn_ms: DEFAULT_PREPARE_WARN_MS,
            backend: BackendChoice::Reference,
            window: None,
        };
        let mut shown_ms = None;
        let mut minimize_at_ms = None;
        let mut minimized_ms = None;
        let mut fallback_rate_hz = None;
        let mut arguments = arguments.into_iter();
        while let Some(option) = arguments.next() {
            if option == "--help" {
                return Ok(None);
            }
            let value = arguments
                .next()
                .ok_or_else(|| format!("{option} takes a value"))?;
            match option.as_str() {
                "--project" => options.project = PathBuf::from(value),
                "--file" => options.file = value,
                "--size" => options.size = size_of(&value)?,
                "--wait-ms" => options.wait_ms = number_of(&option, &value)?,
                "--lease-attempts" => options.lease_attempts = number_of(&option, &value)?,
                "--look-pause-ms" => options.look_pause_ms = number_of(&option, &value)?,
                "--prepare-warn-ms" => options.prepare_warn_ms = number_of(&option, &value)?,
                "--backend" => {
                    options.backend = match value.as_str() {
                        "reference" => BackendChoice::Reference,
                        "metal" => BackendChoice::Metal,
                        _ => {
                            return Err(format!("--backend takes reference or metal, not {value}"));
                        }
                    }
                }
                "--window" => shown_ms = Some(number_of(&option, &value)?),
                "--minimize-at-ms" => minimize_at_ms = Some(number_of(&option, &value)?),
                "--minimized-ms" => minimized_ms = Some(number_of(&option, &value)?),
                "--fallback-rate-hz" => fallback_rate_hz = Some(number_of(&option, &value)?),
                _ => return Err(format!("unknown option {option}")),
            }
        }
        match shown_ms {
            Some(shown_ms) if options.backend == BackendChoice::Metal => {
                options.window = Some(WindowRun {
                    shown_ms,
                    minimize_at_ms,
                    minimized_ms: minimized_ms.unwrap_or(DEFAULT_MINIMIZED_MS),
                    fallback_rate_hz: fallback_rate_hz.unwrap_or(DEFAULT_FALLBACK_RATE_HZ),
                });
            }
            Some(_) => return Err("--window takes --backend metal: a window shows Metal's".into()),
            None if minimize_at_ms.is_some() => {
                return Err("--minimize-at-ms takes --window".into());
            }
            None if minimized_ms.is_some() => {
                return Err("--minimized-ms takes --window".into());
            }
            None if fallback_rate_hz.is_some() => {
                return Err("--fallback-rate-hz takes --window".into());
            }
            None => {}
        }
        if fallback_rate_hz == Some(0) {
            return Err("--fallback-rate-hz takes at least 1: a link asks a rate".into());
        }
        if minimized_ms.is_some() && minimize_at_ms.is_none() {
            return Err("--minimized-ms takes --minimize-at-ms".into());
        }
        if options.lease_attempts == 0 {
            return Err("--lease-attempts takes at least 1: with none, no region is asked".into());
        }
        if options.look_pause_ms == 0 {
            return Err(
                "--look-pause-ms takes at least 1: with none, a wait turns a core without rest"
                    .into(),
            );
        }
        // The device of the example runs with the default settings: a wait past the default of
        // `gpu.wait.max_ms` would be refused by the device, after the work.
        let most = WatchOptions::default()
            .wait_max_ms()
            .map_err(|error| error.to_string())?;
        if options.wait_ms > u64::from(most) {
            return Err(format!(
                "--wait-ms takes at most {most}, the default of gpu.wait.max_ms, not {}",
                options.wait_ms
            ));
        }
        Ok(Some(options))
    }

    /// The bound of each wait.
    fn wait(&self) -> Duration {
        Duration::from_millis(self.wait_ms)
    }

    /// The sleep between two looks of a wait.
    fn look_pause(&self) -> Duration {
        Duration::from_millis(self.look_pause_ms)
    }
}

/// The size `text` writes, `<width>x<height>`, each at least one texel.
fn size_of(text: &str) -> Result<Extent, String> {
    let refused = || format!("--size takes <width>x<height>, not {text}");
    let (width, height) = text.split_once('x').ok_or_else(refused)?;
    let width: u32 = width.parse().map_err(|_| refused())?;
    let height: u32 = height.parse().map_err(|_| refused())?;
    if width == 0 || height == 0 {
        return Err(refused());
    }
    Ok([width, height])
}

/// Whether a test pattern of `[width, height]` fits a texture whose sides are at most `side`
/// and a background region of `region` bytes, checked before it is made.
fn size_fits([width, height]: Extent, side: u32, region: u64) -> Result<(), String> {
    if width > side || height > side {
        return Err(format!(
            "--size {width}x{height} passes the largest side of a texture of the device, {side}"
        ));
    }
    let bytes = u64::from(width)
        .checked_mul(u64::from(height))
        .and_then(|texels| texels.checked_mul(u64::from(TEXEL_BYTES)));
    if bytes.is_none_or(|bytes| bytes > region) {
        return Err(format!(
            "--size {width}x{height} passes what a background region of the upload ring holds, \
             {region} bytes (gpu.upload.bytes_per_image)"
        ));
    }
    Ok(())
}

/// The texels of the test pattern of `size` in `format`: `bgra8_unorm` has the red and the blue
/// of `rgba8_unorm` in each other's place.
fn test_pattern_in(size: Extent, format: TextureFormat) -> Vec<u8> {
    let mut texels = test_pattern(size);
    if format == TextureFormat::Bgra8Unorm {
        let (whole, _) = texels.as_chunks_mut::<{ TEXEL_BYTES as usize }>();
        for texel in whole {
            texel.swap(RED_AT, BLUE_AT);
        }
    }
    texels
}

/// The texels of the test pattern of `[width, height]`, `rgba8_unorm`, rows tight: red grows to
/// the right, green downwards, blue draws a checker, alpha is whole.
fn test_pattern([width, height]: Extent) -> Vec<u8> {
    let ramp = |at: u32, side: u32| {
        let last = u64::from(side.saturating_sub(1).max(1));
        u8::try_from(u64::from(at) * u64::from(u8::MAX) / last).unwrap_or(u8::MAX)
    };
    (0..height)
        .flat_map(|y| (0..width).map(move |x| (x, y)))
        .flat_map(|(x, y)| {
            let checker = ((x / CHECKER_CELL) + (y / CHECKER_CELL)).is_multiple_of(CHECKER_COLOURS);
            [
                ramp(x, width),
                ramp(y, height),
                if checker { u8::MAX } else { 0 },
                u8::MAX,
            ]
        })
        .collect()
}

/// The part of an image of `[width, height]` the render pass clears: its corner and its size.
fn cleared_part([width, height]: Extent) -> (Corner, Extent) {
    let size = [
        (width / CLEARED_SHARE).max(1),
        (height / CLEARED_SHARE).max(1),
    ];
    let corner = Corner {
        x: (width - size[0]) / CENTRED_MARGINS,
        y: (height - size[1]) / CENTRED_MARGINS,
    };
    (corner, size)
}

/// What the example ran: the answer of `gpu.texture.export`, written in JSON; the most strong
/// references to the device at a service point the example served on its own; whether the device
/// was closed once the host stopped.
#[derive(Debug)]
struct Report {
    exported: String,
    most_owners_at_service: usize,
    closed_after_stop: bool,
}

/// What the boundary of the main track reads: its table of reads, the world of the example
/// holding nothing else a boundary reads.
struct BoundaryWorld {
    reads: BoundaryReads,
}

impl WorldRead for BoundaryWorld {
    fn with_resource(&self, id: TypeId, f: &mut dyn FnMut(&dyn Any)) -> bool {
        if id != TypeId::of::<BoundaryReads>() {
            return false;
        }
        f(&self.reads);
        true
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

impl WorldAccess for BoundaryWorld {
    fn with_resource_mut(&mut self, id: TypeId, f: &mut dyn FnMut(&mut dyn Any)) -> bool {
        if id != TypeId::of::<BoundaryReads>() {
            return false;
        }
        f(&mut self.reads);
        true
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}

/// The host of the modules, its world and the registry of its commands, served by the main
/// thread of the example.
struct Session {
    host: ModuleHost,
    registry: Arc<Registry>,
    world: World,
    /// The main track and what its boundary reads, open for the life of the session: every call
    /// enters by a track, the world of the example playing no step on it.
    track: TrackCommands,
    boundary: BoundaryWorld,
    limits: PlayLimits,
    step_nanos: u64,
    global: GlobalCommands,
    history: HistoryStore,
    source: CallSource,
    tick: u64,
    /// The device of the module, as a tool reaches it: never held across a service point.
    device: Weak<GpuDevice>,
    /// The most strong references to the device at a service point the example served while no
    /// job of a command of its ran: one, the module's, when the example lets its own go first.
    most_owners: usize,
    scheduler: Scheduler,
    /// The sleep between two looks of a wait of the example (`--look-pause-ms`).
    look_pause: Duration,
    /// How many times a lease refused because every background region is busy is asked again
    /// (`--lease-attempts`).
    lease_attempts: u32,
}

/// The scheduler of the example on the topology of this machine, `memory` read of it, told that
/// its host is a tool: a host of an unknown kind is read as one that plays images, whose service
/// workers take the idle class on a processor of more than one level under macOS, and every job
/// the example waits for (the preparation of the module, `gpu.texture.export`) would then wait
/// behind every other program of a loaded machine.
fn start_scheduler(memory: &MachineMemoryFacts) -> Outcome<Scheduler> {
    let config = SchedulerConfig {
        host_kind: Some(HostKind::Tool),
        ..SchedulerConfig::default()
    };
    let line = memory.cache_line_bytes.unwrap_or(CACHE_ALIGNMENT_BYTES);
    let topology = read_topology(line, memory.page_bytes, config.same_level_ratio)?;
    // On the clock the journal keeps: the scheduler, the host of the modules and the registry
    // read one origin.
    Ok(Scheduler::start_on(
        &config,
        &topology,
        Box::new(NativeThreads),
        t3dd_journal::shared_clock(),
    )?)
}

impl Session {
    /// The scheduler on the topology of this machine, the module `gpu` declared, prepared on the
    /// reference backend and installed in a world, the registry of its commands storing its files
    /// in `project`, a file being written made aside in `backup`, and the background regions of
    /// the upload ring opened.
    fn start(options: &Options, backup: PathBuf) -> Outcome<Self> {
        let project = options.project.clone();
        let memory = read_machine_memory_facts(DEFAULT_UNREAD_TOTAL_BYTES);
        let scheduler = start_scheduler(&memory)?;
        let clock = t3dd_journal::shared_clock();
        let declared = ModuleStateSettings::default();
        let values = ModuleHostValues {
            history_records: HISTORY_RECORDS,
            install_budget_fraction: INSTALL_BUDGET_FRACTION,
            prepare_warn: NanoDuration::from_millis(options.prepare_warn_ms),
            // The default of `task.max_dedicated_threads`, which the scheduler of the example
            // runs with.
            max_dedicated_threads: usize::try_from(TaskSettings::MAX_DEDICATED_THREADS_DEFAULT)
                .unwrap_or(usize::MAX),
            switch_requests_per_module: declared.switch_requests_per_module,
            switch_outcomes_kept: NonZeroUsize::new(
                usize::try_from(declared.switch_outcomes_kept).unwrap_or(usize::MAX),
            )
            .unwrap_or(NonZeroUsize::MIN),
            blocked_reasons_kept: usize::try_from(declared.blocked_reasons_kept)
                .unwrap_or(usize::MAX),
        };
        let mut host = ModuleHost::declare(&[&GPU], DIRECTORY, values, clock)?;
        let settings = CommandSettingsValues::with_rules(None, memory.allowed_bytes);
        let facts = HostFacts {
            kind: HostKind::Tool,
            profile: HostProfile::Headless,
            output: ShippedOutput::Development,
            capabilities: Capabilities::GPU,
            caller_may_wait: true,
            session_seed: SessionSeed(SESSION_SEED),
            steps_per_second: STEPS_PER_SECOND,
            project_fingerprint: 0,
        };
        let mut builder = RegistryBuilder::new(DIRECTORY, &settings, facts);
        builder.with_clock(clock);
        let mut types = TypeRegistry::new();
        for (_, declared) in host.declarations() {
            for set in declared.command_sets() {
                builder.add_set(set)?;
            }
            for set in declared.resource_sets() {
                types.declare_resources(set);
            }
        }
        builder.with_storage(Box::new(NativeFiles::new(vec![
            (StorageRoot::Project, project),
            (StorageRoot::Backup, backup),
        ])));
        builder.publish(Box::new(host.board()))?;
        let registry = Arc::new(builder.freeze()?);
        let runner = scheduler.job_runner(Arc::downgrade(&registry));
        if !registry.set_runner(Box::new(runner)) {
            return Err("the runner of the jobs is set once".into());
        }
        let opened = Box::new(GpuSettings {
            backend: options.backend,
            headless: HeadlessChoice::Offscreen,
        });
        let host_facts = FactSet::new().with(
            HOST_PROFILE,
            FactValue::Text(HostProfile::Headless.as_str().into()),
        );
        host.prepare_all(
            &scheduler.job_spawner(),
            &scheduler.task_opener(),
            &|_| true,
            &mut |_| {
                PrepareInputs::new(Arc::clone(&registry), host_facts.clone(), clock)
                    .with_settings(opened.clone())
            },
            &mut |_| {},
        )?;
        host.attach_commands(Arc::clone(&registry));
        let step_nanos = NANOS_PER_SECOND / u64::from(STEPS_PER_SECOND);
        let ecs = EcsRules::with_rules(EcsFacts {
            l1d_bytes: None,
            page_bytes: memory.page_bytes,
            allowed_bytes: memory.allowed_bytes,
            returns_to_system: true,
            memory_budget_bytes: memory.allowed_bytes,
            max_backlog_ticks: MAX_BACKLOG_TICKS,
            step_nanos,
        });
        let world = World::new(&types.freeze()?, &ecs)?;
        let mut source = CallSource::interface(CALLER);
        source.set_grants(Grants::interface().grant_all());
        let steps = NonZeroU32::new(STEPS_PER_SECOND).ok_or("a rate of steps")?;
        let limits = PlayLimits::with_rules(steps);
        let track = registry.open_track(MAIN_TRACK, &limits)?;
        let boundary = BoundaryWorld {
            reads: BoundaryReads::new(&track),
        };
        let global = registry.open_global().ok_or("the state of node S2 opens")?;
        let history = HistoryStore::new(HistoryBounds {
            max_steps: settings.history_max_steps,
            max_bytes: settings.history_max_bytes,
        });
        let mut session = Self {
            host,
            registry,
            world,
            track,
            boundary,
            limits,
            step_nanos,
            global,
            history,
            source,
            tick: 0,
            device: Weak::new(),
            most_owners: 0,
            scheduler,
            look_pause: options.look_pause(),
            lease_attempts: options.lease_attempts,
        };
        // The first service point installs the module; the next opens the background regions.
        session.serve();
        session.device = module_device(&session.world).ok_or("the module gpu opened a device")?;
        session.serve();
        Ok(session)
    }

    /// Serves one point of the host, as the facade does once the graphs of the generation the
    /// modules want are in force; notes the strong references to the device first.
    fn serve(&mut self) {
        self.most_owners = self.most_owners.max(self.device.strong_count());
        self.serve_beside_a_job();
    }

    /// Serves one point while a job of a command of the example may hold the device for its
    /// step, as the jobs do.
    fn serve_beside_a_job(&mut self) {
        let wanted = self.host.board().wanted_generation();
        self.host.graphs_in_force(wanted);
        let mut ctx = ServiceContext {
            track: MAIN_TRACK,
            world: &mut self.world,
            output: None,
        };
        self.host.serve(
            &mut ctx,
            ServeLent {
                settings: None,
                budget: None,
            },
        );
    }

    /// The device, for one step: `None` once it is closed.
    fn device(&self) -> Outcome<Arc<GpuDevice>> {
        Ok(self
            .device
            .upgrade()
            .ok_or("the device of the module gpu is closed")?)
    }

    /// Draws the test pattern of `size` into a texture: a lease of a background region taken,
    /// a service point served between two refusals, the device let go before each; then the
    /// device let go, and a point served, which gives back what was retired and opens the region
    /// again. The texture drawn.
    fn draw(&mut self, size: Extent, format: TextureFormat, wait: Duration) -> Outcome<TextureId> {
        // Refused before the test pattern is made: a side past what a texture of the device
        // takes, or a pattern past what a background region of the upload ring holds, would
        // allocate the pattern, then be refused.
        let (side, region) = {
            let device = self.device()?;
            let side = device.capabilities().profile().limits.max_texture_2d_side;
            (side, device.upload_ring().region_bytes())
        };
        size_fits(size, side, region)?;
        let pattern = test_pattern_in(size, format);
        for _ in 0..self.lease_attempts {
            // The device held for the step alone, let go before the point.
            let drawn = draw_step(&*self.device()?, &pattern, (size, format), wait)?;
            self.serve();
            if let Some(texture) = drawn {
                return Ok(texture);
            }
        }
        Err("every background region stayed busy".into())
    }

    /// One pass of node S2 of the registry on the world: the commands of the global scope run or
    /// their jobs launched, and the ends of the jobs put out.
    fn pass(&mut self) {
        t3dd_command::apply_surface_writes(
            &self.registry,
            BoundaryInput {
                world: &mut self.boundary,
                steps: &mut self.history,
                tick: TickIndex(self.tick),
                opens_step: true,
                track: MAIN_TRACK,
                budget: BoundaryBudget::with_defaults(self.step_nanos),
                play_limits: self.limits,
                commands: &mut self.track,
                hook: None,
            },
        );
        t3dd_command::apply_global_writes(
            &self.registry,
            self.global.input(
                &mut self.world,
                &mut self.history,
                TickIndex(self.tick),
                None,
                None,
            ),
        );
        self.tick += 1;
    }

    /// Calls `name` with `args` through the registry, then plays node S2 and serves points until
    /// its answer is no longer pending, at most `wait`: its answer.
    fn call(&mut self, name: &str, args: &str, wait: Duration) -> Outcome<Envelope> {
        let ticket = self
            .registry
            .call(&mut self.source, CallRequest::json(name, args));
        let invocation = match ticket {
            CallTicket::Ready(envelope) => return Ok(*envelope),
            CallTicket::Queued(invocation) => invocation,
        };
        let deadline = Instant::now() + wait;
        loop {
            self.pass();
            let mut answer = None;
            while let Some(envelope) = self.registry.take_outbound() {
                if envelope.invocation == invocation && envelope.status != Status::Pending {
                    answer = Some(*envelope);
                }
            }
            if let Some(answer) = answer {
                return Ok(answer);
            }
            if Instant::now() >= deadline {
                return Err(format!("{name} did not answer within {wait:?}").into());
            }
            self.serve_beside_a_job();
            std::thread::sleep(self.look_pause);
        }
    }

    /// Gives `texture` back, the device let go after, and serves a point.
    fn destroy(&mut self, texture: TextureId) -> Outcome {
        self.device()?.destroy(DeviceObject::Texture(texture))?;
        self.serve();
        Ok(())
    }

    /// Stops the host, the device let go before, then the scheduler: whether the device was
    /// closed within the closing wait of a device of the default settings.
    fn stop(self) -> bool {
        let Self {
            mut host,
            mut world,
            device,
            scheduler,
            look_pause,
            ..
        } = self;
        let mut ctx = ServiceContext {
            track: MAIN_TRACK,
            world: &mut world,
            output: None,
        };
        host.stop_all(&mut ctx, ChangeCause::HostStop);
        let wait = WatchOptions::default()
            .close_wait_ms()
            .map_or(Duration::ZERO, |ms| Duration::from_millis(u64::from(ms)));
        let deadline = Instant::now() + wait;
        while device.strong_count() > 0 && Instant::now() < deadline {
            std::thread::sleep(look_pause);
        }
        let closed = device.upgrade().is_none();
        scheduler.stop();
        closed
    }
}

/// One step on `device`: a lease of a background region, then two textures of `format`, the test
/// pattern `pattern` of `size` sent and copied into the first, the second cleared in a render pass
/// and copied into the middle of the first; submitted off the image on the main queue with the
/// lease, then waited for at most `wait`. The first texture; `None` when every background region
/// is busy, nothing made.
fn draw_step(
    device: &GpuDevice,
    pattern: &[u8],
    (size, format): (Extent, TextureFormat),
    wait: Duration,
) -> Outcome<Option<TextureId>> {
    let mut leased = match device.begin_background_region() {
        Ok(leased) => leased,
        Err(error @ GpuError::UploadRegionBusy { .. }) => {
            eprintln!("{error}: a service point, then again");
            return Ok(None);
        }
        Err(error) => return Err(error.into()),
    };
    let (corner, part) = cleared_part(size);
    let described = |[width, height]: Extent, usage| -> Outcome<TextureDesc> {
        Ok(TextureDesc {
            width,
            height,
            mips: 1,
            layers: 1,
            samples: 1,
            format,
            usage,
            kind: MemoryKind::Device,
            account: declare_account("example.test_pattern")?,
            name: t3dd_collections::intern("test_pattern")?,
        })
    };
    let image = device.create_texture(
        &described(
            size,
            TextureUsage::COPY_SOURCE.with(TextureUsage::COPY_DESTINATION),
        )?,
        None,
    )?;
    let cleared = device.create_texture(
        &described(
            part,
            TextureUsage::RENDER_TARGET.with(TextureUsage::COPY_SOURCE),
        )?,
        None,
    )?;
    let at = |texture, Corner { x, y }: Corner| TextureRegion {
        texture,
        mip: 0,
        layer: 0,
        x,
        y,
    };
    // The test pattern sent and copied into the image.
    let mut sent = device.begin_copy(&PassHeader {
        pass: UPLOAD_PASS,
        queue: QueueRole::Main,
        region: leased.pass_region(),
        accesses: &[],
    })?;
    let range = sent.upload(pattern.len(), &mut |bytes| {
        // The slice is as long as asked: written whole.
        let _ = bytes.write(0, pattern);
    })?;
    sent.copy_texture(&TextureCopy::BufferToTexture {
        from: BufferTexels {
            range,
            row_bytes: size[0]
                .checked_mul(TEXEL_BYTES)
                .ok_or("a row of the test pattern passes four gigabytes")?,
        },
        to: at(image, Corner::ORIGIN),
        extent: size,
    });
    let sent = sent.finish()?;
    // A part cleared, then copied into the middle of the image.
    let colors = [ColorAttachment {
        target: at(cleared, Corner::ORIGIN),
        load: LoadAction::Clear(CLEAR_COLOUR),
        store: StoreAction::Store,
    }];
    let clear = device
        .begin_render(
            &RenderPassDesc {
                colors: &colors,
                depth: None,
                resumes: false,
                suspends: false,
            },
            &PassHeader {
                pass: CLEAR_PASS,
                queue: QueueRole::Main,
                region: PassRegion::without(),
                accesses: &[],
            },
        )?
        .finish()?;
    let mut copied = device.begin_copy(&PassHeader {
        pass: COPY_PASS,
        queue: QueueRole::Main,
        region: PassRegion::without(),
        accesses: &[],
    })?;
    // The copy waits for the clear of the part and for the copy of the pattern into the image,
    // which it writes over: a backend that runs passes side by side (Metal) orders them so.
    copied.cuts(&[CLEARED_THEN_COPIED, COPIED_THEN_COPIED]);
    copied.copy_texture(&TextureCopy::TextureToTexture {
        from: at(cleared, Corner::ORIGIN),
        to: at(image, corner),
        extent: part,
    });
    let copied = copied.finish()?;
    let point = match device.submit_background(
        QueueRole::Main,
        &[&sent, &clear, &copied],
        &[],
        Some(&mut leased),
    )? {
        BackgroundSubmit::Submitted(point) => point,
        // No other thread submits here: no token is ever held.
        BackgroundSubmit::Queued(_) => return Err("a background submission queued".into()),
    };
    let wait = NanoDuration::from_duration(wait);
    device.wait_until(point, wait)?;
    device.destroy(DeviceObject::Texture(cleared))?;
    Ok(Some(image))
}

/// Runs the example with `options`, a file being written made aside in a folder of the
/// temporary folder of the system, removed at the end.
fn run(options: &Options) -> Outcome<Report> {
    in_backup(|backup| run_in(options, backup))
}

/// What `work` gives, a file being written made aside in a folder of this process in the
/// temporary folder of the system, removed once `work` is done.
fn in_backup<T>(work: impl FnOnce(PathBuf) -> T) -> T {
    let backup = std::env::temp_dir().join(format!("p2-image-d-essai-{}", std::process::id()));
    let done = work(backup.clone());
    // Nothing is left on the machine, whatever the outcome; a folder never made is no failure.
    let _ = std::fs::remove_dir_all(&backup);
    done
}

/// The time between two service points the loop of a window serves: one step of the host.
#[cfg(target_os = "macos")]
fn service_period() -> Duration {
    Duration::from_nanos(NANOS_PER_SECOND / u64::from(STEPS_PER_SECOND))
}

/// Shows the test pattern in a window as `run` says, under Metal: the report of its images.
#[cfg(target_os = "macos")]
fn show_window(options: &Options, run: WindowRun) -> Outcome<String> {
    Ok(in_backup(|backup| window::show(options, run, backup))?.lines())
}

/// A window is shown under Metal only, on the systems of Apple where this example opens one.
#[cfg(not(target_os = "macos"))]
fn show_window(_options: &Options, _run: WindowRun) -> Outcome<String> {
    Err("--window shows Metal's, under macOS".into())
}

/// `text` as the inside of a string of JSON: a quote, a backslash and a control character
/// escaped, so that a path holding them stays one value of the arguments.
fn json_text(text: &str) -> String {
    use core::fmt::Write;

    let mut escaped = String::with_capacity(text.len());
    for each in text.chars() {
        match each {
            '"' | '\\' => {
                escaped.push('\\');
                escaped.push(each);
            }
            control if control.is_control() => {
                // Writing into a `String` never fails.
                let _ = write!(escaped, "\\u{:04x}", u32::from(control));
            }
            other => escaped.push(other),
        }
    }
    escaped
}

/// Runs the example with `options`, a file being written made aside in `backup`.
fn run_in(options: &Options, backup: PathBuf) -> Outcome<Report> {
    let mut session = Session::start(options, backup)?;
    let image = session.draw(options.size, TextureFormat::Rgba8Unorm, options.wait())?;
    let raw = image.raw();
    let args = format!(
        r#"{{"handle":"texture:{}v{}","path":"project:{}"}}"#,
        raw.index(),
        raw.generation(),
        json_text(&options.file)
    );
    let answer = session.call("gpu.texture.export", &args, options.wait())?;
    let exported = answer.to_json(&session.registry);
    session.destroy(image)?;
    let most_owners_at_service = session.most_owners;
    if answer.status != Status::Done {
        session.stop();
        return Err(format!("gpu.texture.export: {exported}").into());
    }
    let closed_after_stop = session.stop();
    Ok(Report {
        exported,
        most_owners_at_service,
        closed_after_stop,
    })
}

fn main() -> ExitCode {
    let options = match Options::parse(std::env::args().skip(1)) {
        Ok(Some(options)) => options,
        Ok(None) => {
            eprintln!("{USAGE}");
            return ExitCode::SUCCESS;
        }
        Err(refused) => {
            eprintln!("{refused}\n{USAGE}");
            return ExitCode::FAILURE;
        }
    };
    if let Some(window) = options.window {
        return match show_window(&options, window) {
            Ok(report) => {
                eprintln!("{report}");
                ExitCode::SUCCESS
            }
            Err(error) => {
                eprintln!("{error}");
                ExitCode::FAILURE
            }
        };
    }
    match run(&options) {
        Ok(report) => {
            println!("{}", report.exported);
            eprintln!(
                "written: {}; the most owners of the device at a service point of the example: \
                 {}; the device closed after the stop: {}",
                options.project.join(&options.file).display(),
                report.most_owners_at_service,
                report.closed_after_stop
            );
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests;
#[cfg(target_os = "macos")]
mod window;
