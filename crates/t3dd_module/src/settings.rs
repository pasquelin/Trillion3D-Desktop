//! The settings of the host of the modules that `t3dd_module` declares itself
//! (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/014-core-surface-de-commande.md` §9): read by the host from its own sets, at node S3.

use t3dd_reflect::Reflect;
use t3dd_settings::commands::MANIFEST_ORIGIN_PREFIX;
use t3dd_settings::{KeyedSetting, SettingChoice, Settings};

/// Whether a module present is switched on at the launch of its host.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, SettingChoice, Reflect)]
#[reflect(name = "module.initial_state_choice")]
pub enum InitialChoice {
    /// Switched on.
    #[default]
    On,
    /// Left off.
    Off,
}

impl InitialChoice {
    /// The choice of a module on, or off.
    pub const fn of(on: bool) -> Self {
        if on { Self::On } else { Self::Off }
    }

    /// Whether it says on.
    pub const fn is_on(self) -> bool {
        matches!(self, Self::On)
    }

    /// Its value, as the registry of the settings holds a choice: the rank of its variant.
    pub fn value(self) -> t3dd_settings::SettingValue {
        t3dd_settings::SettingType::to_value(&self)
    }
}

/// Fixed (format): the key of the manifest of a module that gives the default of its key of
/// `module.*.initial_state`, as the text of that default names it after its beginning.
const INITIAL_STATE_KEY: &str = " initial-state";

/// Where the default of a key of `module.*.initial_state` comes from: the key `initial-state`
/// of the manifest of its module, never a constant. Built at compile time on the beginning the
/// registry of the settings reads (`MANIFEST_ORIGIN_PREFIX`), written there only.
pub const INITIAL_STATE_ORIGIN: &str = match core::str::from_utf8(&INITIAL_STATE_ORIGIN_BYTES) {
    Ok(text) => text,
    Err(_) => panic!("the origin of the initial state is not a text"),
};

/// The bytes of `INITIAL_STATE_ORIGIN`: the beginning, then the key.
const INITIAL_STATE_ORIGIN_BYTES: [u8; MANIFEST_ORIGIN_PREFIX.len() + INITIAL_STATE_KEY.len()] =
    joined(MANIFEST_ORIGIN_PREFIX, INITIAL_STATE_KEY);

/// The bytes of `first` then those of `second`, at compile time: `N` is the sum of their
/// lengths, which the type of the result checks.
const fn joined<const N: usize>(first: &str, second: &str) -> [u8; N] {
    let mut out = [0; N];
    let (first, second) = (first.as_bytes(), second.as_bytes());
    let mut at = 0;
    while at < first.len() {
        out[at] = first[at];
        at += 1;
    }
    let mut from = 0;
    while from < second.len() {
        out[at] = second[from];
        at += 1;
        from += 1;
    }
    out
}

/// Setting bound (module.service_min_gap_us): the least, in microseconds.
pub const SERVICE_MIN_GAP_US_LEAST: u64 = 100;
/// Setting bound (module.service_min_gap_us): the most, ten seconds.
pub const SERVICE_MIN_GAP_US_MOST: u64 = 10_000_000;
/// Setting bound (module.start_wait_look_us): the least, one millisecond.
pub const START_WAIT_LOOK_US_LEAST: u64 = 1_000;
/// Setting bound (module.start_wait_look_us): the most, one second.
pub const START_WAIT_LOOK_US_MOST: u64 = 1_000_000;

/// The least gap the host admits, what it takes before node S3 gave it the step of the main
/// track (a host served outside a lot): the bound of `module.service_min_gap_us`.
pub(crate) const SERVICE_GAP_LEAST: t3dd_base::NanoDuration =
    t3dd_base::NanoDuration::from_micros(SERVICE_MIN_GAP_US_LEAST);

/// The settings `module.*` of the host of the modules that this crate declares.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "module.state_settings", version = 1, default)]
#[settings(domain = "module", group = none)]
pub struct ModuleStateSettings {
    /// Margin added to the time a module's threads may take to end after its stop, before a
    /// thread still alive is reported
    #[reflect(range(1..=600000), unit = "ms")]
    #[setting(default = 1000, machine = none,
              origin = "reasoning: a thread asked to stop leaves at its next read of its stop, between two waits its module bounds itself by stop_wait; one second covers the scheduling of a loaded machine",
              sources = "project, session", writer = author, scope = global,
              takes_effect = next_boundary)]
    pub thread_stop_grace_ms: u32,

    /// The gap after the service of a module whose due had already passed at the end of its
    /// service: it is served again that much later, never at each cycle; empty: one nominal
    /// step of the main track
    #[reflect(range(SERVICE_MIN_GAP_US_LEAST..=SERVICE_MIN_GAP_US_MOST), unit = "us")]
    #[setting(default = None, machine = none,
              origin = "to_measure: the test a_due_in_the_past_is_served_once_per_gap; the loop it bounds: docs/specs/P1-coeur-du-moteur/002-boucle-d-image/004-point-de-service-et-publication.md A30.1 (d); a module served more often than the step changes nothing the world sees",
              sources = "project, session", writer = author, scope = global,
              takes_effect = next_boundary)]
    pub service_min_gap_us: Option<u64>,

    /// How often a switch-on that waits for a thread of an earlier life or for an offer held is
    /// looked at again, when neither ends sooner; empty: one nominal step of the main track
    #[reflect(range(START_WAIT_LOOK_US_LEAST..=START_WAIT_LOOK_US_MOST), unit = "us")]
    #[setting(default = None, machine = none,
              origin = "to_measure: the test a_switch_on_waiting_for_an_earlier_thread_costs_no_spin; the loop it bounds: docs/specs/P1-coeur-du-moteur/002-boucle-d-image/004-point-de-service-et-publication.md A30.1 (d); a wait looked at more often than the step changes nothing the world sees",
              sources = "project, session", writer = author, scope = global,
              takes_effect = next_boundary)]
    pub start_wait_look_us: Option<u64>,

    /// The most switches of one sense that wait on one module; the reserve of the places holds
    /// twice this many per module present, plus one per module
    #[reflect(range(2..=64), unit = "count(items)")]
    #[setting(default = 4, machine = none,
              origin = "reasoning: the bound of the requests that wait on one module, one preparation at most, or without bound behind a module blocked; 4 cover a command, its retry and a round trip of both senses; past it the request is refused module.switches_busy by its answer, saying to try again once the module has switched; the reserve is twice this per module present, one half for the lists, the other for the requests between their deposit and their application and for the outcomes their wait has not read yet, plus one place per module for the reopening the host poses itself, so that a slow or blocked module never takes the places of the others; a place lives from the deposit of a request to the end of its wait",
              sources = "project, session", writer = author, scope = global,
              takes_effect = reload(host, reason = "the reserve of the places is made when the host is born"))]
    pub switch_requests_per_module: u32,

    /// The records the ring of the outcomes of the switches keeps, read again after a wait
    /// that ended before its answer
    #[reflect(range(64..=1048576), unit = "count(entries)")]
    #[setting(default = 1024, machine = none,
              origin = "reasoning: the ring serves only to read an outcome again after the end of its wait, as the history of the changes serves module.list_changes, with the same default; the final answer reads the outcome in its place and never depends on it; an outcome takes 1 + N/192 records of five words, so 1024 keep 512 up to 192 modules present; the capacity made is the larger of this and two whole outcomes, so that no combination cuts one; about 40 KiB",
              sources = "project, session", writer = author, scope = global,
              takes_effect = reload(host, reason = "the ring of the outcomes is made when the host is born"))]
    pub switch_outcomes_kept: u32,

    /// The distinct reasons of a block, and the names of the capabilities that block, the host
    /// keeps whole for the life of the process: at most this many of each; past it, a new one
    /// is not kept, counted, and the answer says so and points to the journal
    #[reflect(range(16..=65536), unit = "count(entries)")]
    #[setting(default = 1024, machine = none,
              origin = "reasoning: a process sees few distinct reasons of a block, a capability, a device, a fact that misses; 1024 hold far more; the bound plays only when a reason carries a measured value that changes at each block; the names of the capabilities are bounded apart, so that a burst of measured reasons never costs a name; past it a new one is not kept, the answer says so and points to the journal, module.status counts them; at worst 1024 messages and 1024 names kept for the life of the process",
              sources = "project, session", writer = author, scope = global,
              takes_effect = reload(host, reason = "the table of the reasons is made when the host is born"))]
    pub blocked_reasons_kept: u32,

    /// Whether each module present is switched on at the launch of the host
    #[setting(default = InitialChoice::On, machine = none,
              origin = "reasoning: a module present is one the project took; each module gives the default of its key from its manifest, for the profile of the launch",
              sources = "project, session", writer = author, keys = "modules",
              name = "module.*.initial_state",
              takes_effect = reload(host, reason = "the modules on at the launch are prepared before the first image"))]
    pub initial_state: KeyedSetting<InitialChoice>,
}
