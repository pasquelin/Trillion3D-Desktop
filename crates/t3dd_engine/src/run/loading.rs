//! What the facade says of the window of loading (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` amendment 90 point 2
//! (a) and (g)): the host of the modules opens and closes the window at its service point and
//! tells this relay, which says each opening by `engine.loading_opened`, each closing by
//! `engine.loading_done`, and, once per window, a window that lasts past
//! `engine.loading.warn_after_ms`, in the journal and by `engine.loading_opened` again, naming the
//! modules that hold it. The window never closes on a timer: a loading half done would draw
//! wrong.
//!
//! With each window of loading it opens the window of preparation of the scheduler, of the same
//! kind, gives it the memory the reading of the pressure last read, and closes it with the window
//! (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` amendment 90 point 2 (f), `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` amendment 72): the whole machine prepares
//! during a loading, and not after.

use std::fmt::Write as _;
use std::sync::Arc;

use t3dd_base::{ModuleName, NS_PER_MS, NanoDuration};
use t3dd_command::Registry;
use t3dd_module::{LoadingHeld, LoadingRelay};
use t3dd_settings::SettingsRegistry;
use t3dd_tasks::{Scheduler, WindowKind};

use super::births::tell;
use super::pressure::PressureOut;
use crate::engine_commands::{LOADING_DONE, LOADING_OPENED};
use crate::settings::foundation::LoadingSettings;
use crate::settings::resolved;

/// Fixed (format): the second word of `engine.loading_opened` for a window that opens.
const OPENS: u64 = 0;
/// Fixed (format): the second word of `engine.loading_opened` for a window said late.
const LATE: u64 = 1;

/// Fixed (format): the bytes the line of a late window gives each module beyond its name: the
/// separator, the words around its count, and the longest count.
const HELD_ENTRY_BYTES: usize = ", ".len() + " (waits for )".len() + "4294967295".len();

/// The relay of the window of loading of a host with a conductor: the registry its topics are
/// emitted in, the delay past which a window is said late, as last read, the kind of the window
/// open, and the text of the line of a late window, reserved once.
pub(super) struct LoadingTopics {
    commands: Arc<Registry>,
    warn_after: NanoDuration,
    kind: WindowKind,
    holders: String,
    /// The scheduler whose window of preparation opens with each window of loading, and what the
    /// reading of the pressure shares, where that window is kept while open.
    scheduler: Arc<Scheduler>,
    pressure: Arc<PressureOut>,
}

impl LoadingTopics {
    /// The relay of `commands`, the delay read in `registry`, the text of a late window reserved
    /// for every module of `modules` named in it: what it writes there never grows it.
    pub(super) fn new(
        commands: Arc<Registry>,
        registry: &SettingsRegistry,
        modules: impl Iterator<Item = ModuleName>,
        (scheduler, pressure): (Arc<Scheduler>, Arc<PressureOut>),
    ) -> Self {
        let bytes = modules
            .map(|module| module.0.len() + HELD_ENTRY_BYTES)
            .sum();
        Self {
            commands,
            warn_after: warn_after(registry),
            kind: WindowKind::LoadingScreen,
            holders: String::with_capacity(bytes),
            scheduler,
            pressure,
        }
    }
}

/// `engine.loading.warn_after_ms` in force in `registry`.
fn warn_after(registry: &SettingsRegistry) -> NanoDuration {
    let settings = resolved::<LoadingSettings>(registry, LoadingSettings::DECL);
    NanoDuration::from_millis(u64::from(settings.warn_after_ms))
}

impl LoadingRelay for LoadingTopics {
    fn opened(
        &mut self,
        epoch: u64,
        kind: WindowKind,
        registry: Option<&SettingsRegistry>,
    ) -> NanoDuration {
        if let Some(registry) = registry {
            self.warn_after = warn_after(registry);
        }
        self.kind = kind;
        // One atomic word and a task of service posted: node S3 waits for nothing.
        self.pressure.ask_preparation(Some(kind), &self.scheduler);
        tell(
            &self.commands,
            LOADING_OPENED.name,
            [epoch, OPENS, kind.word(), 0, 0, 0],
        );
        self.warn_after
    }

    /// Says the window late in one line of the journal naming every module that holds it: a
    /// record of the journal takes a fixed number of arguments, so the names are written into one
    /// text first, the text reserved at the start for every module present, emptied and written
    /// again: nothing allocated at the service point that says it.
    fn late(&mut self, epoch: u64, held: &[LoadingHeld]) {
        let holders = &mut self.holders;
        holders.clear();
        for (at, hold) in held.iter().enumerate() {
            let separator = if at == 0 { "" } else { ", " };
            let _written = write!(
                holders,
                "{separator}{} (waits for {})",
                hold.module.0, hold.pending
            );
        }
        t3dd_journal::journal!(
            warn,
            crate::CHANNEL,
            "the window of loading {} is open past {} ms, held by: {}",
            epoch,
            self.warn_after.0 / NS_PER_MS,
            self.holders.as_str()
        );
        tell(
            &self.commands,
            LOADING_OPENED.name,
            [epoch, LATE, self.kind.word(), 0, 0, 0],
        );
    }

    fn late_after(&self) -> NanoDuration {
        self.warn_after
    }

    fn closed(&mut self, epoch: u64, kind: WindowKind, lasted: NanoDuration) {
        self.pressure.ask_preparation(None, &self.scheduler);
        let lasted_ms = lasted.0 / NS_PER_MS;
        t3dd_journal::journal!(
            info,
            crate::CHANNEL,
            "the window of loading {} ({}) closed after {} ms",
            epoch,
            kind.name(),
            lasted_ms
        );
        tell(
            &self.commands,
            LOADING_DONE.name,
            [epoch, lasted_ms, 0, 0, 0, 0],
        );
    }
}
