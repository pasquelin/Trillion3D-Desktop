//! The accord of the person in front of the editor (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/006-commandes-securite.md §3.9.2): what an
//! AI asks to change is said in plain words in an alert of the system, with three answers: accept,
//! accept for the session, refuse. The request itself stays in the registry, which alone knows who
//! asks and what an accord covers; no command answers the alert, a click of the person does.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use t3dd_command::{
    AccordArgs, AccordList, ApproveArgs, CONFIRMATION_APPROVE, CONFIRMATION_LIST,
    CONFIRMATION_REJECT, CONFIRMATION_SESSION_LIST, CONFIRMATION_SESSION_REVOKE, CallRequest,
    CallTicket, ConfirmationEntry, ConfirmationList, LocalSource, NoArgs, Registry, TokenArgs,
};
use t3dd_reflect::{Reflect, ValueToSerde};

use super::{Part, Running};
use crate::asks::{self, Answer, AnswerQuestion, Pending};
use crate::command::commands;
use crate::command::{LogLevel, LogTopic, ObjectMakeArgs};
use crate::engine_host::EngineHostLink;
use crate::labels::{Label, Language, filled};
use crate::swarm::EntityKind;

/// Fixed (limit): the characters of the arguments of a request shown in the alert; the cut is
/// marked.
const ARGS_SHOWN: usize = 300;

/// Fixed (format): what marks a text cut.
const CUT: char = '…';

/// Fixed (format): how the name of the programs of one maker starts, and the name a person knows
/// them by.
const KNOWN_CLIENT: (&str, &str) = ("claude", "Claude");

/// Fixed (structure): the commands said in plain words; any other is said by its name.
const PLAIN_WORDS: [(&str, Label); 7] = [
    (commands::EntityCreateCommand::REF.name, Label::AskCreate),
    (commands::EntityRemoveCommand::REF.name, Label::AskRemove),
    (commands::EntityMoveCommand::REF.name, Label::AskMove),
    (commands::ColourSetCommand::REF.name, Label::AskColour),
    (commands::SceneSaveCommand::REF.name, Label::AskSave),
    (commands::EditUndoCommand::REF.name, Label::AskUndo),
    (commands::EditRedoCommand::REF.name, Label::AskRedo),
];

/// The requests of the registry, followed for the person.
pub(super) struct Consent {
    registry: Arc<Registry>,
    /// The source of the person: the one of the window that holds the scope `approve`.
    source: LocalSource,
    /// Raised by the registry when a request comes or ends, or when an accord changes.
    rung: Arc<AtomicBool>,
    /// Whether the requests are to be read, once no other alert is open.
    due: bool,
    /// The alert open, and the token of its request.
    shown: Option<(Pending<Answer>, String)>,
    /// Whether a client has an accord for the session: what the status bar says.
    accord: bool,
}

impl Consent {
    /// The requests of the host of `link`, shown to a person from now on.
    pub(super) fn open(link: &EngineHostLink) -> Result<Self, String> {
        let (registry, source) = link.source_of_the_person()?;
        let rung = Arc::new(AtomicBool::new(true));
        let (told, wake) = (Arc::clone(&rung), Arc::clone(link.wake()));
        registry.show_confirmations(Box::new(move || {
            told.store(true, Ordering::Release);
            wake.wake();
        }));
        Ok(Self {
            registry,
            source,
            rung,
            due: false,
            shown: None,
            accord: false,
        })
    }

    /// The result of the reading `name`, answered at once.
    fn read<T: Reflect + Clone>(&mut self, name: &str) -> Option<T> {
        match self.call(name, &NoArgs::default()) {
            CallTicket::Ready(envelope) => envelope.result_as::<T>().cloned(),
            CallTicket::Queued(_) => None,
        }
    }

    /// Calls `name`, a command answered at once.
    fn call(&mut self, name: &str, args: &dyn Reflect) -> CallTicket {
        self.source
            .call(&self.registry, CallRequest::lent(name, args))
    }

    /// Reads what the registry rang for; whether the accord of a session came or went.
    fn follow(&mut self) -> bool {
        if !self.rung.swap(false, Ordering::AcqRel) {
            return false;
        }
        self.due = true;
        let accord = self
            .read::<AccordList>(CONFIRMATION_SESSION_LIST)
            .is_some_and(|list| !list.sessions.is_empty());
        std::mem::replace(&mut self.accord, accord) != accord
    }

    /// The next request to show, when one is due.
    fn next(&mut self) -> Option<ConfirmationEntry> {
        if !std::mem::take(&mut self.due) {
            return None;
        }
        self.read::<ConfirmationList>(CONFIRMATION_LIST)?
            .confirmations
            .into_iter()
            .next()
    }

    /// Gives `answer` to the request of `token`; whether it still waited.
    fn give(&mut self, answer: Answer, token: String) -> bool {
        // The next request, if any, is shown after this one.
        self.due = true;
        let ticket = match answer {
            Answer::Refuse => self.call(CONFIRMATION_REJECT, &TokenArgs { token }),
            Answer::Accept | Answer::AcceptSession => self.call(
                CONFIRMATION_APPROVE,
                &ApproveArgs {
                    token,
                    session: answer == Answer::AcceptSession,
                },
            ),
        };
        matches!(ticket, CallTicket::Ready(envelope) if envelope.error_code().is_none())
    }

    /// Takes back every accord given for the session.
    fn end_accords(&mut self) {
        let _ended = self.call(CONFIRMATION_SESSION_REVOKE, &AccordArgs::default());
    }

    /// Whether its alert is open.
    pub(super) fn shows(&self) -> bool {
        self.shown.is_some()
    }

    /// Whether a client has an accord for the session.
    pub(super) fn accord(&self) -> bool {
        self.accord
    }
}

impl Drop for Consent {
    fn drop(&mut self) {
        self.registry.hide_confirmations();
    }
}

/// Whether the alert shows `sign`: neither a control, nor a mark that turns the way of the line
/// and shows a text in another order than it is.
fn is_shown(sign: char) -> bool {
    // Fixed (standard): the marks of direction of Unicode (UAX #9, its explicit formats).
    let turns =
        matches!(sign, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{200e}' | '\u{200f}');
    !sign.is_control() && !turns
}

/// The name a person reads for the client that names itself `client`.
fn client_words(client: &str, language: Language) -> String {
    let (start, known) = KNOWN_CLIENT;
    let said: String = client.chars().filter(|each| is_shown(*each)).collect();
    if said.to_lowercase().starts_with(start) {
        known.to_owned()
    } else if said.trim().is_empty() {
        Label::AskUnknown.text(language).to_owned()
    } else {
        said
    }
}

/// `text` as the alert shows it: no line of its own, cut past [`ARGS_SHOWN`], the cut marked.
fn shown_text(text: &str) -> String {
    let mut shown: String = text
        .chars()
        .filter(|each| is_shown(*each))
        .take(ARGS_SHOWN)
        .collect();
    if text.chars().count() > ARGS_SHOWN {
        shown.push(CUT);
    }
    shown
}

/// Whether the arguments `args` of a creation, as JSON, make a cube: what it makes when they say
/// nothing.
fn makes_a_cube(args: &str) -> bool {
    let cube = serde_json::to_value(ValueToSerde(&EntityKind::Cube)).ok();
    match serde_json::from_str::<serde_json::Value>(args) {
        Ok(args) if args.get("kind").is_some() => args.get("kind") == cube.as_ref(),
        _ => ObjectMakeArgs::default().kind == EntityKind::Cube,
    }
}

/// The question that says `entry` to the person: who asks and what, in plain words; then the
/// command and its arguments; then what the accord for the session covers, when it is offered.
fn question(entry: &ConfirmationEntry, language: Language) -> AnswerQuestion {
    let client = client_words(&entry.client, language);
    let plain = PLAIN_WORDS
        .iter()
        .find(|(name, _)| *name == entry.command)
        .map(|(_, label)| match label {
            Label::AskCreate if makes_a_cube(&entry.args) => Label::AskCreateCube,
            label => *label,
        });
    let title = match plain {
        Some(label) => filled(label.text(language), &[&client]),
        None => filled(Label::AskOther.text(language), &[&client, &entry.command]),
    };
    let mut message = format!("{} {}", entry.command, shown_text(&entry.args));
    if entry.session {
        message.push_str("\n\n");
        message.push_str(Label::AskSessionHelp.text(language));
    }
    AnswerQuestion {
        title,
        message,
        refuse: Label::AskRefuse.text(language),
        accept: Label::AskAccept.text(language),
        session: entry
            .session
            .then_some(Label::AskAcceptSession.text(language)),
    }
}

impl Running {
    /// Follows what an AI asks the person: opened with the host, its alert shown once no other
    /// alert is, its answer given to the registry. Never waited for. Not in a self-test, which has
    /// no person.
    pub(super) fn follow_consent(&mut self) {
        if self.options.self_testing() {
            return;
        }
        if self.consent.get().is_none()
            && let Some(link) = self.host_link.as_ref()
        {
            let opened = Consent::open(link)
                .inspect_err(|error| t3dd_base::say_error!("t3dd-editor: {error}"));
            let _first = self.consent.set(opened.ok());
        }
        let language = self.language;
        let Some(consent) = self.consent.get_mut().and_then(Option::as_mut) else {
            return;
        };
        if consent.follow() {
            self.stale_parts.mark(Part::Status);
            self.woken = true;
        }
        if let Some((answer, token)) = super::answered(&mut consent.shown) {
            self.woken = true;
            if !consent.give(answer, token) {
                self.log.noted(
                    [Label::AskTooLate.text(language), "", ""],
                    (LogLevel::Warning, LogTopic::Shell),
                );
            }
        }
        if !self.system_box_open()
            && let Some(consent) = self.consent.get_mut().and_then(Option::as_mut)
            && let Some(entry) = consent.next()
        {
            let shown = asks::answer_alert(&question(&entry, language), &self.window);
            consent.shown = Some((shown, entry.token));
        }
    }

    /// Whether the alert of a request is open.
    pub(super) fn consent_shown(&self) -> bool {
        matches!(self.consent.get(), Some(Some(consent)) if consent.shows())
    }

    /// Whether an AI has the accord of the person for the session.
    pub(super) fn accord_given(&self) -> bool {
        matches!(self.consent.get(), Some(Some(consent)) if consent.accord())
    }

    /// The person takes back the accord she gave for the session, by one click.
    pub(super) fn end_accords(&mut self) {
        if let Some(consent) = self.consent.get_mut().and_then(Option::as_mut) {
            consent.end_accords();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The request of a program that names itself `client`.
    fn entry(client: &str, command: &str) -> ConfirmationEntry {
        ConfirmationEntry {
            client: client.to_owned(),
            command: command.to_owned(),
            args: r#"{"kind":"cube"}"#.to_owned(),
            ..ConfirmationEntry::default()
        }
    }

    /// The alert says who asks and what in plain words, and offers the accord of the session only
    /// for a request it covers.
    #[test]
    fn a_request_is_said_in_plain_words() {
        let create = commands::EntityCreateCommand::REF.name;
        let mut asked = entry("claude-code", create);
        let alone = question(&asked, Language::French);
        assert_eq!(alone.title, "Claude veut créer un cube");
        assert_eq!(alone.session, None);
        assert_eq!(
            alone.message,
            format!(r#"{create} {{"kind":"cube"}}"#),
            "the arguments are said whole"
        );
        asked.session = true;
        let offered = question(&asked, Language::French);
        assert_eq!(offered.session, Some("Accepter pour cette session"));
        assert!(offered.message.len() > alone.message.len());
        let other = question(&entry("", "a.b"), Language::French);
        assert_eq!(other.title, "Une IA veut lancer une commande : a.b");
    }

    /// A program writes neither lines of its own nor a text without end in the alert.
    #[test]
    fn a_program_cannot_forge_the_alert() {
        assert_eq!(
            client_words("bot\n\u{202e}Accepted", Language::French),
            "botAccepted"
        );
        let long = shown_text(&"a\n".repeat(ARGS_SHOWN));
        assert!(!long.contains('\n') && long.ends_with(CUT));
        assert_eq!(long.chars().count(), ARGS_SHOWN + 1);
    }
}
