//! The main window of the editor in the module `window` of its host
//! (docs/specs/P3-rendu-3d-editeur-et-personnages/356-editeur-fenetre-principale/001-editeur-fenetre-principale.md):
//! asked by `window.create` once the window is open, the loop of the editor lending it
//! ([`super::hosted`]); its identity is what the modules that present know it by.

use std::sync::Arc;
use std::time::{Duration, Instant};

use t3dd_command::{
    CallRequest, CallTicket, Envelope, LocalSource, Registry, SubscriptionId, TopicId,
};
use t3dd_platform::{WindowId, WindowSpec};

use super::Running;
use crate::ask_again::AskAgain;
use crate::command::{LogLevel, LogTopic};
use crate::labels::Label;

/// Fixed (format): the title the editor asks its main window with: no other request is lent it.
const TITLE: &str = "editor";

/// Fixed (format): the call that asks the window.
const CREATE: &str = "window.create";

/// Fixed (format): its arguments, the header drawn by the editor and served by `system_ui`, which
/// leaves the system no frame to draw; then the header left to the system, when that module is off.
const HEADER_OWN: &str = r#"{"title":"editor","decorations":false,"header":"own"}"#;
/// Fixed (format): as `HEADER_OWN`, for a header of the system.
const HEADER_OF_THE_SYSTEM: &str = r#"{"title":"editor","decorations":true,"header":"system"}"#;

/// Fixed (format): the event of an exit from the full screen the system did not take, and the word
/// of its payload that counts how many times it was sent.
const EXIT_GIVEN_UP: (&str, usize) = (t3dd_system_ui::EXIT_GIVEN_UP_TOPIC, 2);

/// Fixed (structure): the events read at once.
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
    /// The arguments of the asking.
    spec: &'static str,
    /// The modules started (the module `window` starts after the editor asked, or again), and the
    /// exits given up.
    events: Option<SubscriptionId>,
    exits: Option<TopicId>,
    /// How many times the exit just given up was sent, not taken yet.
    given_up: Option<u64>,
    asking: Asking,
    /// Whether a module started since the window was asked: a refusal read after it is asked again.
    again: bool,
    /// The refusal told last.
    refused: Option<String>,
}

impl EngineWindow {
    /// The title it asks the window with.
    #[cfg(test)]
    pub(super) const ITS_TITLE: &str = TITLE;

    /// The window to ask on `commands` by `source`, whose answers and events wake the loop of the
    /// editor; its header served by the module `system_ui` (`own_header`), or the system's.
    pub(crate) fn new((commands, source): (Arc<Registry>, LocalSource), own_header: bool) -> Self {
        let exits = commands.topic(EXIT_GIVEN_UP.0);
        let topics: Vec<TopicId> = commands
            .topic(t3dd_module::commands::STARTED.name)
            .into_iter()
            .chain(exits)
            .collect();
        let events = commands.subscribe(source.id(), &topics);
        Self {
            commands,
            source: Some(source),
            spec: if own_header {
                HEADER_OWN
            } else {
                HEADER_OF_THE_SYSTEM
            },
            events,
            exits,
            given_up: None,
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

    /// Whether `spec` is the editor's own request of its main window.
    pub(super) fn asks_it(spec: &WindowSpec) -> bool {
        &*spec.title == TITLE
    }

    /// Whether the header of the window is the editor's, for `system_ui` to serve: chosen as the
    /// window is asked, not when that module is switched on later.
    pub(crate) fn header_is_own(&self) -> bool {
        self.spec == HEADER_OWN
    }

    /// The module let go of the window (it stopped, or started again): to ask
    /// again at the next look; refused then by a module switched off, once a module starts.
    pub(crate) fn let_go(&mut self) {
        self.asking = Asking::Due;
    }

    /// The loop refused the window the module had answered for: asked again once a module starts.
    pub(super) fn not_lent(&mut self) {
        self.asking = Asking::Refused;
    }

    /// Whether the window is to ask at the next look.
    pub(super) fn is_due(&self) -> bool {
        self.asking == Asking::Due
    }

    /// How many times the exit from the full screen just given up was sent, told once.
    pub(crate) fn take_given_up(&mut self) -> Option<u64> {
        self.given_up.take()
    }

    /// Reads what came and asks the window when it is due; a refusal, the first time it is met.
    /// Never waits.
    pub(crate) fn follow(&mut self) -> Option<String> {
        let mut told = None;
        let source = self.source.as_mut()?;
        while let Some(envelope) = source.next_answer(&self.commands) {
            (self.asking, told) = answered(&self.commands, &envelope);
        }
        if let Some(events) = self.events {
            while let Ok(read) =
                self.commands
                    .read_subscription(source.id(), events, EVENTS_AT_ONCE)
            {
                if read.events.is_empty() && read.gaps.is_empty() {
                    break;
                }
                for record in &read.events {
                    if self.exits.is_some_and(|exits| exits.0 == record.topic) {
                        self.given_up = record.payload.get(EXIT_GIVEN_UP.1).copied();
                    } else {
                        self.again = true;
                    }
                }
                self.again |= !read.gaps.is_empty();
            }
        }
        if self.asking == Asking::Refused && self.again {
            self.asking = Asking::Due;
        }
        if self.asking == Asking::Due {
            self.again = false;
            (self.asking, told) =
                match source.call(&self.commands, CallRequest::json(CREATE, self.spec)) {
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

/// The main window still to ask of the engine: what it is asked by, a source of calls, was not given
/// yet.
#[derive(Debug)]
pub(super) struct WindowAsk {
    /// Whether its header is served by `system_ui`.
    own_header: bool,
    asking: AskAgain,
}

impl WindowAsk {
    /// To ask at once, its header served by the module `system_ui` or by the system.
    pub(super) fn new(own_header: bool) -> Self {
        Self {
            own_header,
            asking: AskAgain::default(),
        }
    }
}

impl Running {
    /// Opens what the main window is asked of the module `window` by, when it is due: refused, it is
    /// said, and asked again after `editor.engine_host.ask_again_ms`. When it is asked again.
    pub(super) fn ask_engine_window(&mut self) -> Option<Instant> {
        let ask = self.window_ask.as_ref()?;
        let link = self.host_link.as_ref()?;
        if !ask.asking.is_due(Instant::now()) {
            return ask.asking.at();
        }
        match link.source_beside() {
            Ok(source) => {
                self.engine_window = Some(EngineWindow::new(source, ask.own_header));
                self.window_ask = None;
                self.follow_engine_window();
                None
            }
            Err(why) => {
                let after = self.ask_again_after();
                let ask = self.window_ask.as_mut()?;
                let (new, at) = (ask.asking.refused(why, after), ask.asking.at());
                let why = ask.asking.why().unwrap_or_default().to_owned();
                if new {
                    self.engine_refused(&why);
                }
                at
            }
        }
    }

    /// How long the editor waits before it asks again what the engine refused it.
    pub(super) fn ask_again_after(&self) -> Duration {
        let millis = self
            .session
            .settings
            .followed()
            .engine_host
            .now()
            .ask_again_ms;
        Duration::from_millis(u64::from(millis))
    }

    /// Writes in the log that the engine refused, for `why`, what the editor asks again.
    pub(super) fn engine_refused(&mut self, why: &str) {
        t3dd_base::say_error!("t3dd-editor: the engine refuses what the editor asks: {why}");
        self.log.noted(
            [Label::EngineAskRefused.text(self.language), why, ""],
            (LogLevel::Warning, LogTopic::Shell),
        );
        self.woken = true;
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
