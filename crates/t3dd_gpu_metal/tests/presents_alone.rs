//! `presents_alone_give_their_reserves_back` on the card (`docs/design/gpu.md` amendment 27 line 3,
//! amendment 30 lines 1 and 5), without the harness: a surface of Metal on a window wants the main
//! thread, so this binary's `main` runs the loop of winit and the test.
//!
//! The module `gpu` installed by a host of the modules on the realization of Metal, its background
//! reservoir at one reserve that never grows (`gpu.pools.background` and
//! `gpu.pools.max_growth_factor` at 1); a surface on a window of winit; presents alone, without an
//! image rendered nor a service asked by the test: the host serves only what the watcher of the
//! layer asks. Each present arms the service of the module on its own value; once the card is at
//! the last value, every reserve is back (`count_background_reserves`: as many free as places),
//! and the service points rose by one at most per present (`count_service_points`).
//!
//! Fault seen failing: the arming of the service by the present taken off (`arm_service_at` not
//! called): no service point comes, the reserve of a present never comes back.
//!
//! Without a screen or an adapter at the floor the test is said ignored, with the reason, and
//! passes. Off the systems of Apple, or without the debug assertions (the barrier of the aids of
//! the tests of the host of the modules), the binary says the test ignored, and passes.

use std::process::ExitCode;

/// How a test ends, from the aids of the tests of `t3dd_platform`, where its test runs.
#[cfg(all(debug_assertions, target_os = "macos"))]
use t3dd_platform::test_support::outcome;

/// How a test ends, the same file included by path, where its test cannot run and those aids do
/// not exist.
#[cfg(not(all(debug_assertions, target_os = "macos")))]
#[expect(
    dead_code,
    reason = "where the test cannot run, it is only said ignored: nothing passes nor is checked"
)]
#[path = "../../t3dd_platform/src/test_support/outcome.rs"]
mod outcome;

/// The runner of the test programs without the harness, shared by them.
#[path = "../../t3dd_platform/tests/common/main_thread_runner.rs"]
mod main_thread_runner;

/// The `main` of a program of one test of a window, shared by such programs.
#[path = "../../t3dd_platform/tests/common/one_test_on_main.rs"]
mod one_test_on_main;

/// The name of the one test of the binary.
const NAME: &str = "presents_alone_give_their_reserves_back";

#[cfg(all(debug_assertions, target_os = "macos"))]
mod apple {
    use core::time::Duration;
    use std::sync::Arc;
    use std::time::Instant;

    use t3dd_base::{FrameIndex, HostKind, HostSet, KnownModule, MonotonicClock, NanoDuration};
    use t3dd_command::test_support::test_registry_builder;
    use t3dd_command::{Capabilities, HostFacts};
    use t3dd_ecs::World;
    use t3dd_ecs::test_support::test_world;
    use t3dd_gpu::test_support::window_surface;
    use t3dd_gpu::{
        AccessMask, FinalStep, GpuDevice, GpuModule, GpuPoolSettings, Layout, MemoryKind,
        OutputLastWrite, StageMask, TextureDesc, TextureFormat, TextureUsage, TimelinePoint,
        module_device,
    };
    use t3dd_module::test_support::{self, PrepareGiven, host_values, present_module, types_of};
    use t3dd_module::{
        ChangeCause, ModuleHost, ModuleState, PresentModule, ServeLent, ServiceContext,
    };
    use t3dd_platform::test_support::outcome::{Outcome, Ran, check};
    use t3dd_platform::test_support::run_once_on_main;
    use t3dd_settings::{FactSet, SettingSetValue};
    use t3dd_tasks::Scheduler;
    use t3dd_topology::test_support::one_level_machine;
    use winit::dpi::PhysicalSize;
    use winit::event_loop::ActiveEventLoop;
    use winit::window::Window;

    use super::NAME;
    /// The module `gpu` on the realization of Metal alone.
    static MODULE: GpuModule = GpuModule::new(&[t3dd_gpu_metal::REALIZATION], None);
    static PRESENT: PresentModule =
        present_module("gpu", &[], HostSet::of(&[HostKind::Editor]), &MODULE);
    /// The directory of the test: no module beyond the one present.
    static DIRECTORY: &[KnownModule] = &[];

    /// Fixed (test): the presents of the test.
    const PRESENTS: u64 = 8;
    /// Fixed (test): the bound of a wait for what must come; only a fault reaches it.
    const WAIT_LIMIT: Duration = Duration::from_secs(10);
    /// Fixed (test): how long an acquisition may wait (Metal bounds it by its layer).
    const WAIT: NanoDuration = NanoDuration(2_000_000_000);
    /// Fixed (test): the threads of their own the host gives its modules.
    const MAX_DEDICATED_THREADS: usize = 8;
    /// Fixed (test): the cores of the machine of the scheduler.
    const CORES: u16 = 8;
    /// Fixed (test): the side of the window, in pixels.
    const SIDE: u32 = 64;
    /// Fixed (test): the format of the images of the layer and of the output.
    const FORMAT: TextureFormat = TextureFormat::Bgra8Unorm;
    /// Fixed (test): the track of the test.
    const TRACK: t3dd_base::TrackId = t3dd_base::TrackId::from_raw(0);
    /// Fixed (test): what the output is left in, which the copy of the surface waits for.
    const COPIED: OutputLastWrite = OutputLastWrite {
        layout: Layout::CopyDestination,
        stages: StageMask::COPY,
        accesses: AccessMask::COPY_WRITE,
    };

    /// One pass of the host on `world`: it serves only the modules that asked their service.
    fn serve(host: &mut ModuleHost, world: &mut World) {
        let wanted = host.board().wanted_generation();
        host.graphs_in_force(wanted);
        host.serve(
            &mut ServiceContext {
                track: TRACK,
                world,
                output: None,
            },
            ServeLent {
                settings: None,
                budget: None,
            },
        );
    }

    /// Passes of the host until `done`, at most `WAIT_LIMIT`; whether it came.
    fn serve_until(
        host: &mut ModuleHost,
        world: &mut World,
        mut done: impl FnMut() -> bool,
    ) -> bool {
        let began = Instant::now();
        while began.elapsed() < WAIT_LIMIT {
            if done() {
                return true;
            }
            serve(host, world);
            std::thread::yield_now();
        }
        done()
    }

    /// The device of the module, held for one step.
    fn held(world: &World) -> Result<Arc<GpuDevice>, String> {
        module_device(world)
            .and_then(|weak| weak.upgrade())
            .ok_or_else(|| "the module opened its device".to_owned())
    }

    /// The test, on the main thread.
    fn run_on_main(event_loop: &ActiveEventLoop) -> Ran {
        let scheduler = Scheduler::start(
            &t3dd_tasks::test_support::test_config(),
            &one_level_machine(CORES),
        )
        .map_err(|error| format!("the scheduler: {error}"))?;
        // The background reservoir at one reserve, which never grows.
        let pools = GpuPoolSettings {
            background: 1,
            max_growth_factor: 1,
            ..GpuPoolSettings::default()
        };
        let settings: Vec<Box<dyn SettingSetValue>> = vec![Box::new(pools)];
        let mut builder = test_registry_builder(
            DIRECTORY,
            HostFacts {
                capabilities: Capabilities::GPU,
                ..HostFacts::for_tests()
            },
        );
        let clock = MonotonicClock::start();
        let mut host = ModuleHost::declare(
            &[&PRESENT],
            DIRECTORY,
            host_values(MAX_DEDICATED_THREADS),
            clock,
        )
        .map_err(|error| format!("the host: {error}"))?;
        for (_, declared) in host.declarations() {
            for set in declared.command_sets() {
                builder
                    .add_set(set)
                    .map_err(|error| format!("the commands of the module: {error}"))?;
            }
        }
        let commands = Arc::new(
            builder
                .freeze()
                .map_err(|error| format!("the commands: {error}"))?,
        );
        let facts = FactSet::new();
        let given = PrepareGiven {
            facts: &facts,
            settings: &settings,
            clock,
        };
        test_support::prepare(&mut host, &scheduler, &commands, &given, &|_| true)
            .map_err(|error| format!("the preparation: {error}"))?;
        let mut world =
            test_world(types_of(&host)).map_err(|error| format!("the world: {error}"))?;
        serve(&mut host, &mut world);
        if host.board().state_of("gpu")
            == Some(ModuleState::Blocked {
                capability: "gpu.adapter",
            })
        {
            return Ok(Outcome::Skipped(
                "no adapter of this machine meets the floor",
            ));
        }
        // A machine without a screen skips the test, as one without an adapter does; a window
        // refused on a screen is a failure, said.
        if event_loop.available_monitors().next().is_none() {
            return Ok(Outcome::Skipped("no screen on this machine"));
        }
        let window = event_loop
            .create_window(
                Window::default_attributes()
                    .with_title(NAME)
                    .with_inner_size(PhysicalSize::new(SIDE, SIDE)),
            )
            .map_err(|error| format!("a window: {error}"))?;
        let window = Arc::new(window);
        let size = window.inner_size();
        let extent = [size.width, size.height];
        let device = held(&world)?;
        let name =
            t3dd_collections::intern("presents.alone").map_err(|error| format!("{error:?}"))?;
        let mut surface =
            window_surface(&device, Arc::<Window>::clone(&window), name, extent, FORMAT)
                .map_err(|error| format!("the surface: {error:?}"))?;
        let output = device
            .create_texture(
                &TextureDesc {
                    width: extent[0],
                    height: extent[1],
                    mips: 1,
                    layers: 1,
                    samples: 1,
                    format: FORMAT,
                    usage: TextureUsage::COPY_SOURCE.with(TextureUsage::COPY_DESTINATION),
                    kind: MemoryKind::Device,
                    account: t3dd_alloc::declare_account("test.presents_alone")
                        .map_err(|error| format!("{error}"))?,
                    name,
                },
                None,
            )
            .map_err(|error| format!("the output: {error:?}"))?;
        let before = device.count_service_points();
        drop(device);
        // The device reached through a weak reference that keeps nothing alive, upgraded for one
        // look at a time, as a tool reaches it.
        let weak = module_device(&world).ok_or("the device of the module")?;
        let mut last = None;
        for frame in 0..PRESENTS {
            let device = held(&world)?;
            // A layer that gives no first image within the wait (a window never shown: a screen
            // locked) skips the test: nothing of the reserves is read yet. Once it gave one, an
            // image refused is a failure.
            let Some(image) = surface
                .acquire(&device, WAIT)
                .map_err(|error| format!("an acquisition: {error:?}"))?
            else {
                if frame == 0 {
                    return Ok(Outcome::Skipped(
                        "the layer gave no image: the window is not shown",
                    ));
                }
                return Err(format!("an image of the layer, at the present {frame}"));
            };
            let ticket = surface
                .present(
                    &device,
                    FrameIndex(frame),
                    output,
                    image,
                    FinalStep::Copy { last_write: COPIED },
                    None,
                )
                .map_err(|error| format!("the present {frame}: {error:?}"))?;
            last = Some(ticket.point);
            drop(device);
            // The card at its value, the service the watcher asks played by the host alone.
            let point = ticket.point;
            let reached = serve_until(&mut host, &mut world, || {
                weak.upgrade().is_some_and(|device| device.reached(point))
            });
            check(reached, || format!("the card reaches the present {frame}"))?;
        }
        let last: TimelinePoint = last.ok_or("a present")?;
        // At rest, the card at the last value: every reserve comes back at the service points the
        // watcher asks.
        let back = serve_until(&mut host, &mut world, || {
            weak.upgrade().is_some_and(|device| {
                let count = device.count_background_reserves();
                device.reached(last) && count.free == count.places
            })
        });
        let device = held(&world)?;
        let count = device.count_background_reserves();
        check(back, || {
            format!("every reserve back once the card is at the last value: {count:?}")
        })?;
        let points = device.count_service_points() - before;
        check(points <= PRESENTS, || {
            format!("{points} service points for {PRESENTS} presents")
        })?;
        let _ = device.destroy(t3dd_gpu::DeviceObject::Texture(output));
        drop(device);
        drop(surface);
        drop(window);
        host.stop_all(
            &mut ServiceContext {
                track: TRACK,
                world: &mut world,
                output: None,
            },
            ChangeCause::HostStop,
        );
        drop(scheduler);
        Ok(Outcome::Passed)
    }

    /// Runs the test.
    pub(crate) fn run() -> Ran {
        run_once_on_main(false, run_on_main)
    }
}

/// Runs the one test of the binary on the main thread; the code of the process.
fn main() -> ExitCode {
    one_test_on_main::run_one_test_on_main(NAME, RAN)
}

/// The body of the test, through the harness of a test of a window.
#[cfg(all(debug_assertions, target_os = "macos"))]
const RAN: Option<fn() -> outcome::Ran> = Some(apple::run);

/// None where the test cannot run: it is said ignored, with the reason.
#[cfg(not(all(debug_assertions, target_os = "macos")))]
const RAN: Option<fn() -> outcome::Ran> = None;
