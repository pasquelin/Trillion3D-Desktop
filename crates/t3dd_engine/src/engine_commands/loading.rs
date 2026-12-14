//! What the commands of the window of loading read and answer (`docs/design/core.md` amendment
//! 90 point 4): `engine.loading.status` says the window, each hold and each depot;
//! `engine.loading.open` opens a window as a module does. Both read the board of the modules a
//! host with a conductor publishes; a host without it answers that it has no window.

use std::sync::Arc;

use t3dd_base::NS_PER_MS;
use t3dd_command::{CommandError, Registry, codes as command_codes, published};
use t3dd_module::{LoadingPhase, LoadingReport, ModuleBoard};
use t3dd_tasks::WindowKind;

/// Fixed (format): the longest reason an opening carries, a sentence of the journal.
const REASON_MAX_BYTES: u32 = 256;

/// The arguments of `engine.loading.open`.
#[t3dd_command::command_args]
#[reflect(name = "engine.loading_open_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LoadingOpenArgs {
    /// Why the window opens, which the journal says.
    #[reflect(length(1..=REASON_MAX_BYTES))]
    pub reason: String,
    /// The kind of the window: `loading_screen` (no track plays: the screen of loading) or
    /// `in_play` (a progressive loading while the game plays). When absent, `loading_screen`.
    pub kind: Option<WindowKind>,
}

/// The result of `engine.loading.open`.
#[t3dd_command::command_result]
#[reflect(name = "engine.loading_open_result", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LoadingOpenResult {
    /// The number of the window opened: `engine.loading_opened` and `engine.loading_done` carry
    /// it first.
    pub epoch: u64,
}

/// One module that holds the window.
#[t3dd_command::command_result]
#[reflect(name = "engine.loading_hold_entry", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LoadingHoldEntry {
    /// The module.
    #[reflect(trusted)]
    pub module: String,
    /// The last window it said done; absent for none.
    pub done: Option<u64>,
    /// The count it says it waits for.
    pub pending: u32,
}

/// One depot of loading.
#[t3dd_command::command_result]
#[reflect(name = "engine.loading_depot_entry", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LoadingDepotEntry {
    /// Its name.
    #[reflect(trusted)]
    pub name: String,
    /// The modules that post in it.
    #[reflect(trusted)]
    pub posters: Vec<String>,
    /// The module that takes from it; absent when none declared it.
    #[reflect(trusted)]
    pub taker: Option<String>,
    /// Whether its taker runs and takes.
    pub taken: bool,
    /// The values posted and not taken yet.
    pub waiting: u64,
    /// The posts given back, the depot full or without a taker.
    pub refused_full: u64,
    /// The values of a foreign type its taker refused.
    pub refused_foreign: u64,
}

/// The result of `engine.loading.status`.
#[t3dd_command::command_result]
#[reflect(name = "engine.loading_status_result", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LoadingStatusResult {
    /// The number of the window open, or of the last one; 0 before the first opens.
    pub epoch: u64,
    /// Whether it is open.
    pub open: bool,
    /// Its kind: `loading_screen` or `in_play`.
    pub kind: WindowKind,
    /// The milliseconds since it opened, when open; since it closed otherwise.
    pub since_ms: u64,
    /// Each module that holds the window, in the order of the start.
    pub holds: Vec<LoadingHoldEntry>,
    /// Each depot declared.
    pub depots: Vec<LoadingDepotEntry>,
}

impl LoadingStatusResult {
    /// What `report` says, as the command answers it.
    pub(crate) fn of(report: &LoadingReport) -> Self {
        let (epoch, open) = match report.phase {
            LoadingPhase::Open { epoch } => (epoch, true),
            LoadingPhase::Closed { epoch } => (epoch, false),
        };
        Self {
            epoch,
            open,
            kind: report.kind,
            since_ms: report.since.0 / NS_PER_MS,
            holds: report
                .holds
                .iter()
                .map(|hold| LoadingHoldEntry {
                    module: hold.module.0.to_owned(),
                    done: hold.done,
                    pending: hold.pending,
                })
                .collect(),
            depots: report
                .depots
                .iter()
                .map(|depot| LoadingDepotEntry {
                    name: depot.name.to_owned(),
                    posters: depot
                        .posters
                        .iter()
                        .map(|poster| poster.0.to_owned())
                        .collect(),
                    taker: depot.taker.map(|taker| taker.0.to_owned()),
                    taken: depot.taken,
                    waiting: depot.waiting,
                    refused_full: depot.full,
                    refused_foreign: depot.foreign,
                })
                .collect(),
        }
    }
}

/// The board of the modules a host with a conductor publishes, or the refusal that says the host
/// has no window of loading.
pub(crate) fn board_of(registry: &Registry) -> Result<&ModuleBoard, CommandError> {
    published::<Arc<ModuleBoard>>(registry)
        .map(|board| &**board)
        .ok_or_else(|| {
            CommandError::new(
                command_codes::UNAVAILABLE,
                t3dd_base::message!("this host runs no module: it has no window of loading";
                    hint = "start the engine with its frame loop"),
            )
        })
}
