//! CPU-side instrumentation: zone sites, zones, the frame mark and thread names.
//!
//! This module is the same in both builds. It only delegates to the sink selected at
//! compile time, and every function here is always inlined so that nothing of it remains
//! when the sink is the inert one.

use std::marker::PhantomData;
use std::rc::Rc;

use crate::sink;

/// One instrumented place in the code: a zone name and where it was declared.
///
/// Built by [`zone_site!`](crate::zone_site), once per call site. A plain value: copying
/// it is free, and it may be stored and shared between threads.
#[derive(Clone, Copy)]
pub struct ZoneSite {
    pub(crate) site: sink::ZoneSite,
}

/// An open CPU zone. The zone closes when this guard is dropped.
///
/// Built by [`cpu_zone!`](crate::cpu_zone). Zones opened on a thread close in the reverse
/// order of their opening, which scopes guarantee. A zone closes on the thread that opened
/// it: the guard cannot be sent to another thread, in either build.
///
/// ```compile_fail,E0277
/// fn requires_send<T: Send>(_: T) {}
/// requires_send(t3dd_profiling::cpu_zone!("stays on its thread"));
/// ```
// Only a nightly toolchain checks the error code named above: on a stable one this example
// passes on any error. What holds the claim on every toolchain is the unit test
// `a_zone_guard_cannot_be_sent_to_another_thread`, at the end of this file.
#[must_use = "a zone closes as soon as its guard is dropped: bind it to a named variable"]
pub struct CpuZone {
    _zone: sink::CpuZone,
    /// Never instantiated: ties the guard to its thread in both builds, so that code which
    /// compiles without instrumentation also compiles with it.
    _thread_bound: PhantomData<Rc<()>>,
}

impl CpuZone {
    /// Opens a zone at `site`. [`cpu_zone!`](crate::cpu_zone) is the usual way in.
    #[inline(always)]
    pub fn enter(site: ZoneSite) -> Self {
        Self {
            _zone: sink::CpuZone::enter(site.site),
            _thread_bound: PhantomData,
        }
    }

    /// Attaches a short text to this open zone: the profiler shows it with the zone (the
    /// context of trace of a call, for example). Each call adds a line.
    ///
    /// Without instrumentation it does nothing and allocates nothing. With it, the client
    /// copies the text; a text longer than the build setting `profiling.zone_text_max_bytes`
    /// ([`ZONE_TEXT_MAX_BYTES_BUILT`](crate::ZONE_TEXT_MAX_BYTES_BUILT)) is cut at the last
    /// character boundary before that length.
    #[inline(always)]
    pub fn attach_text(&self, text: &str) {
        self._zone.attach_text(text);
    }
}

/// Marks the end of a frame of the main loop.
///
/// Call it once per frame, at the point where one frame ends and the next begins.
///
/// With instrumentation, each call takes a lock inside the Tracy client, the one GPU
/// events take: zones and plots do not.
#[inline(always)]
pub fn mark_frame() {
    sink::mark_frame();
}

/// Starts the profiler client, so that no event pays for its start (`crate`, "On").
///
/// Call it once, when the program is launched, before its first thread and its first event. The
/// hosts of the engine and the editor do. A program that forgets it loses nothing but time: the
/// first event starts the client. Called again, it does nothing. The client is already started
/// before `main` elsewhere than on Apple systems, and without instrumentation there is none.
#[inline(always)]
pub fn start_client() {
    sink::start_client();
}

/// Names the calling thread in the capture.
///
/// Call it once, from the thread itself, when the thread starts: never per task nor per
/// frame, because the profiler client keeps every name it is given until the process
/// ends. The name stops at its first NUL character, if it has one.
///
/// This is not the way to name a thread for the operating system. Without instrumentation
/// it does nothing; with it, the client also renames the thread of the system on Linux and
/// on Windows, and not on macOS.
#[inline(always)]
pub fn name_current_thread(name: &str) {
    sink::name_current_thread(name);
}

/// True while a profiler is connected and reading the capture.
///
/// Always false without instrumentation.
#[inline(always)]
#[must_use]
pub fn is_profiler_connected() -> bool {
    sink::is_profiler_connected()
}

/// Gives the profiler client time to send the last events, before the process ends.
///
/// Call it once, when everything there was to record has been recorded, just before the
/// process ends. Never call it in a frame: it may put the calling thread to sleep.
///
/// This is a wait, not a guarantee. On Apple systems the client library never stops its
/// client: when the process ends, nothing sends what the client still holds. The manual
/// of Tracy states that limit in its section "Apple woes": "profiling is interrupted when
/// the application exits", which "will result in missing zones". Neither the
/// `TRACY_NO_EXIT` variable nor the `flush-on-exit` option of the client library changes
/// it: both only act when the client is stopped, which never happens there.
///
/// What is lost is what the client had not sent yet. Its sending thread, when it finds
/// nothing to send, sleeps a fixed period before it looks again: what is emitted during
/// its last sleep never leaves, which takes the end of the last frame out of the capture.
/// This function waits two of those periods, time for that thread to come round and send.
/// Nothing tells it that the events have left: a machine busy enough can still lose them.
/// Nor does the wait cover a sending that runs late, when the profiler connected late or
/// the client holds a large backlog. And the names first seen at the very end (zone
/// locations, thread and plot names) are asked for by the profiler to the living client,
/// which no longer answers once it is gone.
/// A clean stop of the client will replace this wait once the client can be stopped from
/// here.
///
/// It returns at once when there is nothing to wait for: when no profiler is connected,
/// since the client then sends nothing; on the systems where the client stops by itself
/// at the end of the process and sends what remains; and without instrumentation, where
/// it is nothing at all.
#[inline(always)]
pub fn let_last_events_leave() {
    sink::let_last_events_leave();
}

#[cfg(test)]
mod tests {
    use crate::{
        INSTRUMENTED, cpu_zone, is_profiler_connected, let_last_events_leave, mark_frame,
        name_current_thread,
    };

    /// Nothing can be observed from inside the process: this checks that every entry point
    /// can be called, in the build under test, without a profiler attached.
    #[test]
    fn the_whole_cpu_interface_runs_without_a_profiler() {
        name_current_thread("cpu interface test");
        name_current_thread("stops here\0never shown");
        for frame in 0..3_u32 {
            let _frame_zone = cpu_zone!("test frame");
            {
                let _nested_zone = cpu_zone!("test nested");
                crate::plot!("test frame index", f64::from(frame));
            }
            mark_frame();
        }
        let_last_events_leave();
    }

    #[test]
    fn a_plot_value_is_evaluated_only_when_instrumented() {
        let mut evaluations = 0_u32;
        crate::plot!("test evaluation count", {
            evaluations += 1;
            f64::from(evaluations)
        });
        assert_eq!(evaluations, u32::from(INSTRUMENTED));
    }

    #[test]
    fn no_profiler_is_ever_connected_without_instrumentation() {
        if !INSTRUMENTED {
            assert!(!is_profiler_connected());
        }
    }

    /// Checked when this test is compiled, in the build under test: were the guard `Send`,
    /// both implementations below would apply to it and the call could not choose one.
    ///
    /// The doctest of the guard shows the same to a reader, but it passes on any error: a
    /// stable toolchain does not check the error code it names.
    #[test]
    fn a_zone_guard_cannot_be_sent_to_another_thread() {
        trait AmbiguousIfSend<Marker> {
            fn check() {}
        }
        struct WhenSend;
        impl<T: ?Sized> AmbiguousIfSend<()> for T {}
        impl<T: ?Sized + Send> AmbiguousIfSend<WhenSend> for T {}

        <crate::CpuZone as AmbiguousIfSend<_>>::check();
    }
}
