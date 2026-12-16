//! Sink of an instrumented build: every event goes to the Tracy client.
//!
//! The client library starts its client by itself when the program is loaded, before
//! `main`. `Client::start()` only returns a handle to it: calling it on every event costs
//! nothing and cannot fail.

use std::ffi::CString;
use std::thread;
use std::time::Duration;

use tracy_client::{
    Client, GpuContext, GpuContextCreationError, GpuContextType, Span, SpanLocation,
};

use crate::gpu::{GpuApi, GpuClock, GpuTimelineError};
use crate::timestamp_ring::TimestampRing;

/// True on the systems where the client library never stops its client: Apple's. There
/// the client lives on the heap and is never destroyed, so nothing sends what it still
/// holds when the process ends: the limit the manual of Tracy states in its section
/// "Apple woes". Everywhere else the client is a static object: it is destroyed at the
/// end of the process, which waits for its sending thread, and that thread sends what
/// remains before it returns.
const CLIENT_IS_NEVER_STOPPED: bool = cfg!(target_vendor = "apple");

/// Fixed (standard): how long the sending thread of the client sleeps when it finds nothing
/// to send, before it looks again. Fixed by the client library, as read in the release
/// [`TRACY_RELEASE`](crate::TRACY_RELEASE) names: not a setting, and to be read again
/// when that release changes.
const CLIENT_POLL_PERIOD: Duration = Duration::from_millis(10);

/// Fixed (structure): polling periods the last events are given to leave, one for the sleep
/// the sending thread may have just begun, one for the pass in which it collects and sends
/// them.
///
/// Not a setting: the number follows from the loop of the sending thread, which sleeps
/// once, then makes one pass that sends. It changes only if that loop does.
const POLL_PERIODS_FOR_LAST_EVENTS: u32 = 2;

/// How long [`let_last_events_leave`] waits when a profiler is connected.
const LAST_EVENTS_WAIT: Duration = CLIENT_POLL_PERIOD.saturating_mul(POLL_PERIODS_FOR_LAST_EVENTS);

#[derive(Clone, Copy)]
pub struct ZoneSite {
    location: &'static SpanLocation,
}

pub struct CpuZone {
    /// Closes the zone when dropped.
    _span: Span,
}

impl CpuZone {
    #[inline]
    pub fn enter(site: ZoneSite) -> Self {
        Self {
            _span: Client::start().span(site.location, crate::ZONE_CALL_STACK_DEPTH),
        }
    }

    pub fn attach_text(&self, text: &str) {
        self._span.emit_text(kept_zone_text(text));
    }
}

/// What a zone keeps of `text`: at most `ZONE_TEXT_MAX_BYTES` bytes, cut at the last
/// character boundary before them.
fn kept_zone_text(text: &str) -> &str {
    let end = text.floor_char_boundary(crate::ZONE_TEXT_MAX_BYTES);
    text.get(..end).unwrap_or_default()
}

#[inline]
pub fn mark_frame() {
    Client::start().frame_mark();
}

pub fn name_current_thread(name: &str) {
    // The client copies the name and keeps the copy until the process ends: one call per
    // thread, not one per task. It turns the name into a C string and panics when the name
    // contains a NUL: cutting the name at its first NUL keeps it from panicking.
    let visible = name
        .split_once('\0')
        .map_or(name, |(before_nul, _)| before_nul);
    Client::start().set_thread_name(visible);
}

#[inline]
pub fn is_profiler_connected() -> bool {
    Client::is_connected()
}

pub fn let_last_events_leave() {
    // The wait covers the last sleep of the sending thread, and nothing more. It does not
    // cover a sending that runs late: a profiler that connected late, or a large backlog.
    // Nor does it cover the names first seen at the very end, which the profiler asks the
    // living client for (zone locations, thread and plot names), and which a client that
    // is gone no longer answers.
    if let Some(wait) = last_events_wait(CLIENT_IS_NEVER_STOPPED, Client::is_connected) {
        thread::sleep(wait);
    }
}

/// How long to wait for the last events to leave, if at all. Decides, and does nothing.
///
/// Waiting is due only where the client is never stopped, and only while a profiler is
/// connected: with none, the client sends nothing. `profiler_connected` is asked only when
/// the answer matters.
fn last_events_wait(
    client_is_never_stopped: bool,
    profiler_connected: impl FnOnce() -> bool,
) -> Option<Duration> {
    (client_is_never_stopped && profiler_connected()).then_some(LAST_EVENTS_WAIT)
}

/// Number of a pending GPU timestamp, as the capture protocol identifies it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TimestampSlot(u16);

pub struct GpuTimeline {
    context: GpuContext,
    ring: TimestampRing,
    /// The sites of the zones named at run time, by the key of their name, sorted: made once
    /// per key, at its first zone, never given back (the client keeps a site for the whole
    /// run); `None` for a name the client cannot carry, refused once.
    named_sites: Vec<(u32, Option<&'static SpanLocation>)>,
}

impl GpuTimeline {
    pub fn new(name: &str, api: GpuApi, clock: GpuClock) -> Result<Self, GpuTimelineError> {
        let created = Client::start().new_gpu_context(
            Some(name),
            context_type(api),
            clock.now_ticks,
            clock.nanoseconds_per_tick,
        );
        match created {
            Ok(context) => Ok(Self {
                context,
                ring: TimestampRing::new(),
                named_sites: Vec::new(),
            }),
            Err(GpuContextCreationError::TooManyContextsCreated) => {
                Err(GpuTimelineError::TooManyTimelines)
            }
        }
    }

    #[inline]
    pub fn begin_zone(&mut self, site: ZoneSite) -> Option<TimestampSlot> {
        let slot = self.ring.begin_zone()?;
        self.context.begin_span(site.location, slot);
        Some(TimestampSlot(slot))
    }

    #[inline]
    pub fn begin_named_zone(&mut self, key: u32, name: &'static str) -> Option<TimestampSlot> {
        let location = self.named_site(key, name)?;
        let slot = self.ring.begin_zone()?;
        self.context.begin_span(location, slot);
        Some(TimestampSlot(slot))
    }

    #[inline]
    pub fn end_zone(&mut self) -> Option<TimestampSlot> {
        let slot = self.ring.end_zone()?;
        self.context.end_span(slot);
        Some(TimestampSlot(slot))
    }

    #[inline]
    pub fn resolve(&mut self, slot: TimestampSlot, gpu_ticks: i64) -> Result<(), GpuTimelineError> {
        self.ring.resolve(slot.0)?;
        self.context.upload_gpu_timestamp(slot.0, gpu_ticks);
        Ok(())
    }

    #[inline]
    pub fn resynchronize(&mut self, gpu_ticks: i64) {
        self.context.sync_gpu_time(gpu_ticks);
    }

    /// The site of the zones of `key`, named `name`: made at its first zone, then found by a
    /// binary search, without lock. `None` for a name the client cannot carry (a zero byte
    /// inside), the refusal kept.
    fn named_site(&mut self, key: u32, name: &'static str) -> Option<&'static SpanLocation> {
        let place = match self.named_sites.binary_search_by_key(&key, |(key, _)| *key) {
            Ok(place) => return self.named_sites.get(place).and_then(|(_, site)| *site),
            Err(place) => place,
        };
        let site = made_site(name);
        self.named_sites.insert(place, (key, site));
        site
    }
}

/// Fixed (format): the function the profiler shows for a zone named at run time, with the three
/// characters the client cuts from a type name.
const NAMED_SITE_FUNCTION: &str = "gpu timing::S";

/// Fixed (format): the file the profiler shows for a zone named at run time.
const NAMED_SITE_FILE: &[u8] = b"gpu timing\0";

/// A site for the zones of `name`, kept for the whole run; `None` for a name the client cannot
/// carry (a zero byte inside).
fn made_site(name: &'static str) -> Option<&'static SpanLocation> {
    // Kept for the whole run: the client reads the text at each zone of the name.
    let text: &'static core::ffi::CStr = Box::leak(CString::new(name).ok()?.into_boxed_c_str());
    let site: &'static SpanLocation =
        Box::leak(Box::new(tracy_client::internal::make_span_location(
            NAMED_SITE_FUNCTION,
            text.as_ptr().cast(),
            NAMED_SITE_FILE.as_ptr(),
            0,
        )));
    Some(site)
}

/// The label the profiler shows next to the name of a timeline.
///
/// The client library does not offer the Metal label yet, and the profiler refuses a
/// timeline without a label. Until it does, a Metal timeline carries the label of the
/// other explicit interface whose zones the profiler lays out the same way; its name
/// tells it apart.
const fn context_type(api: GpuApi) -> GpuContextType {
    match api {
        GpuApi::Metal | GpuApi::Vulkan => GpuContextType::Vulkan,
        GpuApi::Direct3D12 => GpuContextType::Direct3D12,
    }
}

/// What the exported macros expand to in this build.
pub mod macro_support {
    /// The two macros of the client library the exported macros expand to, and nothing
    /// else of it: the client is reached through this crate only.
    pub use tracy_client::{plot_name, span_location};

    use super::{Client, ZoneSite};

    /// Wraps the static location the client library built for a call site.
    #[inline]
    #[must_use]
    pub fn zone_site(location: &'static tracy_client::SpanLocation) -> crate::ZoneSite {
        crate::ZoneSite {
            site: ZoneSite { location },
        }
    }

    /// Adds a point to `plot`.
    #[inline]
    pub fn record_plot(plot: tracy_client::PlotName, value: f64) {
        Client::start().plot(plot, value);
    }
}

/// Declares a zone site: a static location, built on first use, kept for the whole run.
#[doc(hidden)]
#[macro_export]
macro_rules! __t3dd_zone_site {
    ($name:literal) => {
        $crate::macro_support::zone_site($crate::macro_support::span_location!($name))
    };
}

/// Records a plot point under a static, NUL-terminated name.
#[doc(hidden)]
#[macro_export]
macro_rules! __t3dd_record_plot {
    ($name:expr, $value:expr) => {
        $crate::macro_support::record_plot($crate::macro_support::plot_name!($name), $value)
    };
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::time::Instant;

    use super::{
        Client, LAST_EVENTS_WAIT, kept_zone_text, last_events_wait, let_last_events_leave,
    };

    /// A zone keeps the length of text its build setting says, cut at a character
    /// boundary: whatever `T3DD_PROFILING_ZONE_TEXT_MAX_BYTES` the build was given.
    #[test]
    fn a_zone_keeps_the_length_of_text_its_build_setting_says() {
        let most = crate::ZONE_TEXT_MAX_BYTES;
        let long = "a".repeat(most + 1);
        assert_eq!(kept_zone_text(&long).len(), most);
        assert_eq!(kept_zone_text(&long[..most]), &long[..most]);
        // A character of two bytes across the limit is left out whole.
        let across = format!("{}é", "a".repeat(most - 1));
        assert_eq!(kept_zone_text(&across), &across[..most - 1]);
    }

    /// A text as long as the upper bound of `profiling.zone_text_max_bytes` reaches the
    /// client, which takes a length strictly under `u16::MAX` and stops the process
    /// otherwise: the process goes on. Built with the variable of the build at that bound,
    /// `attach_text` cuts a longer text to it and sends it the same way.
    #[test]
    fn a_text_of_the_upper_bound_reaches_the_client() {
        let Ok(most) = usize::try_from(crate::ZONE_TEXT_MAX_BYTES_MOST) else {
            panic!("the upper bound of the length of a text does not fit a length");
        };
        let text = "a".repeat(most);
        let span = Client::start().span(
            tracy_client::span_location!("test text at the upper bound"),
            crate::ZONE_CALL_STACK_DEPTH,
        );
        span.emit_text(&text);
        let zone = crate::cpu_zone!("test text cut at the build setting");
        zone.attach_text(&format!("{text}a"));
    }

    /// Calls made in a row. On a busy machine one call that returned at once cannot be
    /// told from one that waited: a wait is too short. This many waits cannot be missed.
    const CALLS: u32 = 200;

    #[test]
    fn only_a_client_never_stopped_with_a_profiler_connected_is_waited_for() {
        // (client never stopped, profiler connected, wait expected)
        let cases = [
            (false, false, None),
            (false, true, None),
            (true, false, None),
            (true, true, Some(LAST_EVENTS_WAIT)),
        ];
        for (client_is_never_stopped, profiler_connected, expected) in cases {
            assert_eq!(
                last_events_wait(client_is_never_stopped, || profiler_connected),
                expected,
                "client never stopped: {client_is_never_stopped}, profiler connected: \
                 {profiler_connected}",
            );
        }
    }

    #[test]
    fn the_connection_is_not_read_where_the_client_stops_by_itself() {
        let asked = Cell::new(false);
        let wait = last_events_wait(false, || {
            asked.set(true);
            true
        });
        assert_eq!(wait, None);
        assert!(
            !asked.get(),
            "the connection was read where no wait can be due"
        );
    }

    /// The decision is checked above, on every system. This checks how the real client is
    /// wired to it: on the systems where the client is never stopped, a wrong reading of
    /// the connection would make every call wait.
    #[test]
    fn nothing_is_waited_for_when_no_profiler_listens() {
        // A profiler left waiting for the first port of the client connects to this very
        // test when it starts. The waits are then due, and nothing can be concluded: the
        // test returns before them, or after them if the profiler came during the calls.
        if Client::is_connected() {
            return;
        }
        let start = Instant::now();
        for _ in 0..CALLS {
            let_last_events_leave();
        }
        let elapsed = start.elapsed();

        if Client::is_connected() {
            return;
        }
        assert!(
            elapsed < LAST_EVENTS_WAIT * CALLS,
            "with no profiler connected, {CALLS} calls took {elapsed:?}: as long as \
             {CALLS} waits of {LAST_EVENTS_WAIT:?}",
        );
    }
}
