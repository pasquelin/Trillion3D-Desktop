//! `presents_alone_give_their_reserves_back` on the card (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 3,
//! `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` lines 1 and 5), without the harness: a surface of Metal on a window wants the main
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

/// The `main` of a program of one test of a window, shared by such programs.
#[macro_use]
#[path = "../../t3dd_platform/tests/common/one_test_on_main.rs"]
mod one_test_on_main;

/// The name of the one test of the binary.
const NAME: &str = "presents_alone_give_their_reserves_back";

/// The host of the module `gpu` shared with `tests/readiness.rs`.
#[cfg(all(debug_assertions, target_os = "macos"))]
mod present_host;
// The realization the shared host installs.
#[cfg(all(debug_assertions, target_os = "macos"))]
use t3dd_gpu_metal::REALIZATION;

#[cfg(all(debug_assertions, target_os = "macos"))]
mod apple {
    use core::time::Duration;
    use std::sync::Arc;

    use t3dd_base::FrameIndex;
    use t3dd_base::test_support::TEST_WAIT_LIMIT;
    use t3dd_ecs::World;
    use t3dd_gpu::conformance::NO_ADAPTER_AT_THE_FLOOR;
    use t3dd_gpu::test_support::window_surface;
    use t3dd_gpu::{
        FinalStep, GpuDevice, GpuPoolSettings, OutputLastWrite, TextureDesc, TextureFormat,
        TextureUsage, TimelinePoint, module_device,
    };
    use t3dd_module::{ChangeCause, ModuleHost, ModuleState, ServeLent, ServiceContext};
    use t3dd_platform::test_support::outcome::Ran;
    use t3dd_platform::test_support::run_once_on_main;
    use t3dd_platform::test_support::skipped_without_screen;
    use t3dd_settings::SettingSetValue;
    use t3dd_tasks::Scheduler;
    use t3dd_topology::test_support::one_level_machine;
    use winit::dpi::PhysicalSize;
    use winit::event_loop::ActiveEventLoop;
    use winit::window::Window;

    use super::NAME;
    use super::present_host::prepared_present_host;
    /// Fixed (test): the presents of the test.
    const PRESENTS: u64 = 8;
    /// Fixed (test): the side of the window, in pixels.
    const SIDE: u32 = 64;
    /// Fixed (test): the format of the images of the layer and of the output.
    const FORMAT: TextureFormat = TextureFormat::Bgra8Unorm;

    /// One pass of the host on `world`: it serves only the modules that asked their service.
    fn serve(host: &mut ModuleHost, world: &mut World) {
        let wanted = host.board().wanted_generation();
        host.graphs_in_force(wanted);
        host.serve(
            &mut ServiceContext::main(world),
            ServeLent {
                settings: None,
                budget: None,
            },
        );
    }

    /// Passes of the host until `done`, at most `TEST_WAIT_LIMIT`; whether it came.
    fn serve_until(
        host: &mut ModuleHost,
        world: &mut World,
        mut done: impl FnMut() -> bool,
    ) -> bool {
        // No pause but a yield of the thread between two looks: each look serves a pass.
        t3dd_base::test_support::until_within(TEST_WAIT_LIMIT, Duration::ZERO, &mut || {
            if done() {
                return true;
            }
            serve(host, world);
            false
        })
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
            &one_level_machine(t3dd_topology::test_support::TEST_CORES),
        )
        .map_err(|error| format!("the scheduler: {error}"))?;
        // The background reservoir at one reserve, which never grows.
        let pools = GpuPoolSettings {
            background: 1,
            max_growth_factor: 1,
            ..GpuPoolSettings::default()
        };
        let settings: Vec<Box<dyn SettingSetValue>> = vec![Box::new(pools)];
        let (mut host, mut world) = prepared_present_host(&scheduler, &settings)?;
        serve(&mut host, &mut world);
        if host.board().state_of("gpu")
            == Some(ModuleState::Blocked {
                capability: "gpu.adapter",
            })
        {
            return Ok(Some(NO_ADAPTER_AT_THE_FLOOR));
        }
        // A machine without a screen skips the test, as one without an adapter does; a window
        // refused on a screen is a failure, said.
        if let Some(no_screen) = skipped_without_screen(event_loop) {
            return Ok(Some(no_screen));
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
                &TextureDesc::one_level(
                    extent,
                    FORMAT,
                    TextureUsage::COPY_SOURCE.with(TextureUsage::COPY_DESTINATION),
                    t3dd_alloc::declare_account("test.presents_alone")
                        .map_err(|error| format!("{error}"))?,
                    name,
                ),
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
                .acquire(&device, t3dd_gpu::test_support::TEST_DEVICE_WAIT)
                .map_err(|error| format!("an acquisition: {error:?}"))?
            else {
                if frame == 0 {
                    return Ok(Some("the layer gave no image: the window is not shown"));
                }
                return Err(format!("an image of the layer, at the present {frame}"));
            };
            let ticket = surface
                .present(
                    &device,
                    FrameIndex(frame),
                    output,
                    image,
                    FinalStep::Copy {
                        last_write: OutputLastWrite::COPY_WRITE,
                    },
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
            if !reached {
                return Err(format!("the card reaches the present {frame}"));
            }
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
        if !back {
            return Err(format!(
                "every reserve back once the card is at the last value: {count:?}"
            ));
        }
        let points = device.count_service_points() - before;
        if points > PRESENTS {
            return Err(format!("{points} service points for {PRESENTS} presents"));
        }
        let _ = device.destroy(t3dd_gpu::DeviceObject::Texture(output));
        drop(device);
        drop(surface);
        drop(window);
        host.stop_all(&mut ServiceContext::main(&mut world), ChangeCause::HostStop);
        drop(scheduler);
        Ok(None)
    }

    /// Runs the test.
    pub(crate) fn run() -> Ran {
        run_once_on_main(false, run_on_main)
    }
}

one_test_on_main!(NAME, all(debug_assertions, target_os = "macos"), apple::run);
