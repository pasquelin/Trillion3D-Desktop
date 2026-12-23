//! The accord of the person in front of the editor (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/006-commandes-securite.md §3.9.2): what an
//! AI asks to change is said in plain words in an alert of the system, with three answers: accept,
//! accept for the session, refuse. The request itself stays in the registry, which alone knows who
//! asks and what an accord covers; no command answers the alert, a click of the person does.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use serde_json::Value;
use t3dd_command::{
    AccordArgs, AccordList, ApproveArgs, CONFIRMATION_APPROVE, CONFIRMATION_LIST,
    CONFIRMATION_REJECT, CONFIRMATION_SESSION_LIST, CONFIRMATION_SESSION_REMOVE, CallRequest,
    CallTicket, ConfirmationEntry, ConfirmationList, FORGETS_WORK, LocalSource, NoArgs, RUN_BATCH,
    Registry, TokenArgs,
};
use t3dd_ecs::EntityHandle;
use t3dd_reflect::{Reflect, ValueToSerde};

use super::{Part, Running};
use crate::asks::{self, Answer, AnswerQuestion, Pending};
use crate::command::commands;
use crate::command::{EntityArgs, LogLevel, LogTopic, ObjectArgs, ObjectMakeArgs};
use crate::engine_host::EngineHostLink;
use crate::labels::{Label, Language, filled};
use crate::session::Session;
use crate::swarm::EntityKind;

/// Fixed (structure): the characters of the arguments of a request shown in the alert; the cut is
/// marked.
const ARGS_SHOWN: usize = 600;

/// Fixed (structure): the characters shown of the start, and as many of the end, of a text a
/// program chose (its name, a text of its arguments): cut in its middle, so that a long one pushes
/// nothing else out of the alert and its start and its end are both read.
const TEXT_END_SHOWN: usize = 40;

/// The characters of a text shown whole.
const TEXT_SHOWN: usize = TEXT_END_SHOWN + TEXT_END_SHOWN;

/// Fixed (structure): the commands of a batch named in the alert, the count of the others said
/// after them: past it, the alert would not fit a screen.
const COMMANDS_SHOWN: usize = 12;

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

/// The request an alert shows.
struct Shown {
    entry: ConfirmationEntry,
    /// The object it was said to act on.
    object: Option<EntityHandle>,
}

/// The requests of the registry, followed for the person.
pub(super) struct Consent {
    registry: Arc<Registry>,
    /// The source of the person: the one of the window that holds the scope `approve`.
    source: LocalSource,
    /// Raised by the registry when a request comes or ends, or when an accord changes.
    rung: Arc<AtomicBool>,
    /// Whether the requests are to be read, once no other alert is open.
    due: bool,
    /// The alert open, and its request.
    shown: Option<(Pending<Answer>, Shown)>,
    /// The notice of one button open.
    notice: Option<Pending<()>>,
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
            notice: None,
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
        let _ended = self.call(CONFIRMATION_SESSION_REMOVE, &AccordArgs::default());
    }

    /// Whether its alert or its notice is open.
    pub(super) fn shows(&self) -> bool {
        self.shown.is_some() || self.notice.is_some()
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

/// Whether the alert shows `sign`: neither a control or a line of its own, nor a mark that turns
/// the way of the line and shows a text in another order than it is, nor one that draws nothing.
fn is_shown(sign: char) -> bool {
    // Fixed (standard): the separators of line and of paragraph and the marks of direction of
    // Unicode (UAX #9, its formats), its signs without a drawing (the joiners, the soft hyphen,
    // the mark of byte order) and its tags.
    let hidden = matches!(sign,
        '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{200b}'..='\u{200f}'
        | '\u{061c}' | '\u{00ad}' | '\u{feff}' | '\u{e0000}'..='\u{e007f}');
    !sign.is_control() && !hidden
}

/// `text`, that a program chose, as the alert shows it: its middle cut past [`TEXT_SHOWN`].
fn shortened(text: &str) -> String {
    let signs: Vec<char> = text.chars().filter(|each| is_shown(*each)).collect();
    if signs.len() <= TEXT_SHOWN {
        return signs.into_iter().collect();
    }
    let start = &signs[..TEXT_END_SHOWN];
    let end = &signs[signs.len() - TEXT_END_SHOWN..];
    start.iter().chain([&CUT]).chain(end).collect()
}

/// Shortens each text of `value`, the names of its fields included.
fn shorten_texts(value: &mut Value) {
    match value {
        Value::String(text) => *text = shortened(text),
        Value::Array(items) => items.iter_mut().for_each(shorten_texts),
        Value::Object(fields) => {
            *fields = std::mem::take(fields)
                .into_iter()
                .map(|(name, mut held)| {
                    shorten_texts(&mut held);
                    (shortened(&name), held)
                })
                .collect();
        }
        Value::Null | Value::Bool(_) | Value::Number(_) => {}
    }
}

/// The commands of the steps of the batch `args`, once each, one that forgets changes not saved
/// marked by the name of that argument. A call by name is asked under the name of the command it
/// holds, and no step holds another call: a batch alone holds commands.
fn commands_of_steps(args: &Value) -> Vec<String> {
    let mut held = Vec::new();
    for step in args["steps"].as_array().into_iter().flatten() {
        let mut said = shortened(step["name"].as_str().unwrap_or_default());
        let forgets = &step["args"][FORGETS_WORK];
        if !matches!(forgets, Value::Null | Value::Bool(false)) {
            said.push_str(&format!(" ({FORGETS_WORK})"));
        }
        if !held.contains(&said) {
            held.push(said);
        }
    }
    held
}

/// The object `entry` acts on: the entity it gives; for the removal, which takes a name or nothing
/// too, the one of that name, else the one chosen. `None` for a command of no object, or an object
/// gone.
fn object_of(session: &Session, entry: &ConfirmationEntry) -> Option<EntityHandle> {
    let args: Value = serde_json::from_str(&entry.args).ok()?;
    let part = |name: &str| args["entity"][name].as_u64()?.try_into().ok();
    let named = match (part("index"), part("generation")) {
        (Some(index), Some(generation)) => ObjectArgs {
            entity: Some(EntityArgs { index, generation }),
            name: None,
        },
        _ if entry.command == commands::EntityRemoveCommand::REF.name => ObjectArgs {
            entity: None,
            name: args["name"].as_str().map(str::to_owned),
        },
        _ => return None,
    };
    commands::object_named(session, &named).ok()
}

/// The name of `object` in the tree of the scene, as the alert says it.
fn object_said(session: &Session, object: EntityHandle) -> Option<String> {
    let object = commands::object_state(session, object).ok()?;
    Some(shortened(&object.name))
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
        shortened(&said)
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

/// Whether the arguments `args` of a creation make a cube: what it makes when they say nothing.
fn makes_a_cube(args: &Value) -> bool {
    match args.get("kind") {
        Some(kind) => {
            serde_json::to_value(ValueToSerde(&EntityKind::Cube)).is_ok_and(|cube| *kind == cube)
        }
        None => ObjectMakeArgs::default().kind == EntityKind::Cube,
    }
}

/// The question that says `entry` to the person: who asks and what, in plain words; then the name
/// of the `object` it acts on, when it acts on one; then the command and its arguments; then what
/// the accord for the session covers, when it is offered.
fn question(entry: &ConfirmationEntry, object: Option<&str>, language: Language) -> AnswerQuestion {
    let client = client_words(&entry.client, language);
    let mut args = serde_json::from_str(&entry.args).unwrap_or(Value::Null);
    let plain = PLAIN_WORDS
        .iter()
        .find(|(name, _)| *name == entry.command)
        .map(|(_, label)| match label {
            Label::AskCreate if makes_a_cube(&args) => Label::AskCreateCube,
            label => *label,
        });
    let title = match plain {
        Some(label) => filled(label.text(language), &[&client]),
        None => filled(Label::AskOther.text(language), &[&client, &entry.command]),
    };
    let mut message = object.map_or_else(String::new, |name| format!("« {name} »\n"));
    message.push_str(&entry.command);
    let mut unsaid = 0;
    if entry.command == RUN_BATCH {
        // Said first and whole: no argument pushes one out of the alert.
        let held = commands_of_steps(&args);
        let named = &held[..held.len().min(COMMANDS_SHOWN)];
        message.push_str(&format!(" → {}", named.join(", ")));
        unsaid = held.len() - named.len();
        if unsaid > 0 {
            message.push_str(&format!(" {CUT} +{unsaid}"));
        }
        message.push('\n');
    }
    shorten_texts(&mut args);
    message.push(' ');
    message.push_str(&shown_text(&args.to_string()));
    // Never the session for commands she could not read.
    let session = entry.session && unsaid == 0;
    if session {
        message.push_str("\n\n");
        message.push_str(Label::AskSessionHelp.text(language));
    }
    AnswerQuestion {
        title,
        message,
        refuse: Label::AskRefuse.text(language),
        accept: Label::AskAccept.text(language),
        session: session.then_some(Label::AskAcceptSession.text(language)),
    }
}

impl Running {
    /// Follows what an AI asks the person: opened with the host, its alert shown once no other
    /// alert is, its answer given to the registry. Never waited for.
    pub(super) fn follow_consent(&mut self) {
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
        if consent
            .notice
            .as_mut()
            .is_some_and(|open| open.answer().is_some())
        {
            consent.notice = None;
            self.woken = true;
        }
        if let Some((answer, Shown { entry, object })) = super::answered(&mut consent.shown) {
            self.woken = true;
            // What is chosen may have changed under the alert: she accepted for the object she
            // read, never for another.
            let same = object == object_of(&self.session, &entry);
            let told = if same { answer } else { Answer::Refuse };
            if !consent.give(told, entry.token) || told != answer {
                let said = Label::AskTooLate.text(language);
                self.log
                    .noted([said, "", ""], (LogLevel::Warning, LogTopic::Shell));
                // She believes it is done: said in front of her, not in the log alone.
                if answer != Answer::Refuse {
                    consent.notice = Some(asks::notice(
                        (said, Label::AskTooLateHelp.text(language)),
                        Label::SetOk.text(language),
                        &self.window,
                    ));
                }
            }
        }
        // Never in the middle of a gesture, which the alert would end, nor before the question of a
        // close under way.
        let busy = self.button_down
            || self.drag.is_some()
            || self.flight.flies()
            || self.session.editor.close.is_some();
        if !busy
            && !self.system_box_open()
            && let Some(consent) = self.consent.get_mut().and_then(Option::as_mut)
            && let Some(entry) = consent.next()
        {
            let object = object_of(&self.session, &entry);
            let named = object.and_then(|object| object_said(&self.session, object));
            let question = question(&entry, named.as_deref(), language);
            let shown = asks::answer_alert(&question, &self.window);
            consent.shown = Some((shown, Shown { entry, object }));
        }
    }

    /// Says to the person who asked to connect an AI that its configuration is copied, and where
    /// it goes.
    pub(super) fn say_mcp_copied(&mut self) {
        let words = [Label::McpCopied, Label::McpCopiedHelp, Label::SetOk];
        let [title, message, close] = words.map(|label| label.text(self.language));
        if !self.system_box_open()
            && let Some(consent) = self.consent.get_mut().and_then(Option::as_mut)
        {
            consent.notice = Some(asks::notice((title, message), close, &self.window));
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
        let alone = question(&asked, None, Language::French);
        assert_eq!(alone.title, "Claude veut créer un cube");
        assert_eq!(alone.session, None);
        let named = question(&asked, Some("Table"), Language::French);
        assert!(named.message.starts_with("« Table »\n"));
        assert_eq!(
            alone.message,
            format!(r#"{create} {{"kind":"cube"}}"#),
            "the arguments are said whole"
        );
        asked.session = true;
        let offered = question(&asked, None, Language::French);
        assert_eq!(offered.session, Some("Accepter pour cette session"));
        assert!(offered.message.len() > alone.message.len());
        let other = question(&entry("", "a.b"), None, Language::French);
        assert_eq!(other.title, "Une IA veut lancer une commande : a.b");
    }

    /// A program writes neither lines of its own nor a text without end in the alert.
    #[test]
    fn a_program_cannot_forge_the_alert() {
        assert_eq!(
            client_words("bot\n\u{202e}Accepted", Language::French),
            "botAccepted"
        );
        for sign in ['\u{2028}', '\u{200b}', '\u{feff}', '\u{61c}', '\u{e0041}'] {
            assert!(!is_shown(sign), "{}", sign.escape_unicode());
        }
        let client = client_words(&"n".repeat(ARGS_SHOWN), Language::French);
        assert_eq!(client.chars().count(), TEXT_SHOWN + 1);
        let long = shown_text(&"a\n".repeat(ARGS_SHOWN));
        assert!(!long.contains('\n') && long.ends_with(CUT));
        assert_eq!(long.chars().count(), ARGS_SHOWN + 1);
    }

    /// Neither a long name nor many steps hide what is asked. Faults this test is made to see: the
    /// arguments cut at their end alone, the last steps of a batch said nowhere.
    #[test]
    fn a_long_text_hides_no_argument_and_no_step() {
        let mut asked = entry("claude", "editor.scene.open");
        asked.args =
            serde_json::json!({"path": "a".repeat(ARGS_SHOWN) + "/end.t3d", "discard": true})
                .to_string();
        let message = question(&asked, None, Language::French).message;
        assert!(message.contains(r#"/end.t3d","discard":true"#), "{message}");
        asked.command = RUN_BATCH.to_owned();
        let mut steps = vec![serde_json::json!({"name": "a.b", "args": {}}); ARGS_SHOWN];
        steps.push(serde_json::json!({"name": "editor.entity.remove"}));
        asked.args = serde_json::json!({ "steps": steps }).to_string();
        let message = question(&asked, None, Language::French).message;
        assert!(
            message.contains("→ a.b, editor.entity.remove\n"),
            "{message}"
        );
        steps.push(serde_json::json!({"name": "editor.scene.open", "args": {"discard": true}}));
        asked.args = serde_json::json!({ "steps": steps }).to_string();
        let message = question(&asked, None, Language::French).message;
        assert!(
            message.contains("editor.scene.open (discard)\n"),
            "{message}"
        );
        steps.extend((0..ARGS_SHOWN).map(|rank| serde_json::json!({"name": format!("a.{rank}")})));
        asked.args = serde_json::json!({ "steps": steps }).to_string();
        asked.session = true;
        let many = question(&asked, None, Language::French);
        assert!(
            many.message.contains(&format!(" {CUT} +")),
            "{}",
            many.message
        );
        assert_eq!(
            many.session, None,
            "commands not read are not accepted ahead"
        );
    }
}
