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
use crate::engine_host::{HostWake, source_of_the_person};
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

/// Fixed (structure): the commands of a batch, its objects and the items of a list named in the
/// alert, the count of the others said after them: past it, the alert would not fit a screen.
const COMMANDS_SHOWN: usize = 12;

/// Fixed (format): what marks a text cut.
const CUT: char = '…';

/// Fixed (format): what stands for a sign the alert does not show: a text that holds one is never
/// read as the same text without it.
const HIDDEN: char = '\u{fffd}';

/// Fixed (structure): the commands that act on the object chosen when they are given none.
const ACT_ON_THE_CHOSEN: [&str; 3] = [
    commands::CameraTargetSetChosenCommand::REF.name,
    commands::EntityRemoveCommand::REF.name,
    commands::VisibilitySetChosenCommand::REF.name,
];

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
    /// The objects it was said to act on, one a call.
    objects: Vec<Option<Object>>,
}

/// The object a call acts on.
#[derive(Clone, Copy, PartialEq)]
struct Object {
    entity: EntityHandle,
    /// Whether it is the one chosen, that the call does not name.
    chosen: bool,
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
    /// The requests of `registry`, shown to a person from now on; a request wakes the loop by
    /// `wake`.
    pub(super) fn open(registry: &Arc<Registry>, wake: &Arc<HostWake>) -> Result<Self, String> {
        let source = source_of_the_person(registry, wake)?;
        let registry = Arc::clone(registry);
        let rung = Arc::new(AtomicBool::new(true));
        let (told, wake) = (Arc::clone(&rung), Arc::clone(wake));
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

/// The alert open on a request of an engine the editor let go of, which hears no answer any more;
/// then the notice that says so.
#[derive(Debug, Default)]
pub(super) struct LeftAlert {
    shown: Option<Pending<Answer>>,
    notice: Option<Pending<()>>,
}

impl LeftAlert {
    /// Whether one of them is open.
    fn shows(&self) -> bool {
        self.shown.is_some() || self.notice.is_some()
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
    // the mark of byte order, the fillers, the selectors of variation) and its tags.
    let hidden = matches!(sign,
        '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{200b}'..='\u{200f}'
        | '\u{061c}' | '\u{00ad}' | '\u{feff}' | '\u{e0000}'..='\u{e007f}'
        | '\u{034f}' | '\u{115f}' | '\u{1160}' | '\u{180b}'..='\u{180f}' | '\u{2800}'
        | '\u{3164}' | '\u{ffa0}' | '\u{fe00}'..='\u{fe0f}' | '\u{e0100}'..='\u{e01ef}');
    !sign.is_control() && !hidden
}

/// `text`, that a program chose, as the alert shows it: its middle cut past [`TEXT_SHOWN`], each
/// sign it does not show marked ([`HIDDEN`]).
fn shortened(text: &str) -> String {
    let signs: Vec<char> = text
        .chars()
        .map(|each| if is_shown(each) { each } else { HIDDEN })
        .collect();
    if signs.len() <= TEXT_SHOWN {
        return signs.into_iter().collect();
    }
    let start = &signs[..TEXT_END_SHOWN];
    let end = &signs[signs.len() - TEXT_END_SHOWN..];
    start.iter().chain([&CUT]).chain(end).collect()
}

/// Shortens each text of `value`, the names of its fields included, and each list past
/// [`COMMANDS_SHOWN`], the count of what it left out said: a long one hides no field after it.
fn shorten_texts(value: &mut Value) {
    match value {
        Value::String(text) => *text = shortened(text),
        Value::Array(items) => {
            let unsaid = items.len().saturating_sub(COMMANDS_SHOWN);
            items.truncate(COMMANDS_SHOWN);
            items.iter_mut().for_each(shorten_texts);
            if unsaid > 0 {
                items.push(Value::String(format!("{CUT} +{unsaid}")));
            }
        }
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
        if forgets_work(&step["args"]) {
            said.push_str(&format!(" ({FORGETS_WORK})"));
        }
        if !held.contains(&said) {
            held.push(said);
        }
    }
    held
}

/// Whether the arguments `args` of a call forget work not saved.
fn forgets_work(args: &Value) -> bool {
    !matches!(&args[FORGETS_WORK], Value::Null | Value::Bool(false))
}

/// Whether `entry`, its command or a step of its batch, loses the changes not saved of the scene.
fn loses_work(session: &Session, entry: &ConfirmationEntry) -> bool {
    let args = serde_json::from_str(&entry.args).unwrap_or(Value::Null);
    let mut steps = args["steps"].as_array().into_iter().flatten();
    session.editor.history.unsaved()
        && (forgets_work(&args) || steps.any(|step| forgets_work(&step["args"])))
}

/// The object a call of `command` with `args` acts on: the entity it gives, however it gives it;
/// else, for a command of [`ACT_ON_THE_CHOSEN`], the one it names or the one chosen. `None` for a
/// command of no object, an object gone, or one a step before makes.
fn object_of(session: &Session, command: &str, args: &Value) -> Option<Object> {
    let given = |held: &Value, index: &str, generation: &str| {
        let part = |name: &str| held[name].as_u64()?.try_into().ok();
        Some(EntityArgs {
            index: part(index)?,
            generation: part(generation)?,
        })
    };
    let entity = given(&args["entity"], "index", "generation")
        .or_else(|| given(args, "index", "generation"))
        .or_else(|| given(args, "entity_index", "entity_generation"));
    let takes_the_chosen = ACT_ON_THE_CHOSEN.contains(&command) && !args["entity"].is_object();
    if entity.is_none() && !takes_the_chosen {
        return None;
    }
    let name = match entity {
        Some(_) => None,
        None => args["name"].as_str().map(str::to_owned),
    };
    let chosen = entity.is_none() && name.is_none();
    let entity = commands::object_named(session, &ObjectArgs { entity, name }).ok()?;
    Some(Object { entity, chosen })
}

/// The objects `entry` acts on: that of its command, or that of each step of a batch.
fn objects_of(session: &Session, entry: &ConfirmationEntry) -> Vec<Option<Object>> {
    let args = serde_json::from_str(&entry.args).unwrap_or(Value::Null);
    if entry.command != RUN_BATCH {
        return vec![object_of(session, &entry.command, &args)];
    }
    let steps = args["steps"].as_array().into_iter().flatten();
    steps
        .map(|step| {
            let command = step["name"].as_str().unwrap_or_default();
            let args = &step["args"];
            // One a step gives by its name is read in the arguments: looked for in the whole scene
            // for each step, it would stop the image.
            let by_name = args["name"].is_string() && !args["entity"].is_object();
            if by_name && ACT_ON_THE_CHOSEN.contains(&command) {
                return None;
            }
            object_of(session, command, args)
        })
        .collect()
}

/// The names of the `objects` of `entry` in the tree of the scene, once each, as the alert says
/// them. The one chosen is not said for a batch: a step before may choose another.
fn objects_said(
    session: &Session,
    entry: &ConfirmationEntry,
    objects: &[Option<Object>],
) -> Vec<String> {
    let mut said = Vec::new();
    for object in objects.iter().flatten() {
        if object.chosen && entry.command == RUN_BATCH {
            continue;
        }
        if let Ok(state) = commands::object_state(session, object.entity) {
            let name = format!("« {} »", shortened(&state.name));
            if !said.contains(&name) {
                said.push(name);
            }
        }
    }
    said
}

/// The first of `names` the alert says, the count of the others after them, and that count.
fn listed(names: &[String]) -> (String, usize) {
    let named = &names[..names.len().min(COMMANDS_SHOWN)];
    let unsaid = names.len() - named.len();
    let mut said = named.join(", ");
    if unsaid > 0 {
        said.push_str(&format!(" {CUT} +{unsaid}"));
    }
    (said, unsaid)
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

/// The question that says `entry` to the person: who asks and what, in plain words; then the names
/// of the `objects` it acts on, when it acts on some; then the command and its arguments; then what
/// the accord for the session covers, when it is offered.
fn question(entry: &ConfirmationEntry, objects: &[String], language: Language) -> AnswerQuestion {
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
    let mut message = String::new();
    if !objects.is_empty() {
        message.push_str(&listed(objects).0);
        message.push('\n');
    }
    message.push_str(&entry.command);
    let mut unsaid = 0;
    if entry.command == RUN_BATCH {
        // Said first and whole: no argument pushes one out of the alert.
        let (held, more) = listed(&commands_of_steps(&args));
        message.push_str(&format!(" → {held}\n"));
        unsaid = more;
    }
    let to_read = t3dd_command::texts_to_read(&args);
    shorten_texts(&mut args);
    let shown = shown_text(&args.to_string());
    // The places the cut would hide, said before the arguments.
    let hidden: Vec<String> = to_read
        .iter()
        .map(|text| shortened(text))
        .filter(|text| {
            // Between its bounds, as a whole text or in one given as a text of JSON: a longer name
            // that holds it does not show it.
            let whole = Value::from(text.as_str()).to_string();
            let within = Value::from(whole.as_str()).to_string();
            !shown.contains(&whole) && !shown.contains(within.trim_matches('"'))
        })
        .collect();
    if !hidden.is_empty() {
        let (said, more) = listed(&hidden);
        message.push_str(&format!(" → {said}\n"));
        unsaid += more;
    }
    message.push(' ');
    message.push_str(&shown);
    // Never the session for commands or places she could not read.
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

/// `question`, what she would lose said before anything else.
fn that_loses_work(mut question: AnswerQuestion, language: Language) -> AnswerQuestion {
    let said = Label::AskLosesWork.text(language);
    question.message = format!("{said}\n\n{}", question.message);
    question
}

/// Says that what the person accepted is not done, its request over: in `log`, and in front of her,
/// who believes it is.
fn too_late(
    log: &mut crate::command::Log,
    language: Language,
    window: &crate::desk::SystemWindow,
) -> Pending<()> {
    let said = Label::AskTooLate.text(language);
    log.noted([said, "", ""], (LogLevel::Warning, LogTopic::Shell));
    asks::notice(
        (said, Label::AskTooLateHelp.text(language)),
        Label::SetOk.text(language),
        window,
    )
}

impl Running {
    /// Follows what an AI asks the person: opened with the host, its alert shown once no other
    /// alert is, its answer given to the registry. Never waited for.
    pub(super) fn follow_consent(&mut self) {
        // A file written, or a scene read, since the last boundary.
        self.host.say_unsaved_work(&self.session);
        self.follow_left_alert();
        if self.consent.get().is_none() && (self.host_link.is_some() || self.own_link.serves()) {
            let opened = Consent::open(self.host.shared_registry(), &self.wake)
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
        if let Some((answer, Shown { entry, objects })) = super::answered(&mut consent.shown) {
            self.woken = true;
            // What is chosen may have changed under the alert: she accepted for the objects of
            // then, never for others.
            let same = objects == objects_of(&self.session, &entry);
            let told = if same { answer } else { Answer::Refuse };
            if !consent.give(told, entry.token) || told != answer {
                if answer == Answer::Refuse {
                    self.log.noted(
                        [Label::AskTooLate.text(language), "", ""],
                        (LogLevel::Warning, LogTopic::Shell),
                    );
                } else {
                    consent.notice = Some(too_late(&mut self.log, language, &self.window));
                }
            }
        }
        // Never in the middle of a gesture, which the alert would end, nor before the question of a
        // close under way, nor for an engine about to stop, which would hear no answer.
        let busy = self.button_down
            || self.drag.is_some()
            || self.flight.flies()
            || self.session.editor.close.is_some()
            || self.session.editor.change.step().under_way();
        if !busy
            && !self.system_box_open()
            && let Some(consent) = self.consent.get_mut().and_then(Option::as_mut)
            && let Some(entry) = consent.next()
        {
            let objects = objects_of(&self.session, &entry);
            let named = objects_said(&self.session, &entry, &objects);
            let mut question = question(&entry, &named, language);
            if loses_work(&self.session, &entry) {
                question = that_loses_work(question, language);
            }
            let shown = asks::answer_alert(&question, &self.window);
            consent.shown = Some((shown, Shown { entry, objects }));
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

    /// Lets go of the requests of the registry served, an alert open kept until its answer.
    pub(super) fn leave_consent(&mut self) {
        let left = std::mem::take(&mut self.consent).into_inner().flatten();
        if let Some(mut consent) = left {
            if let Some((shown, _)) = consent.shown.take() {
                self.left_alert.shown = Some(shown);
            }
            if let Some(notice) = consent.notice.take() {
                self.left_alert.notice = Some(notice);
            }
        }
    }

    /// Reads the answer to a request of an engine let go of: accepted, the person is told that
    /// nothing is done.
    fn follow_left_alert(&mut self) {
        let left = &mut self.left_alert;
        if left.notice.as_mut().and_then(Pending::answer).is_some() {
            left.notice = None;
            self.woken = true;
        }
        if let Some(answer) = left.shown.as_mut().and_then(Pending::answer) {
            left.shown = None;
            self.woken = true;
            if answer != Answer::Refuse {
                left.notice = Some(too_late(&mut self.log, self.language, &self.window));
            }
        }
    }

    /// Whether the alert of a request is open.
    pub(super) fn consent_shown(&self) -> bool {
        self.left_alert.shows()
            || matches!(self.consent.get(), Some(Some(consent)) if consent.shows())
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

    /// What she would lose is read before anything else, for a command and for a step of a batch,
    /// and never said when nothing is lost.
    #[test]
    fn what_would_be_lost_is_said_first() {
        let (mut host, mut session) = crate::test_kit::opened(0);
        let mut asked = entry("claude-code", "editor.scene.open");
        asked.args = r#"{"path":"a.scene.toml","discard":true}"#.to_owned();
        let mut batch = entry("claude-code", RUN_BATCH);
        batch.args = format!(r#"{{"steps":[{{"name":"a.b","args":{}}}]}}"#, asked.args);
        assert!(!loses_work(&session, &asked), "nothing to lose");
        crate::test_kit::box_made(&mut host, &mut session);
        for asked in [&asked, &batch] {
            assert!(loses_work(&session, asked));
            let said = that_loses_work(question(asked, &[], Language::French), Language::French);
            assert!(said.message.starts_with("Si vous acceptez"), "{said:?}");
        }
        asked.args = r#"{"path":"a.scene.toml","discard":false}"#.to_owned();
        assert!(!loses_work(&session, &asked));
    }

    /// The alert says who asks and what in plain words, and offers the accord of the session only
    /// for a request it covers.
    #[test]
    fn a_request_is_said_in_plain_words() {
        let create = commands::EntityCreateCommand::REF.name;
        let mut asked = entry("claude-code", create);
        let alone = question(&asked, &[], Language::French);
        assert_eq!(alone.title, "Claude veut créer un cube");
        assert_eq!(alone.session, None);
        let named = question(&asked, &["« Table »".to_owned()], Language::French);
        assert!(named.message.starts_with("« Table »\n"));
        assert_eq!(
            alone.message,
            format!(r#"{create} {{"kind":"cube"}}"#),
            "the arguments are said whole"
        );
        asked.session = true;
        let offered = question(&asked, &[], Language::French);
        assert_eq!(offered.session, Some("Accepter pour cette session"));
        assert!(offered.message.len() > alone.message.len());
        let other = question(&entry("", "a.b"), &[], Language::French);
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

    /// The objects said are those the request acts on, and they are seen to change: the one chosen
    /// for a call or a step that names none. Faults this test is made to see: a sign not shown
    /// dropped, two objects read as one; the object of a step followed by nobody.
    #[test]
    fn the_objects_of_a_request_are_said_and_followed() {
        let (mut host, mut session) = crate::test_kit::opened(0);
        let first = crate::test_kit::box_made(&mut host, &mut session);
        let remove = commands::EntityRemoveCommand::REF.name;
        let mut alone = entry("claude", remove);
        alone.args = "{}".to_owned();
        let mut batch = entry("claude", RUN_BATCH);
        batch.args = serde_json::json!({"steps": [{"name": remove, "args": {}}]}).to_string();
        let mut named = entry("claude", RUN_BATCH);
        let handle = crate::command::entity_args(first);
        let given = serde_json::json!({"index": handle.index, "generation": handle.generation});
        let step = serde_json::json!({"name": "a.b", "args": {"entity": given}});
        named.args = serde_json::json!({ "steps": [step] }).to_string();
        let before = [&alone, &batch, &named].map(|asked| objects_of(&session, asked));
        let said = |session: &Session, asked: &ConfirmationEntry| {
            objects_said(session, asked, &objects_of(session, asked)).len()
        };
        assert_eq!(
            [&alone, &batch, &named].map(|asked| said(&session, asked)),
            [1, 0, 1]
        );
        let second = crate::test_kit::box_made(&mut host, &mut session);
        assert_ne!(first, second);
        let after = [&alone, &batch, &named].map(|asked| objects_of(&session, asked));
        assert!(before[0] != after[0], "another chosen");
        assert!(before[1] != after[1], "another chosen, for a step");
        assert!(before[2] == after[2], "the same object named");
        assert_eq!(shortened("Table\u{200b}"), format!("Table{HIDDEN}"));
    }

    /// Neither a long name nor many steps hide what is asked. Faults this test is made to see: the
    /// arguments cut at their end alone, the last steps of a batch said nowhere.
    #[test]
    fn a_long_text_hides_no_argument_and_no_step() {
        let mut asked = entry("claude", "editor.scene.open");
        asked.args =
            serde_json::json!({"path": "a".repeat(ARGS_SHOWN) + "/end.t3d", "discard": true})
                .to_string();
        let message = question(&asked, &[], Language::French).message;
        assert!(message.contains(r#"/end.t3d","discard":true"#), "{message}");
        // A long list hides no field after it.
        let names = vec!["a.b"; ARGS_SHOWN];
        asked.args = serde_json::json!({"names": names, "to": "user"}).to_string();
        let message = question(&asked, &[], Language::French).message;
        assert!(message.contains(r#""to":"user""#), "{message}");
        asked.command = RUN_BATCH.to_owned();
        let mut steps = vec![serde_json::json!({"name": "a.b", "args": {}}); ARGS_SHOWN];
        steps.push(serde_json::json!({"name": "editor.entity.remove"}));
        asked.args = serde_json::json!({ "steps": steps }).to_string();
        let message = question(&asked, &[], Language::French).message;
        assert!(
            message.contains("→ a.b, editor.entity.remove\n"),
            "{message}"
        );
        steps.push(serde_json::json!({"name": "editor.scene.open", "args": {"discard": true}}));
        asked.args = serde_json::json!({ "steps": steps }).to_string();
        let message = question(&asked, &[], Language::French).message;
        assert!(
            message.contains("editor.scene.open (discard)\n"),
            "{message}"
        );
        // A place far in the arguments is said before them.
        let save = serde_json::json!({"name": "a.save", "args": {"path": "scenes/last.t3d"}});
        steps.push(save);
        asked.args = serde_json::json!({ "steps": steps }).to_string();
        let message = question(&asked, &[], Language::French).message;
        assert!(message.contains(" → scenes/last.t3d\n"), "{message}");
        // A longer name shown does not show it.
        steps[0]["args"] = serde_json::json!({"path": "scenes/last.t3d.bak"});
        asked.args = serde_json::json!({ "steps": steps }).to_string();
        let message = question(&asked, &[], Language::French).message;
        assert!(message.contains(" → scenes/last.t3d\n"), "{message}");
        steps.extend((0..ARGS_SHOWN).map(|rank| serde_json::json!({"name": format!("a.{rank}")})));
        asked.args = serde_json::json!({ "steps": steps }).to_string();
        asked.session = true;
        let many = question(&asked, &[], Language::French);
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
