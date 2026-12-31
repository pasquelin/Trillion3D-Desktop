//! The two tests of the loop of the module `window` that need the real loop of winit on the main
//! thread
//! (`docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md`
//! 16.17 (n) (3), the part that is winit's own, and §3.3, switching on and off in operation;
//! `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/031-presentation-plan-de-tests-et-de-mesures.md`
//! §12), without the harness: winit makes its loop on the main thread only, once per process, and
//! the standard harness runs each test on a thread of its own. Both run in the one loop of this
//! process, one after the other, driven by a thread of the test while the main thread runs the
//! loop.
//!
//! **Run only when asked**: they open a window, which a machine without a screen (the CI, the
//! daily check) has not. Without the variable `T3DD_WINDOW_LOOP_TESTS` set to `1`, the binary says
//! its one test, `winit_wait`, ignored, with the reason, and succeeds. The arguments are read by
//! `libtest-mimic` (`--list` lists the test without running it, a filter chooses it or leaves it
//! out; `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/001-mires-sommaire-et-validation.md`), and the test runs on the main thread. To run
//! them, on a machine with a screen:
//!
//! ```text
//! T3DD_WINDOW_LOOP_TESTS=1 cargo test -p t3dd_platform --features conformance --test winit_wait
//! ```
//!
//! - `winit_wait_follows_the_turn_asked`: a turn asked for a window, then three more asked by the
//!   writer of the tests at each passage due, give exactly four passages that winit began because
//!   the time was reached (`StartCause::ResumeTimeReached`), each within `TURN_LATE_LIMIT` of its
//!   time; afterwards the loop waits `Wait` (read back from `ActiveEventLoop::control_flow`), and
//!   none comes at rest. The fault « `next_turn_due` read before `take_requests` » would give two
//!   for each time.
//! - `window_off_in_operation_costs_one_parked_thread`: the stop of the module (`module.disable
//!   window`) closes the window through the loop, which stays on the main thread without a window;
//!   for ten seconds nothing of the engine wakes it (no turn, no `WaitUntil`), and the passages the
//!   system gives of itself are counted and printed.

/// The `main` of a program of one test of a window, shared by such programs.
#[macro_use]
#[path = "common/one_test_on_main.rs"]
mod one_test_on_main;

#[cfg(debug_assertions)]
#[path = "winit_wait/checks.rs"]
mod checks;

/// The name of the one test of the binary: its two checks share the one loop of the process.
const NAME: &str = "winit_wait";

one_test_on_main!(NAME, debug_assertions, checks::run);
