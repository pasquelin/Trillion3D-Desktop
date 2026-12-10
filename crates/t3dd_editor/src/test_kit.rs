//! What the tests of the editor share, written once: the look and the text of the controls as the
//! editor makes them, with what it reads of the system. What the controls' own kit makes as the
//! editor would (a click) is taken from it (`t3dd_controls::widgets::test_kit`, opened by the
//! option `test-support`), never written again here.

use t3dd_controls::settings::{LookValues, TextValues};
use t3dd_controls::text::Text;
use t3dd_controls::widgets::Look;

/// The look of the chart at `scale`: the default values, with what the editor makes of macOS when
/// the tests, which make no window, read nothing of it: the buttons of a window in its head, its
/// bar of title at the height of the default of the system.
pub(crate) fn look(scale: f64) -> Look {
    let system = crate::panes::system_look_of(crate::panes::MACOS_HEAD, None);
    Look::chart(&LookValues::default(), &system, scale)
}

/// The text of the font the editor reads by default, the sans-serif of the system asked by its
/// generic family, made with the default values, not yet made ready for a density; the font of
/// dots where none is found.
pub(crate) fn loaded() -> Text {
    Text::load(None, &TextValues::default())
}

/// The text of the font the editor reads by default, made ready for `scale`.
pub(crate) fn text(scale: f64) -> Text {
    let mut text = loaded();
    text.prepare(scale);
    text
}

/// The engine's settings as the editor opens them, every value at its default.
pub(crate) fn settings() -> crate::engine_settings::EngineSettings {
    match crate::engine_settings::EngineSettings::open() {
        Ok(settings) => settings,
        Err(error) => panic!("the registry of settings opens: {error}"),
    }
}

/// The registry of the commands and the session of the editor over the world of the opening and a
/// swarm of `boxes` boxes, every setting at its default: the one opening of the tests.
pub(crate) fn opened(boxes: u64) -> (crate::session::Host, crate::session::Session) {
    let swarm = match crate::swarm::Swarm::new(boxes, Some(TEST_RATE_HZ)) {
        Ok(swarm) => swarm,
        Err(error) => panic!("a world: {error}"),
    };
    match crate::session::Host::open(
        swarm,
        crate::session::StepRate {
            hz: TEST_RATE_HZ,
            follows_assumed: false,
        },
        settings(),
    ) {
        Ok(opened) => opened,
        Err(error) => panic!("the registry: {error}"),
    }
}

/// The options of the command line `arguments` as a run takes them: read, its settings written for
/// the session, then taken back from the registry, the one writer of the values of the settings.
pub(crate) fn run_options(
    arguments: impl IntoIterator<Item = std::ffi::OsString>,
) -> crate::args::Options {
    let Ok(crate::args::Parsed::Run(options)) = crate::args::parse(arguments) else {
        panic!("the arguments are read");
    };
    let mut options = *options;
    match crate::app::open_settings(&options.given) {
        Ok(settings) => options.adopt(&settings),
        Err(error) => panic!("the settings the command line gives: {error}"),
    }
    options
}

/// The rate of the steps of the world of the tests, a screen at 120 images a second.
const TEST_RATE_HZ: u32 = 120;

/// Fixed (time): how long a test that waits sleeps between two looks, so that no core turns
/// while it waits.
const LOOK_EVERY: core::time::Duration = core::time::Duration::from_millis(1);

/// Waits for `done`, looking every [`LOOK_EVERY`], at most `patience`; whether it came.
pub(crate) fn until(patience: core::time::Duration, mut done: impl FnMut() -> bool) -> bool {
    t3dd_base::test_support::until_within(patience, LOOK_EVERY, &mut done)
}

/// The milliseconds of a processor the calling thread works while `work` runs: its own time on a
/// core (`CLOCK_THREAD_CPUTIME_ID`), not the time of the wall clock, of which other processes of a
/// loaded machine may take any part. A drawing runs on the thread that asks it (the controls start
/// no thread), so its work is all counted.
pub(crate) fn thread_work_ms(work: impl FnOnce()) -> f64 {
    let worked = || {
        let time = rustix::time::clock_gettime(rustix::time::ClockId::ThreadCPUTime);
        // Exact below 2^53 nanoseconds, a hundred days of a processor.
        time.tv_sec as f64 * crate::readout::MILLI
            + time.tv_nsec as f64 / t3dd_base::NS_PER_MS as f64
    };
    let began = worked();
    work();
    worked() - began
}

/// The milliseconds of an image of the screen the editor assumes when the screen tells none, at the
/// default of `editor.present.assumed_rate_hz`: the time a drawing that must not delay an image
/// has.
pub(crate) fn image_of_the_screen_ms() -> f64 {
    crate::readout::MILLI / f64::from(crate::settings::PresentSettings::ASSUMED_RATE_HZ_DEFAULT)
}
