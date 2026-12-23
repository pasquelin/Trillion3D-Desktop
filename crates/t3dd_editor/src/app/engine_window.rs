//! The main window of the editor in the module `window` of its host
//! (docs/specs/P3-rendu-3d-editeur-et-personnages/356-editeur-fenetre-principale/001-editeur-fenetre-principale.md):
//! asked by `window.create` once the window is open, the loop of the editor lending it
//! ([`super::hosted`]); its identity is what the modules that present know it by.

use std::sync::Arc;

use t3dd_command::{CallRequest, CallTicket, Envelope, LocalSource, Registry, SubscriptionId};
use t3dd_platform::WindowId;

/// Fixed (format): the call that asks the window, and its arguments: its header is the editor's.
const CREATE: (&str, &str) = (
    "window.create",
    r#"{"title":"editor","decorations":true,"header":"system"}"#,
);

/// Fixed (structure): the events of the modules started read at once.
const EVENTS_AT_ONCE: usize = 16;

/// Where the asking of the window is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Asking {
    /// To ask at the next look.
    Due,
    /// Asked, not answered yet.
    Asked,
    /// Refused: asked again once a module started.
    Refused,
    /// The module holds the window, under this identity.
    Held(WindowId),
}

/// The main window of the editor, as the module `window` holds it.
pub(crate) struct EngineWindow {
    commands: Arc<Registry>,
    /// Taken as this goes, to be closed.
    source: Option<LocalSource>,
    /// The modules started: the module `window` starts after the editor asked, or again.
    started: Option<SubscriptionId>,
    asking: Asking,
    /// Whether a module started since the window was asked: a refusal read after it is asked again.
    again: bool,
    /// The refusal told last.
    refused: Option<String>,
}

impl EngineWindow {
    /// The window to ask on `commands` by `source`, whose answers and events wake the loop of the
    /// editor.
    pub(crate) fn new((commands, source): (Arc<Registry>, LocalSource)) -> Self {
        let started = commands
            .topic(t3dd_module::commands::STARTED.name)
            .and_then(|topic| commands.subscribe(source.id(), &[topic]));
        Self {
            commands,
            source: Some(source),
            started,
            asking: Asking::Due,
            again: false,
            refused: None,
        }
    }

    /// The identity of the window in the module `window`: none until it holds it.
    pub(crate) fn id(&self) -> Option<WindowId> {
        match self.asking {
            Asking::Held(id) => Some(id),
            Asking::Due | Asking::Asked | Asking::Refused => None,
        }
    }

    /// The module let go of the window (switched off): asked again once a module starts.
    pub(crate) fn let_go(&mut self) {
        self.asking = Asking::Refused;
    }

    /// Reads what came and asks the window when it is due; a refusal, the first time it is met.
    /// Never waits.
    pub(crate) fn follow(&mut self) -> Option<String> {
        let mut told = None;
        let source = self.source.as_mut()?;
        while let Some(envelope) = source.next_answer(&self.commands) {
            (self.asking, told) = answered(&self.commands, &envelope);
        }
        if let Some(started) = self.started {
            while let Ok(read) =
                self.commands
                    .read_subscription(source.id(), started, EVENTS_AT_ONCE)
            {
                if read.events.is_empty() && read.gaps.is_empty() {
                    break;
                }
                self.again = true;
            }
        }
        if self.asking == Asking::Refused && self.again {
            self.asking = Asking::Due;
        }
        if self.asking == Asking::Due {
            self.again = false;
            (self.asking, told) =
                match source.call(&self.commands, CallRequest::json(CREATE.0, CREATE.1)) {
                    CallTicket::Queued(_) => (Asking::Asked, None),
                    CallTicket::Ready(envelope) => answered(&self.commands, &envelope),
                };
        }
        let told = told.filter(|why| self.refused.as_ref() != Some(why))?;
        self.refused = Some(told.clone());
        Some(told)
    }
}

/// What `envelope` answers to the asking of the window, and why it is refused.
fn answered(commands: &Registry, envelope: &Envelope) -> (Asking, Option<String>) {
    let answer = envelope.json_value(commands);
    match answer["result"]["id"]
        .as_str()
        .and_then(|id| WindowId::parse(id).ok())
    {
        Some(id) => (Asking::Held(id), None),
        None => {
            let why = envelope
                .error
                .as_ref()
                .map_or_else(|| answer.to_string(), ToString::to_string);
            (Asking::Refused, Some(why))
        }
    }
}

impl std::fmt::Debug for EngineWindow {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EngineWindow")
            .field("asking", &self.asking)
            .finish_non_exhaustive()
    }
}

impl Drop for EngineWindow {
    /// Its source closed, its subscription with it.
    fn drop(&mut self) {
        if let Some(source) = self.source.take() {
            let _closed = source.close(&self.commands);
        }
    }
}
