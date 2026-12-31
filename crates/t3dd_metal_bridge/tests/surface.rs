//! The tests of the surface, without the harness (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/033-gpu-suite-essai-ce-qu-il-prouve.md` §12).
//!
//! The calls of the presentation layer need the main thread, and the standard harness runs each
//! test on a thread of its own: this binary's `main` runs on the main thread of the process, and
//! the runner the binaries without the harness share
//! (`t3dd_base/tests/common/main_thread_runner.rs`) has `libtest-mimic` choose, run and report
//! the tests there; each test receives the marker of the main thread. Without an adapter at the
//! floor, a test of a device is said ignored, with the reason, and passes.
//!
//! Nothing is left on the screen: the views are never in a window, so nothing is shown; every
//! view and surface ends with its test; no process is started; every wait has its bound, and the
//! bound is a failure.

/// The names the shared helpers of the tests take from their parent module.
#[cfg(target_os = "macos")]
use t3dd_metal_bridge::{AdapterInfo, ApiPath, FloorVerdict, OpenOptions, PoolSizes, adapters};

/// The helpers the tests of the crate share (`tests/common.rs`).
#[cfg(target_os = "macos")]
mod common;

/// The check of a fact of a test and the reading of the screens, shared by the two programs
/// without the harness (`tests/main_thread_aids.rs`).
#[cfg(target_os = "macos")]
#[macro_use]
mod main_thread_aids;

/// The runner of the test programs without the harness, shared by them, included by path.
#[cfg(target_os = "macos")]
#[path = "../../t3dd_base/tests/common/main_thread_runner.rs"]
mod main_thread_runner;

/// The switch of the tests that open a window, written once in `t3dd_platform`, included by path.
#[cfg(target_os = "macos")]
#[path = "../../t3dd_platform/src/test_support/window_loop.rs"]
mod window_loop;

#[cfg(target_os = "macos")]
mod apple {
    use core::ffi::c_void;
    use core::num::{NonZeroU32, NonZeroUsize};
    use core::ptr::NonNull;
    use core::sync::atomic::{AtomicBool, Ordering};
    use core::time::Duration;
    use std::process::ExitCode;
    use std::sync::Arc;
    use std::time::Instant;

    use objc2::MainThreadOnly;
    use objc2::rc::Retained;
    use objc2::runtime::{AnyClass, AnyObject, NSObject};
    use objc2_app_kit::{
        NSApplication, NSEventMask, NSView, NSViewController, NSWindow, NSWindowOcclusionState,
    };
    use objc2_foundation::{NSDate, NSDefaultRunLoopMode, NSPoint, NSRect, NSRunLoop, NSSize};
    use objc2_quartz_core::{CAEDRMetadata, CAMetalLayer, CATransaction};
    use raw_window_handle::{AppKitWindowHandle, RawWindowHandle, WebWindowHandle, WindowHandle};
    use t3dd_metal_bridge::{
        ApiPath, BackgroundRefusal, BatchKind, BridgeDevice, BridgeError, BridgeSurface,
        ClearColor, CommandPool, Cut, DisplayLinkControl, DisplayLinkDesc, DisplayLinkSink,
        FinalCopy, FrameRateRange, HdrMetadata, LayerDesc, LayerExtent, MainThreadMarker,
        MemoryKind, NativeBatch, NativeQueue, NativeSlot, OpenOptions, OpenedDevice, PassKinds,
        PoolSizes, PresentReserves, PresentedKind, PresentedTime, PresentedTimesMode, SpentBatch,
        SurfaceColorSpace, SurfaceImage, SurfaceTimes, TextureDesc, TextureFormat, TextureUsage,
        create_surface, kept_at_close, main_thread, open, prime_this_thread,
    };

    use super::common::{
        FAULT_DELAY, NO_ADAPTER_AT_THE_FLOOR, allocations, floor_adapter, options, paths,
    };
    use super::main_thread_aids::{
        NO_SCREEN, a_child_ends_with_its_parent, refused, sees_no_screen,
    };
    use super::main_thread_runner::outcome::Ran;
    use super::main_thread_runner::{self, Test};
    use super::window_loop::{WINDOW_LOOP_NOT_ASKED, window_loop_tests_asked};

    /// The slice of time the main run loop runs for, between two looks at a condition.
    const RUN_SLICE: f64 = 0.01;

    /// Fixed (test): how long a link paused is watched to give nothing: many periods of a display.
    const STILL: Duration = Duration::from_millis(100);

    /// The side of the views and of the images of the tests, in points and in pixels.
    const SIDE: f64 = 64.0;

    /// The side of the images of the tests, in pixels.
    const PIXELS: u32 = 64;

    /// The rounds an allocation test counts, once primed.
    const ROUNDS: usize = 16;

    /// The batches of a submission that a batch which presents cuts: one before it, itself, one
    /// after it.
    const CUT_SUBMISSION: usize = 3;

    /// A description of a layer on the path of the copy.
    const COPY_LAYER: LayerDesc = LayerDesc {
        format: TextureFormat::Bgra8Unorm,
        final_copy: FinalCopy::Copy,
        extended_range: false,
        color_space: SurfaceColorSpace::Srgb,
        opaque: true,
        images: None,
        display_sync: true,
    };

    /// The times of the surfaces of the tests: a history of four places, the images presented
    /// kept until their time.
    const TIMES: SurfaceTimes = SurfaceTimes {
        history_images: match NonZeroUsize::new(4) {
            Some(places) => places,
            None => NonZeroUsize::MIN,
        },
        mode: PresentedTimesMode::Keep,
    };

    /// The size of the images of the tests.
    const EXTENT: LayerExtent = LayerExtent {
        width: PIXELS,
        height: PIXELS,
    };

    /// A larger size of the images, after a change of the layer.
    const LARGER: LayerExtent = LayerExtent {
        width: PIXELS * 2,
        height: PIXELS * 2,
    };

    /// A description of a layer of another format.
    const WIDE_LAYER: LayerDesc = LayerDesc {
        format: TextureFormat::Rgba16Float,
        ..COPY_LAYER
    };

    /// The two numbers of images a layer takes, the low one and the high one.
    const TWO_IMAGES: u32 = 2;
    const THREE_IMAGES: u32 = 3;

    /// The reservoirs of a device of the test of the reserves of presentation: one spare pool and
    /// one background pool per queue, no growth, at most five pools per queue, so that the places
    /// of the reserves of a queue are P = 5 − (1 + 1) × 1 = [`RESERVE_PLACES`].
    const RESERVE_POOLS: PoolSizes = PoolSizes {
        spare: NonZeroUsize::MIN,
        background: NonZeroUsize::MIN,
        max_growth_factor: NonZeroUsize::MIN,
        max_per_queue: match NonZeroUsize::new(5) {
            Some(bound) => bound,
            None => NonZeroUsize::MIN,
        },
    };

    /// The places of the reserves of a queue of a device opened with [`RESERVE_POOLS`].
    const RESERVE_PLACES: usize = 3;

    /// Numbers of images a layer does not take, on each side of those it takes.
    const REFUSED_IMAGES: [u32; 2] = [1, 4];

    /// Metadata of HDR10 with right values: no light at the least, a thousand nits at the most, an
    /// output scale of a hundred.
    const RIGHT_HDR10: HdrMetadata = HdrMetadata::Hdr10 {
        min_nits: 0.0,
        max_nits: 1000.0,
        optical_output_scale: 100.0,
        max_content_nits: None,
        max_frame_average_nits: None,
    };

    /// A time already past in the clock of Core Animation: its start.
    const PAST: f64 = 0.0;

    /// A time of the clock of Core Animation a presentation at a time is aimed at: the bound of a
    /// failure ahead of now, so that it is never past while the test runs, however loaded the
    /// machine; the tests that aim at it wait for the GPU, never for the screen.
    fn ahead() -> f64 {
        objc2_quartz_core::CACurrentMediaTime() + FAULT_DELAY.as_secs_f64()
    }

    /// The color the output image is cleared to.
    const CLEAR: ClearColor = [0.0, 0.5, 1.0, 1.0];

    /// A display link of the tests: two images in flight, any rate.
    const LINK: DisplayLinkDesc = DisplayLinkDesc {
        latency_frames: 2,
        rate: FrameRateRange {
            minimum_hz: 1.0,
            maximum_hz: 120.0,
            preferred_hz: None,
        },
    };

    /// The body of a test of this binary: it receives the marker of the main thread.
    type Body = fn(MainThreadMarker) -> Ran;

    /// Every test of the binary.
    const TESTS: [Test<Body>; 63] = [
        Test {
            name: "a_child_run_again_ends_with_its_parent",
            allocation: false,
            body: a_child_run_again_ends_with_its_parent,
        },
        Test {
            name: "a_default_of_the_system_is_refused_without_own_flags",
            allocation: false,
            body: a_default_of_the_system_is_refused_without_own_flags,
        },
        Test {
            name: "a_submission_that_presents_reaches_its_value",
            allocation: false,
            body: a_submission_that_presents_reaches_its_value,
        },
        Test {
            name: "apple_layer_calls_need_the_main_thread",
            allocation: false,
            body: apple_layer_calls_need_the_main_thread,
        },
        Test {
            name: "window_handle_of_another_kind_is_refused",
            allocation: false,
            body: window_handle_of_another_kind_is_refused,
        },
        Test {
            name: "metal_child_view_hosts_the_layer",
            allocation: false,
            body: metal_child_view_hosts_the_layer,
        },
        Test {
            name: "child_view_passes_events_to_its_parent",
            allocation: false,
            body: child_view_passes_events_to_its_parent,
        },
        Test {
            name: "child_view_stays_under_existing_subviews",
            allocation: false,
            body: child_view_stays_under_existing_subviews,
        },
        Test {
            name: "raised_surface_goes_above_the_others",
            allocation: false,
            body: raised_surface_goes_above_the_others,
        },
        Test {
            name: "unpresented_image_is_held_and_reused",
            allocation: false,
            body: unpresented_image_is_held_and_reused,
        },
        Test {
            name: "image_of_a_resized_layer_is_presented",
            allocation: false,
            body: image_of_a_resized_layer_is_presented,
        },
        Test {
            name: "image_of_a_reformatted_layer_is_presented",
            allocation: false,
            body: image_of_a_reformatted_layer_is_presented,
        },
        Test {
            name: "late_present_thread_takes_the_newest_link_update",
            allocation: false,
            body: late_present_thread_takes_the_newest_link_update,
        },
        Test {
            name: "an_image_is_shown_while_a_transaction_is_open",
            allocation: false,
            body: an_image_is_shown_while_a_transaction_is_open,
        },
        Test {
            name: "presented_times_read_once_per_turn",
            allocation: false,
            body: presented_times_read_once_per_turn,
        },
        Test {
            name: "times_are_handed_once",
            allocation: false,
            body: times_are_handed_once,
        },
        Test {
            name: "a_layer_gives_its_images_while_its_link_lives",
            allocation: false,
            body: a_layer_gives_its_images_while_its_link_lives,
        },
        Test {
            name: "dropped_surface_pauses_its_link_in_its_target",
            allocation: false,
            body: dropped_surface_pauses_its_link_in_its_target,
        },
        Test {
            name: "an_image_held_takes_the_newest_update",
            allocation: false,
            body: an_image_held_takes_the_newest_update,
        },
        Test {
            name: "a_link_made_anew_gives_its_updates_again",
            allocation: false,
            body: a_link_made_anew_gives_its_updates_again,
        },
        Test {
            name: "replaced_link_updates_never_starve_the_layer",
            allocation: false,
            body: replaced_link_updates_never_starve_the_layer,
        },
        Test {
            name: "layer_resize_closes_its_transaction",
            allocation: false,
            body: layer_resize_closes_its_transaction,
        },
        Test {
            name: "a_layer_never_presents_in_a_transaction",
            allocation: false,
            body: a_layer_never_presents_in_a_transaction,
        },
        Test {
            name: "layer_scale_follows_its_pixels",
            allocation: false,
            body: layer_scale_follows_its_pixels,
        },
        Test {
            name: "color_space_change_clears_hdr_metadata",
            allocation: false,
            body: color_space_change_clears_hdr_metadata,
        },
        Test {
            name: "layer_settings_off_the_main_thread_close_their_transaction",
            allocation: false,
            body: layer_settings_off_the_main_thread_close_their_transaction,
        },
        Test {
            name: "layer_takes_its_color_space",
            allocation: false,
            body: layer_takes_its_color_space,
        },
        Test {
            name: "a_layer_says_the_opacity_it_was_given",
            allocation: false,
            body: a_layer_says_the_opacity_it_was_given,
        },
        Test {
            name: "layer_images_are_set_at_creation",
            allocation: false,
            body: layer_images_are_set_at_creation,
        },
        Test {
            name: "layer_images_lower_and_rise_at_configure",
            allocation: false,
            body: layer_images_lower_and_rise_at_configure,
        },
        Test {
            name: "configure_makes_no_new_chain",
            allocation: false,
            body: configure_makes_no_new_chain,
        },
        Test {
            name: "display_sync_off_is_immediate_on_macos",
            allocation: false,
            body: display_sync_off_is_immediate_on_macos,
        },
        Test {
            name: "present_output_follows_the_layer_path",
            allocation: false,
            body: present_output_follows_the_layer_path,
        },
        Test {
            name: "compose_presents_the_drawn_image_without_a_copy",
            allocation: false,
            body: compose_presents_the_drawn_image_without_a_copy,
        },
        Test {
            name: "the_layer_holds_the_image_presented_byte_for_byte",
            allocation: false,
            body: the_layer_holds_the_image_presented_byte_for_byte,
        },
        Test {
            name: "a_texture_that_comes_back_is_not_inscribed_again",
            allocation: false,
            body: a_texture_that_comes_back_is_not_inscribed_again,
        },
        Test {
            name: "an_acquired_texture_leaves_the_table_after_its_last_submission",
            allocation: false,
            body: an_acquired_texture_leaves_the_table_after_its_last_submission,
        },
        Test {
            name: "an_image_taken_before_a_lowering_keeps_its_place",
            allocation: false,
            body: an_image_taken_before_a_lowering_keeps_its_place,
        },
        Test {
            name: "a_raised_number_retires_nothing",
            allocation: false,
            body: a_raised_number_retires_nothing,
        },
        Test {
            name: "a_held_return_does_not_close_the_turn",
            allocation: false,
            body: a_held_return_does_not_close_the_turn,
        },
        Test {
            name: "a_held_image_keeps_its_place_at_the_end_of_a_turn",
            allocation: false,
            body: a_held_image_keeps_its_place_at_the_end_of_a_turn,
        },
        Test {
            name: "an_image_whose_place_was_retired_is_refused",
            allocation: false,
            body: an_image_whose_place_was_retired_is_refused,
        },
        Test {
            name: "a_place_in_excess_is_given_back_after_a_turn",
            allocation: false,
            body: a_place_in_excess_is_given_back_after_a_turn,
        },
        Test {
            name: "an_image_taken_on_copy_is_refused_on_compose",
            allocation: false,
            body: an_image_taken_on_copy_is_refused_on_compose,
        },
        Test {
            name: "no_inscription_once_the_device_is_gone",
            allocation: false,
            body: no_inscription_once_the_device_is_gone,
        },
        Test {
            name: "a_stale_slot_of_a_layer_texture_is_stale",
            allocation: false,
            body: a_stale_slot_of_a_layer_texture_is_stale,
        },
        Test {
            name: "present_reserves_come_and_go_with_the_surface",
            allocation: false,
            body: present_reserves_come_and_go_with_the_surface,
        },
        Test {
            name: "presented_image_is_kept_until_its_time",
            allocation: false,
            body: presented_image_is_kept_until_its_time,
        },
        Test {
            name: "no_link_while_a_presentation_at_a_time_waits",
            allocation: false,
            body: no_link_while_a_presentation_at_a_time_waits,
        },
        Test {
            name: "display_link_control_refuses_values_out_of_bounds",
            allocation: false,
            body: display_link_control_refuses_values_out_of_bounds,
        },
        Test {
            name: "display_link_control_ends_with_its_surface",
            allocation: false,
            body: display_link_control_ends_with_its_surface,
        },
        Test {
            name: "display_link_control_survives_recreate",
            allocation: false,
            body: display_link_control_survives_recreate,
        },
        Test {
            name: "surface_dropped_off_main_thread_is_swept",
            allocation: false,
            body: surface_dropped_off_main_thread_is_swept,
        },
        Test {
            name: "surface_dropped_off_main_thread_ends_without_a_later_call",
            allocation: false,
            body: surface_dropped_off_main_thread_ends_without_a_later_call,
        },
        Test {
            name: "surface_outlives_its_device_without_waiting",
            allocation: false,
            body: surface_outlives_its_device_without_waiting,
        },
        Test {
            name: "display_link_wakes_the_present_thread",
            allocation: false,
            body: display_link_wakes_the_present_thread,
        },
        Test {
            name: "past_target_time_presents_at_once_and_is_counted",
            allocation: false,
            body: past_target_time_presents_at_once_and_is_counted,
        },
        Test {
            name: "display_link_image_is_never_presented_at_a_time",
            allocation: false,
            body: display_link_image_is_never_presented_at_a_time,
        },
        Test {
            name: "letting_go_held_images_keeps_the_link_and_the_chain",
            allocation: false,
            body: letting_go_held_images_keeps_the_link_and_the_chain,
        },
        Test {
            name: "acquire_allocates_nothing",
            allocation: true,
            body: acquire_allocates_nothing,
        },
        Test {
            name: "let_go_held_allocates_nothing",
            allocation: true,
            body: let_go_held_allocates_nothing,
        },
        Test {
            name: "display_link_delegate_allocates_nothing",
            allocation: true,
            body: display_link_delegate_allocates_nothing,
        },
        Test {
            name: "layer_texture_inscription_allocates_nothing",
            allocation: true,
            body: layer_texture_inscription_allocates_nothing,
        },
    ];

    /// Runs the tests the arguments choose, each with the marker of the main thread; the code of
    /// the process.
    pub(crate) fn run() -> ExitCode {
        let (arguments, []) = main_thread_runner::arguments(std::env::args(), []);
        main_thread_runner::run(&arguments, &TESTS, |body| match MainThreadMarker::new() {
            Some(main) => body(main),
            None => Err("the tests of the surface run on the main thread".to_owned()),
        })
    }

    /// The value, or the failure of the test with what came instead.
    fn must<T, E: core::fmt::Debug>(made: Result<T, E>, what: &str) -> Result<T, String> {
        made.map_err(|error| format!("{what}: {error:?}"))
    }

    /// The value, or the failure of the test.
    fn some<T>(value: Option<T>, what: &str) -> Result<T, String> {
        value.ok_or_else(|| what.to_owned())
    }

    /// The times `surface` hands now, taken: handed once, they are not handed again.
    fn taken(surface: &mut BridgeSurface) -> Vec<PresentedTime> {
        let mut times = Vec::new();
        surface.take_presented_times(&mut |time| times.push(time));
        times
    }

    /// One reserve of presentation on the first queue of `device`: what every surface of the tests
    /// brings, far below the places of the reserves of a device of the tests.
    fn one_reserve(device: &BridgeDevice) -> Result<PresentReserves, String> {
        reserves_on(device, 0, 1)
    }

    /// `count` reserves of presentation on the queue `index` of `device`.
    fn reserves_on(
        device: &BridgeDevice,
        index: usize,
        count: u32,
    ) -> Result<PresentReserves, String> {
        Ok(PresentReserves {
            queue: must(device.queue(index), "the queue")?,
            count: some(NonZeroU32::new(count), "a number of reserves")?,
        })
    }

    /// `count` as a number of images of a layer, or the failure of the test.
    fn image_count(count: u32) -> Result<NonZeroU32, String> {
        some(NonZeroU32::new(count), "a number of images")
    }

    /// A failure of a test, with the fixed text `what`, unless the actions of the calling thread
    /// are on: no transaction that took them off stays open.
    fn transaction_closed(what: &str) -> Result<(), String> {
        check!(!CATransaction::disableActions(), "{}", what)
    }

    /// The reason a test of the metadata of extended range is skipped on a system without them.
    const NO_METADATA: &str = "no metadata of extended range on this system";

    /// A device of the path `api`, or `None` without an adapter at the floor that takes it.
    fn device(api: ApiPath) -> Result<Option<OpenedDevice>, String> {
        device_with(api, &options(api))
    }

    /// As [`device`], opened with `options`.
    fn device_with(api: ApiPath, options: &OpenOptions) -> Result<Option<OpenedDevice>, String> {
        let Some((adapter, _)) = paths().into_iter().find(|&(_, path)| path == api) else {
            return Ok(None);
        };
        must(open(adapter, options), "the device opens").map(Some)
    }

    /// Runs `body` on each path of Metal: each path says how it ended, by its name, on a line of its
    /// own of the error output, as the runner says a test (`ok`, or `ignored` with the reason, a
    /// path the adapter does not take included); a failure on one fails the test, with the path's
    /// name.
    fn each_path(main: MainThreadMarker, body: fn(MainThreadMarker, ApiPath) -> Ran) -> Ran {
        let Some(adapter) = floor_adapter() else {
            return Ok(Some(NO_ADAPTER_AT_THE_FLOOR));
        };
        for api in [ApiPath::Metal4, ApiPath::Metal3] {
            if api == ApiPath::Metal4 && !adapter.metal4 {
                eprintln!("    {api:?}: ignored, the adapter does not take this path");
                continue;
            }
            match body(main, api) {
                Ok(None) => eprintln!("    {api:?}: ok"),
                Ok(Some(reason)) => eprintln!("    {api:?}: ignored, {reason}"),
                Err(message) => return Err(format!("{api:?}: {message}")),
            }
        }
        Ok(None)
    }

    /// A new `NSView` of the given frame, never in a window. AppKit is linked by `objc2-app-kit`,
    /// as an application's window library links it, before any layer.
    fn new_view(
        main: MainThreadMarker,
        x: f64,
        y: f64,
        width: f64,
        height: f64,
    ) -> Retained<NSView> {
        let frame = NSRect::new(NSPoint::new(x, y), NSSize::new(width, height));
        NSView::initWithFrame(NSView::alloc(main), frame)
    }

    /// The subviews of `view`, from the lowest.
    fn subviews(view: &NSView) -> Vec<Retained<NSView>> {
        view.subviews().to_vec()
    }

    /// The deepest view of `view` that holds the point, in the coordinates of its parent.
    fn hit(view: &NSView, x: f64, y: f64) -> Option<Retained<NSView>> {
        view.hitTest(NSPoint::new(x, y))
    }

    /// Whether two references name the same object.
    fn same(first: &AnyObject, second: &AnyObject) -> bool {
        core::ptr::eq(first, second)
    }

    /// The window handle of `view`, borrowed for the length of the call.
    fn handle_of(view: &AnyObject) -> WindowHandle<'_> {
        let pointer: NonNull<c_void> = NonNull::from(view).cast();
        let raw = RawWindowHandle::AppKit(AppKitWindowHandle::new(pointer));
        // SAFETY: P169 — the pointer names `view`, alive for the lifetime of the handle, which
        // borrows it.
        unsafe { WindowHandle::borrow_raw(raw) }
    }

    /// A surface on a new parent view: the view, the surface, and the device.
    struct Made {
        opened: OpenedDevice,
        parent: Retained<NSView>,
        surface: Option<BridgeSurface>,
    }

    /// A device of the path `api`, a parent view, and a surface on it made with [`COPY_LAYER`], or
    /// `None` without an adapter at the floor that takes the path.
    fn made(main: MainThreadMarker, api: ApiPath) -> Result<Option<Made>, String> {
        made_with(main, api, &COPY_LAYER)
    }

    /// As [`made`], with a [`Presenter`] of its device for images of [`COPY_LAYER`] and [`EXTENT`].
    fn made_presenting(
        main: MainThreadMarker,
        api: ApiPath,
    ) -> Result<Option<(Made, Presenter)>, String> {
        let Some(mut made) = made(main, api)? else {
            return Ok(None);
        };
        let presenter = Presenter::new(&mut made.opened, COPY_LAYER.format, EXTENT)?;
        Ok(Some((made, presenter)))
    }

    /// As [`made`], the surface made with `desc`.
    fn made_with(
        main: MainThreadMarker,
        api: ApiPath,
        desc: &LayerDesc,
    ) -> Result<Option<Made>, String> {
        let Some(opened) = device(api)? else {
            return Ok(None);
        };
        let (parent, surface) =
            surface_on(main, &opened.device, desc, TIMES, "the surface is made")?;
        Ok(Some(Made {
            opened,
            parent,
            surface: Some(surface),
        }))
    }

    /// A parent view of `device` and a surface on it made with [`COPY_LAYER`] on the path
    /// `compose`; the view is kept as long as the surface.
    fn compose_surface(
        main: MainThreadMarker,
        device: &BridgeDevice,
    ) -> Result<(Retained<NSView>, BridgeSurface), String> {
        let compose = LayerDesc {
            final_copy: FinalCopy::Compose,
            ..COPY_LAYER
        };
        surface_on(
            main,
            device,
            &compose,
            TIMES,
            "the surface of the path compose",
        )
    }

    /// A parent view of `device` and a surface on it made with [`COPY_LAYER`], set to estimate the
    /// times of its images; the view is kept as long as the surface.
    fn estimating(
        main: MainThreadMarker,
        device: &BridgeDevice,
    ) -> Result<(Retained<NSView>, BridgeSurface), String> {
        let estimate = SurfaceTimes {
            mode: PresentedTimesMode::Estimate,
            ..TIMES
        };
        surface_on(
            main,
            device,
            &COPY_LAYER,
            estimate,
            "a surface set to estimate",
        )
    }

    /// A new parent view and a surface of `device` on it, of [`EXTENT`], made with `desc` and
    /// `times`, one reserve of presentation brought; `what` names the making in a failure.
    fn surface_on(
        main: MainThreadMarker,
        device: &BridgeDevice,
        desc: &LayerDesc,
        times: SurfaceTimes,
        what: &str,
    ) -> Result<(Retained<NSView>, BridgeSurface), String> {
        let parent = new_view(main, 0.0, 0.0, SIDE, SIDE);
        let surface = surface_in(main, device, &parent, desc, times, what)?;
        Ok((parent, surface))
    }

    /// A surface of `device` on `parent`, of [`EXTENT`], made with `desc` and `times`, one reserve
    /// of presentation brought; `what` names the making in a failure.
    fn surface_in(
        main: MainThreadMarker,
        device: &BridgeDevice,
        parent: &NSView,
        desc: &LayerDesc,
        times: SurfaceTimes,
        what: &str,
    ) -> Result<BridgeSurface, String> {
        must(
            surface_of(device, parent, desc, times, one_reserve(device)?, main),
            what,
        )
    }

    /// Why the updates of a display link cannot be awaited here, or none: the system calls the link of
    /// a view only while a window shows it on a display, so its tests open one, small, that takes
    /// neither the keyboard nor the pointer. **Run only when asked** (`T3DD_WINDOW_LOOP_TESTS=1`).
    fn no_updates(main: MainThreadMarker) -> Option<&'static str> {
        if !window_loop_tests_asked() {
            Some(WINDOW_LOOP_NOT_ASKED)
        } else if sees_no_screen(main) {
            Some(NO_SCREEN)
        } else {
            None
        }
    }

    /// A window of a test on the screen, taken off it at the end.
    struct InSight(Retained<NSWindow>);

    impl Drop for InSight {
        fn drop(&mut self) {
            self.0.orderOut(None);
        }
    }

    /// Shows `parent` in a window on the screen, which takes neither the keyboard nor the pointer. Another
    /// window may cover it: its link is called all the same.
    fn in_sight(main: MainThreadMarker, parent: &NSView) -> InSight {
        let content = NSViewController::new(main);
        content.setView(parent);
        let window = InSight(NSWindow::windowWithContentViewController(&content));
        window.0.setIgnoresMouseEvents(true);
        window.0.orderFrontRegardless();
        window
    }

    /// Waits until the system says `window` in sight, its events served: it says it by them alone.
    fn wait_until_seen(main: MainThreadMarker, window: &InSight) -> Result<(), String> {
        let application = NSApplication::sharedApplication(main);
        run_until(
            || {
                // SAFETY: the default mode of the run loops, a constant of Foundation, read once.
                let mode = unsafe { NSDefaultRunLoopMode };
                while let Some(event) = application.nextEventMatchingMask_untilDate_inMode_dequeue(
                    NSEventMask::Any,
                    None,
                    mode,
                    true,
                ) {
                    application.sendEvent(&event);
                }
                window
                    .0
                    .occlusionState()
                    .contains(NSWindowOcclusionState::Visible)
            },
            "the window on the screen",
        )
    }

    /// The display link of `surface`, of [`LINK`], that wakes the calling thread.
    fn linked(
        surface: &mut BridgeSurface,
        main: MainThreadMarker,
    ) -> Result<DisplayLinkControl, String> {
        linked_waking(surface, std::thread::current(), main)
    }

    /// The display link of `surface`, of [`LINK`], that wakes `wake`.
    fn linked_waking(
        surface: &mut BridgeSurface,
        wake: std::thread::Thread,
        main: MainThreadMarker,
    ) -> Result<DisplayLinkControl, String> {
        must(
            surface.display_link(&LINK, DisplayLinkSink { wake }, main),
            "the link",
        )
    }

    /// Lets `surface` go on another thread, waited for.
    fn dropped_off_main(surface: BridgeSurface) -> Result<(), String> {
        let off = std::thread::spawn(move || drop(surface));
        must(
            off.join().map_err(|_| "the thread panicked"),
            "the drop off the main thread",
        )
    }

    /// Runs the main run loop until `done`, at most `FAULT_DELAY`.
    fn run_until(mut done: impl FnMut() -> bool, what: &str) -> Result<(), String> {
        let start = Instant::now();
        while !done() {
            if start.elapsed() > FAULT_DELAY {
                return Err(format!("never came: {what}"));
            }
            NSRunLoop::currentRunLoop()
                .runUntilDate(&NSDate::dateWithTimeIntervalSinceNow(RUN_SLICE));
        }
        Ok(())
    }

    /// What presents images of a surface: a pool, the output image the presentations copy from
    /// (of a format and a size, cleared before each copy), and the lists of a submission, made
    /// once: a presentation then allocates nothing in the test either.
    struct Presenter {
        pool: CommandPool,
        texture: NativeSlot,
        batches: Vec<NativeBatch>,
        spent: Vec<SpentBatch>,
    }

    impl Presenter {
        /// The presenter of `opened` for images of `format` and `extent`; the output image is
        /// resident once the service point ran.
        fn new(
            opened: &mut OpenedDevice,
            format: TextureFormat,
            extent: LayerExtent,
        ) -> Result<Self, String> {
            let texture = must(
                opened.device.create_texture(&TextureDesc {
                    width: extent.width,
                    height: extent.height,
                    format,
                    usage: TextureUsage::COPY_SOURCE.with(TextureUsage::RENDER_TARGET),
                    kind: MemoryKind::Device,
                }),
                "the output image",
            )?;
            must(opened.service.service(&opened.device), "the service point")?;
            let queue = must(opened.device.queue(0), "the queue")?;
            Ok(Self {
                pool: must(opened.device.create_pool(queue), "a pool")?,
                texture,
                batches: Vec::with_capacity(CUT_SUBMISSION),
                spent: Vec::with_capacity(CUT_SUBMISSION),
            })
        }

        /// Clears the output image, presents `image` copied from it, submits, and waits for the
        /// GPU. Gives the refusal of `present`, if any.
        fn present(
            &mut self,
            device: &BridgeDevice,
            surface: &mut BridgeSurface,
            image: SurfaceImage,
            at: Option<f64>,
        ) -> Result<Result<(), BridgeError>, String> {
            let mut batch = self.open(device)?;
            let presented = batch.present(device, surface, Some(self.texture), image, at);
            self.submit(device, batch)?;
            Ok(presented)
        }

        /// A batch that clears the output image, then a cut before the copy. Under Metal 4, the
        /// pool is busy from the GPU's end of its last batch until Metal's feedback of its commit:
        /// the opening is tried again, yielding the core, the delay bounding a fault alone. Under
        /// Metal 3, the pool is free once the value is reached, which the submission waited for:
        /// a refusal fails at once.
        fn open(&mut self, device: &BridgeDevice) -> Result<NativeBatch, String> {
            let mut batch = open_in(device, &mut self.pool)?;
            must(batch.clear(device, self.texture, CLEAR), "the clear")?;
            let cut = Cut {
                before: PassKinds::RENDER,
                after: PassKinds::COPY,
            };
            must(batch.cut(device, &cut), "the cut")?;
            Ok(batch)
        }

        /// Submits `batch`, waits for the GPU at most `FAULT_DELAY`, and takes its parts back.
        fn submit(&mut self, device: &BridgeDevice, batch: NativeBatch) -> Result<(), String> {
            self.batches.push(batch);
            self.submit_and_wait(device)?;
            while let Some(parts) = self.spent.pop() {
                must(self.pool.recycle(parts), "the parts back to their pool")?;
            }
            Ok(())
        }

        /// Submits the batches of the list, and waits for the GPU at most `FAULT_DELAY`; their
        /// parts are left in the list of the spent batches.
        fn submit_and_wait(&mut self, device: &BridgeDevice) -> Result<(), String> {
            let value = must(
                device.submit(&mut self.batches, &[], &mut self.spent),
                "the submission",
            )?;
            let queue = must(device.queue(0), "the queue")?;
            let start = Instant::now();
            while device.completed(queue) < value {
                check!(
                    start.elapsed() < FAULT_DELAY,
                    "the GPU never reached the submission"
                )?;
                std::thread::yield_now();
            }
            Ok(())
        }

        /// Presents `image` in one submission of three batches that the batch which presents
        /// cuts: an empty batch of `pools[0]`, the presenter's, an empty batch of `pools[1]`
        /// (under Metal 4, the run before it, its own commit, the run after it); waits for the GPU
        /// and gives each set of parts back to its pool. Gives the refusal of `present`, if any.
        fn present_between(
            &mut self,
            device: &BridgeDevice,
            surface: &mut BridgeSurface,
            image: SurfaceImage,
            pools: &mut [CommandPool; 2],
        ) -> Result<Result<(), BridgeError>, String> {
            let [before, after] = pools;
            let first = open_in(device, before)?;
            let mut shown = self.open(device)?;
            let presented = shown.present(device, surface, Some(self.texture), image, None);
            let last = open_in(device, after)?;
            self.batches.extend([first, shown, last]);
            self.submit_and_wait(device)?;
            for (parts, pool) in self.spent.drain(..).zip([before, &mut self.pool, after]) {
                must(pool.recycle(parts), "the parts back to their pool")?;
            }
            Ok(presented)
        }
    }

    /// A batch of `pool`. Under Metal 4, the pool is busy from the GPU's end of its last batch
    /// until Metal's feedback of its commit: the opening is tried again, yielding the core, the
    /// delay bounding a fault alone. Under Metal 3, the pool is free once the value is reached,
    /// which the submission waited for: a refusal fails at once.
    fn open_in(device: &BridgeDevice, pool: &mut CommandPool) -> Result<NativeBatch, String> {
        let start = Instant::now();
        let feedback = device.api() == ApiPath::Metal4;
        loop {
            match device.open_batch(pool, BatchKind::Image) {
                Err(BridgeError::PoolBusy) if feedback && start.elapsed() < FAULT_DELAY => {
                    std::thread::yield_now();
                }
                opened => return must(opened, "a batch"),
            }
        }
    }

    /// The bound of the wait for the value of a submission that presents: the default of
    /// `gpu.watch.hang_ms`, the delay of the watcher of the layer, which this crate does not depend
    /// on.
    const RETURN_BOUND: Duration = Duration::from_secs(2);

    /// A child of this program ends with the process that launched it, killed alone included.
    fn a_child_run_again_ends_with_its_parent(_: MainThreadMarker) -> Ran {
        a_child_ends_with_its_parent()?;
        Ok(None)
    }

    /// A program that declares no own flag, as this one and every program of one test of a window,
    /// refuses a default of the system (`-AppleTextDirection YES`): the reading of the arguments
    /// hands it to `libtest-mimic`, which refuses it by its name and ends the process, run here as
    /// a child, under `--list`, so that no test runs. Fails if the child takes it, or ends any
    /// other way.
    fn a_default_of_the_system_is_refused_without_own_flags(_: MainThreadMarker) -> Ran {
        refused(&["-AppleTextDirection", "YES"], &[])?;
        Ok(None)
    }

    /// The half of `metal4_completion_waits_for_the_commit_feedback` the surface plays, under Metal
    /// 4: a submission of two batches, the first presenting, so two commits with a presentation
    /// between them; once Metal returned both, `completed` reaches the value of the submission,
    /// within `RETURN_BOUND`. Fault seen failing: the flag of the last commit never set on the
    /// commit of the run that ends the submission, `completed` stays under the value until the
    /// bound. Not seen by this test: the flag set too early, on the commit that presents, which the
    /// event signaled after the last commit masks; the reading alone sees it.
    fn a_submission_that_presents_reaches_its_value(main: MainThreadMarker) -> Ran {
        let Some(mut made) = made(main, ApiPath::Metal4)? else {
            return Ok(Some(NO_ADAPTER_AT_THE_FLOOR));
        };
        if made.opened.device.api() != ApiPath::Metal4 {
            return Ok(Some("Metal 3 has no return of its commits"));
        }
        // Made after the check of the path: Metal 3 leaves the test before it makes anything.
        let mut presenter = Presenter::new(&mut made.opened, COPY_LAYER.format, EXTENT)?;
        let device = &made.opened.device;
        let queue = must(device.queue(0), "the queue")?;
        let mut after = must(device.create_pool(queue), "a pool")?;
        let surface = some(made.surface.as_mut(), "the surface")?;
        let image = some(surface.acquire(), "an image")?;
        let mut shown = presenter.open(device)?;
        must(
            shown.present(device, surface, Some(presenter.texture), image, None),
            "the present",
        )?;
        let last = open_in(device, &mut after)?;
        presenter.batches.extend([shown, last]);
        let value = must(
            device.submit(&mut presenter.batches, &[], &mut presenter.spent),
            "the submission",
        )?;
        let start = Instant::now();
        while device.completed(queue) < value {
            check!(
                start.elapsed() < RETURN_BOUND,
                "the value of a submission that presents is reached once both commits returned"
            )?;
            std::thread::yield_now();
        }
        for (parts, pool) in presenter
            .spent
            .drain(..)
            .zip([&mut presenter.pool, &mut after])
        {
            must(pool.recycle(parts), "the parts back to their pool")?;
        }
        Ok(None)
    }

    fn apple_layer_calls_need_the_main_thread(_main: MainThreadMarker) -> Ran {
        check!(main_thread().is_ok(), "the main thread has its marker")?;
        let off = std::thread::spawn(|| main_thread().err());
        let refused = must(
            off.join().map_err(|_| "the thread panicked"),
            "the other thread",
        )?;
        check!(
            refused == Some(BridgeError::NotMainThread)
                && refused.map(BridgeError::code)
                    == Some(t3dd_gpu_words::codes::NOT_MAIN_THREAD.as_str()),
            "another thread is refused by its name"
        )?;
        Ok(None)
    }

    fn window_handle_of_another_kind_is_refused(main: MainThreadMarker) -> Ran {
        let Some(opened) = device(ApiPath::Metal3)? else {
            return Ok(Some(NO_ADAPTER_AT_THE_FLOOR));
        };
        let web = RawWindowHandle::Web(WebWindowHandle::new(1));
        // SAFETY: P169 — a handle of the web holds no pointer, only a number.
        let web = unsafe { WindowHandle::borrow_raw(web) };
        let reserve = one_reserve(&opened.device)?;
        let refused = create_surface(
            &opened.device,
            &web,
            &COPY_LAYER,
            EXTENT,
            TIMES,
            reserve,
            main,
        )
        .err();
        check!(
            refused == Some(BridgeError::WindowKindUnsupported),
            "a handle of the web is refused"
        )?;
        let object = NSObject::new();
        let refused = create_surface(
            &opened.device,
            &handle_of(&object),
            &COPY_LAYER,
            EXTENT,
            TIMES,
            reserve,
            main,
        )
        .err();
        check!(
            refused == Some(BridgeError::WindowKindUnsupported),
            "an object that is no view is refused, before any message"
        )?;
        Ok(None)
    }

    fn metal_child_view_hosts_the_layer(main: MainThreadMarker) -> Ran {
        let Some(mut made) = made(main, ApiPath::Metal3)? else {
            return Ok(Some(NO_ADAPTER_AT_THE_FLOOR));
        };
        let children = subviews(&made.parent);
        check!(children.len() == 1, "the surface adds one subview")?;
        let child = &children[0];
        let layer = some(child.layer(), "the child view has a layer")?;
        let metal = some(AnyClass::get(c"CAMetalLayer"), "the class CAMetalLayer")?;
        check!(
            same_class(&layer, metal),
            "the layer of the child view is a CAMetalLayer"
        )?;
        check!(child.wantsLayer(), "the child view hosts its layer")?;
        check!(
            child.frame().size == NSSize::new(SIDE, SIDE),
            "the child view has the size of its parent"
        )?;
        check!(
            made.parent.layer().is_none(),
            "the layer of the view received is never touched"
        )?;
        made.surface = None;
        check!(
            subviews(&made.parent).is_empty(),
            "the child view ends with its surface"
        )?;
        // The view received is never retained: once it is gone, a resize is refused by its name,
        // nothing changed (§3.20).
        let Some(made) = self::made(main, ApiPath::Metal3)? else {
            return Ok(Some(NO_ADAPTER_AT_THE_FLOOR));
        };
        let Made {
            opened,
            parent,
            surface,
        } = made;
        drop(parent);
        let mut surface = some(surface, "the surface")?;
        check!(
            surface.resize_layer(LARGER, main) == Err(BridgeError::WindowUnavailable),
            "a resize after the view is gone is refused"
        )?;
        drop(surface);
        drop(opened);
        Ok(None)
    }

    /// Whether `object` is of `class` exactly.
    fn same_class(object: &AnyObject, class: &AnyClass) -> bool {
        object.class() == class
    }

    fn child_view_passes_events_to_its_parent(main: MainThreadMarker) -> Ran {
        let Some(made) = made(main, ApiPath::Metal3)? else {
            return Ok(Some(NO_ADAPTER_AT_THE_FLOOR));
        };
        let children = subviews(&made.parent);
        let child = some(children.first(), "the child view")?;
        // SAFETY: P170 — `nextResponder` of the child view, on the main thread; its next responder
        // is not retained by it (the binding's rule), and is the parent, alive in `made` for the
        // whole test.
        let next = unsafe { child.nextResponder() };
        let next = some(next, "the child view has a next responder")?;
        check!(
            same(&next, &made.parent),
            "the next responder of the child view is its parent"
        )?;
        let reached = some(hit(&made.parent, SIDE / 2.0, SIDE / 2.0), "a click inside")?;
        check!(
            same(&reached, child),
            "a click only the child covers reaches it, then its parent"
        )?;
        Ok(None)
    }

    fn child_view_stays_under_existing_subviews(main: MainThreadMarker) -> Ran {
        let Some(opened) = device(ApiPath::Metal3)? else {
            return Ok(Some(NO_ADAPTER_AT_THE_FLOOR));
        };
        let parent = new_view(main, 0.0, 0.0, SIDE, SIDE);
        let quarter = SIDE / 4.0;
        let button = new_view(main, 0.0, 0.0, quarter, quarter);
        parent.addSubview(&button);
        let surface = surface_in(
            main,
            &opened.device,
            &parent,
            &COPY_LAYER,
            TIMES,
            "the surface is made",
        )?;
        let children = subviews(&parent);
        check!(children.len() == 2, "one subview more")?;
        check!(
            same(&children[1], &button),
            "the subview already there stays on top"
        )?;
        let clicked = some(
            hit(&parent, quarter / 2.0, quarter / 2.0),
            "a click on the subview",
        )?;
        check!(same(&clicked, &button), "the subview receives its clicks")?;
        let elsewhere = some(hit(&parent, SIDE - 1.0, SIDE - 1.0), "a click elsewhere")?;
        check!(
            same(&elsewhere, &children[0]),
            "the child view takes the rest"
        )?;
        drop(surface);
        check!(
            subviews(&parent).len() == 1,
            "the subview stays when the surface ends"
        )?;
        Ok(None)
    }

    fn raised_surface_goes_above_the_others(main: MainThreadMarker) -> Ran {
        let Some(opened) = device(ApiPath::Metal3)? else {
            return Ok(Some(NO_ADAPTER_AT_THE_FLOOR));
        };
        let parent = new_view(main, 0.0, 0.0, SIDE, SIDE);
        let button = new_view(main, 0.0, 0.0, SIDE / 4.0, SIDE / 4.0);
        parent.addSubview(&button);
        let make = || {
            surface_in(
                main,
                &opened.device,
                &parent,
                &COPY_LAYER,
                TIMES,
                "the surface is made",
            )
        };
        let first = make()?;
        let first_view = subviews(&parent)[0].clone();
        let second = make()?;
        check!(
            same(&subviews(&parent)[1], &first_view),
            "a surface is made below the one already there"
        )?;
        second.raise(main);
        let children = subviews(&parent);
        check!(children.len() == 3, "moved, not added")?;
        check!(same(&children[0], &first_view), "the raised one is above")?;
        check!(
            same(&children[2], &button),
            "the other subview stays on top"
        )?;
        drop(first);
        drop(second);
        Ok(None)
    }

    fn display_link_control_refuses_values_out_of_bounds(main: MainThreadMarker) -> Ran {
        let Some(mut made) = made(main, ApiPath::Metal3)? else {
            return Ok(Some(NO_ADAPTER_AT_THE_FLOOR));
        };
        let sink = DisplayLinkSink {
            wake: std::thread::current(),
        };
        let surface = some(made.surface.as_mut(), "the surface")?;
        let mut wrong = LINK;
        wrong.latency_frames = 3;
        let refused = surface.display_link(&wrong, sink.clone(), main).err();
        check!(
            refused == Some(BridgeError::LinkOutOfBounds),
            "a latency of 3 is refused"
        )?;
        let control = must(surface.display_link(&LINK, sink, main), "the link")?;
        must(control.set_paused(true, main), "the link pauses")?;
        for frames in [0, 3] {
            check!(
                control.set_latency(frames, main) == Err(BridgeError::LinkOutOfBounds),
                "a latency other than 1 or 2 is refused"
            )?;
        }
        must(control.set_latency(1, main), "a latency of 1")?;
        let bad = [
            FrameRateRange {
                minimum_hz: 0.0,
                maximum_hz: 60.0,
                preferred_hz: None,
            },
            FrameRateRange {
                minimum_hz: 60.0,
                maximum_hz: 30.0,
                preferred_hz: None,
            },
            FrameRateRange {
                minimum_hz: 30.0,
                maximum_hz: 60.0,
                preferred_hz: Some(90.0),
            },
            FrameRateRange {
                minimum_hz: 30.0,
                maximum_hz: f32::INFINITY,
                preferred_hz: None,
            },
            FrameRateRange {
                minimum_hz: f32::NAN,
                maximum_hz: 60.0,
                preferred_hz: None,
            },
        ];
        for range in bad {
            check!(
                control.set_rate_range(range, main) == Err(BridgeError::LinkOutOfBounds),
                "a range out of bounds is refused"
            )?;
        }
        must(
            control.set_rate_range(LINK.rate, main),
            "a range inside its bounds",
        )?;
        Ok(None)
    }

    fn display_link_control_ends_with_its_surface(main: MainThreadMarker) -> Ran {
        let Some(mut made) = made(main, ApiPath::Metal3)? else {
            return Ok(Some(NO_ADAPTER_AT_THE_FLOOR));
        };
        let sink = DisplayLinkSink {
            wake: std::thread::current(),
        };
        let surface = some(made.surface.as_mut(), "the surface")?;
        let first = must(
            surface.display_link(&LINK, sink.clone(), main),
            "the first link",
        )?;
        let second = must(surface.display_link(&LINK, sink, main), "the second link")?;
        check!(
            first.set_paused(true, main) == Err(BridgeError::LinkEnded),
            "a second link ends the first"
        )?;
        must(second.set_paused(true, main), "the second link is live")?;
        made.surface = None;
        check!(
            second.set_paused(false, main) == Err(BridgeError::LinkEnded)
                && second.set_latency(1, main) == Err(BridgeError::LinkEnded)
                && second.set_rate_range(LINK.rate, main) == Err(BridgeError::LinkEnded),
            "every setting is refused once the surface is destroyed"
        )?;
        Ok(None)
    }

    fn display_link_control_survives_recreate(main: MainThreadMarker) -> Ran {
        let Some(mut made) = made(main, ApiPath::Metal3)? else {
            return Ok(Some(NO_ADAPTER_AT_THE_FLOOR));
        };
        let surface = some(made.surface.as_mut(), "the surface")?;
        let control = linked(surface, main)?;
        must(surface.resize_layer(LARGER, main), "the layer resized")?;
        surface.recreate();
        check!(surface.extent() == LARGER, "the chain takes the new size")?;
        must(control.set_paused(true, main), "the control is still live")?;
        Ok(None)
    }

    fn surface_dropped_off_main_thread_is_swept(main: MainThreadMarker) -> Ran {
        let Some(mut made) = made(main, ApiPath::Metal3)? else {
            return Ok(Some(NO_ADAPTER_AT_THE_FLOOR));
        };
        let mut surface = some(made.surface.take(), "the surface")?;
        let control = linked(&mut surface, main)?;
        dropped_off_main(surface)?;
        check!(
            subviews(&made.parent).len() == 1,
            "the child view stays until the next call"
        )?;
        let refused = control.set_paused(true, main);
        check!(
            refused == Err(BridgeError::LinkEnded),
            "the next call ends the link first"
        )?;
        check!(
            subviews(&made.parent).is_empty(),
            "and takes the child view out"
        )?;
        Ok(None)
    }

    /// `surface_dropped_off_main_thread_ends_without_a_later_call` (§3.20): a surface
    /// with a link, let go off the main thread, ends at a turn of the main queue, its child view
    /// taken out, without any call of the boundary; its control is refused after.
    fn surface_dropped_off_main_thread_ends_without_a_later_call(main: MainThreadMarker) -> Ran {
        let Some(mut made) = made(main, ApiPath::Metal3)? else {
            return Ok(Some(NO_ADAPTER_AT_THE_FLOOR));
        };
        let mut surface = some(made.surface.take(), "the surface")?;
        let control = linked(&mut surface, main)?;
        dropped_off_main(surface)?;
        let parent = Retained::clone(&made.parent);
        run_until(
            || subviews(&parent).is_empty(),
            "the child view taken out by the main queue",
        )?;
        check!(
            control.set_paused(true, main) == Err(BridgeError::LinkEnded),
            "the link ended with its surface"
        )?;
        Ok(None)
    }

    /// `surface_outlives_its_device_without_waiting` (P194): a surface that
    /// presented outlives its device, whose end waits for no surface; after it, the surface still
    /// takes an image of its layer, which holds the native device, and its own end waits for
    /// nothing and keeps nothing. The same surface let go with its device open keeps nothing
    /// either. On each path (the residency set of the images of the layer is on the queues under
    /// Metal 4; that its end waits for its epoch is shown by `surface_end_waits_for_its_epoch`).
    fn surface_outlives_its_device_without_waiting(main: MainThreadMarker) -> Ran {
        each_path(main, outlives_its_device_on)
    }

    fn outlives_its_device_on(main: MainThreadMarker, api: ApiPath) -> Ran {
        let kept = kept_at_close();
        // The device open when the surface ends.
        let Some(mut open_first) = made(main, api)? else {
            return Ok(Some(NO_ADAPTER_AT_THE_FLOOR));
        };
        present_once(&mut open_first)?;
        drop(open_first.surface.take());
        let opened = &mut open_first.opened;
        for _ in 0..ROUNDS {
            must(opened.service.service(&opened.device), "the service point")?;
        }
        drop(open_first);
        // The device destroyed first.
        let Some(mut made) = made(main, api)? else {
            return Ok(Some(NO_ADAPTER_AT_THE_FLOOR));
        };
        present_once(&mut made)?;
        let Made {
            opened, surface, ..
        } = made;
        drop(opened);
        let mut surface = some(surface, "the surface")?;
        let image = some(surface.acquire(), "an image of the layer after its device")?;
        drop(image);
        drop(surface);
        check!(
            kept_at_close() == kept,
            "the ends of the surface and of its device keep nothing"
        )?;
        Ok(None)
    }

    /// Presents one image of the surface of `made`, then lets the presenter go: the image shown
    /// is let go with its parts.
    fn present_once(made: &mut Made) -> Result<(), String> {
        let mut presenter = Presenter::new(&mut made.opened, COPY_LAYER.format, EXTENT)?;
        let surface = some(made.surface.as_mut(), "the surface")?;
        let image = some(surface.acquire(), "an image")?;
        let presented = presenter.present(&made.opened.device, surface, image, None)?;
        check!(presented == Ok(()), "the image is presented")
    }

    fn display_link_wakes_the_present_thread(main: MainThreadMarker) -> Ran {
        if let Some(why) = no_updates(main) {
            return Ok(Some(why));
        }
        let Some(mut made) = made(main, ApiPath::Metal3)? else {
            return Ok(Some(NO_ADAPTER_AT_THE_FLOOR));
        };
        let _window = in_sight(main, &made.parent);
        let mut surface = some(made.surface.take(), "the surface")?;
        let done = Arc::new(AtomicBool::new(false));
        let ended = Arc::clone(&done);
        let (give, take) = std::sync::mpsc::sync_channel::<BridgeSurface>(1);
        // The thread of presentation: "link_update, park with no delay" until an update; a lost
        // wake would leave it parked, and the bound of the main thread fails the test.
        let present = std::thread::spawn(move || {
            let mut surface = take.recv_timeout(FAULT_DELAY).ok()?;
            let update = loop {
                if let Some(update) = surface.link_update() {
                    break update;
                }
                std::thread::park();
            };
            ended.store(true, Ordering::Release);
            Some((surface, update))
        });
        let control = linked_waking(&mut surface, present.thread().clone(), main)?;
        must(
            give.send(surface).map_err(|_| "the thread is gone"),
            "the surface moves",
        )?;
        run_until(
            || done.load(Ordering::Acquire),
            "the wake of the thread of presentation",
        )?;
        let back = must(
            present.join().map_err(|_| "the thread panicked"),
            "the thread",
        )?;
        let (surface, update) = some(back, "the surface comes back")?;
        check!(
            update.render_deadline > 0.0 && update.target_display >= update.render_deadline,
            "the update carries its two times"
        )?;
        must(control.set_paused(true, main), "the link pauses")?;
        drop(surface);
        Ok(None)
    }

    fn unpresented_image_is_held_and_reused(main: MainThreadMarker) -> Ran {
        each_path(main, held_and_reused_on)
    }

    fn held_and_reused_on(main: MainThreadMarker, api: ApiPath) -> Ran {
        let Some((mut made, mut presenter)) = made_presenting(main, api)? else {
            return Ok(Some(NO_ADAPTER_AT_THE_FLOOR));
        };
        let surface = some(made.surface.as_mut(), "the surface")?;
        let image = some(surface.acquire(), "an image")?;
        let first = image.drawable_id();
        drop(image);
        let again = some(surface.acquire(), "the image held")?;
        check!(
            again.drawable_id() == first,
            "the image let go is held and taken again"
        )?;
        surface.recreate();
        let device = &made.opened.device;
        let surface = some(made.surface.as_mut(), "the surface")?;
        let stale = presenter.present(device, surface, again, None)?;
        check!(
            stale == Err(BridgeError::StaleHandle),
            "an image of the chain before a recreation is refused as a stale handle"
        )?;
        let image = some(
            made.surface.as_mut().and_then(BridgeSurface::acquire),
            "an image of the new chain",
        )?;
        let surface = some(made.surface.as_mut(), "the surface")?;
        let presented = presenter.present(device, surface, image, None)?;
        check!(presented == Ok(()), "an image of this chain is presented")?;
        Ok(None)
    }

    fn image_of_a_resized_layer_is_presented(main: MainThreadMarker) -> Ran {
        each_path(main, |main, api| {
            changed_layer_on(main, api, LARGER, COPY_LAYER, |surface, main| {
                surface.resize_layer(LARGER, main)?;
                surface.recreate();
                Ok(())
            })
        })
    }

    /// `layer_takes_its_color_space` (P112, P191): `configure`
    /// poses each of the six spaces on the layer, the two of BT.2100 with their transfer
    /// function, the others without, the extended ones of extended range; metadata of HDR10 or
    /// of HLG without the space they describe are refused (`gpu.path_blocked`), and taken with it
    /// where the system has them. On each path.
    fn layer_takes_its_color_space(main: MainThreadMarker) -> Ran {
        each_path(main, color_space_on)
    }

    fn color_space_on(main: MainThreadMarker, api: ApiPath) -> Ran {
        let Some(mut made) = made(main, api)? else {
            return Ok(Some(NO_ADAPTER_AT_THE_FLOOR));
        };
        let layer = layer_of(&made.parent)?;
        let surface = some(made.surface.as_mut(), "the surface")?;
        for (space, bt2100, extended) in [
            (SurfaceColorSpace::Srgb, false, false),
            (SurfaceColorSpace::DisplayP3, false, false),
            (SurfaceColorSpace::ExtendedSrgb, false, true),
            (SurfaceColorSpace::ExtendedLinearSrgb, false, true),
            (SurfaceColorSpace::Pq, true, false),
            (SurfaceColorSpace::Hlg, true, false),
        ] {
            let desc = LayerDesc {
                color_space: space,
                extended_range: true,
                ..WIDE_LAYER
            };
            must(surface.configure(&desc), "configure")?;
            let posed = some(layer.colorspace(), "a color space on the layer")?;
            check!(
                posed.uses_itur_2100_tf() == bt2100,
                "{space:?}: the transfer function of BT.2100"
            )?;
            if extended {
                check!(posed.uses_extended_range(), "{space:?}: an extended range")?;
            }
        }
        for (metadata, space) in [
            (RIGHT_HDR10, SurfaceColorSpace::Pq),
            (HdrMetadata::Hlg, SurfaceColorSpace::Hlg),
        ] {
            let without = LayerDesc {
                color_space: SurfaceColorSpace::Srgb,
                extended_range: true,
                ..WIDE_LAYER
            };
            must(surface.configure(&without), "configure")?;
            check!(
                surface.set_hdr_metadata(&metadata) == Err(BridgeError::PathBlocked),
                "metadata without their space are refused"
            )?;
            let with = LayerDesc {
                color_space: space,
                ..without
            };
            must(surface.configure(&with), "configure")?;
            if CAEDRMetadata::isAvailable() {
                must(
                    surface.set_hdr_metadata(&metadata),
                    "metadata with their space",
                )?;
            }
        }
        Ok(None)
    }

    /// `a_layer_says_the_opacity_it_was_given` (§3.20): a surface made not opaque has a layer
    /// that says it is not; `configure` makes it opaque, then not opaque again. Each way is set,
    /// so the test fails whatever the default of the class is. On each path.
    fn a_layer_says_the_opacity_it_was_given(main: MainThreadMarker) -> Ran {
        each_path(main, opacity_on)
    }

    fn opacity_on(main: MainThreadMarker, api: ApiPath) -> Ran {
        let see_through = LayerDesc {
            opaque: false,
            ..COPY_LAYER
        };
        switch_follows_configure(
            (main, api),
            &see_through,
            |layer| layer.isOpaque(),
            [
                "a layer made not opaque",
                "configure, opaque",
                "a layer set opaque",
                "configure, not opaque",
                "a layer set not opaque again",
            ],
        )
    }

    /// A switch of a layer, read by `read`: off on a layer made with `off`; on once `configure`
    /// is given `COPY_LAYER`, which has it on; off again once given `off`. `said`: the five
    /// steps, in this order, for the messages of a failure. On the path `api`.
    fn switch_follows_configure(
        (main, api): (MainThreadMarker, ApiPath),
        off: &LayerDesc,
        read: fn(&CAMetalLayer) -> bool,
        said: [&str; 5],
    ) -> Ran {
        let Some(mut made) = made_with(main, api, off)? else {
            return Ok(Some(NO_ADAPTER_AT_THE_FLOOR));
        };
        let layer = layer_of(&made.parent)?;
        check!(!read(&layer), "{}", said[0])?;
        let surface = some(made.surface.as_mut(), "the surface")?;
        must(surface.configure(&COPY_LAYER), said[1])?;
        check!(read(&layer), "{}", said[2])?;
        must(surface.configure(off), said[3])?;
        check!(!read(&layer), "{}", said[4])?;
        Ok(None)
    }

    /// `layer_images_are_set_at_creation` (F21): a surface made with two images, then one made
    /// with three, has a layer of that many images, whatever the layer's own number is, and
    /// `configure` with the same number keeps it; a number the layer does not take is refused at
    /// the making. What `configure` does with another number is shown by
    /// `layer_images_lower_and_rise_at_configure`. On each path.
    fn layer_images_are_set_at_creation(main: MainThreadMarker) -> Ran {
        each_path(main, layer_images_on)
    }

    fn layer_images_on(main: MainThreadMarker, api: ApiPath) -> Ran {
        for count in [TWO_IMAGES, THREE_IMAGES] {
            let desc = LayerDesc {
                images: Some(image_count(count)?),
                ..COPY_LAYER
            };
            let Some(mut made) = made_with(main, api, &desc)? else {
                return Ok(Some(NO_ADAPTER_AT_THE_FLOOR));
            };
            let layer = layer_of(&made.parent)?;
            check!(
                layer.maximumDrawableCount() == count as usize,
                "a layer made with {count} images has them"
            )?;
            let surface = some(made.surface.as_mut(), "the surface")?;
            must(surface.configure(&desc), "configure, the same number")?;
            check!(
                layer.maximumDrawableCount() == count as usize && surface.desc() == desc,
                "the layer keeps its number of images"
            )?;
        }
        let Some(opened) = device(api)? else {
            return Ok(Some(NO_ADAPTER_AT_THE_FLOOR));
        };
        let parent = new_view(main, 0.0, 0.0, SIDE, SIDE);
        for refused in REFUSED_IMAGES {
            let desc = LayerDesc {
                images: Some(image_count(refused)?),
                ..COPY_LAYER
            };
            let made = surface_of(
                &opened.device,
                &parent,
                &desc,
                TIMES,
                one_reserve(&opened.device)?,
                main,
            );
            check!(
                made.err() == Some(BridgeError::InvalidDescription),
                "a layer of {refused} images is refused"
            )?;
        }
        check!(
            subviews(&parent).is_empty(),
            "a surface refused leaves no view"
        )?;
        Ok(None)
    }

    /// `layer_images_lower_and_rise_at_configure` (F21): a layer made with three images, its three
    /// images taken; `configure` with two sets two on the layer, without an exception and without a
    /// new chain: the three images taken before are presented, then the acquisition goes on;
    /// `recreate`, then `configure` without a number, keep two; `configure` with three sets three
    /// again; images presented until the keeper of the times holds three without a time,
    /// `configure` with two lets the oldest go, counted (`without_time`). Then a layer made with
    /// two refuses three at `configure` (`gpu.invalid_description`, the number of the making
    /// passed), the layer as it was: the number of the making is the one read after it was set, so
    /// that a reading before the setting (three, the layer's own) fails here. On each path.
    fn layer_images_lower_and_rise_at_configure(main: MainThreadMarker) -> Ran {
        each_path(main, images_at_configure_on)
    }

    fn images_at_configure_on(main: MainThreadMarker, api: ApiPath) -> Ran {
        let three = LayerDesc {
            images: Some(image_count(THREE_IMAGES)?),
            ..COPY_LAYER
        };
        let two = LayerDesc {
            images: Some(image_count(TWO_IMAGES)?),
            ..COPY_LAYER
        };
        let Some(mut made) = made_with(main, api, &three)? else {
            return Ok(Some(NO_ADAPTER_AT_THE_FLOOR));
        };
        let layer = layer_of(&made.parent)?;
        let mut presenter = Presenter::new(&mut made.opened, COPY_LAYER.format, EXTENT)?;
        let device = &made.opened.device;
        let surface = some(made.surface.as_mut(), "the surface")?;
        let mut taken = Vec::with_capacity(THREE_IMAGES as usize);
        for _ in 0..THREE_IMAGES {
            taken.push(some(
                surface.acquire(),
                "an image of the layer made with three",
            )?);
        }
        must(surface.configure(&two), "configure, two images")?;
        check!(
            layer.maximumDrawableCount() == TWO_IMAGES as usize,
            "the layer has two images after `configure` with two"
        )?;
        for image in taken {
            let presented = presenter.present(device, surface, image, None)?;
            check!(
                presented == Ok(()),
                "an image taken before the number was lowered is presented"
            )?;
        }
        let image = some(surface.acquire(), "an image after the number was lowered")?;
        must(
            presenter.present(device, surface, image, None)?,
            "the image after the number was lowered",
        )?;
        surface.recreate();
        must(
            surface.configure(&COPY_LAYER),
            "configure, without a number",
        )?;
        check!(
            layer.maximumDrawableCount() == TWO_IMAGES as usize && surface.desc() == two,
            "`recreate` and `configure` without a number keep two images"
        )?;
        must(surface.configure(&three), "configure, three images")?;
        check!(
            layer.maximumDrawableCount() == THREE_IMAGES as usize && surface.desc() == three,
            "the layer has three images again after `configure` with three"
        )?;
        // Images presented until the keeper of the times lets one go past three: then it holds
        // three, none with a time (the view is in no window, so no image shows).
        let full = surface.counters().without_time;
        let start = Instant::now();
        while surface.counters().without_time == full {
            check!(
                start.elapsed() < FAULT_DELAY,
                "the keeper of the times never held three images"
            )?;
            let image = some(surface.acquire(), "an image of three again")?;
            must(presenter.present(device, surface, image, None)?, "present")?;
            // Reads the images presented, back once their batch is done.
            surface.link_update();
        }
        let before = surface.counters().without_time;
        must(surface.configure(&two), "configure, two images again")?;
        check!(
            surface.counters().without_time == before + 1,
            "the oldest image kept past the lowered number is let go, counted"
        )?;
        let Some(made_two) = made_with(main, api, &two)? else {
            return Ok(Some(NO_ADAPTER_AT_THE_FLOOR));
        };
        let layer = layer_of(&made_two.parent)?;
        let mut surface = some(made_two.surface, "the surface made with two")?;
        check!(
            surface.configure(&three) == Err(BridgeError::InvalidDescription),
            "three images are refused by `configure` on a layer made with two"
        )?;
        check!(
            layer.maximumDrawableCount() == TWO_IMAGES as usize && surface.desc() == two,
            "the layer made with two keeps them"
        )?;
        Ok(None)
    }

    /// `configure_makes_no_new_chain` (under Metal, the generation moves on at `recreate` only):
    /// - an image taken, then a `configure` that changes the opacity: the image is presented;
    /// - an image let go unpresented, held, then a `configure` that changes the opacity: the next
    ///   acquisition gives it again, and it is presented;
    /// - an image taken, then a `configure` that changes the format: the image is refused by the
    ///   guard of the size, the format and the path (`gpu.surface.image_stale`), not as an image of
    ///   a chain passed;
    /// - an image taken, then a `configure` that changes the format, then the image let go
    ///   unpresented: the next acquisition passes it, and gives an image that is presented;
    /// - on a layer of the path `compose`, an image taken, then a `configure` to the path `copy`:
    ///   the image, `framebufferOnly`, which the path `copy` cannot write, is refused by the same
    ///   guard, never copied into (the path `compose` takes an image of either kind).
    ///
    /// On each path.
    fn configure_makes_no_new_chain(main: MainThreadMarker) -> Ran {
        each_path(main, no_new_chain_on)
    }

    fn no_new_chain_on(main: MainThreadMarker, api: ApiPath) -> Ran {
        let Some((mut made, mut presenter)) = made_presenting(main, api)? else {
            return Ok(Some(NO_ADAPTER_AT_THE_FLOOR));
        };
        let device = &made.opened.device;
        let surface = some(made.surface.as_mut(), "the surface")?;
        let image = some(surface.acquire(), "an image")?;
        let see_through = LayerDesc {
            opaque: false,
            ..COPY_LAYER
        };
        must(surface.configure(&see_through), "configure, not opaque")?;
        check!(
            presenter.present(device, surface, image, None)? == Ok(()),
            "an image taken before a change of the opacity is presented"
        )?;
        let image = some(surface.acquire(), "an image")?;
        let held = image.drawable_id();
        drop(image);
        must(surface.configure(&COPY_LAYER), "configure, opaque")?;
        let image = some(surface.acquire(), "the image held")?;
        check!(
            image.drawable_id() == held,
            "an image held across a change of the opacity is given again"
        )?;
        check!(
            presenter.present(device, surface, image, None)? == Ok(()),
            "the image held across a change of the opacity is presented"
        )?;
        let image = some(surface.acquire(), "an image")?;
        must(surface.configure(&WIDE_LAYER), "configure, another format")?;
        check!(
            presenter.present(device, surface, image, None)? == Err(BridgeError::SurfaceImageStale),
            "an image taken before a change of the format is refused by the guard of the format"
        )?;
        let image = some(surface.acquire(), "an image of the format now")?;
        must(
            surface.configure(&COPY_LAYER),
            "configure, the format before",
        )?;
        drop(image);
        let image = some(surface.acquire(), "an image after the image unfit let go")?;
        check!(
            presenter.present(device, surface, image, None)? == Ok(()),
            "an image let go after a change of the format is never given again"
        )?;
        let (_parent, mut drawn) = compose_surface(main, device)?;
        let image = some(drawn.acquire(), "an image to draw")?;
        must(drawn.configure(&COPY_LAYER), "configure, the path copy")?;
        check!(
            presenter.present(device, &mut drawn, image, None)?
                == Err(BridgeError::SurfaceImageStale),
            "an image taken on the path compose is refused by the guard of the path"
        )?;
        Ok(None)
    }

    /// `display_sync_off_is_immediate_on_macos` (F21): a surface made with the synchronisation
    /// with the display off has a layer that does not wait for the display (the mode `Immediate`);
    /// `configure` turns it on (the mode `Fifo`), then off again.
    /// Each way is set, so the test fails whatever the default of the class is. On each path.
    fn display_sync_off_is_immediate_on_macos(main: MainThreadMarker) -> Ran {
        each_path(main, display_sync_on)
    }

    fn display_sync_on(main: MainThreadMarker, api: ApiPath) -> Ran {
        let immediate = LayerDesc {
            display_sync: false,
            ..COPY_LAYER
        };
        switch_follows_configure(
            (main, api),
            &immediate,
            |layer| layer.displaySyncEnabled(),
            [
                "a layer made without the synchronisation",
                "configure, synchronised",
                "a layer set synchronised",
                "configure, immediate",
                "a layer set without the synchronisation again",
            ],
        )
    }

    /// `present_output_follows_the_layer_path` (F21): on a layer of the path `copy`, a
    /// presentation without an output is refused (`gpu.invalid_description`) and the image is held,
    /// then presented with one; on a layer of the path `compose`, a presentation with an output is
    /// refused the same way, and one without is refused by `gpu.path_blocked` (the path is not yet
    /// written), the image held each time. On each path.
    fn present_output_follows_the_layer_path(main: MainThreadMarker) -> Ran {
        each_path(main, present_output_on)
    }

    fn present_output_on(main: MainThreadMarker, api: ApiPath) -> Ran {
        let Some((mut made, mut presenter)) = made_presenting(main, api)? else {
            return Ok(Some(NO_ADAPTER_AT_THE_FLOOR));
        };
        let device = &made.opened.device;
        let surface = some(made.surface.as_mut(), "the surface")?;
        let image = some(surface.acquire(), "an image")?;
        let first = image.drawable_id();
        let mut batch = presenter.open(device)?;
        check!(
            batch.present(device, surface, None, image, None)
                == Err(BridgeError::InvalidDescription),
            "a copy without an output is refused"
        )?;
        presenter.submit(device, batch)?;
        let image = some(surface.acquire(), "the image held")?;
        check!(image.drawable_id() == first, "the image refused is held")?;
        must(
            presenter.present(device, surface, image, None)?,
            "a copy with its output",
        )?;
        let (_parent, mut drawn) = compose_surface(main, device)?;
        let image = some(drawn.acquire(), "an image to draw")?;
        let first = image.drawable_id();
        let mut batch = presenter.open(device)?;
        let presented = batch.present(device, &mut drawn, Some(presenter.texture), image, None);
        presenter.submit(device, batch)?;
        check!(
            presented == Err(BridgeError::InvalidDescription),
            "a composition with an output is refused"
        )?;
        let image = some(drawn.acquire(), "the image held")?;
        check!(image.drawable_id() == first, "the image refused is held")?;
        must(
            compose_present(device, &mut drawn, &mut presenter, image)?,
            "a composition without an output",
        )?;
        Ok(None)
    }

    /// `the_layer_holds_the_image_presented_byte_for_byte` (P1.19 of the presentation): on a layer
    /// of the path `copy`, never shown, the image the layer gives to the screen holds, once
    /// presented, every byte of the output image, a pattern no clear writes. On each path. Fault
    /// seen failing, under Metal 4: the copy into the image of the layer left out.
    #[cfg(all(feature = "test-support", debug_assertions))]
    fn the_layer_holds_the_image_presented_byte_for_byte(main: MainThreadMarker) -> Ran {
        each_path(main, layer_holds_on)
    }

    #[cfg(not(all(feature = "test-support", debug_assertions)))]
    fn the_layer_holds_the_image_presented_byte_for_byte(_: MainThreadMarker) -> Ran {
        Ok(Some("asks the feature `test-support`"))
    }

    #[cfg(all(feature = "test-support", debug_assertions))]
    fn layer_holds_on(main: MainThreadMarker, api: ApiPath) -> Ran {
        use t3dd_metal_bridge::{
            BufferDesc, BufferToTexture, BufferUsage, ReadOutcome, ReadSource, RegionOutcome,
        };
        /// Fixed (test): the bytes of the pattern before it starts again: a prime, so that no two
        /// rows of the image are the same.
        const PATTERN_TURN: usize = 251;
        let row = u64::from(PIXELS) * COPY_LAYER.format.texel_bytes();
        let bytes = row * u64::from(PIXELS);
        let options = OpenOptions {
            readback_slot_bytes: bytes,
            ..options(api)
        };
        let Some(mut opened) = device_with(api, &options)? else {
            return Ok(Some(NO_ADAPTER_AT_THE_FLOOR));
        };
        let ring = must(
            opened.device.create_upload_ring(
                &BufferDesc {
                    bytes,
                    kind: MemoryKind::Upload,
                    usage: BufferUsage::COPY_SOURCE,
                    upload_ring: true,
                },
                NonZeroUsize::MIN,
            ),
            "the upload ring",
        )?;
        let output = must(
            opened.device.create_texture(&TextureDesc {
                width: PIXELS,
                height: PIXELS,
                format: COPY_LAYER.format,
                usage: TextureUsage::COPY_SOURCE.with(TextureUsage::COPY_DESTINATION),
                kind: MemoryKind::Device,
            }),
            "the output image",
        )?;
        let mut presenter = Presenter::new(&mut opened, COPY_LAYER.format, EXTENT)?;
        let device = &opened.device;
        let (_parent, mut surface) =
            surface_on(main, device, &COPY_LAYER, TIMES, "the surface is made")?;
        let pattern: Vec<u8> = (0..PATTERN_TURN)
            .filter_map(|byte| u8::try_from(byte).ok())
            .cycle()
            .take(must(usize::try_from(bytes), "the bytes of the image")?)
            .collect();
        check!(
            ring.begin_region(device, 0, None) == Ok(RegionOutcome::Opened),
            "the region of the bytes sent opens"
        )?;
        let mut slice = must(ring.upload_slice(0, pattern.len()), "the bytes sent")?;
        for (cell, byte) in slice.bytes().iter_mut().zip(&pattern) {
            cell.write(*byte);
        }
        let source_offset = slice.offset();
        drop(slice);
        let image = some(surface.acquire(), "an image")?;
        let held = must(
            t3dd_metal_bridge::test_kit::texture_of(device, &image, COPY_LAYER.format),
            "the texture of the image",
        )?;
        let mut batch = open_in(device, &mut presenter.pool)?;
        let sent = BufferToTexture {
            source: ring.slot(),
            source_offset,
            bytes_per_row: row,
            destination: output,
            origin: [0, 0],
            extent: [PIXELS, PIXELS],
        };
        must(
            batch.copy_buffer_to_texture(device, &sent),
            "the output written",
        )?;
        let cut = Cut {
            before: PassKinds::COPY,
            after: PassKinds::COPY,
        };
        must(batch.cut(device, &cut), "the cut")?;
        must(
            batch.present(device, &mut surface, Some(output), image, None),
            "the presentation",
        )?;
        presenter.submit(device, batch)?;
        let slot = must(device.readback_slot(0), "a slot to read back in")?;
        let mut batch = open_in(device, &mut presenter.pool)?;
        let whole = ReadSource::Texture {
            texture: held,
            origin: [0, 0],
            extent: [PIXELS, PIXELS],
            bytes_per_row: row,
        };
        must(batch.read_back(device, whole, slot), "the reading back")?;
        presenter.submit(device, batch)?;
        let ReadOutcome::Ready(read) = must(device.try_take(slot), "the bytes read")? else {
            return Err("the bytes read back are there once the card ended".to_owned());
        };
        check!(
            read.bytes() == pattern,
            "the image of the layer holds the bytes of the output"
        )?;
        Ok(None)
    }

    /// Clears the inscription of `image` of the surface `drawn`, on the path `compose`, then
    /// presents `image` in the same batch, nothing copied; submits, and waits for the GPU. Gives
    /// the refusal of `present`, if any.
    fn compose_present(
        device: &BridgeDevice,
        drawn: &mut BridgeSurface,
        presenter: &mut Presenter,
        image: SurfaceImage,
    ) -> Result<Result<(), BridgeError>, String> {
        let (_, slot, _) = some(
            must(image.slot(), "the inscription of the image")?,
            "an inscription on the path compose",
        )?;
        let mut batch = open_in(device, &mut presenter.pool)?;
        must(batch.clear(device, slot, CLEAR), "the image written")?;
        let presented = batch.present(device, drawn, None, image, None);
        presenter.submit(device, batch)?;
        Ok(presented)
    }

    /// One turn of a surface on the path `compose`: an image acquired, its inscription written and
    /// presented; gives its place, its slot and whether its inscription is new.
    fn compose_turn(
        device: &BridgeDevice,
        drawn: &mut BridgeSurface,
        presenter: &mut Presenter,
    ) -> Result<(u32, NativeSlot, bool), String> {
        let image = some(drawn.acquire(), "an image to draw")?;
        let inscribed = some(
            must(image.slot(), "the inscription of the image")?,
            "an inscription on the path compose",
        )?;
        must(
            compose_present(device, drawn, presenter, image)?,
            "a composition",
        )?;
        Ok(inscribed)
    }

    /// The turns that prime a chain of the path `compose`: every image of the layer acquired at
    /// once, then each presented, its texture inscribed; then each acquired and presented once
    /// more. Core Animation makes the texture of an image the first time it has none free: turns
    /// that each present before the next acquisition may be given two textures over and over, and
    /// the last only later, once the compositor holds the others longer (seen under a loaded
    /// machine). Held at once, the images are given every texture of the layer.
    fn primed(
        device: &BridgeDevice,
        drawn: &mut BridgeSurface,
        presenter: &mut Presenter,
    ) -> Result<(), String> {
        take_all_and_present(device, drawn, presenter)?;
        for _ in 0..drawn.made_images() {
            compose_turn(device, drawn, presenter)?;
        }
        Ok(())
    }

    /// `compose_presents_the_drawn_image_without_a_copy`: on the path `compose`, the texture of an
    /// image acquired is inscribed in the table, a render target a batch writes before it presents
    /// the image, nothing copied; new at its first acquisition, counted (`fresh_images`); the
    /// boundary refuses to retire it, its surface alone does; on the path `copy`, nothing is
    /// inscribed. On each path. Faults seen failing: the inscription skipped, `slot` gives none;
    /// the retirement by the caller let through, `retire` accepts it.
    fn compose_presents_the_drawn_image_without_a_copy(main: MainThreadMarker) -> Ran {
        each_path(main, compose_inscribed_on)
    }

    fn compose_inscribed_on(main: MainThreadMarker, api: ApiPath) -> Ran {
        let Some((mut made, mut presenter)) = made_presenting(main, api)? else {
            return Ok(Some(NO_ADAPTER_AT_THE_FLOOR));
        };
        let device = &made.opened.device;
        let copied = some(
            made.surface.as_mut().and_then(BridgeSurface::acquire),
            "an image to copy into",
        )?;
        check!(
            copied.slot() == Ok(None),
            "nothing is inscribed on the path copy"
        )?;
        let surface = some(made.surface.as_mut(), "the surface")?;
        check!(
            surface.counters().fresh_images == 0,
            "no inscription counted on the path copy"
        )?;
        drop(copied);
        let (_parent, mut drawn) = compose_surface(main, device)?;
        let image = some(drawn.acquire(), "an image to draw")?;
        let (_, slot, fresh) = some(
            must(image.slot(), "the inscription of the image")?,
            "an inscription on the path compose",
        )?;
        check!(fresh, "the first inscription is new")?;
        check!(
            drawn.counters().fresh_images == 1,
            "the new inscription is counted"
        )?;
        check!(
            device.retire(slot) == Err(BridgeError::UsageMismatch),
            "the caller cannot retire a texture of a layer"
        )?;
        must(
            compose_present(device, &mut drawn, &mut presenter, image)?,
            "the image written and presented",
        )?;
        Ok(None)
    }

    /// `a_texture_that_comes_back_is_not_inscribed_again`: once a chain of the path `compose` is
    /// primed, Core Animation gives its textures again, and each comes back to its place and its
    /// slot, nothing inscribed anew, over every round. On each path. Fault seen failing: the
    /// look-up by address skipped, every acquisition is a new inscription and `fresh_images` grows.
    fn a_texture_that_comes_back_is_not_inscribed_again(main: MainThreadMarker) -> Ran {
        each_path(main, comes_back_on)
    }

    fn comes_back_on(main: MainThreadMarker, api: ApiPath) -> Ran {
        let Some((made, mut presenter)) = made_presenting(main, api)? else {
            return Ok(Some(NO_ADAPTER_AT_THE_FLOOR));
        };
        let device = &made.opened.device;
        let (_parent, mut drawn) = compose_surface(main, device)?;
        primed(device, &mut drawn, &mut presenter)?;
        let fresh = drawn.counters().fresh_images;
        check!(
            fresh == u64::from(drawn.made_images()),
            "a primed chain is inscribed once per image of the layer"
        )?;
        let mut seen: Vec<Option<NativeSlot>> = vec![None; drawn.made_images() as usize];
        for _ in 0..ROUNDS {
            let (place, slot, anew) = compose_turn(device, &mut drawn, &mut presenter)?;
            check!(!anew, "a texture that comes back is not inscribed anew")?;
            let kept = some(seen.get_mut(place as usize), "a place of the surface")?;
            check!(
                kept.get_or_insert(slot) == &slot,
                "a place keeps its slot while its texture comes back"
            )?;
        }
        check!(
            drawn.counters().fresh_images == fresh,
            "no inscription is made once the chain is primed"
        )?;
        Ok(None)
    }

    /// The reason a test that holds a batch on the GPU is skipped: the brake is built with the
    /// option `hold-on-gpu` and the debug assertions alone.
    #[cfg(not(all(feature = "hold-on-gpu", debug_assertions)))]
    const NEEDS_THE_HOLD: &str =
        "the brake of the GPU needs the option hold-on-gpu and the debug assertions";

    /// `an_acquired_texture_leaves_the_table_after_its_last_submission`
    /// (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/042-gpu-suite-metal-pont-l1-frontiere-metal.md`
    /// §14): the inscription of an image whose batch is held on the GPU is retired by `recreate`,
    /// and stays in the table (retired, not given back) over every service point while that batch
    /// is not done; once it is, the service point gives it back; the next acquisition inscribes the
    /// textures anew; the end of the surface retires its inscriptions the same way. On each path.
    /// Faults seen failing: the retirement given back without its epoch (`give_never_named` in the
    /// service point), the slot is given back while its batch is held; the inscriptions kept by
    /// `recreate`, the old slot is still live.
    fn an_acquired_texture_leaves_the_table_after_its_last_submission(
        main: MainThreadMarker,
    ) -> Ran {
        #[cfg(all(feature = "hold-on-gpu", debug_assertions))]
        {
            each_path(main, leaves_after_its_submission_on)
        }
        #[cfg(not(all(feature = "hold-on-gpu", debug_assertions)))]
        {
            let _ = main;
            Ok(Some(NEEDS_THE_HOLD))
        }
    }

    #[cfg(all(feature = "hold-on-gpu", debug_assertions))]
    fn leaves_after_its_submission_on(main: MainThreadMarker, api: ApiPath) -> Ran {
        let Some((mut made, mut presenter)) = made_presenting(main, api)? else {
            return Ok(Some(NO_ADAPTER_AT_THE_FLOOR));
        };
        let (_parent, mut drawn) = compose_surface(main, &made.opened.device)?;
        // Primed, and the epochs moved on past the first by the service point, so that the epoch
        // of the retirement below is not the first one by chance.
        primed(&made.opened.device, &mut drawn, &mut presenter)?;
        for _ in 0..ROUNDS {
            must(
                made.opened.service.service(&made.opened.device),
                "the service point",
            )?;
        }
        let image = some(drawn.acquire(), "an image to draw")?;
        let (_, before, _) = some(
            must(image.slot(), "the inscription of the image")?,
            "an inscription on the path compose",
        )?;
        let device = &made.opened.device;
        let mut batch = open_in(device, &mut presenter.pool)?;
        let hold = must(batch.hold_until_released(device), "the hold")?;
        must(batch.clear(device, before, CLEAR), "the image written")?;
        must(
            batch.present(device, &mut drawn, None, image, None),
            "the image presented",
        )?;
        presenter.batches.push(batch);
        let value = must(
            device.submit(&mut presenter.batches, &[], &mut presenter.spent),
            "the submission",
        )?;
        drawn.recreate();
        check!(
            made.opened.device.is_ready(before) == Err(BridgeError::NotLive),
            "an inscription of the chain before is retired by recreate"
        )?;
        for _ in 0..ROUNDS {
            must(
                made.opened.service.service(&made.opened.device),
                "the service point",
            )?;
        }
        check!(
            made.opened.device.is_ready(before) == Err(BridgeError::NotLive),
            "an inscription stays in the table while a batch that names it is not done"
        )?;
        hold.release();
        let queue = must(made.opened.device.queue(0), "the queue")?;
        let start = Instant::now();
        while made.opened.device.completed(queue) < value {
            check!(
                start.elapsed() < FAULT_DELAY,
                "the GPU never reached the submission"
            )?;
            std::thread::yield_now();
        }
        while let Some(parts) = presenter.spent.pop() {
            must(
                presenter.pool.recycle(parts),
                "the parts back to their pool",
            )?;
        }
        given_back(&mut made.opened, before)?;
        let fresh = drawn.counters().fresh_images;
        let (_, after, anew) = compose_turn(&made.opened.device, &mut drawn, &mut presenter)?;
        check!(anew, "the textures of the new chain are inscribed anew")?;
        check!(
            drawn.counters().fresh_images == fresh + 1,
            "the inscription anew is counted"
        )?;
        drop(drawn);
        check!(
            made.opened.device.is_ready(after) == Err(BridgeError::NotLive),
            "an inscription is retired by the end of its surface"
        )?;
        given_back(&mut made.opened, after)?;
        Ok(None)
    }

    /// A surface of the path `compose` whose three textures are inscribed: its device, its
    /// presenter, and the slots of its three inscriptions.
    struct ThreeInscribed {
        made: Made,
        presenter: Presenter,
        drawn: BridgeSurface,
        slots: Vec<NativeSlot>,
    }

    /// A surface of the path `compose` of three images, on a device of `api`, and the three
    /// slots of three images taken at once, each written and presented: the three textures of the
    /// layer inscribed.
    fn three_inscribed(
        main: MainThreadMarker,
        api: ApiPath,
    ) -> Result<Option<ThreeInscribed>, String> {
        let three = LayerDesc {
            final_copy: FinalCopy::Compose,
            images: Some(image_count(THREE_IMAGES)?),
            ..COPY_LAYER
        };
        let Some(mut made) = made_with(main, api, &three)? else {
            return Ok(None);
        };
        let mut presenter = Presenter::new(&mut made.opened, COPY_LAYER.format, EXTENT)?;
        let mut drawn = some(made.surface.take(), "the surface")?;
        let slots = take_all_and_present(&made.opened.device, &mut drawn, &mut presenter)?;
        check!(
            drawn.counters().fresh_images == u64::from(THREE_IMAGES),
            "three images out at once inscribe three textures"
        )?;
        Ok(Some(ThreeInscribed {
            made,
            presenter,
            drawn,
            slots,
        }))
    }

    /// Takes as many images of `drawn` at once as its layer had at its making, then writes and
    /// presents each; gives their slots.
    fn take_all_and_present(
        device: &BridgeDevice,
        drawn: &mut BridgeSurface,
        presenter: &mut Presenter,
    ) -> Result<Vec<NativeSlot>, String> {
        let mut taken = Vec::with_capacity(drawn.made_images() as usize);
        for _ in 0..drawn.made_images() {
            taken.push(some(drawn.acquire(), "an image of the layer")?);
        }
        let mut slots = Vec::with_capacity(taken.len());
        for image in taken {
            let (_, slot, _) = some(
                must(image.slot(), "the inscription of the image")?,
                "an inscription on the path compose",
            )?;
            slots.push(slot);
            must(
                compose_present(device, drawn, presenter, image)?,
                "an image presented",
            )?;
        }
        Ok(slots)
    }

    /// The number of images in service set on `drawn`, the rest of the layer kept.
    fn images_in_service(drawn: &mut BridgeSurface, count: u32) -> Result<(), String> {
        let desc = LayerDesc {
            images: Some(image_count(count)?),
            ..drawn.desc()
        };
        must(drawn.configure(&desc), "configure, the number of images")
    }

    /// `an_image_taken_before_a_lowering_keeps_its_place`: on the path `compose`, an image taken
    /// before `configure` lowers the number of images stays valid: its slot is live, written and
    /// presented. On each path. Fault seen failing: `configure` that retires the inscriptions when
    /// the number changes, the slot is retired and its write refused.
    fn an_image_taken_before_a_lowering_keeps_its_place(main: MainThreadMarker) -> Ran {
        each_path(main, kept_at_lowering_on)
    }

    fn kept_at_lowering_on(main: MainThreadMarker, api: ApiPath) -> Ran {
        let Some(ThreeInscribed {
            made,
            mut presenter,
            mut drawn,
            ..
        }) = three_inscribed(main, api)?
        else {
            return Ok(Some(NO_ADAPTER_AT_THE_FLOOR));
        };
        let image = some(drawn.acquire(), "an image to draw")?;
        images_in_service(&mut drawn, TWO_IMAGES)?;
        check!(
            image.slot().is_ok_and(|inscribed| {
                inscribed.is_some_and(|(_, slot, _)| made.opened.device.is_ready(slot) == Ok(true))
            }),
            "the inscription of an image taken before a lowering stays live"
        )?;
        must(
            compose_present(&made.opened.device, &mut drawn, &mut presenter, image)?,
            "the image taken before the lowering written and presented",
        )?;
        Ok(None)
    }

    /// `a_raised_number_retires_nothing`: on the path `compose`, a number lowered then raised again
    /// before a whole turn of the lowered number retires no inscription and makes none, then and
    /// over the turns that follow: every slot stays live and the count of the inscriptions does not
    /// move. On each path. Fault seen failing: `configure` that retires the inscriptions when the
    /// number changes, the slots are retired.
    fn a_raised_number_retires_nothing(main: MainThreadMarker) -> Ran {
        each_path(main, raised_on)
    }

    fn raised_on(main: MainThreadMarker, api: ApiPath) -> Ran {
        let Some(ThreeInscribed {
            made,
            mut presenter,
            mut drawn,
            slots,
        }) = three_inscribed(main, api)?
        else {
            return Ok(Some(NO_ADAPTER_AT_THE_FLOOR));
        };
        images_in_service(&mut drawn, TWO_IMAGES)?;
        images_in_service(&mut drawn, THREE_IMAGES)?;
        for _ in 0..THREE_IMAGES {
            compose_turn(&made.opened.device, &mut drawn, &mut presenter)?;
        }
        check!(
            slots
                .iter()
                .all(|&slot| made.opened.device.is_ready(slot) == Ok(true)),
            "a number raised retires no inscription"
        )?;
        check!(
            drawn.counters().fresh_images == u64::from(THREE_IMAGES),
            "a number raised makes no inscription"
        )?;
        Ok(None)
    }

    /// `a_held_return_does_not_close_the_turn`: on the path `compose`, three textures inscribed,
    /// the number lowered to two; an image given by Core Animation, let go, then taken again from
    /// the way of the held images and presented: two acquisitions, one texture given by Core
    /// Animation, so the turn is not whole and every inscription stays live. On each path. Fault
    /// seen failing: the return counted in the turn, which closes and retires the places not taken.
    fn a_held_return_does_not_close_the_turn(main: MainThreadMarker) -> Ran {
        each_path(main, held_return_on)
    }

    fn held_return_on(main: MainThreadMarker, api: ApiPath) -> Ran {
        let Some(ThreeInscribed {
            made,
            mut presenter,
            mut drawn,
            slots,
        }) = three_inscribed(main, api)?
        else {
            return Ok(Some(NO_ADAPTER_AT_THE_FLOOR));
        };
        images_in_service(&mut drawn, TWO_IMAGES)?;
        drop(some(drawn.acquire(), "an image given by Core Animation")?);
        let image = some(drawn.acquire(), "the image held, taken again")?;
        must(
            compose_present(&made.opened.device, &mut drawn, &mut presenter, image)?,
            "the image taken again written and presented",
        )?;
        check!(
            slots
                .iter()
                .all(|&slot| made.opened.device.is_ready(slot) == Ok(true)),
            "a return by the way of the held images does not close the turn"
        )?;
        Ok(None)
    }

    /// `a_held_image_keeps_its_place_at_the_end_of_a_turn`: on the path `compose`, three textures
    /// inscribed, the number lowered to two, an image taken and kept, and the turn armed again
    /// after it (raised, then lowered); a whole turn goes by without taking that image again: its
    /// place, held, is not retired, and the image is written and presented after the turn. On each
    /// path. Fault seen failing: the hold not read at the end of the turn, the place retired and
    /// the write of its slot refused.
    fn a_held_image_keeps_its_place_at_the_end_of_a_turn(main: MainThreadMarker) -> Ran {
        each_path(main, held_at_turn_end_on)
    }

    fn held_at_turn_end_on(main: MainThreadMarker, api: ApiPath) -> Ran {
        let Some(ThreeInscribed {
            made,
            mut presenter,
            mut drawn,
            ..
        }) = three_inscribed(main, api)?
        else {
            return Ok(Some(NO_ADAPTER_AT_THE_FLOOR));
        };
        // Lowered before the image is kept, so that no acquisition of the turn waits for a
        // texture of the layer; raised and lowered again once it is kept, so that the turn starts
        // after its acquisition and judges its place.
        images_in_service(&mut drawn, TWO_IMAGES)?;
        let kept = some(drawn.acquire(), "an image kept through the turn")?;
        images_in_service(&mut drawn, THREE_IMAGES)?;
        images_in_service(&mut drawn, TWO_IMAGES)?;
        for _ in 0..TWO_IMAGES {
            compose_turn(&made.opened.device, &mut drawn, &mut presenter)?;
        }
        check!(
            kept.slot().is_ok_and(|inscribed| {
                inscribed.is_some_and(|(_, slot, _)| made.opened.device.is_ready(slot) == Ok(true))
            }),
            "a place held at the end of a turn is not retired"
        )?;
        must(
            compose_present(&made.opened.device, &mut drawn, &mut presenter, kept)?,
            "the image kept written and presented after the turn",
        )?;
        Ok(None)
    }

    /// `an_image_whose_place_was_retired_is_refused`: an image taken on the path `compose`, then
    /// the layer set to `copy` and back to `compose`, or to another format and back: its place was
    /// retired between, and the image, which no batch could write through a slot alive, is refused
    /// by `gpu.surface.image_stale` and let go. On each path. Fault seen failing: the check that
    /// the place still holds the slot of the image replaced by a check of its inscription alone,
    /// the image is presented.
    fn an_image_whose_place_was_retired_is_refused(main: MainThreadMarker) -> Ran {
        each_path(main, place_retired_on)
    }

    fn place_retired_on(main: MainThreadMarker, api: ApiPath) -> Ran {
        let Some((made, mut presenter)) = made_presenting(main, api)? else {
            return Ok(Some(NO_ADAPTER_AT_THE_FLOOR));
        };
        let device = &made.opened.device;
        let (_parent, mut drawn) = compose_surface(main, device)?;
        let compose = drawn.desc();
        let away = [
            LayerDesc {
                final_copy: FinalCopy::Copy,
                ..compose
            },
            LayerDesc {
                format: WIDE_LAYER.format,
                ..compose
            },
        ];
        for there in away {
            let image = some(drawn.acquire(), "an image to draw")?;
            check!(
                image.slot().is_ok_and(|inscribed| inscribed.is_some()),
                "the image is inscribed"
            )?;
            must(drawn.configure(&there), "configure, away")?;
            must(drawn.configure(&compose), "configure, back")?;
            let mut batch = open_in(device, &mut presenter.pool)?;
            let presented = batch.present(device, &mut drawn, None, image, None);
            presenter.submit(device, batch)?;
            check!(
                presented == Err(BridgeError::SurfaceImageStale),
                "an image whose place was retired by {there:?} is refused"
            )?;
        }
        Ok(None)
    }

    /// `a_place_in_excess_is_given_back_after_a_turn`: on the path `compose`, three textures
    /// inscribed, the number lowered to two: after one acquisition, every inscription is still
    /// live; once a whole turn of two acquisitions went by, the inscriptions no acquisition took
    /// again are retired, at least one, and the service point gives them back, while those taken
    /// again stay live. On each path. Fault seen failing: no retirement after the lowering, the
    /// place in excess stays live.
    fn a_place_in_excess_is_given_back_after_a_turn(main: MainThreadMarker) -> Ran {
        each_path(main, excess_on)
    }

    fn excess_on(main: MainThreadMarker, api: ApiPath) -> Ran {
        let Some(ThreeInscribed {
            mut made,
            mut presenter,
            mut drawn,
            slots,
        }) = three_inscribed(main, api)?
        else {
            return Ok(Some(NO_ADAPTER_AT_THE_FLOOR));
        };
        images_in_service(&mut drawn, TWO_IMAGES)?;
        let (_, first, _) = compose_turn(&made.opened.device, &mut drawn, &mut presenter)?;
        check!(
            slots
                .iter()
                .all(|&slot| made.opened.device.is_ready(slot) == Ok(true)),
            "no inscription is retired before a whole turn of the new number"
        )?;
        let (_, second, _) = compose_turn(&made.opened.device, &mut drawn, &mut presenter)?;
        let (kept, excess): (Vec<NativeSlot>, Vec<NativeSlot>) = slots
            .into_iter()
            .partition(|&slot| slot == first || slot == second);
        check!(!excess.is_empty(), "a place no acquisition took again")?;
        for &slot in &kept {
            check!(
                made.opened.device.is_ready(slot) == Ok(true),
                "an inscription taken again in the turn stays live"
            )?;
        }
        for slot in excess {
            check!(
                made.opened.device.is_ready(slot) == Err(BridgeError::NotLive),
                "an inscription no acquisition took again in a turn is retired"
            )?;
            given_back(&mut made.opened, slot)?;
        }
        Ok(None)
    }

    /// `an_image_taken_on_copy_is_refused_on_compose` (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`): an
    /// image taken on the path `copy`, the layer then set to `compose`, has no inscription: its
    /// presentation is refused by `gpu.surface.image_stale` and the image let go; the next one is
    /// inscribed and presented. On each path. Fault seen failing: the check of the inscription
    /// left out of `present`, the image is presented without being drawn.
    fn an_image_taken_on_copy_is_refused_on_compose(main: MainThreadMarker) -> Ran {
        each_path(main, copy_then_compose_on)
    }

    fn copy_then_compose_on(main: MainThreadMarker, api: ApiPath) -> Ran {
        let Some((mut made, mut presenter)) = made_presenting(main, api)? else {
            return Ok(Some(NO_ADAPTER_AT_THE_FLOOR));
        };
        let device = &made.opened.device;
        let mut drawn = some(made.surface.take(), "the surface")?;
        let image = some(drawn.acquire(), "an image to copy into")?;
        check!(
            image.slot() == Ok(None),
            "nothing is inscribed on the path copy"
        )?;
        let compose = LayerDesc {
            final_copy: FinalCopy::Compose,
            ..COPY_LAYER
        };
        must(drawn.configure(&compose), "configure, the path compose")?;
        let mut batch = open_in(device, &mut presenter.pool)?;
        let presented = batch.present(device, &mut drawn, None, image, None);
        presenter.submit(device, batch)?;
        check!(
            presented == Err(BridgeError::SurfaceImageStale),
            "an image without an inscription is refused on the path compose"
        )?;
        let (_, _, anew) = compose_turn(device, &mut drawn, &mut presenter)?;
        check!(anew, "the next image is inscribed")?;
        Ok(None)
    }

    /// `no_inscription_once_the_device_is_gone`: a surface of the path `compose` that outlives its
    /// device gives images whose inscription is refused by `gpu.use_after_destroy`, nothing
    /// inscribed nor counted. On each path. Not seen by this test: the closing of the device before
    /// its table goes, a window no test can stop in; its refusal (`ServiceHome::is_open`) and the
    /// one of the table gone guard the same case, and the fault of either one alone leaves this
    /// test green.
    fn no_inscription_once_the_device_is_gone(main: MainThreadMarker) -> Ran {
        each_path(main, device_gone_on)
    }

    fn device_gone_on(main: MainThreadMarker, api: ApiPath) -> Ran {
        let Some(opened) = device(api)? else {
            return Ok(Some(NO_ADAPTER_AT_THE_FLOOR));
        };
        let (_parent, mut drawn) = compose_surface(main, &opened.device)?;
        drop(opened);
        let image = some(drawn.acquire(), "an image of the layer after its device")?;
        check!(
            image.slot() == Err(BridgeError::NotLive),
            "no inscription once the device is gone"
        )?;
        check!(
            drawn.counters().fresh_images == 0,
            "an inscription refused is not counted"
        )?;
        Ok(None)
    }

    /// `a_stale_slot_of_a_layer_texture_is_stale`: a slot of the device given back, whose rank now
    /// holds a texture of a layer, is refused by `retire` as stale, not as a texture of a layer:
    /// the generation is read first. On each path. Fault seen failing: the mark read before the
    /// generation, `UsageMismatch`.
    fn a_stale_slot_of_a_layer_texture_is_stale(main: MainThreadMarker) -> Ran {
        each_path(main, stale_layer_slot_on)
    }

    fn stale_layer_slot_on(main: MainThreadMarker, api: ApiPath) -> Ran {
        let Some((mut made, mut presenter)) = made_presenting(main, api)? else {
            return Ok(Some(NO_ADAPTER_AT_THE_FLOOR));
        };
        // The output of the presenter is left alone: a texture of its own, retired and given
        // back, gives its rank to the next creation, the inscription below.
        let gone = must(
            made.opened.device.create_texture(&TextureDesc {
                width: PIXELS,
                height: PIXELS,
                format: COPY_LAYER.format,
                usage: TextureUsage::RENDER_TARGET,
                kind: MemoryKind::Device,
            }),
            "a texture",
        )?;
        must(made.opened.device.retire(gone), "the texture retired")?;
        // Given back by its caller, in two steps (out of the residency set, then gone).
        let opened = &mut made.opened;
        let mut released = false;
        for _ in 0..ROUNDS {
            must(opened.service.service(&opened.device), "the service point")?;
            if opened.service.release(&opened.device, gone).is_ok() {
                released = true;
                break;
            }
        }
        check!(released, "the texture retired is given back")?;
        let (_parent, mut drawn) = compose_surface(main, &made.opened.device)?;
        let image = some(drawn.acquire(), "an image to draw")?;
        let (_, slot, _) = some(
            must(image.slot(), "the inscription of the image")?,
            "an inscription on the path compose",
        )?;
        check!(
            made.opened.device.retire(slot) == Err(BridgeError::UsageMismatch),
            "the caller cannot retire a texture of a layer"
        )?;
        check!(
            made.opened.device.retire(gone) == Err(BridgeError::StaleHandle),
            "a stale slot is refused as stale, whatever its rank holds now"
        )?;
        must(
            compose_present(&made.opened.device, &mut drawn, &mut presenter, image)?,
            "the image presented",
        )?;
        Ok(None)
    }

    /// Runs the service point of `opened` until the slot `retired` is given back (its generation
    /// moved on), at most `ROUNDS` times; the GPU is done with every batch already.
    fn given_back(opened: &mut OpenedDevice, retired: NativeSlot) -> Result<(), String> {
        for _ in 0..ROUNDS {
            must(opened.service.service(&opened.device), "the service point")?;
            if opened.device.is_ready(retired) == Err(BridgeError::StaleHandle) {
                return Ok(());
            }
        }
        Err("an inscription retired is never given back by the service point".to_owned())
    }

    /// `layer_texture_inscription_allocates_nothing` (« Sous Metal, l'essai
    /// d'allocation »): on a surface of the path `compose` whose view is in no window, after a
    /// chain that primes it, a turn (`acquire`, the inscription of a texture that comes back, its
    /// slot cleared and `NativeBatch::present` without an output) allocates nothing, over every
    /// round; no inscription is made anew. On each path. An allocation seen stops the lot: the
    /// textures are not taken again by Core Animation, to be measured.
    fn layer_texture_inscription_allocates_nothing(main: MainThreadMarker) -> Ran {
        if cfg!(debug_assertions) {
            return Ok(Some(UNDER_DEBUG_ASSERTIONS));
        }
        each_path(main, inscription_allocates_nothing_on)
    }

    fn inscription_allocates_nothing_on(main: MainThreadMarker, api: ApiPath) -> Ran {
        let Some(mut made) = made(main, api)? else {
            return Ok(Some(NO_ADAPTER_AT_THE_FLOOR));
        };
        prime_this_thread();
        let mut presenter = Presenter::new(&mut made.opened, COPY_LAYER.format, EXTENT)?;
        let device = &made.opened.device;
        let (_parent, mut drawn) = compose_surface(main, device)?;
        primed(device, &mut drawn, &mut presenter)?;
        let fresh = drawn.counters().fresh_images;
        let mut outcome = Ok(());
        let (counted, ()) = allocations(|| {
            outcome = (0..ROUNDS)
                .try_for_each(|_| compose_turn(device, &mut drawn, &mut presenter).map(|_| ()));
        });
        outcome?;
        check!(
            drawn.counters().fresh_images == fresh,
            "no inscription is made once the chain is primed"
        )?;
        check!(
            counted == 0,
            "acquire, the inscription or present on the path compose allocated"
        )?;
        Ok(None)
    }

    /// A device of the path `api` opened with [`RESERVE_POOLS`] and `queues` native queues, or
    /// `None` without an adapter at the floor that takes the path.
    fn reserve_device(api: ApiPath, queues: NonZeroUsize) -> Result<Option<OpenedDevice>, String> {
        let options = OpenOptions {
            queues,
            pools: RESERVE_POOLS,
            ..options(api)
        };
        device_with(api, &options)
    }

    /// The pools in the background reservoir of `queue`, read by the public calls: pools taken
    /// until the reservoir refuses, counted, then let go and put back by a service point (which
    /// also withdraws the reserves left to withdraw). Nothing grows: the reservoirs of
    /// [`RESERVE_POOLS`] start at their bound.
    fn background_pools(opened: &mut OpenedDevice, queue: NativeQueue) -> Result<usize, String> {
        let mut taken = Vec::new();
        loop {
            match opened.device.take_background_pool(queue) {
                Ok(pool) => taken.push(pool),
                Err(BackgroundRefusal::Exhausted(_)) => break,
                Err(refused) => return Err(format!("the background pool: {refused:?}")),
            }
        }
        let count = taken.len();
        drop(taken);
        must(opened.service.service(&opened.device), "the service point")?;
        Ok(count)
    }

    /// A surface of [`COPY_LAYER`] on `parent` with `reserves`.
    fn surface_with(
        device: &BridgeDevice,
        parent: &NSView,
        reserves: PresentReserves,
        main: MainThreadMarker,
    ) -> Result<BridgeSurface, BridgeError> {
        surface_of(device, parent, &COPY_LAYER, TIMES, reserves, main)
    }

    /// The making of a surface of `device` on `parent`, of [`EXTENT`], with `desc`, `times` and
    /// `reserves`: the one call of [`create_surface`] on a view of these tests.
    fn surface_of(
        device: &BridgeDevice,
        parent: &NSView,
        desc: &LayerDesc,
        times: SurfaceTimes,
        reserves: PresentReserves,
        main: MainThreadMarker,
    ) -> Result<BridgeSurface, BridgeError> {
        create_surface(
            device,
            &handle_of(parent),
            desc,
            EXTENT,
            times,
            reserves,
            main,
        )
    }

    /// `present_reserves_come_and_go_with_the_surface` (F21, F15): the reserves of presentation a
    /// surface brings join the background reservoir of their queue at its making and leave it at
    /// the service point after its end, within the places of the reserves of the queue. A queue
    /// past the queues of the device is refused first (`gpu.unknown_queue`), nothing made; then,
    /// the reservoir read: 1 at the start; 4 with a surface of 3 reserves; a surface of 1 more
    /// refused by `BridgeError::PoolExhausted` (`gpu.pool_exhausted`), nothing made, still 4; the
    /// first surface let go and one of 2 made before any service point (2 taken back), then 3
    /// after one; that one let go without any image presented, a service point first, then 1; a
    /// surface of 3 let go while a pool of the reservoir is kept in flight: the service point
    /// withdraws 2 and leaves 1 waiting, the background work still takes a pool without a
    /// refusal, and once the pools are back and a service point ran, 1; and a surface whose
    /// device closes first ends without a fault, keeping nothing. On each path.
    fn present_reserves_come_and_go_with_the_surface(main: MainThreadMarker) -> Ran {
        each_path(main, reserves_on_path)
    }

    fn reserves_on_path(main: MainThreadMarker, api: ApiPath) -> Ran {
        let kept = kept_at_close();
        let Some(two_queues) = NonZeroUsize::new(2) else {
            return Err("two queues".to_owned());
        };
        let Some(mut opened) = reserve_device(api, two_queues)? else {
            return Ok(Some(NO_ADAPTER_AT_THE_FLOOR));
        };
        check!(
            opened.device.present_reserve_places() == RESERVE_PLACES,
            "the places of the reserves of a queue"
        )?;
        let queue = must(opened.device.queue(0), "the queue")?;
        let parent = new_view(main, 0.0, 0.0, SIDE, SIDE);
        // A queue of a device of two queues, given to a device of one.
        let Some(mut alone) = reserve_device(api, NonZeroUsize::MIN)? else {
            return Ok(Some(NO_ADAPTER_AT_THE_FLOOR));
        };
        let foreign = reserves_on(&opened.device, 1, 1)?;
        check!(
            surface_with(&alone.device, &parent, foreign, main).err()
                == Some(BridgeError::UnknownQueue),
            "a queue past the queues of the device is refused"
        )?;
        let alone_queue = must(alone.device.queue(0), "the queue")?;
        check!(
            background_pools(&mut alone, alone_queue)? == 1 && subviews(&parent).is_empty(),
            "nothing made for a queue refused"
        )?;
        drop(alone);
        check!(background_pools(&mut opened, queue)? == 1, "1 at the start")?;
        let views = [0; 5].map(|_| new_view(main, 0.0, 0.0, SIDE, SIDE));
        let device = &opened.device;
        let first = must(
            surface_with(device, &views[0], reserves_on(device, 0, 3)?, main),
            "a surface of 3 reserves",
        )?;
        check!(
            background_pools(&mut opened, queue)? == 4,
            "4 with a surface of 3 reserves"
        )?;
        let device = &opened.device;
        let refused = surface_with(device, &views[1], one_reserve(device)?, main).err();
        check!(
            refused == Some(BridgeError::PoolExhausted)
                && refused.map(BridgeError::code)
                    == Some(t3dd_gpu_words::codes::POOL_EXHAUSTED.as_str()),
            "reserves past the places are refused"
        )?;
        check!(
            subviews(&views[1]).is_empty() && background_pools(&mut opened, queue)? == 4,
            "nothing made for reserves refused"
        )?;
        drop(first);
        let device = &opened.device;
        let again = must(
            surface_with(device, &views[2], reserves_on(device, 0, 2)?, main),
            "a surface of 2 reserves before any service point, taken back",
        )?;
        must(opened.service.service(&opened.device), "the service point")?;
        check!(
            background_pools(&mut opened, queue)? == 3,
            "3 after a service point: one withdrawn, two taken back"
        )?;
        drop(again);
        must(opened.service.service(&opened.device), "the service point")?;
        check!(
            background_pools(&mut opened, queue)? == 1,
            "1 once the reserves never used are withdrawn"
        )?;
        // A pool of the reservoir in flight when its surface ends: the withdrawal takes the
        // surplus alone, never the part of the background work.
        let device = &opened.device;
        let ended = must(
            surface_with(device, &views[3], reserves_on(device, 0, 3)?, main),
            "a surface of 3 reserves, ended with a pool in flight",
        )?;
        let in_flight = must(
            device.take_background_pool(queue),
            "a pool of the reservoir kept",
        )?;
        drop(ended);
        must(opened.service.service(&opened.device), "the service point")?;
        let refused = opened.device.pool_counts().background_refused;
        let taken = opened.device.take_background_pool(queue);
        check!(
            taken.is_ok() && opened.device.pool_counts().background_refused == refused,
            "the background work keeps its pool: two reserves withdrawn, one waits"
        )?;
        drop(taken);
        drop(in_flight);
        must(opened.service.service(&opened.device), "the service point")?;
        check!(
            background_pools(&mut opened, queue)? == 1,
            "1 once the pool in flight is back and the last reserve withdrawn"
        )?;
        let device = &opened.device;
        let last = must(
            surface_with(device, &views[4], one_reserve(device)?, main),
            "a surface of 1 reserve",
        )?;
        drop(opened);
        drop(last);
        check!(
            kept_at_close() == kept,
            "a surface after its device keeps nothing"
        )?;
        Ok(None)
    }

    /// `late_present_thread_takes_the_newest_link_update` (§3.20, the sink): a first update is
    /// taken; then more updates come than the images in flight while the thread of presentation
    /// reads none, each replacing the one before, counted; the one the thread then takes is the
    /// newest. Each update the link gives is shown at least one period of its fastest rate after
    /// the one before, so the newest, `late` updates past the first taken, is shown at least `late`
    /// such periods after it, where the oldest kept would be one period after it: a comparison of
    /// the times the link gives, never of the clock now, so no load of the machine moves it.
    fn late_present_thread_takes_the_newest_link_update(main: MainThreadMarker) -> Ran {
        if let Some(why) = no_updates(main) {
            return Ok(Some(why));
        }
        let Some(mut made) = made(main, ApiPath::Metal3)? else {
            return Ok(Some(NO_ADAPTER_AT_THE_FLOOR));
        };
        let _window = in_sight(main, &made.parent);
        let surface = some(made.surface.as_mut(), "the surface")?;
        let control = linked(surface, main)?;
        let mut first = None;
        run_until(
            || {
                first = made.surface.as_mut().and_then(BridgeSurface::link_update);
                first.is_some()
            },
            "a first update",
        )?;
        let first = some(first, "the first update")?;
        let replaced = |made: &Made| {
            made.surface
                .as_ref()
                .map_or(0, |surface| surface.counters().link_replaced)
        };
        let before = replaced(&made);
        // Past the images in flight.
        let late = u64::from(LINK.latency_frames) + 2;
        run_until(
            || replaced(&made) >= before + late,
            "updates replaced while none is read",
        )?;
        let surface = some(made.surface.as_mut(), "the surface")?;
        let update = some(surface.link_update(), "the newest update")?;
        let fastest_period = 1.0 / f64::from(LINK.rate.maximum_hz);
        check!(
            update.target_display - first.target_display >= late as f64 * fastest_period,
            "the update taken is the newest, shown late periods after the first"
        )?;
        must(control.set_paused(true, main), "the link paused")?;
        Ok(None)
    }

    /// `presented_times_read_once_per_turn` (§3.20, P149): on a surface set to estimate, the time
    /// of an image presented is handed when the images presented are read, and only
    /// then. Without a link, `acquire` reads; `present` never does. With a link, `link_update`
    /// reads, and the `acquire` after it does not: a time presented between the two waits for the
    /// next `link_update`.
    fn presented_times_read_once_per_turn(main: MainThreadMarker) -> Ran {
        if let Some(why) = no_updates(main) {
            return Ok(Some(why));
        }
        let Some(mut opened) = device(ApiPath::Metal3)? else {
            return Ok(Some(NO_ADAPTER_AT_THE_FLOOR));
        };
        let mut presenter = Presenter::new(&mut opened, COPY_LAYER.format, EXTENT)?;
        let device = &opened.device;
        // A surface set to estimate, on a view of its own.
        let (_first_parent, mut surface) = estimating(main, device)?;
        let entries = |surface: &mut BridgeSurface| taken(surface).len();
        // Without a link: two images presented one after the other, the second while the time of
        // the first waits to be read.
        let images = [
            some(surface.acquire(), "an image")?,
            some(surface.acquire(), "a second image")?,
        ];
        for image in images {
            must(
                presenter.present(device, &mut surface, image, None)?,
                "present",
            )?;
        }
        check!(entries(&mut surface) == 0, "present reads nothing")?;
        drop(surface.acquire());
        check!(entries(&mut surface) == 2, "acquire without a link reads")?;
        // With a link, on a layer no image was taken from without it.
        let (second_parent, mut surface) = estimating(main, device)?;
        let _window = in_sight(main, &second_parent);
        let control = linked(&mut surface, main)?;
        run_until(|| surface.link_update().is_some(), "an update of the link")?;
        let kept = some(surface.acquire(), "an image for the update")?;
        run_until(|| surface.link_update().is_some(), "an update of the link")?;
        must(
            presenter.present(device, &mut surface, kept, None)?,
            "present",
        )?;
        drop(surface.acquire());
        check!(
            entries(&mut surface) == 0,
            "the acquire after link_update reads nothing"
        )?;
        run_until(|| surface.link_update().is_some(), "an update of the link")?;
        check!(entries(&mut surface) == 1, "link_update reads")?;
        must(control.set_paused(true, main), "the link paused")?;
        Ok(None)
    }

    /// `times_are_handed_once`: on a surface set to estimate, after a turn, a first taking hands
    /// the times of the images presented, a second none. Fault posed: the taking that does not
    /// empty the times, the second hands them again, seen failing.
    fn times_are_handed_once(main: MainThreadMarker) -> Ran {
        if sees_no_screen(main) {
            return Ok(Some(NO_SCREEN));
        }
        let Some(mut opened) = device(ApiPath::Metal3)? else {
            return Ok(Some(NO_ADAPTER_AT_THE_FLOOR));
        };
        let mut presenter = Presenter::new(&mut opened, COPY_LAYER.format, EXTENT)?;
        let device = &opened.device;
        let (_parent, mut surface) = estimating(main, device)?;
        let images = [
            some(surface.acquire(), "an image")?,
            some(surface.acquire(), "a second image")?,
        ];
        let presented = images.len();
        for image in images {
            must(
                presenter.present(device, &mut surface, image, None)?,
                "present",
            )?;
        }
        // The turn after: `acquire` reads the times of the images presented.
        drop(surface.acquire());
        check!(
            taken(&mut surface).len() == presented,
            "the first taking hands every time"
        )?;
        check!(taken(&mut surface).is_empty(), "the second hands none")?;
        Ok(None)
    }

    /// `a_layer_gives_its_images_while_its_link_lives` (request 182): a surface with its real display link
    /// on its real layer gives an image at each acquisition, more than the layer has, whether the
    /// link runs, rests or was just made anew, and without one update of it: the image of the
    /// fallback, once the signal of the display is missed or lost. Fault seen failing: the link of
    /// Metal posed on the layer (`CAMetalDisplayLink`), under which the system refuses
    /// `nextDrawable` by an exception that ends the program. No window, no screen needed.
    fn a_layer_gives_its_images_while_its_link_lives(main: MainThreadMarker) -> Ran {
        each_path(main, given_under_a_link_on)
    }

    fn given_under_a_link_on(main: MainThreadMarker, api: ApiPath) -> Ran {
        let Some((mut made, mut presenter)) = made_presenting(main, api)? else {
            return Ok(Some(NO_ADAPTER_AT_THE_FLOOR));
        };
        let device = &made.opened.device;
        let surface = some(made.surface.as_mut(), "the surface")?;
        let control = linked(surface, main)?;
        for (paused, renewed) in [(false, false), (true, false), (true, true), (false, true)] {
            must(control.set_paused(paused, main), "the link is set")?;
            if renewed {
                must(control.renew(main), "the link is made anew")?;
            }
            for _ in 0..=surface.made_images() {
                let image = some(surface.acquire(), "an image of the layer")?;
                let presented = presenter.present(device, surface, image, None)?;
                check!(presented == Ok(()), "the image is presented")?;
            }
        }
        Ok(None)
    }

    /// `dropped_surface_pauses_its_link_in_its_target` (§12): the target leaves the link of a live
    /// surface running, its update given, and pauses the link of a surface dead, none given: the true
    /// target and the true link of a view, posed on no run loop; neither a card nor a window is asked. Fault to see failing: the link not paused.
    /// The order between the system and the turn of the main queue is kept by the reading and
    /// `examples/p2-fenetre`.
    #[cfg(all(feature = "test-support", debug_assertions))]
    fn dropped_surface_pauses_its_link_in_its_target(main: MainThreadMarker) -> Ran {
        use t3dd_metal_bridge::test_kit::link_left_by_its_target;
        check!(
            link_left_by_its_target(false, main) == (true, false),
            "the link of a live surface runs, its update given"
        )?;
        check!(
            link_left_by_its_target(true, main) == (false, true),
            "the link of a dead surface is paused, no update given"
        )?;
        Ok(None)
    }

    #[cfg(not(all(feature = "test-support", debug_assertions)))]
    fn dropped_surface_pauses_its_link_in_its_target(_: MainThreadMarker) -> Ran {
        Ok(Some("asks the feature `test-support`"))
    }

    /// Reads the update waiting, its time of display kept in `newest`; whether one came.
    #[cfg(all(feature = "test-support", debug_assertions))]
    fn read_newest(surface: &mut BridgeSurface, newest: &mut Option<f64>) -> bool {
        let update = surface.link_update();
        *newest = update.map(|update| update.target_display).or(*newest);
        update.is_some()
    }

    /// `an_image_held_takes_the_newest_update` (request 182): an image let go unpresented, given again for the
    /// newest update, takes it: it is expected at the time of that update, never at the one it was held
    /// with; the update after it replaces none, and `link_replaced` counts only the updates of the sink
    /// no one read. Faults to see failing: the image held given before the update is taken (one more
    /// replaced); the image held keeps its own time.
    #[cfg(all(feature = "test-support", debug_assertions))]
    fn an_image_held_takes_the_newest_update(main: MainThreadMarker) -> Ran {
        use t3dd_metal_bridge::test_kit::expected_of;
        if let Some(why) = no_updates(main) {
            return Ok(Some(why));
        }
        let Some(mut made) = made(main, ApiPath::Metal3)? else {
            return Ok(Some(NO_ADAPTER_AT_THE_FLOOR));
        };
        let _window = in_sight(main, &made.parent);
        let surface = some(made.surface.as_mut(), "the surface")?;
        drop(some(surface.acquire(), "an image let go, held")?);
        let control = linked(surface, main)?;
        // The time of the newest update read, kept as each is read.
        let mut newest = None;
        run_until(
            || read_newest(surface, &mut newest),
            "an update of the link",
        )?;
        must(control.set_paused(true, main), "the link pauses")?;
        while read_newest(surface, &mut newest) {}
        let before = surface.counters();
        check!(before.link_deposits > 0, "updates were deposited")?;
        let held = some(surface.acquire(), "the image held, for the update")?;
        check!(
            newest.is_some() && expected_of(&held) == newest,
            "the image held shows at the time of the newest update"
        )?;
        drop(held);
        let first = newest;
        must(control.set_paused(false, main), "the link runs")?;
        run_until(|| read_newest(surface, &mut newest), "an update after")?;
        must(control.set_paused(true, main), "the link pauses")?;
        let after = surface.counters();
        let deposited = after.link_deposits - before.link_deposits;
        check!(
            after.link_replaced - before.link_replaced == deposited - 1,
            "only the updates never read are replaced"
        )?;
        let again = some(surface.acquire(), "the image held, for the update after")?;
        check!(newest != first, "the update after has a time of its own")?;
        check!(
            expected_of(&again) == newest,
            "the image held leaves the time of the update before"
        )?;
        Ok(None)
    }

    #[cfg(not(all(feature = "test-support", debug_assertions)))]
    fn an_image_held_takes_the_newest_update(_: MainThreadMarker) -> Ran {
        Ok(Some("asks the feature `test-support`"))
    }

    /// `a_link_made_anew_gives_its_updates_again` (request 182): a link paused then made anew stays paused, no
    /// update deposited; let run, it gives its updates again to the same surface, by the same control,
    /// and wakes the same thread; made anew while it runs, it runs still. Faults to see failing: the
    /// new link posed on no run loop; the new link paused whatever the one before was.
    fn a_link_made_anew_gives_its_updates_again(main: MainThreadMarker) -> Ran {
        if let Some(why) = no_updates(main) {
            return Ok(Some(why));
        }
        let Some(mut made) = made(main, ApiPath::Metal3)? else {
            return Ok(Some(NO_ADAPTER_AT_THE_FLOOR));
        };
        let _window = in_sight(main, &made.parent);
        let surface = some(made.surface.as_mut(), "the surface")?;
        let control = linked(surface, main)?;
        run_until(|| surface.link_update().is_some(), "an update of the link")?;
        must(control.set_paused(true, main), "the link pauses")?;
        must(control.renew(main), "the link is made anew")?;
        while surface.link_update().is_some() {}
        let before = surface.counters().link_deposits;
        let start = Instant::now();
        while start.elapsed() < STILL {
            NSRunLoop::currentRunLoop()
                .runUntilDate(&NSDate::dateWithTimeIntervalSinceNow(RUN_SLICE));
        }
        check!(
            surface.counters().link_deposits == before,
            "still paused once made anew"
        )?;
        must(control.set_paused(false, main), "the link runs")?;
        run_until(
            || surface.link_update().is_some(),
            "an update of the link made anew",
        )?;
        must(control.renew(main), "the running link is made anew")?;
        while surface.link_update().is_some() {}
        run_until(
            || surface.link_update().is_some(),
            "an update of the link made anew while it ran",
        )?;
        must(control.set_paused(true, main), "the link pauses")?;
        Ok(None)
    }

    /// `replaced_link_updates_never_starve_the_layer` (§3.20, P157): the link gives ten times as
    /// many updates as the layer has images while none is read, each replaced and counted; then
    /// the surface reads one per turn, more turns than the layer has images: the link still gives
    /// one each turn, each replacing the update the turn before took without an image, counted; and
    /// the layer still gives an image after.
    fn replaced_link_updates_never_starve_the_layer(main: MainThreadMarker) -> Ran {
        /// The updates replaced unread, per image of the layer.
        const REPLACED_PER_IMAGE: u64 = 10;
        if let Some(why) = no_updates(main) {
            return Ok(Some(why));
        }
        let Some(mut made) = made(main, ApiPath::Metal3)? else {
            return Ok(Some(NO_ADAPTER_AT_THE_FLOOR));
        };
        let images = layer_of(&made.parent)?.maximumDrawableCount();
        let _window = in_sight(main, &made.parent);
        let surface = some(made.surface.as_mut(), "the surface")?;
        let control = linked(surface, main)?;
        let unread = REPLACED_PER_IMAGE * images as u64;
        let replaced = |made: &Made| {
            made.surface
                .as_ref()
                .map_or(0, |surface| surface.counters().link_replaced)
        };
        run_until(
            || replaced(&made) >= unread,
            "updates replaced while none is read",
        )?;
        let before = replaced(&made);
        for _ in 0..=images {
            run_until(
                || {
                    made.surface
                        .as_mut()
                        .and_then(BridgeSurface::link_update)
                        .is_some()
                },
                "an update of the link, each turn",
            )?;
        }
        check!(
            replaced(&made) - before >= images as u64,
            "the update taken before each one read is replaced, counted"
        )?;
        let image = made.surface.as_mut().and_then(BridgeSurface::acquire);
        check!(image.is_some(), "an image of the layer after")?;
        drop(image);
        must(control.set_paused(true, main), "the link paused")?;
        Ok(None)
    }

    /// `layer_resize_closes_its_transaction` (§3.20): a resize of the layer leaves no transaction
    /// open, so that the next change of a property of a layer outside any transaction of its own
    /// is animated as before; and no animation on the layer. Under macOS, only the first can fail:
    /// AppKit animates not the layer its child view hosts, even with the actions of the resize
    /// left on; the second is the one of a bare sublayer under UIKit, compiled, not run here.
    fn layer_resize_closes_its_transaction(main: MainThreadMarker) -> Ran {
        let Some(mut made) = made(main, ApiPath::Metal3)? else {
            return Ok(Some(NO_ADAPTER_AT_THE_FLOOR));
        };
        let layer = layer_of(&made.parent)?;
        let surface = some(made.surface.as_mut(), "the surface")?;
        must(surface.resize_layer(LARGER, main), "the layer resized")?;
        check!(
            layer.animationKeys().is_none(),
            "no animation on the layer resized"
        )?;
        transaction_closed("the transaction of the resize is closed")?;
        Ok(None)
    }

    /// `a_layer_never_presents_in_a_transaction` (§3.20): a layer made, then set by `configure`,
    /// then resized, presents apart from the transactions of Core Animation
    /// (`presentsWithTransaction` off, the default of the system): an image never waits for the
    /// commit of one. What it does not hold: what the compositor does with an image on a screen.
    /// Fault seen failing: the property set by the settings of the layer. On each path.
    fn a_layer_never_presents_in_a_transaction(main: MainThreadMarker) -> Ran {
        each_path(main, presents_apart_on)
    }

    /// `an_image_is_shown_while_a_transaction_is_open` (§3.20): in a window on the screen, a thread
    /// without a run loop leaves open an implicit transaction of Core Animation, which nothing
    /// commits, then presents an image: Metal gives the time the image showed, the transaction still
    /// open. What it does not hold: what a person sees. Fault seen failing: `presentsWithTransaction`
    /// set on the layer, the image waits for the commit and never shows. On each path. **Run only when
    /// asked** (`T3DD_WINDOW_LOOP_TESTS=1`).
    fn an_image_is_shown_while_a_transaction_is_open(main: MainThreadMarker) -> Ran {
        if let Some(why) = no_updates(main) {
            return Ok(Some(why));
        }
        each_path(main, shown_in_a_transaction_on)
    }

    fn shown_in_a_transaction_on(main: MainThreadMarker, api: ApiPath) -> Ran {
        let Some((made, mut presenter)) = made_presenting(main, api)? else {
            return Ok(Some(NO_ADAPTER_AT_THE_FLOOR));
        };
        let Made {
            opened,
            parent,
            surface,
        } = made;
        let mut surface = some(surface, "the surface")?;
        let window = in_sight(main, &parent);
        wait_until_seen(main, &window)?;
        let done = AtomicBool::new(false);
        let shown = std::thread::scope(|scope| {
            let presents = scope.spawn(|| {
                let shown =
                    shown_with_a_transaction_open(&opened.device, &mut presenter, &mut surface);
                done.store(true, Ordering::Release);
                shown
            });
            // The main thread serves the window meanwhile; the thread bounds its own wait.
            while !done.load(Ordering::Acquire) && !presents.is_finished() {
                NSRunLoop::currentRunLoop()
                    .runUntilDate(&NSDate::dateWithTimeIntervalSinceNow(RUN_SLICE));
            }
            presents
                .join()
                .unwrap_or_else(|_| Err("the thread of presentation panicked".to_owned()))
        });
        drop(window);
        drop(surface);
        shown?;
        Ok(None)
    }

    /// Opens an implicit transaction on the calling thread, presents an image on `surface`, and waits
    /// for the time it showed, at most `FAULT_DELAY`.
    fn shown_with_a_transaction_open(
        device: &BridgeDevice,
        presenter: &mut Presenter,
        surface: &mut BridgeSurface,
    ) -> Result<(), String> {
        // Written out of any explicit transaction, it opens the implicit one, which keeps it until its
        // commit: a thread without a run loop never makes it.
        CATransaction::setDisableActions(true);
        let image = some(surface.acquire(), "an image")?;
        let identity = some(image.drawable_id(), "its identity")?;
        must(presenter.present(device, surface, image, None)?, "present")?;
        let start = Instant::now();
        let shown = loop {
            // Without a link, the acquisition reads the times; its image is held for the next.
            drop(surface.acquire());
            if let Some(time) = taken(surface)
                .into_iter()
                .find(|time| time.drawable_id == identity)
            {
                break time;
            }
            check!(
                start.elapsed() < FAULT_DELAY,
                "the image presented never showed: a transaction holds it"
            )?;
            std::thread::sleep(Duration::from_secs_f64(RUN_SLICE));
        };
        check!(
            CATransaction::disableActions(),
            "the implicit transaction is still open"
        )?;
        check!(
            shown.kind == PresentedKind::Displayed && shown.seconds > 0.0,
            "the time is the one Metal gives, not {shown:?}"
        )
    }

    fn presents_apart_on(main: MainThreadMarker, api: ApiPath) -> Ran {
        let Some(mut made) = made(main, api)? else {
            return Ok(Some(NO_ADAPTER_AT_THE_FLOOR));
        };
        let layer = layer_of(&made.parent)?;
        check!(!layer.presentsWithTransaction(), "apart once made")?;
        let surface = some(made.surface.as_mut(), "the surface")?;
        must(surface.configure(&WIDE_LAYER), "another format")?;
        check!(!layer.presentsWithTransaction(), "apart once set")?;
        must(surface.resize_layer(LARGER, main), "the layer resized")?;
        check!(!layer.presentsWithTransaction(), "apart once resized")?;
        Ok(None)
    }

    /// `layer_settings_off_the_main_thread_close_their_transaction` (§3.20): a surface made on the
    /// main thread is set, on a thread the test starts, without a run loop: `configure` to a space
    /// of PQ, of extended range and not opaque; metadata of HDR10 with right values; metadata of
    /// HDR10 refused (a largest luminance of zero); `configure` to a space of HLG, which changes the
    /// space after the metadata. After each call, the actions of that thread are on again: the
    /// transaction that took them off is closed. Then, on the main thread, the layer says the
    /// opacity, the space, the range and the absence of metadata set. Where the system has no such
    /// metadata, only the steps of the metadata are left out.
    ///
    /// What it holds: on the paths it runs, a `configure` that sets, a `set_hdr_metadata` that sets
    /// and one refused before any write, no call leaves open a transaction it began (a `begin`
    /// without its `commit` keeps the actions off, red). A refusal after the transaction is begun (a
    /// color space the system does not make) and a panic inside it are not run: their commit holds
    /// only by the guard that closes the transaction, read in the code. What it does not hold: that the settings reach the
    /// compositor. A write left out of any explicit transaction opens an implicit one, which the
    /// safe reads cannot tell from no transaction at all, and the layer read on the main thread is
    /// the model, which carries the values with or without a commit; what the compositor received
    /// is read only through `presentationLayer`, not safe in the binding. That every write of
    /// `configure` and `set_hdr_metadata` goes through the one function of transaction is read in
    /// the code, and the settings on screen are looked at by hand where the thread of presentation
    /// first calls `configure` (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` §15, the transaction of the settings of the
    /// layer; `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/040-presentation-suite-lot-contenu-fichiers-possedes.md` §14, the row of the first code that holds the thread of
    /// presentation).
    fn layer_settings_off_the_main_thread_close_their_transaction(main: MainThreadMarker) -> Ran {
        let metadata = CAEDRMetadata::isAvailable();
        let Some(mut made) = made(main, ApiPath::Metal3)? else {
            return Ok(Some(NO_ADAPTER_AT_THE_FLOOR));
        };
        let layer = layer_of(&made.parent)?;
        let surface = some(made.surface.as_mut(), "the surface")?;
        let off = std::thread::scope(|scope| {
            scope
                .spawn(|| settings_off_the_main_thread(surface, metadata))
                .join()
        });
        must(
            off.map_err(|_| "the thread panicked"),
            "the settings off the main thread",
        )??;
        check!(!layer.isOpaque(), "the layer is not opaque")?;
        let posed = some(layer.colorspace(), "a color space on the layer")?;
        check!(posed.is_hlg_based(), "the space of HLG")?;
        check!(
            layer.wantsExtendedDynamicRangeContent(),
            "the extended range"
        )?;
        if metadata {
            check!(
                layer.EDRMetadata().is_none(),
                "no metadata stays on the space of HLG"
            )?;
        }
        Ok(None)
    }

    /// The calls of [`layer_settings_off_the_main_thread_close_their_transaction`], on a thread
    /// without a run loop, each followed by a look at the actions of the thread; those of the
    /// metadata only where the system has them (`metadata`).
    fn settings_off_the_main_thread(
        surface: &mut BridgeSurface,
        metadata: bool,
    ) -> Result<(), String> {
        let pq = LayerDesc {
            color_space: SurfaceColorSpace::Pq,
            extended_range: true,
            opaque: false,
            ..WIDE_LAYER
        };
        must(surface.configure(&pq), "configure to PQ")?;
        transaction_closed("the transaction of the configure to PQ is closed")?;
        if metadata {
            metadata_off_the_main_thread(surface)?;
        }
        let hlg = LayerDesc {
            color_space: SurfaceColorSpace::Hlg,
            ..pq
        };
        must(surface.configure(&hlg), "configure to HLG")?;
        transaction_closed("the transaction of the configure to HLG is closed")
    }

    /// The steps of the metadata of [`settings_off_the_main_thread`]: right metadata of HDR10, then
    /// metadata refused, each followed by a look at the actions of the thread.
    fn metadata_off_the_main_thread(surface: &mut BridgeSurface) -> Result<(), String> {
        must(surface.set_hdr_metadata(&RIGHT_HDR10), "metadata of HDR10")?;
        transaction_closed("the transaction of the metadata is closed")?;
        let unlit = HdrMetadata::Hdr10 {
            min_nits: 0.0,
            max_nits: 0.0,
            optical_output_scale: 100.0,
            max_content_nits: None,
            max_frame_average_nits: None,
        };
        check!(
            surface.set_hdr_metadata(&unlit) == Err(BridgeError::InvalidDescription),
            "a largest luminance of zero is refused"
        )?;
        transaction_closed("no transaction stays after a refusal")
    }

    /// `layer_scale_follows_its_pixels` (§3.20): the scale of the layer is its pixels across the
    /// points of its view, set at its making and at each resize: a window moved to a screen of
    /// twice the density keeps its points and doubles its pixels, and its layer's scale follows,
    /// then comes back with it.
    fn layer_scale_follows_its_pixels(main: MainThreadMarker) -> Ran {
        let Some(mut made) = made(main, ApiPath::Metal3)? else {
            return Ok(Some(NO_ADAPTER_AT_THE_FLOOR));
        };
        let layer = layer_of(&made.parent)?;
        let scale_of = |extent: LayerExtent| f64::from(extent.width) / SIDE;
        check!(
            layer.contentsScale() == scale_of(EXTENT),
            "the scale of the layer made"
        )?;
        let surface = some(made.surface.as_mut(), "the surface")?;
        must(surface.resize_layer(LARGER, main), "the denser screen")?;
        check!(
            layer.contentsScale() == scale_of(LARGER),
            "the scale follows the pixels of a denser screen"
        )?;
        must(surface.resize_layer(EXTENT, main), "the screen before")?;
        check!(
            layer.contentsScale() == scale_of(EXTENT),
            "the scale comes back with the window"
        )?;
        Ok(None)
    }

    /// `color_space_change_clears_hdr_metadata` (P112): metadata of HDR10 set on a space of PQ, a
    /// `configure` to another space leaves the layer without metadata; a largest luminance or an
    /// output scale of zero is refused. On each path; skipped where the system has no such
    /// metadata.
    fn color_space_change_clears_hdr_metadata(main: MainThreadMarker) -> Ran {
        each_path(main, hdr_cleared_on)
    }

    fn hdr_cleared_on(main: MainThreadMarker, api: ApiPath) -> Ran {
        if !CAEDRMetadata::isAvailable() {
            return Ok(Some(NO_METADATA));
        }
        let Some(mut made) = made(main, api)? else {
            return Ok(Some(NO_ADAPTER_AT_THE_FLOOR));
        };
        let layer = layer_of(&made.parent)?;
        let surface = some(made.surface.as_mut(), "the surface")?;
        let pq = LayerDesc {
            color_space: SurfaceColorSpace::Pq,
            extended_range: true,
            ..WIDE_LAYER
        };
        must(surface.configure(&pq), "configure")?;
        for (max_nits, optical_output_scale) in [(0.0, 100.0), (1000.0, 0.0)] {
            check!(
                surface.set_hdr_metadata(&HdrMetadata::Hdr10 {
                    min_nits: 0.0,
                    max_nits,
                    optical_output_scale,
                    max_content_nits: None,
                    max_frame_average_nits: None,
                }) == Err(BridgeError::InvalidDescription),
                "a luminance or a scale of zero is refused"
            )?;
        }
        must(surface.set_hdr_metadata(&RIGHT_HDR10), "metadata on PQ")?;
        check!(layer.EDRMetadata().is_some(), "the metadata set")?;
        let hlg = LayerDesc {
            color_space: SurfaceColorSpace::Hlg,
            ..pq
        };
        must(surface.configure(&hlg), "configure")?;
        check!(
            layer.EDRMetadata().is_none(),
            "no metadata stays on another space"
        )?;
        Ok(None)
    }

    /// The layer of the child view of `parent`.
    fn layer_of(parent: &NSView) -> Result<Retained<CAMetalLayer>, String> {
        let child = some(subviews(parent).into_iter().next(), "the child view")?;
        let layer = some(child.layer(), "the layer of the child view")?;
        layer
            .downcast::<CAMetalLayer>()
            .map_err(|_| "the layer is not a layer of Metal".to_owned())
    }

    fn image_of_a_reformatted_layer_is_presented(main: MainThreadMarker) -> Ran {
        each_path(main, |main, api| {
            changed_layer_on(main, api, EXTENT, WIDE_LAYER, |surface, _| {
                surface.configure(&WIDE_LAYER)
            })
        })
    }

    /// `presented_image_is_kept_until_its_time` (P149), on the layer: the bookkeeping itself is
    /// shown by the test of the same name in `src/times.rs`, with times the test gives. Here, a
    /// surface set to keep its images presents many more than its layer has: each comes back once
    /// its batch is done and is kept until its time, at most as many as the layer has images, so
    /// that its times not taken fill, of times of the images presented only, and lose their
    /// oldest, counted. A surface set to estimate keeps none: its times are the ones aimed at,
    /// `Estimated`, entered once their image is submitted, never for an image whose batch is
    /// thrown away. On each path.
    fn presented_image_is_kept_until_its_time(main: MainThreadMarker) -> Ran {
        each_path(main, kept_until_its_time_on)
    }

    fn kept_until_its_time_on(main: MainThreadMarker, api: ApiPath) -> Ran {
        let Some((mut made, mut presenter)) = made_presenting(main, api)? else {
            return Ok(Some(NO_ADAPTER_AT_THE_FLOOR));
        };
        let device = &made.opened.device;
        let mut presented = Vec::with_capacity(ROUNDS);
        for _ in 0..ROUNDS {
            let surface = some(made.surface.as_mut(), "the surface")?;
            let image = some(surface.acquire(), "an image")?;
            presented.push(some(image.drawable_id(), "its identity")?);
            must(presenter.present(device, surface, image, None)?, "present")?;
        }
        let surface = some(made.surface.as_mut(), "the surface")?;
        let times = taken(surface);
        check!(
            times.len() == TIMES.history_images.get(),
            "the times not taken fill with the images kept, at most as many as the layer has"
        )?;
        check!(
            times
                .iter()
                .all(|time| presented.contains(&time.drawable_id)),
            "every time is of an image presented"
        )?;
        let counters = surface.counters();
        check!(
            counters.times_lost > 0,
            "the times not taken full lose their oldest, counted"
        )?;
        // Set to estimate: nothing kept, the time aimed at given as it is.
        let (_parent, mut surface) = estimating(main, device)?;
        // An image whose batch is thrown away enters nothing.
        let image = some(surface.acquire(), "an image")?;
        let mut thrown = presenter.open(device)?;
        must(
            thrown.present(device, &mut surface, Some(presenter.texture), image, None),
            "present",
        )?;
        must(presenter.pool.discard(thrown), "the batch thrown away")?;
        let image = some(surface.acquire(), "the image held again")?;
        check!(
            taken(&mut surface).is_empty(),
            "an image never submitted has no time"
        )?;
        let aimed = ahead();
        must(
            presenter.present(device, &mut surface, image, Some(aimed))?,
            "present at a time",
        )?;
        // Its time enters at the submission, read on the thread of presentation.
        drop(surface.acquire());
        let times = taken(&mut surface);
        check!(
            times.len() == 1
                && times[0].kind == PresentedKind::Estimated
                && times[0].seconds == aimed,
            "the time aimed at, estimated"
        )?;
        check!(
            surface.counters().without_time == 0,
            "a surface set to estimate keeps no image"
        )?;
        Ok(None)
    }

    /// With a live link, the surface holding an image of the layer as it was, the layer changes by
    /// `change`; the first image taken after it is of the chain now (`extent` and `desc`), and is
    /// presented.
    fn changed_layer_on(
        main: MainThreadMarker,
        api: ApiPath,
        extent: LayerExtent,
        desc: LayerDesc,
        change: fn(&mut BridgeSurface, MainThreadMarker) -> Result<(), BridgeError>,
    ) -> Ran {
        let Some(mut made) = made(main, api)? else {
            return Ok(Some(NO_ADAPTER_AT_THE_FLOOR));
        };
        let mut presenter = Presenter::new(&mut made.opened, desc.format, extent)?;
        let surface = some(made.surface.as_mut(), "the surface")?;
        let control = linked(surface, main)?;
        // An image of the layer as it was, let go unpresented, so held.
        drop(some(surface.acquire(), "an image before the change")?);
        let surface = some(made.surface.as_mut(), "the surface")?;
        must(change(surface, main), "the change of the layer")?;
        let mut image = None;
        run_until(
            || {
                image = made.surface.as_mut().and_then(BridgeSurface::acquire);
                image.is_some()
            },
            "an image after the change",
        )?;
        let device = &made.opened.device;
        let surface = some(made.surface.as_mut(), "the surface")?;
        let presented = presenter.present(device, surface, some(image, "the image")?, None)?;
        check!(
            presented == Ok(()),
            "the first image after the change is of the chain now"
        )?;
        must(control.set_paused(true, main), "the link pauses")?;
        Ok(None)
    }

    fn no_link_while_a_presentation_at_a_time_waits(main: MainThreadMarker) -> Ran {
        each_path(main, no_link_while_timed_on)
    }

    /// A presentation at a time accepted in a batch keeps a link out until the batch is
    /// submitted; then the link is made.
    fn no_link_while_timed_on(main: MainThreadMarker, api: ApiPath) -> Ran {
        let Some((mut made, mut presenter)) = made_presenting(main, api)? else {
            return Ok(Some(NO_ADAPTER_AT_THE_FLOOR));
        };
        let image = some(
            made.surface.as_mut().and_then(BridgeSurface::acquire),
            "an image",
        )?;
        let device = &made.opened.device;
        let mut batch = presenter.open(device)?;
        let surface = some(made.surface.as_mut(), "the surface")?;
        must(
            batch.present(
                device,
                surface,
                Some(presenter.texture),
                image,
                Some(ahead()),
            ),
            "a presentation at a time, without a link",
        )?;
        let sink = DisplayLinkSink {
            wake: std::thread::current(),
        };
        let surface = some(made.surface.as_mut(), "the surface")?;
        let refused = surface.display_link(&LINK, sink.clone(), main).err();
        check!(
            refused == Some(BridgeError::TargetTimeWithLink),
            "no link while a presentation at a time waits for its submission"
        )?;
        presenter.submit(device, batch)?;
        let surface = some(made.surface.as_mut(), "the surface")?;
        let control = must(surface.display_link(&LINK, sink, main), "the link, after")?;
        must(control.set_paused(true, main), "the link pauses")?;
        Ok(None)
    }

    fn past_target_time_presents_at_once_and_is_counted(main: MainThreadMarker) -> Ran {
        each_path(main, past_time_on)
    }

    /// `past_target_time_presents_at_once_and_is_counted` (P158): a
    /// presentation aimed at a time already past is presented at once, and counted at its
    /// submission; its batch thrown away, it is not; no time is kept, so a link is taken at once
    /// after it.
    fn past_time_on(main: MainThreadMarker, api: ApiPath) -> Ran {
        let Some((mut made, mut presenter)) = made_presenting(main, api)? else {
            return Ok(Some(NO_ADAPTER_AT_THE_FLOOR));
        };
        let device = &made.opened.device;
        let surface = some(made.surface.as_mut(), "the surface")?;
        let image = some(surface.acquire(), "an image")?;
        let mut thrown = presenter.open(device)?;
        must(
            thrown.present(device, surface, Some(presenter.texture), image, Some(PAST)),
            "a presentation at a time already past, then thrown away",
        )?;
        must(presenter.pool.discard(thrown), "the batch thrown away")?;
        check!(
            surface.counters().past_times == 0,
            "a batch thrown away presents nothing"
        )?;
        let image = some(surface.acquire(), "the image held again")?;
        let mut batch = presenter.open(device)?;
        must(
            batch.present(device, surface, Some(presenter.texture), image, Some(PAST)),
            "a presentation at a time already past",
        )?;
        let sink = DisplayLinkSink {
            wake: std::thread::current(),
        };
        let control = must(
            surface.display_link(&LINK, sink, main),
            "a link while the presentation waits: it keeps no time",
        )?;
        must(control.set_paused(true, main), "the link pauses")?;
        presenter.submit(device, batch)?;
        let surface = some(made.surface.as_ref(), "the surface")?;
        check!(
            surface.counters().past_times == 1,
            "the time already past is counted at the submission"
        )?;
        Ok(None)
    }

    fn display_link_image_is_never_presented_at_a_time(main: MainThreadMarker) -> Ran {
        if let Some(why) = no_updates(main) {
            return Ok(Some(why));
        }
        each_path(main, never_at_a_time_on)
    }

    fn never_at_a_time_on(main: MainThreadMarker, api: ApiPath) -> Ran {
        let Some((mut made, mut presenter)) = made_presenting(main, api)? else {
            return Ok(Some(NO_ADAPTER_AT_THE_FLOOR));
        };
        let _window = in_sight(main, &made.parent);
        let surface = some(made.surface.as_mut(), "the surface")?;
        let control = linked(surface, main)?;
        let mut update = None;
        run_until(
            || {
                update = made.surface.as_mut().and_then(BridgeSurface::link_update);
                update.is_some()
            },
            "an update of the link",
        )?;
        let surface = some(made.surface.as_mut(), "the surface")?;
        let image = some(surface.acquire(), "an image under the link")?;
        let first = image.drawable_id();
        let device = &made.opened.device;
        let surface = some(made.surface.as_mut(), "the surface")?;
        let at = some(update, "the update")?.target_display;
        let refused = presenter.present(device, surface, image, Some(at))?;
        check!(
            refused == Err(BridgeError::TargetTimeWithLink),
            "a time is refused while the surface has a link"
        )?;
        let held = some(
            made.surface.as_mut().and_then(BridgeSurface::acquire),
            "the image held",
        )?;
        check!(
            held.drawable_id() == first,
            "the image refused is held, never lost"
        )?;
        let surface = some(made.surface.as_mut(), "the surface")?;
        let presented = presenter.present(device, surface, held, None)?;
        check!(presented == Ok(()), "without a time, it is presented")?;
        must(control.set_paused(true, main), "the link pauses")?;
        Ok(None)
    }

    /// `letting_go_held_images_keeps_the_link_and_the_chain` (F21 `let_go_held`, P150): two images
    /// taken before the link, one kept out, one let go unpresented, so held; the link then puts an
    /// update in its sink, seen by the thread it wakes, a thread of the test, so that the sink is
    /// read by nothing before `let_go_held`. `let_go_held` gives one image let go, then none; the
    /// update is still in the sink; the image kept out, of the chain before the call, is presented,
    /// not refused as a stale handle: the generation did not move. Then, an image taken for that
    /// update and let go unpresented, held, and a new update taken by `link_update`: `let_go_held`
    /// lets go the image held, and `acquire` gives another for the update taken, presented. On each
    /// path.
    fn letting_go_held_images_keeps_the_link_and_the_chain(main: MainThreadMarker) -> Ran {
        if let Some(why) = no_updates(main) {
            return Ok(Some(why));
        }
        each_path(main, let_go_held_on)
    }

    fn let_go_held_on(main: MainThreadMarker, api: ApiPath) -> Ran {
        let Some((mut made, mut presenter)) = made_presenting(main, api)? else {
            return Ok(Some(NO_ADAPTER_AT_THE_FLOOR));
        };
        let _window = in_sight(main, &made.parent);
        let surface = some(made.surface.as_mut(), "the surface")?;
        let kept = some(surface.acquire(), "an image kept out")?;
        drop(some(surface.acquire(), "an image let go")?);
        // The count of the deposits, never a wake, which may come without a deposit: the thread of
        // the test takes nothing of the sink until `let_go_held`.
        let control = linked(surface, main)?;
        run_until(
            || surface.counters().link_deposits > 0,
            "an update in the sink",
        )?;
        let surface = some(made.surface.as_mut(), "the surface")?;
        check!(
            surface.let_go_held() == 1,
            "the image held is let go, counted"
        )?;
        check!(surface.let_go_held() == 0, "nothing is held any more")?;
        check!(
            surface.link_update().is_some(),
            "the update in the sink is still there"
        )?;
        let device = &made.opened.device;
        let presented = presenter.present(device, surface, kept, None)?;
        check!(
            presented == Ok(()),
            "the image of the chain before is presented: the generation did not move"
        )?;
        // The image taken for the first update, let go unpresented, is held; a new update is taken.
        let surface = some(made.surface.as_mut(), "the surface")?;
        drop(some(surface.acquire(), "the image of the first update")?);
        run_until(
            || {
                made.surface
                    .as_mut()
                    .and_then(BridgeSurface::link_update)
                    .is_some()
            },
            "a new update taken",
        )?;
        let surface = some(made.surface.as_mut(), "the surface")?;
        check!(
            surface.let_go_held() == 1,
            "the image of the first update, held, is let go"
        )?;
        let taken = some(surface.acquire(), "an image for the update taken")?;
        let presented = presenter.present(device, surface, taken, None)?;
        check!(
            presented == Ok(()),
            "the image of the update taken is presented"
        )?;
        must(control.set_paused(true, main), "the link pauses")?;
        Ok(None)
    }

    /// The reason a test of allocation is skipped under debug assertions: `objc2` checks every
    /// message then, which allocates.
    const UNDER_DEBUG_ASSERTIONS: &str =
        "objc2 checks every message under debug assertions, which allocates";

    fn acquire_allocates_nothing(main: MainThreadMarker) -> Ran {
        if cfg!(debug_assertions) {
            return Ok(Some(UNDER_DEBUG_ASSERTIONS));
        }
        if sees_no_screen(main) {
            return Ok(Some(NO_SCREEN));
        }
        each_path(main, acquire_allocates_nothing_on)
    }

    /// Every branch of `acquire`, and a presentation after each, counted once primed: without a
    /// link, a new image of the layer (`nextDrawable`), then the image held; a presentation in a
    /// submission of several batches that it cuts (under Metal 4, the run before it, its own
    /// commit, the run after it); with a link, an image of the layer for an update waiting in the
    /// sink, where a window can be opened to have one. The target of the link runs on the counted
    /// thread. The times each acquisition read are taken in the count, by a sink that allocates
    /// nothing.
    fn acquire_allocates_nothing_on(main: MainThreadMarker, api: ApiPath) -> Ran {
        let Some(mut made) = made(main, api)? else {
            return Ok(Some(NO_ADAPTER_AT_THE_FLOOR));
        };
        prime_this_thread();
        let mut presenter = Presenter::new(&mut made.opened, COPY_LAYER.format, EXTENT)?;
        let device = &made.opened.device;
        // Primed: one round of each branch before the count.
        let mut without_link = || -> Result<(), String> {
            let surface = some(made.surface.as_mut(), "the surface")?;
            drop(some(surface.acquire(), "a new image of the layer")?);
            let held = some(surface.acquire(), "the image held")?;
            let surface = some(made.surface.as_mut(), "the surface")?;
            must(presenter.present(device, surface, held, None)?, "present")
        };
        without_link()?;
        let mut outcome = Ok(());
        let (counted, ()) = allocations(|| {
            outcome = (0..ROUNDS).try_for_each(|_| without_link());
        });
        outcome?;
        check!(counted == 0, "acquire or present allocated, without a link")?;
        // A submission that a batch which presents cuts, primed once, then counted.
        let queue = must(device.queue(0), "the queue")?;
        let mut pools = [
            must(device.create_pool(queue), "a pool")?,
            must(device.create_pool(queue), "a pool")?,
        ];
        let mut handed = 0_u64;
        let mut cut_by_a_presentation = || -> Result<(), String> {
            let surface = some(made.surface.as_mut(), "the surface")?;
            let image = some(surface.acquire(), "an image")?;
            surface.take_presented_times(&mut |_| handed += 1);
            must(
                presenter.present_between(device, surface, image, &mut pools)?,
                "present between two batches",
            )
        };
        cut_by_a_presentation()?;
        let mut outcome = Ok(());
        let (counted, ()) = allocations(|| {
            outcome = (0..ROUNDS).try_for_each(|_| cut_by_a_presentation());
        });
        outcome?;
        check!(
            counted == 0,
            "a submission cut by a batch that presents allocated"
        )?;
        check!(
            handed > 0,
            "the times of the images presented were taken in the count"
        )?;
        let surface = some(made.surface.as_mut(), "the surface")?;
        let control = linked(surface, main)?;
        let window = no_updates(main)
            .is_none()
            .then(|| in_sight(main, &made.parent));
        let mut outcome: Result<(), String> = Ok(());
        let (counted, ()) = allocations(|| {
            outcome = (|| {
                let surface = some(made.surface.as_mut(), "the surface")?;
                if window.is_some() {
                    run_until(
                        || surface.counters().link_deposits > 0,
                        "an update waiting in the sink",
                    )?;
                }
                let waiting = some(surface.acquire(), "an image for the update")?;
                must(
                    presenter.present(device, surface, waiting, None)?,
                    "present",
                )
            })();
        });
        outcome?;
        must(control.set_paused(true, main), "the link pauses")?;
        let surface = some(made.surface.as_mut(), "the surface")?;
        check!(
            surface.counters().delegate_off_main == 0,
            "the delegate ran off the counted thread"
        )?;
        check!(
            counted == 0,
            "acquire, link_update or present allocated, with a link"
        )?;
        Ok(None)
    }

    /// `let_go_held_allocates_nothing` (F21 `let_go_held`, `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`): on a surface that holds
    /// an image (taken, let go unpresented), `let_go_held` lets it go, counted, and allocates
    /// nothing; primed once, then counted over every round. On each path.
    fn let_go_held_allocates_nothing(main: MainThreadMarker) -> Ran {
        if cfg!(debug_assertions) {
            return Ok(Some(UNDER_DEBUG_ASSERTIONS));
        }
        each_path(main, let_go_held_allocates_nothing_on)
    }

    fn let_go_held_allocates_nothing_on(main: MainThreadMarker, api: ApiPath) -> Ran {
        let Some(mut made) = made(main, api)? else {
            return Ok(Some(NO_ADAPTER_AT_THE_FLOOR));
        };
        prime_this_thread();
        let surface = some(made.surface.as_mut(), "the surface")?;
        let mut counted = 0;
        for round in 0..=ROUNDS {
            drop(some(surface.acquire(), "an image let go unpresented")?);
            let (allocated, let_go) = allocations(|| surface.let_go_held());
            check!(let_go == 1, "the image held is let go, counted")?;
            // The first round primes: its count is left out.
            if round > 0 {
                counted += allocated;
            }
        }
        check!(counted == 0, "let_go_held allocated")?;
        Ok(None)
    }

    fn display_link_delegate_allocates_nothing(main: MainThreadMarker) -> Ran {
        if cfg!(debug_assertions) {
            return Ok(Some(UNDER_DEBUG_ASSERTIONS));
        }
        if let Some(why) = no_updates(main) {
            return Ok(Some(why));
        }
        let Some(mut made) = made(main, ApiPath::Metal3)? else {
            return Ok(Some(NO_ADAPTER_AT_THE_FLOOR));
        };
        prime_this_thread();
        // The parts of the presenter's batches made by one presentation before the link.
        let mut presenter = Presenter::new(&mut made.opened, COPY_LAYER.format, EXTENT)?;
        let device = &made.opened.device;
        let first = some(
            made.surface.as_mut().and_then(BridgeSurface::acquire),
            "an image",
        )?;
        let surface = some(made.surface.as_mut(), "the surface")?;
        must(
            presenter.present(device, surface, first, None)?,
            "a first presentation",
        )?;
        let _window = in_sight(main, &made.parent);
        let surface = some(made.surface.as_mut(), "the surface")?;
        let control = linked(surface, main)?;
        let replaced_more = |surface: &Option<BridgeSurface>, before: u64| {
            surface
                .as_ref()
                .is_some_and(|surface| surface.counters().link_replaced > before)
        };
        // Counted from the first update of a fresh link: a deposit, then an update that replaces it in
        // the sink, then the newest taken by `link_update`, an image taken for it and presented.
        let mut deposits = 0;
        let mut outcome: Result<(), String> = Ok(());
        let (counted, ()) = allocations(|| {
            outcome = (|| {
                run_until(
                    || replaced_more(&made.surface, 0),
                    "an update replaced in the sink",
                )?;
                let update = made.surface.as_mut().and_then(BridgeSurface::link_update);
                deposits += usize::from(update.is_some());
                let image = some(
                    made.surface.as_mut().and_then(BridgeSurface::acquire),
                    "an image for the update",
                )?;
                let surface = some(made.surface.as_mut(), "the surface")?;
                must(presenter.present(device, surface, image, None)?, "present")
            })();
        });
        outcome?;
        must(control.set_paused(true, main), "the link pauses")?;
        let surface = some(made.surface.as_mut(), "the surface")?;
        check!(deposits == 1, "the update counted was taken by link_update")?;
        check!(
            surface.counters().delegate_off_main == 0,
            "the delegate ran off the counted thread"
        )?;
        check!(counted == 0, "the delegate or link_update allocated")?;
        Ok(None)
    }
}

#[cfg(target_os = "macos")]
fn main() -> std::process::ExitCode {
    main_thread_aids::end_with_parent();
    apple::run()
}

#[cfg(not(target_os = "macos"))]
fn main() {}
