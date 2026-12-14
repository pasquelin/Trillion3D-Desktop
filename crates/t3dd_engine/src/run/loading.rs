//! What the facade says of the window of loading (`docs/design/core.md` amendment 90 point 2
//! (a) and (g)): the host of the modules opens and closes the window at its service point and
//! tells this relay, which says each opening by `engine.loading_opened`, each closing by
//! `engine.loading_done`, and, once per window, a window that lasts past
//! `engine.loading.warn_after_ms`, in the journal and by `engine.loading_opened` again, naming the
//! modules that hold it. The window never closes on a timer: a loading half done would draw
//! wrong.

use std::fmt::Write as _;
use std::sync::Arc;

use t3dd_base::{NS_PER_MS, NanoDuration};
use t3dd_command::Registry;
use t3dd_module::{LoadingHeld, LoadingRelay};
use t3dd_settings::SettingsRegistry;
use t3dd_tasks::WindowKind;

use super::births::tell;
use crate::engine_commands::{LOADING_DONE, LOADING_OPENED};
use crate::settings::foundation::LoadingSettings;
use crate::settings::resolved;

/// Fixed (format): the second word of `engine.loading_opened` for a window that opens.
const OPENS: u64 = 0;
/// Fixed (format): the second word of `engine.loading_opened` for a window said late.
const LATE: u64 = 1;

/// The word of `kind` in `engine.loading_opened`: 0 the screen of loading, 1 in play.
const fn kind_word(kind: WindowKind) -> u64 {
    match kind {
        WindowKind::LoadingScreen => 0,
        WindowKind::InPlay => 1,
    }
}

/// The name of `kind`, as its argument writes it.
const fn kind_name(kind: WindowKind) -> &'static str {
    match kind {
        WindowKind::LoadingScreen => "loading_screen",
        WindowKind::InPlay => "in_play",
    }
}

/// The relay of the window of loading of a host with a conductor: the registry its topics are
/// emitted in, the delay past which a window is said late, as last read, and the kind of the
/// window open.
pub(super) struct LoadingTopics {
    commands: Arc<Registry>,
    warn_after: NanoDuration,
    kind: WindowKind,
}

impl LoadingTopics {
    /// The relay of `commands`, the delay read in `registry`.
    pub(super) fn new(commands: Arc<Registry>, registry: &SettingsRegistry) -> Self {
        Self {
            commands,
            warn_after: warn_after(registry),
            kind: WindowKind::LoadingScreen,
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
        tell(
            &self.commands,
            LOADING_OPENED.name,
            [epoch, OPENS, kind_word(kind), 0, 0, 0],
        );
        self.warn_after
    }

    fn late(&mut self, epoch: u64, held: &[LoadingHeld]) {
        let mut holders = String::new();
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
            "engine",
            "the window of loading {} is open past {} ms, held by: {}",
            epoch,
            self.warn_after.0 / NS_PER_MS,
            holders
        );
        tell(
            &self.commands,
            LOADING_OPENED.name,
            [epoch, LATE, kind_word(self.kind), 0, 0, 0],
        );
    }

    fn closed(&mut self, epoch: u64, kind: WindowKind, lasted: NanoDuration) {
        let lasted_ms = lasted.0 / NS_PER_MS;
        t3dd_journal::journal!(
            info,
            "engine",
            "the window of loading {} ({}) closed after {} ms",
            epoch,
            kind_name(kind),
            lasted_ms
        );
        tell(
            &self.commands,
            LOADING_DONE.name,
            [epoch, lasted_ms, 0, 0, 0, 0],
        );
    }
}
