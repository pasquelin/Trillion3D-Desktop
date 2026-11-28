//! The tests of the surface, without the harness (`docs/design/gpu.md` §12; amendment 3, line 2).
//!
//! The calls of the presentation layer need the main thread, and the standard harness runs each
//! test on a thread of its own: this binary's `main` runs on the main thread of the process. It
//! says the name and the result of each test, then the counts passed and skipped; it ends in
//! failure at the first failure. It takes the arguments the steps of `tools/check.sh` give it
//! (`--ignored`: the tests of allocation only, else only the others) and those of a run by hand
//! (a filter of names, `--exact`, `--include-ignored`, `--list`; `--nocapture`, `--test-threads`
//! and `--quiet` taken without effect); any other argument is refused by its name. Without an
//! adapter at the floor, a test of a device says "skipped", with the reason, and passes.
//!
//! Nothing is left on the screen: the views are never in a window, so nothing is shown; every
//! view and surface ends with its test; no process is started; every wait has its bound, and the
//! bound is a failure.

#[cfg(target_os = "macos")]
mod apple {
    use core::ffi::c_void;
    use core::num::NonZeroUsize;
    use core::ptr::NonNull;
    use core::sync::atomic::{AtomicBool, Ordering};
    use core::time::Duration;
    use std::panic::AssertUnwindSafe;
    use std::sync::Arc;
    use std::time::Instant;

    use objc2::msg_send;
    use objc2::rc::{Allocated, Retained};
    use objc2::runtime::{AnyClass, AnyObject, NSObject};
    use objc2_foundation::{NSBundle, NSDate, NSPoint, NSRect, NSRunLoop, NSSize, ns_string};
    use raw_window_handle::{AppKitWindowHandle, RawWindowHandle, WebWindowHandle, WindowHandle};
    use t3dd_metal_bridge::{
        ApiPath, BatchKind, BridgeDevice, BridgeError, BridgeSurface, ClearColor, Cut,
        DisplayLinkControl, DisplayLinkDesc, DisplayLinkSink, FinalCopy, FloorVerdict,
        FrameRateRange, LayerDesc, LayerExtent, MainThreadMarker, MemoryKind, NativeSlot,
        OpenOptions, OpenedDevice, PassStages, TextureDesc, TextureFormat, TextureUsage, adapters,
        create_surface, main_thread, open, prime_this_thread,
    };

    /// The bound of every wait: never a condition of success, only the bound of a fault.
    const FAULT_DELAY: Duration = Duration::from_secs(10);

    /// The slice of time the main run loop runs for, between two looks at a condition.
    const RUN_SLICE: f64 = 0.01;

    /// The side of the views and of the images of the tests, in points and in pixels.
    const SIDE: f64 = 64.0;

    /// The side of the images of the tests, in pixels.
    const PIXELS: u32 = 64;

    /// The rounds an allocation test counts, once primed.
    const ROUNDS: usize = 16;

    /// A description of a layer on the path of the copy.
    const COPY_LAYER: LayerDesc = LayerDesc {
        format: TextureFormat::Bgra8Unorm,
        final_copy: FinalCopy::Copy,
        extended_range: false,
    };

    /// The size of the images of the tests.
    const EXTENT: LayerExtent = LayerExtent {
        width: PIXELS,
        height: PIXELS,
    };

    /// A display link of the tests: two images in flight, any rate.
    const LINK: DisplayLinkDesc = DisplayLinkDesc {
        latency_frames: 2,
        rate: FrameRateRange {
            minimum_hz: 1.0,
            maximum_hz: 120.0,
            preferred_hz: None,
        },
    };

    /// What a test gives: passed, or skipped with its reason.
    enum Outcome {
        Passed,
        Skipped(&'static str),
    }

    /// The result of a test: its outcome, or the message of its failure.
    type Ran = Result<Outcome, String>;

    /// A test: its name, whether it is a test of allocation (run under `--ignored`), its body.
    struct Test {
        name: &'static str,
        allocation: bool,
        body: fn(MainThreadMarker) -> Ran,
    }

    /// Every test of the binary.
    const TESTS: [Test; 15] = [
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
            name: "unpresented_image_is_held_and_reused",
            allocation: false,
            body: unpresented_image_is_held_and_reused,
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
            name: "display_link_wakes_the_present_thread",
            allocation: false,
            body: display_link_wakes_the_present_thread,
        },
        Test {
            name: "display_link_image_is_never_presented_at_a_time",
            allocation: false,
            body: display_link_image_is_never_presented_at_a_time,
        },
        Test {
            name: "acquire_allocates_nothing",
            allocation: true,
            body: acquire_allocates_nothing,
        },
        Test {
            name: "display_link_delegate_allocates_nothing",
            allocation: true,
            body: display_link_delegate_allocates_nothing,
        },
        Test {
            name: "present_without_link_allocates_nothing",
            allocation: true,
            body: present_without_link_allocates_nothing,
        },
    ];

    /// Which tests a run takes.
    struct Choice {
        ignored: bool,
        include_ignored: bool,
        exact: bool,
        list: bool,
        filter: Option<String>,
    }

    impl Choice {
        fn takes(&self, test: &Test) -> bool {
            let kind = self.include_ignored || test.allocation == self.ignored;
            let named = match &self.filter {
                None => true,
                Some(filter) if self.exact => test.name == filter,
                Some(filter) => test.name.contains(filter.as_str()),
            };
            kind && named
        }
    }

    /// The arguments, or the name of the one refused.
    fn choice(arguments: impl Iterator<Item = String>) -> Result<Choice, String> {
        let mut choice = Choice {
            ignored: false,
            include_ignored: false,
            exact: false,
            list: false,
            filter: None,
        };
        let mut arguments = arguments.peekable();
        while let Some(argument) = arguments.next() {
            match argument.as_str() {
                "--ignored" => choice.ignored = true,
                "--include-ignored" => choice.include_ignored = true,
                "--exact" => choice.exact = true,
                "--list" => choice.list = true,
                "--nocapture" | "--quiet" | "-q" => {}
                "--test-threads" => {
                    arguments.next();
                }
                other if other.starts_with("--test-threads=") => {}
                other if other.starts_with('-') => return Err(other.to_owned()),
                other if choice.filter.is_none() => choice.filter = Some(other.to_owned()),
                other => return Err(other.to_owned()),
            }
        }
        Ok(choice)
    }

    /// Runs the tests the arguments choose; the code of the process.
    pub(crate) fn run() -> i32 {
        let Some(main) = MainThreadMarker::new() else {
            eprintln!("error: the tests of the surface run on the main thread");
            return 1;
        };
        let choice = match choice(std::env::args().skip(1)) {
            Ok(choice) => choice,
            Err(refused) => {
                eprintln!("error: unknown argument `{refused}`");
                return 1;
            }
        };
        // AppKit first, as in an application, whose window library links it before any layer.
        if let Err(message) = view_class() {
            eprintln!("error: {message}");
            return 1;
        }
        if choice.list {
            for test in TESTS.iter().filter(|test| choice.takes(test)) {
                println!("{}: test", test.name);
            }
            return 0;
        }
        let (mut passed, mut skipped) = (0, 0);
        for test in TESTS.iter().filter(|test| choice.takes(test)) {
            let ran = std::panic::catch_unwind(AssertUnwindSafe(|| (test.body)(main)));
            match ran {
                Ok(Ok(Outcome::Passed)) => {
                    passed += 1;
                    println!("test {} ... ok", test.name);
                }
                Ok(Ok(Outcome::Skipped(reason))) => {
                    skipped += 1;
                    println!("test {} ... skipped: {reason}", test.name);
                }
                Ok(Err(message)) => {
                    println!("test {} ... FAILED: {message}", test.name);
                    return 1;
                }
                Err(_) => {
                    println!("test {} ... FAILED (panicked)", test.name);
                    return 1;
                }
            }
        }
        println!("test result: ok. {passed} passed; {skipped} skipped");
        0
    }

    /// A failure of a test, with what came instead, unless `holds`.
    fn check(holds: bool, what: &str) -> Result<(), String> {
        if holds { Ok(()) } else { Err(what.to_owned()) }
    }

    /// The value, or the failure of the test with what came instead.
    fn must<T, E: core::fmt::Debug>(made: Result<T, E>, what: &str) -> Result<T, String> {
        made.map_err(|error| format!("{what}: {error:?}"))
    }

    /// The value, or the failure of the test.
    fn some<T>(value: Option<T>, what: &str) -> Result<T, String> {
        value.ok_or_else(|| what.to_owned())
    }

    /// The reason a test of a device is skipped on a machine without an adapter at the floor.
    const NO_ADAPTER: &str = "no adapter of this machine meets the floor";

    /// A device of the machine's best path, or `None` without an adapter at the floor.
    fn device() -> Result<Option<OpenedDevice>, String> {
        let Some(adapter) = adapters()
            .into_iter()
            .find(|adapter| adapter.floor == FloorVerdict::Meets)
        else {
            return Ok(None);
        };
        let api = if adapter.metal4 {
            ApiPath::Metal4
        } else {
            ApiPath::Metal3
        };
        let options = OpenOptions {
            api,
            queues: some(NonZeroUsize::new(1), "one queue")?,
            max_buffers: 8,
            max_textures: 8,
            max_pipelines: 0,
            max_accels: 0,
            max_heaps: 1,
            close_wait: FAULT_DELAY,
            snapshots: some(NonZeroUsize::new(8), "eight snapshots")?,
            table_cases: 8,
            readback_slots: 1,
            readback_slot_bytes: 256,
        };
        must(open(adapter.registry_id, &options), "the device opens").map(Some)
    }

    /// The class `NSView`, AppKit loaded first if the binary does not link it: `classNamed:` of
    /// its bundle loads its code (the bridge itself never loads it, the window's library does).
    fn view_class() -> Result<&'static AnyClass, String> {
        if let Some(class) = AnyClass::get(c"NSView") {
            return Ok(class);
        }
        let appkit = some(
            NSBundle::bundleWithPath(ns_string!("/System/Library/Frameworks/AppKit.framework")),
            "the bundle of AppKit",
        )?;
        some(appkit.classNamed(ns_string!("NSView")), "the class NSView")
    }

    /// A new `NSView` of the given frame, never in a window.
    fn new_view(x: f64, y: f64, width: f64, height: f64) -> Result<Retained<AnyObject>, String> {
        let class = view_class()?;
        let frame = NSRect::new(NSPoint::new(x, y), NSSize::new(width, height));
        // SAFETY: P170 — `alloc` of the class `NSView`, on the main thread (the binary's `main`);
        // the object is initialized once, just below.
        let view: Allocated<AnyObject> = unsafe { msg_send![class, alloc] };
        // SAFETY: P170 — `initWithFrame:`, the initializer of `NSView`, once, with a rectangle.
        let view: Option<Retained<AnyObject>> = unsafe { msg_send![view, initWithFrame: frame] };
        some(view, "a new view")
    }

    /// Adds `child` on top of the subviews of `parent`.
    fn add_subview(parent: &AnyObject, child: &AnyObject) {
        // SAFETY: P170 — both are `NSView`s this binary made, on the main thread.
        let () = unsafe { msg_send![parent, addSubview: child] };
    }

    /// The subviews of `view`, from the lowest.
    fn subviews(view: &AnyObject) -> Vec<Retained<AnyObject>> {
        // SAFETY: P170 — `view` is an `NSView`, on the main thread; `subviews` gives an array.
        let array: Retained<AnyObject> = unsafe { msg_send![view, subviews] };
        // SAFETY: the array of the subviews, an `NSArray`; `count` takes nothing.
        let count: usize = unsafe { msg_send![&*array, count] };
        (0..count)
            .map(|index| {
                // SAFETY: the index is below the count of the array.
                let child: Retained<AnyObject> =
                    unsafe { msg_send![&*array, objectAtIndex: index] };
                child
            })
            .collect()
    }

    /// The deepest view of `view` that holds the point, in the coordinates of its parent.
    fn hit(view: &AnyObject, x: f64, y: f64) -> Option<Retained<AnyObject>> {
        // SAFETY: P170 — `view` is an `NSView`, on the main thread; `hitTest:` takes a point.
        unsafe { msg_send![view, hitTest: NSPoint::new(x, y)] }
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
        parent: Retained<AnyObject>,
        surface: Option<BridgeSurface>,
    }

    /// A device, a parent view, and a surface on it, or `None` without an adapter at the floor.
    fn made(main: MainThreadMarker) -> Result<Option<Made>, String> {
        let Some(opened) = device()? else {
            return Ok(None);
        };
        let parent = new_view(0.0, 0.0, SIDE, SIDE)?;
        let surface = must(
            create_surface(
                &opened.device,
                &handle_of(&parent),
                &COPY_LAYER,
                EXTENT,
                main,
            ),
            "the surface is made",
        )?;
        Ok(Some(Made {
            opened,
            parent,
            surface: Some(surface),
        }))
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

    /// A texture of the device the output image of a presentation is: the format and size of the
    /// layer, cleared and copied from; resident once the service point ran.
    fn output(opened: &mut OpenedDevice) -> Result<NativeSlot, String> {
        let texture = must(
            opened.device.create_texture(&TextureDesc {
                width: PIXELS,
                height: PIXELS,
                format: TextureFormat::Bgra8Unorm,
                usage: TextureUsage::COPY_SOURCE.with(TextureUsage::RENDER_TARGET),
                kind: MemoryKind::Device,
            }),
            "the output image",
        )?;
        must(opened.service.service(&opened.device), "the service point")?;
        Ok(texture)
    }

    /// Clears `texture`, presents `image` copied from it, submits, and waits for the GPU. Gives
    /// the refusal of `present`, if any.
    fn present_once(
        device: &BridgeDevice,
        pool: &mut t3dd_metal_bridge::CommandPool,
        surface: &BridgeSurface,
        texture: NativeSlot,
        image: t3dd_metal_bridge::SurfaceImage,
        at: Option<f64>,
    ) -> Result<Result<(), BridgeError>, String> {
        let mut batch = must(device.open_batch(pool, BatchKind::Frame), "a batch opens")?;
        let color: ClearColor = [0.0, 0.5, 1.0, 1.0];
        must(batch.clear(device, texture, color), "the clear")?;
        let cut = Cut {
            before: PassStages::RENDER,
            after: PassStages::COPY,
        };
        must(batch.cut(device, &cut), "the cut")?;
        let presented = batch.present(device, surface, texture, image, at);
        let mut batches = vec![batch];
        let mut spent = Vec::with_capacity(1);
        let value = must(
            device.submit(&mut batches, &[], &mut spent),
            "the submission",
        )?;
        let queue = must(device.queue(0), "the queue")?;
        let start = Instant::now();
        while device.completed(queue) < value {
            check(
                start.elapsed() < FAULT_DELAY,
                "the GPU never reached the presentation",
            )?;
            std::thread::yield_now();
        }
        for parts in spent {
            must(pool.recycle(parts), "the parts back to their pool")?;
        }
        Ok(presented)
    }

    fn apple_layer_calls_need_the_main_thread(_main: MainThreadMarker) -> Ran {
        check(main_thread().is_ok(), "the main thread has its marker")?;
        let off = std::thread::spawn(|| main_thread().err());
        let refused = must(
            off.join().map_err(|_| "the thread panicked"),
            "the other thread",
        )?;
        check(
            refused == Some(BridgeError::NotMainThread)
                && refused.map(BridgeError::code) == Some("gpu.not_main_thread"),
            "another thread is refused by its name",
        )?;
        Ok(Outcome::Passed)
    }

    fn window_handle_of_another_kind_is_refused(main: MainThreadMarker) -> Ran {
        let Some(opened) = device()? else {
            return Ok(Outcome::Skipped(NO_ADAPTER));
        };
        let web = RawWindowHandle::Web(WebWindowHandle::new(1));
        // SAFETY: P169 — a handle of the web holds no pointer, only a number.
        let web = unsafe { WindowHandle::borrow_raw(web) };
        let refused = create_surface(&opened.device, &web, &COPY_LAYER, EXTENT, main).err();
        check(
            refused == Some(BridgeError::WindowKindUnsupported),
            "a handle of the web is refused",
        )?;
        let object = NSObject::new();
        let refused = create_surface(
            &opened.device,
            &handle_of(&object),
            &COPY_LAYER,
            EXTENT,
            main,
        )
        .err();
        check(
            refused == Some(BridgeError::WindowKindUnsupported),
            "an object that is no view is refused, before any message",
        )?;
        Ok(Outcome::Passed)
    }

    fn metal_child_view_hosts_the_layer(main: MainThreadMarker) -> Ran {
        let Some(mut made) = made(main)? else {
            return Ok(Outcome::Skipped(NO_ADAPTER));
        };
        let children = subviews(&made.parent);
        check(children.len() == 1, "the surface adds one subview")?;
        let child = &children[0];
        // SAFETY: P170 — the child is an `NSView`, on the main thread; `layer` gives its layer.
        let layer: Option<Retained<AnyObject>> = unsafe { msg_send![&**child, layer] };
        let layer = some(layer, "the child view has a layer")?;
        let metal = some(AnyClass::get(c"CAMetalLayer"), "the class CAMetalLayer")?;
        check(
            same_class(&layer, metal),
            "the layer of the child view is a CAMetalLayer",
        )?;
        // SAFETY: P170 — `wantsLayer` of the child view.
        let wants: bool = unsafe { msg_send![&**child, wantsLayer] };
        check(wants, "the child view hosts its layer")?;
        // SAFETY: P170 — `frame` of the child view.
        let frame: NSRect = unsafe { msg_send![&**child, frame] };
        check(
            frame.size == NSSize::new(SIDE, SIDE),
            "the child view has the size of its parent",
        )?;
        // SAFETY: P170 — `layer` of the parent view received.
        let parent_layer: Option<Retained<AnyObject>> = unsafe { msg_send![&*made.parent, layer] };
        check(
            parent_layer.is_none(),
            "the layer of the view received is never touched",
        )?;
        made.surface = None;
        check(
            subviews(&made.parent).is_empty(),
            "the child view ends with its surface",
        )?;
        Ok(Outcome::Passed)
    }

    /// Whether `object` is of `class` exactly.
    fn same_class(object: &AnyObject, class: &AnyClass) -> bool {
        object.class() == class
    }

    fn child_view_passes_events_to_its_parent(main: MainThreadMarker) -> Ran {
        let Some(made) = made(main)? else {
            return Ok(Outcome::Skipped(NO_ADAPTER));
        };
        let children = subviews(&made.parent);
        let child = some(children.first(), "the child view")?;
        // SAFETY: P170 — `nextResponder` of the child view.
        let next: Option<Retained<AnyObject>> = unsafe { msg_send![&**child, nextResponder] };
        let next = some(next, "the child view has a next responder")?;
        check(
            same(&next, &made.parent),
            "the next responder of the child view is its parent",
        )?;
        let reached = some(hit(&made.parent, SIDE / 2.0, SIDE / 2.0), "a click inside")?;
        check(
            same(&reached, child),
            "a click only the child covers reaches it, then its parent",
        )?;
        Ok(Outcome::Passed)
    }

    fn child_view_stays_under_existing_subviews(main: MainThreadMarker) -> Ran {
        let Some(opened) = device()? else {
            return Ok(Outcome::Skipped(NO_ADAPTER));
        };
        let parent = new_view(0.0, 0.0, SIDE, SIDE)?;
        let quarter = SIDE / 4.0;
        let button = new_view(0.0, 0.0, quarter, quarter)?;
        add_subview(&parent, &button);
        let surface = must(
            create_surface(
                &opened.device,
                &handle_of(&parent),
                &COPY_LAYER,
                EXTENT,
                main,
            ),
            "the surface is made",
        )?;
        let children = subviews(&parent);
        check(children.len() == 2, "one subview more")?;
        check(
            same(&children[1], &button),
            "the subview already there stays on top",
        )?;
        let clicked = some(
            hit(&parent, quarter / 2.0, quarter / 2.0),
            "a click on the subview",
        )?;
        check(same(&clicked, &button), "the subview receives its clicks")?;
        let elsewhere = some(hit(&parent, SIDE - 1.0, SIDE - 1.0), "a click elsewhere")?;
        check(
            same(&elsewhere, &children[0]),
            "the child view takes the rest",
        )?;
        drop(surface);
        check(
            subviews(&parent).len() == 1,
            "the subview stays when the surface ends",
        )?;
        Ok(Outcome::Passed)
    }

    fn unpresented_image_is_held_and_reused(main: MainThreadMarker) -> Ran {
        let Some(mut made) = made(main)? else {
            return Ok(Outcome::Skipped(NO_ADAPTER));
        };
        let texture = output(&mut made.opened)?;
        let queue = must(made.opened.device.queue(0), "the queue")?;
        let mut pool = must(made.opened.device.create_pool(queue), "a pool")?;
        let surface = some(made.surface.as_mut(), "the surface")?;
        let image = some(surface.acquire(), "an image")?;
        let first = image.drawable_id();
        drop(image);
        let again = some(surface.acquire(), "the image held")?;
        check(
            again.drawable_id() == first,
            "the image let go is held and taken again",
        )?;
        surface.recreate();
        let device = &made.opened.device;
        let surface = some(made.surface.as_ref(), "the surface")?;
        let stale = present_once(device, &mut pool, surface, texture, again, None)?;
        check(
            stale == Err(BridgeError::SurfaceImageStale),
            "an image of the chain before a recreation is refused",
        )?;
        let surface = some(made.surface.as_mut(), "the surface")?;
        let image = some(surface.acquire(), "an image of the new chain")?;
        let surface = some(made.surface.as_ref(), "the surface")?;
        let presented = present_once(device, &mut pool, surface, texture, image, None)?;
        check(presented == Ok(()), "an image of this chain is presented")?;
        Ok(Outcome::Passed)
    }

    fn display_link_control_refuses_values_out_of_bounds(main: MainThreadMarker) -> Ran {
        let Some(mut made) = made(main)? else {
            return Ok(Outcome::Skipped(NO_ADAPTER));
        };
        let sink = DisplayLinkSink {
            wake: std::thread::current(),
        };
        let surface = some(made.surface.as_mut(), "the surface")?;
        let mut wrong = LINK;
        wrong.latency_frames = 3;
        let refused = surface.display_link(&wrong, sink.clone(), main).err();
        check(
            refused == Some(BridgeError::LinkOutOfBounds),
            "a latency of 3 is refused",
        )?;
        let control = must(surface.display_link(&LINK, sink, main), "the link")?;
        must(control.set_paused(true, main), "the link pauses")?;
        for frames in [0, 3] {
            check(
                control.set_latency(frames, main) == Err(BridgeError::LinkOutOfBounds),
                "a latency other than 1 or 2 is refused",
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
            check(
                control.set_rate_range(range, main) == Err(BridgeError::LinkOutOfBounds),
                "a range out of bounds is refused",
            )?;
        }
        must(
            control.set_rate_range(LINK.rate, main),
            "a range inside its bounds",
        )?;
        Ok(Outcome::Passed)
    }

    fn display_link_control_ends_with_its_surface(main: MainThreadMarker) -> Ran {
        let Some(mut made) = made(main)? else {
            return Ok(Outcome::Skipped(NO_ADAPTER));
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
        check(
            first.set_paused(true, main) == Err(BridgeError::LinkEnded),
            "a second link ends the first",
        )?;
        must(second.set_paused(true, main), "the second link is live")?;
        made.surface = None;
        let ended: [&DisplayLinkControl; 1] = [&second];
        for control in ended {
            check(
                control.set_paused(false, main) == Err(BridgeError::LinkEnded)
                    && control.set_latency(1, main) == Err(BridgeError::LinkEnded)
                    && control.set_rate_range(LINK.rate, main) == Err(BridgeError::LinkEnded),
                "every setting is refused once the surface is destroyed",
            )?;
        }
        Ok(Outcome::Passed)
    }

    fn display_link_control_survives_recreate(main: MainThreadMarker) -> Ran {
        let Some(mut made) = made(main)? else {
            return Ok(Outcome::Skipped(NO_ADAPTER));
        };
        let sink = DisplayLinkSink {
            wake: std::thread::current(),
        };
        let surface = some(made.surface.as_mut(), "the surface")?;
        let control = must(surface.display_link(&LINK, sink, main), "the link")?;
        let larger = LayerExtent {
            width: PIXELS * 2,
            height: PIXELS * 2,
        };
        must(surface.resize_layer(larger, main), "the layer resized")?;
        surface.recreate();
        check(surface.extent() == larger, "the chain takes the new size")?;
        must(control.set_paused(true, main), "the control is still live")?;
        Ok(Outcome::Passed)
    }

    fn surface_dropped_off_main_thread_is_swept(main: MainThreadMarker) -> Ran {
        let Some(mut made) = made(main)? else {
            return Ok(Outcome::Skipped(NO_ADAPTER));
        };
        let sink = DisplayLinkSink {
            wake: std::thread::current(),
        };
        let surface = some(made.surface.take(), "the surface")?;
        let mut surface = surface;
        let control = must(surface.display_link(&LINK, sink, main), "the link")?;
        let off = std::thread::spawn(move || drop(surface));
        must(
            off.join().map_err(|_| "the thread panicked"),
            "the drop off the main thread",
        )?;
        check(
            subviews(&made.parent).len() == 1,
            "the child view stays until the next call",
        )?;
        let refused = control.set_paused(true, main);
        check(
            refused == Err(BridgeError::LinkEnded),
            "the next call ends the link first",
        )?;
        check(
            subviews(&made.parent).is_empty(),
            "and takes the child view out",
        )?;
        Ok(Outcome::Passed)
    }

    fn display_link_wakes_the_present_thread(main: MainThreadMarker) -> Ran {
        let Some(mut made) = made(main)? else {
            return Ok(Outcome::Skipped(NO_ADAPTER));
        };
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
        let sink = DisplayLinkSink {
            wake: present.thread().clone(),
        };
        let control = must(surface.display_link(&LINK, sink, main), "the link")?;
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
        check(
            update.render_deadline > 0.0 && update.target_display >= update.render_deadline,
            "the update carries its two times",
        )?;
        must(control.set_paused(true, main), "the link pauses")?;
        drop(surface);
        Ok(Outcome::Passed)
    }

    fn display_link_image_is_never_presented_at_a_time(main: MainThreadMarker) -> Ran {
        let Some(mut made) = made(main)? else {
            return Ok(Outcome::Skipped(NO_ADAPTER));
        };
        let texture = output(&mut made.opened)?;
        let queue = must(made.opened.device.queue(0), "the queue")?;
        let mut pool = must(made.opened.device.create_pool(queue), "a pool")?;
        let sink = DisplayLinkSink {
            wake: std::thread::current(),
        };
        let surface = some(made.surface.as_mut(), "the surface")?;
        let control = must(surface.display_link(&LINK, sink, main), "the link")?;
        let mut update = None;
        run_until(
            || {
                update = made.surface.as_mut().and_then(BridgeSurface::link_update);
                update.is_some()
            },
            "an update of the link",
        )?;
        let surface = some(made.surface.as_mut(), "the surface")?;
        let image = some(surface.acquire(), "the image of the link")?;
        let first = image.drawable_id();
        let device = &made.opened.device;
        let surface = some(made.surface.as_ref(), "the surface")?;
        let at = some(update, "the update")?.target_display;
        let refused = present_once(device, &mut pool, surface, texture, image, Some(at))?;
        check(
            refused == Err(BridgeError::TargetTimeWithLink),
            "a time is refused while the surface has a link",
        )?;
        let surface = some(made.surface.as_mut(), "the surface")?;
        let held = some(surface.acquire(), "the image held")?;
        check(
            held.drawable_id() == first,
            "the image refused is held, never lost",
        )?;
        let surface = some(made.surface.as_ref(), "the surface")?;
        let presented = present_once(device, &mut pool, surface, texture, held, None)?;
        check(presented == Ok(()), "without a time, it is presented")?;
        must(control.set_paused(true, main), "the link pauses")?;
        Ok(Outcome::Passed)
    }

    /// The reason a test of allocation is skipped under debug assertions: `objc2` checks every
    /// message then, which allocates.
    const UNDER_DEBUG_ASSERTIONS: &str =
        "objc2 checks every message under debug assertions, which allocates";

    /// Counts what `act` allocates on this thread.
    fn allocations(act: impl FnOnce()) -> u64 {
        allocation_counter::measure(act).count_total
    }

    fn acquire_allocates_nothing(main: MainThreadMarker) -> Ran {
        if cfg!(debug_assertions) {
            return Ok(Outcome::Skipped(UNDER_DEBUG_ASSERTIONS));
        }
        let Some(mut made) = made(main)? else {
            return Ok(Outcome::Skipped(NO_ADAPTER));
        };
        prime_this_thread();
        let surface = some(made.surface.as_mut(), "the surface")?;
        drop(surface.acquire());
        let counted = allocations(|| {
            for _ in 0..ROUNDS {
                drop(surface.acquire());
            }
        });
        check(counted == 0, &format!("acquire allocated {counted} times"))?;
        Ok(Outcome::Passed)
    }

    fn present_without_link_allocates_nothing(main: MainThreadMarker) -> Ran {
        if cfg!(debug_assertions) {
            return Ok(Outcome::Skipped(UNDER_DEBUG_ASSERTIONS));
        }
        let Some(mut made) = made(main)? else {
            return Ok(Outcome::Skipped(NO_ADAPTER));
        };
        prime_this_thread();
        let texture = output(&mut made.opened)?;
        let queue = must(made.opened.device.queue(0), "the queue")?;
        let mut pool = must(made.opened.device.create_pool(queue), "a pool")?;
        let device = &made.opened.device;
        let surface = some(made.surface.as_mut(), "the surface")?;
        let image = some(surface.acquire(), "an image")?;
        let surface = some(made.surface.as_ref(), "the surface")?;
        must(
            present_once(device, &mut pool, surface, texture, image, None)?,
            "the first",
        )?;
        let mut batches = Vec::with_capacity(1);
        let mut spent = Vec::with_capacity(1);
        let mut outcome: Result<(), String> = Ok(());
        let counted = allocations(|| {
            outcome = (|| {
                let mut batch = must(device.open_batch(&mut pool, BatchKind::Frame), "a batch")?;
                let surface = some(made.surface.as_mut(), "the surface")?;
                let image = some(surface.acquire(), "an image")?;
                let surface = some(made.surface.as_ref(), "the surface")?;
                must(
                    batch.present(device, surface, texture, image, None),
                    "present",
                )?;
                batches.push(batch);
                let value = must(device.submit(&mut batches, &[], &mut spent), "submit")?;
                let start = Instant::now();
                while device.completed(queue) < value {
                    check(start.elapsed() < FAULT_DELAY, "the GPU never reached it")?;
                    std::thread::yield_now();
                }
                for parts in spent.drain(..) {
                    must(pool.recycle(parts), "recycle")?;
                }
                Ok(())
            })();
        });
        outcome?;
        check(counted == 0, &format!("present allocated {counted} times"))?;
        Ok(Outcome::Passed)
    }

    fn display_link_delegate_allocates_nothing(main: MainThreadMarker) -> Ran {
        if cfg!(debug_assertions) {
            return Ok(Outcome::Skipped(UNDER_DEBUG_ASSERTIONS));
        }
        let Some(mut made) = made(main)? else {
            return Ok(Outcome::Skipped(NO_ADAPTER));
        };
        prime_this_thread();
        let sink = DisplayLinkSink {
            wake: std::thread::current(),
        };
        let surface = some(made.surface.as_mut(), "the surface")?;
        let control = must(surface.display_link(&LINK, sink, main), "the link")?;
        // Primed: the first updates pass, and the sink's place is taken from then on.
        run_until(
            || {
                made.surface
                    .as_ref()
                    .is_some_and(|surface| surface.counters().link_refused > 0)
            },
            "a refused update",
        )?;
        let before = made
            .surface
            .as_ref()
            .map_or(0, |surface| surface.counters().link_refused);
        let mut outcome = Ok(());
        let counted = allocations(|| {
            outcome = run_until(
                || {
                    made.surface
                        .as_ref()
                        .is_some_and(|surface| surface.counters().link_refused > before + 1)
                },
                "two updates more",
            );
        });
        outcome?;
        must(control.set_paused(true, main), "the link pauses")?;
        check(
            counted == 0,
            &format!("the delegate allocated {counted} times"),
        )?;
        Ok(Outcome::Passed)
    }
}

fn main() {
    #[cfg(target_os = "macos")]
    std::process::exit(apple::run());
}
