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
    CallTicket, CommandDecl, ConfirmationEntry, ConfirmationList, Effect, FORGETS_WORK,
    LocalSource, NoArgs, OTHER_PLAYERS, RUN_BATCH, Registry, TokenArgs, UndoKind,
};
use t3dd_ecs::EntityHandle;
use t3dd_reflect::{Reflect, ValueToSerde};

use super::engine_change::box_window_of;
use super::{Part, Running};
use crate::asks::{self, Answer, AnswerQuestion, Pending};
use crate::command::commands;
use crate::command::{EntityArgs, LogLevel, LogTopic, ObjectArgs, ObjectMakeArgs};
use crate::engine_host::{HostWake, source_of_the_person};
use crate::labels::{Label, Language, filled};
use crate::session::Session;
use crate::settings::EditorSettings;
use crate::swarm::EntityKind;

/// How much of a request the alert shows, so that it fits a screen, as the person chose it.
#[derive(Debug, Clone, Copy)]
struct ShownMost {
    /// The characters of its arguments; the cut is marked (`editor.ask_args_shown`).
    args: usize,
    /// The characters of the start, and as many of the end, of a text a program chose (its name, a
    /// text of its arguments): cut in its middle, so that a long one pushes nothing else out of
    /// the alert and its start and its end are both read (`editor.ask_text_ends_shown`).
    text_end: usize,
    /// The commands of a batch, its objects and the items of a list named, the count of the others
    /// said after them (`editor.ask_names_shown`).
    names: usize,
}

impl ShownMost {
    /// What `settings` say.
    fn of(settings: &EditorSettings) -> Self {
        Self {
            args: settings.ask_args_shown as usize,
            text_end: settings.ask_text_ends_shown as usize,
            names: settings.ask_names_shown as usize,
        }
    }
}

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
const PLAIN_WORDS: [(&str, Label); 26] = [
    (commands::EntityCreateCommand::REF.name, Label::AskCreate),
    (commands::EntityRemoveCommand::REF.name, Label::AskRemove),
    (commands::EntityMoveCommand::REF.name, Label::AskMove),
    (commands::ColourSetCommand::REF.name, Label::AskColour),
    (commands::SceneSaveCommand::REF.name, Label::AskSave),
    (commands::EditUndoCommand::REF.name, Label::AskUndo),
    (commands::EditRedoCommand::REF.name, Label::AskRedo),
    // What a program shows by the system.
    ("system_ui.alert.create", Label::AskShowAlert),
    ("system_ui.alert.destroy", Label::AskTakeAway),
    ("system_ui.app_menu.close", Label::AskTakeAway),
    ("system_ui.app_menu.open", Label::AskOpenMenu),
    ("system_ui.app_menu.set", Label::AskChangeMenu),
    ("system_ui.buttons.set", Label::AskPlaceButtons),
    ("system_ui.context_menu.create", Label::AskOpenMenu),
    ("system_ui.context_menu.destroy", Label::AskTakeAway),
    ("system_ui.file_dialog.create", Label::AskShowFiles),
    ("system_ui.file_dialog.destroy", Label::AskTakeAway),
    ("system_ui.menu.simulate", Label::AskPickInMenu),
    ("system_ui.notification.clear", Label::AskTakeAway),
    ("system_ui.notification.create", Label::AskNotify),
    ("system_ui.notification.destroy", Label::AskTakeAway),
    ("system_ui.popup.create", Label::AskShowOver),
    ("system_ui.popup.destroy", Label::AskTakeAway),
    ("system_ui.popup.set", Label::AskShowOver),
    ("system_ui.tooltip.clear", Label::AskTakeAway),
    ("system_ui.tooltip.set", Label::AskShowOver),
];

/// Fixed (structure): what a person loses for good by a command, in plain words; a command of the
/// class that loses something, absent here, is said by [`Label::AskLosesOther`] and by its plan.
const LOSSES: [(&str, Label); 40] = [
    (commands::SceneOpenCommand::REF.name, Label::AskMayEmptyUndo),
    (
        commands::RescueRestoreCommand::REF.name,
        Label::AskMayEmptyUndo,
    ),
    (
        commands::ProjectOpenCommand::REF.name,
        Label::AskMayEmptyUndo,
    ),
    (
        commands::ProjectCreateCommand::REF.name,
        Label::AskMayEmptyUndo,
    ),
    (
        commands::ProjectCloseCommand::REF.name,
        Label::AskMayEmptyUndo,
    ),
    (commands::AppCloseCommand::REF.name, Label::AskMayEmptyUndo),
    (commands::SwarmAddCommand::REF.name, Label::AskMayEmptyUndo),
    (
        commands::SwarmRemoveCommand::REF.name,
        Label::AskMayEmptyUndo,
    ),
    (commands::LogClearCommand::REF.name, Label::AskLosesLog),
    (
        commands::HistoryClearCommand::REF.name,
        Label::HistoryClearHelp,
    ),
    (
        commands::RescueRemoveCommand::REF.name,
        Label::AskLosesRescue,
    ),
    (commands::SceneSaveCommand::REF.name, Label::AskReplacesFile),
    (
        commands::SceneSaveAsCommand::REF.name,
        Label::AskReplacesFile,
    ),
    ("journal.clear", Label::AskLosesLog),
    ("render.view.close", Label::AskClosesView),
    ("shader.inventory.clear", Label::AskLosesInventory),
    ("shader_build.job_cache.clear", Label::AskLosesShaderCache),
    ("shader_build.job_cache.trim", Label::AskLosesShaderCache),
    // What they lose is read in their arguments and in their plan.
    (
        commands::RecentProjectRemoveCommand::REF.name,
        Label::AskLosesOther,
    ),
    (
        commands::ShortcutRestoreCommand::REF.name,
        Label::AskLosesOther,
    ),
    ("engine.stop", Label::AskLosesOther),
    ("task.counter.clear", Label::AskLosesOther),
    ("entity.destroy", Label::AskLosesOther),
    ("entity.relation.add", Label::AskLosesOther),
    ("entity.relation.remove", Label::AskLosesOther),
    ("setting.profile.remove", Label::AskLosesOther),
    ("setting.user.remove", Label::AskLosesOther),
    ("window.destroy", Label::AskLosesOther),
    ("world.track.close", Label::AskLosesOther),
    // They pose settings that nobody reads here, one that bounds what is kept among them maybe.
    ("backup.restore", Label::AskMayLoseKept),
    ("setting.fact.clear", Label::AskMayLoseKept),
    ("setting.fact.simulate", Label::AskMayLoseKept),
    ("setting.file.merge", Label::AskMayLoseKept),
    ("setting.file.migrate", Label::AskMayLoseKept),
    ("setting.file.reload", Label::AskMayLoseKept),
    ("setting.platform.create", Label::AskMayLoseKept),
    ("setting.platform.match.clear", Label::AskMayLoseKept),
    ("setting.platform.match.set", Label::AskMayLoseKept),
    ("setting.platform.order.set", Label::AskMayLoseKept),
    ("setting.platform.remove", Label::AskMayLoseKept),
];

/// Fixed (structure): the commands whose change is a step of undo of the scene.
const UNDOABLE: [&str; 11] = [
    commands::EntityCreateCommand::REF.name,
    commands::EntityRemoveCommand::REF.name,
    commands::EntityMoveCommand::REF.name,
    commands::PositionSetCommand::REF.name,
    commands::RotationSetCommand::REF.name,
    commands::ScaleSetCommand::REF.name,
    commands::ColourSetCommand::REF.name,
    commands::ColourShowCommand::REF.name,
    commands::VisibilitySetCommand::REF.name,
    commands::VisibilitySetChosenCommand::REF.name,
    commands::EntityNameSetCommand::REF.name,
];

/// Fixed (format): how the name of a command of the editor starts: the alert says those in its own
/// words, never by their plan.
const OF_THE_EDITOR: &str = "editor.";

/// The request an alert shows.
struct Shown {
    entry: ConfirmationEntry,
    /// The objects it was said to act on, one a call.
    objects: Vec<Option<Object>>,
}

/// What became of the answer of the person.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Given {
    /// The registry took it.
    Taken,
    /// The request waited no more.
    TooLate,
    /// The scene changed under the alert, and the request would lose other changes than those said:
    /// it still waits, to be shown again.
    AskedAgain,
}

/// The object a call acts on.
#[derive(Clone, Copy, PartialEq)]
struct Object {
    entity: EntityHandle,
    /// Whether it is one of those chosen, that the call does not name.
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
    /// Whether one read while the person was busy is to be shown once she no longer is.
    behind: bool,
    /// The alert open, and its request.
    shown: Option<(Pending<Answer>, Shown)>,
    /// The notice of one button open.
    notice: Option<Pending<()>>,
    /// Whether a client has an accord for the session: what the status bar says.
    accord: bool,
    /// The token of the request to show again, the scene changed under its alert.
    again: Option<String>,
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
            behind: false,
            shown: None,
            notice: None,
            accord: false,
            again: None,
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

    /// [`Self::next`], once the person is not `busy` with something else: a request that comes
    /// meanwhile is asked next, and its caller, told so, waits as long as she may take.
    fn next_unless(&mut self, busy: bool) -> Option<ConfirmationEntry> {
        if !busy {
            self.due |= std::mem::take(&mut self.behind);
        }
        if !self.due {
            return None;
        }
        let next = self.next();
        self.registry.say_request_on_screen(next.is_some());
        if busy {
            // Read once a ring, never at each turn.
            self.behind = next.is_some();
            return None;
        }
        next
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

    /// Gives `answer` to the request of `token`, said to lose the changes `work`
    /// (`ConfirmationEntry::work`).
    fn give(&mut self, answer: Answer, token: String, work: u64) -> Given {
        // The next request, if any, is shown after this one.
        self.due = true;
        let ticket = match answer {
            Answer::Refuse => self.call(
                CONFIRMATION_REJECT,
                &TokenArgs {
                    token: token.clone(),
                },
            ),
            Answer::Accept | Answer::AcceptSession => self.call(
                CONFIRMATION_APPROVE,
                &ApproveArgs {
                    token: token.clone(),
                    session: answer == Answer::AcceptSession,
                    work: Some(work),
                },
            ),
        };
        let CallTicket::Ready(envelope) = ticket else {
            return Given::TooLate;
        };
        match envelope.error_code() {
            None => Given::Taken,
            Some(code) if code == t3dd_command::codes::CONFLICT => {
                self.again = Some(token);
                Given::AskedAgain
            }
            Some(_) => Given::TooLate,
        }
    }

    /// What accepting `entry` would lose, and whether it can be undone, in the words of a person:
    /// her work not saved, then what each command erases for good; else that the change can be
    /// undone, when each command makes a step of undo. Nothing for a command that does neither. The
    /// plan of a command that is not of the editor is said with it, as the command wrote it.
    fn consequences(
        &self,
        entry: &ConfirmationEntry,
        (language, most): (Language, ShownMost),
    ) -> Vec<String> {
        let args = serde_json::from_str(&entry.args).unwrap_or(Value::Null);
        let calls: Vec<(&str, &Value)> = if entry.command == RUN_BATCH {
            steps_of(&args).collect()
        } else {
            vec![(&entry.command, &args)]
        };
        let mut lost: Vec<Label> = (entry.work != 0)
            .then_some(Label::AskLosesWork)
            .into_iter()
            .collect();
        let decl = |command: &str| self.registry.decl(self.registry.find(command)?);
        for (command, args) in &calls {
            let loss = loss_of(command, decl(command));
            let kept = kept_loss_of((command, args), decl(command));
            for loss in loss.into_iter().chain(kept) {
                if !lost.contains(&loss) {
                    lost.push(loss);
                }
            }
        }
        let undoable = |name: &str| {
            UNDOABLE.contains(&name) || decl(name).is_some_and(|decl| decl.undo == UndoKind::Step)
        };
        let comes_back =
            |name: &str| decl(name).is_some_and(|decl| decl.undo == UndoKind::Recoverable);
        if !lost.is_empty() {
            // What a command puts aside, such as the copy of the file it replaces, comes back.
            if entry.work != 0 || !calls.iter().all(|(name, _)| comes_back(name)) {
                lost.push(Label::CannotBeUndone);
            }
        } else if !calls.is_empty() && calls.iter().all(|(name, _)| undoable(name)) {
            lost.push(Label::AskUndoable);
        }
        let mut said: Vec<String> = lost
            .iter()
            .map(|label| label.text(language).to_owned())
            .collect();
        let own_words = entry.command == RUN_BATCH || entry.command.starts_with(OF_THE_EDITOR);
        if !own_words && !entry.plan.is_empty() {
            let plan = shown_text(&entry.plan, most);
            said.push(filled(Label::AskPlan.text(language), &[&plan]));
        }
        said
    }

    /// What the alert of `entry` says, the names of its `objects` with it: first why she is asked
    /// again, when the scene changed under it, then what is read of the other players, then what she
    /// would lose and whether it can be undone.
    fn asked(
        &mut self,
        entry: &ConfirmationEntry,
        objects: &[String],
        (language, most): (Language, ShownMost),
    ) -> AnswerQuestion {
        let mut asked = question(entry, objects, (language, most));
        let consequences = self.consequences(entry, (language, most));
        if !consequences.is_empty() {
            asked = said_first(&consequences.join("\n"), asked);
        }
        if takes_other_players(&entry.args) {
            asked = said_first(Label::AskOtherPlayers.text(language), asked);
        }
        if self.again.take_if(|token| *token == entry.token).is_some() {
            asked = said_first(Label::AskSceneChanged.text(language), asked);
        }
        asked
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

/// `text`, that a program chose, as the alert shows it: its middle cut past what `most` shows of its two ends, each
/// sign it does not show marked ([`HIDDEN`]).
fn shortened(text: &str, most: ShownMost) -> String {
    let signs: Vec<char> = text
        .chars()
        .map(|each| if is_shown(each) { each } else { HIDDEN })
        .collect();
    if signs.len() <= most.text_end + most.text_end {
        return signs.into_iter().collect();
    }
    let start = &signs[..most.text_end];
    let end = &signs[signs.len() - most.text_end..];
    start.iter().chain([&CUT]).chain(end).collect()
}

/// Shortens each text of `value`, the names of its fields included, and each list past
/// `most.names`, the count of what it left out said: a long one hides no field after it.
fn shorten_texts(value: &mut Value, most: ShownMost) {
    match value {
        Value::String(text) => *text = shortened(text, most),
        Value::Array(items) => {
            let unsaid = items.len().saturating_sub(most.names);
            items.truncate(most.names);
            items.iter_mut().for_each(|item| shorten_texts(item, most));
            if unsaid > 0 {
                items.push(Value::String(format!("{CUT} +{unsaid}")));
            }
        }
        Value::Object(fields) => {
            *fields = std::mem::take(fields)
                .into_iter()
                .map(|(name, mut held)| {
                    shorten_texts(&mut held, most);
                    (shortened(&name, most), held)
                })
                .collect();
        }
        Value::Null | Value::Bool(_) | Value::Number(_) => {}
    }
}

/// What a person loses for good by `command`, declared by `decl`: in its own words, or as its class
/// alone says it, for a command of a game.
fn loss_of(command: &str, decl: Option<&CommandDecl>) -> Option<Label> {
    let known = LOSSES.iter().find(|(name, _)| *name == command);
    known.map(|(_, label)| *label).or_else(|| {
        decl.is_some_and(CommandDecl::loses_for_good)
            .then_some(Label::AskLosesOther)
    })
}

/// What `call`, a command declared by `decl` and its arguments, may forget of what is kept, by a setting
/// that bounds it. Nothing for a command that only reads.
fn kept_loss_of((command, args): (&str, &Value), decl: Option<&CommandDecl>) -> Option<Label> {
    let reads = decl.is_some_and(|decl| decl.effect() == Effect::Observe);
    (!reads && t3dd_command::may_forget_steps(command, args)).then_some(Label::AskMayLoseKept)
}

/// The command and the arguments of each step of the batch `args`, in their order.
fn steps_of(args: &Value) -> impl Iterator<Item = (&str, &Value)> {
    let steps = args["steps"].as_array().into_iter().flatten();
    steps.map(|step| (step["name"].as_str().unwrap_or_default(), &step["args"]))
}

/// The commands of the steps of the batch `args`, once each, one that forgets changes not saved
/// marked by the name of that argument. A call by name is asked under the name of the command it
/// holds, and no step holds another call: a batch alone holds commands.
fn commands_of_steps(args: &Value, most: ShownMost) -> Vec<String> {
    let mut held = Vec::new();
    for (command, args) in steps_of(args) {
        let mut said = shortened(command, most);
        if forgets_work(args) {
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
    args.get(FORGETS_WORK).is_some_and(t3dd_command::may_forget)
}

/// Whether the arguments `args` of a request take the game actions of the other players. No batch
/// holds such a call.
fn takes_other_players(args: &str) -> bool {
    serde_json::from_str::<Value>(args).is_ok_and(|args| args[OTHER_PLAYERS] == true)
}

/// The objects a call of `command` with `args` acts on: the entity it gives, however it gives it;
/// else, for a command of [`ACT_ON_THE_CHOSEN`], the one it names or all those chosen. One `None` for
/// a command of no object, an object gone, or one a step before makes.
fn objects_of_call(session: &Session, command: &str, args: &Value) -> Vec<Option<Object>> {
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
        return vec![None];
    }
    let name = match entity {
        Some(_) => None,
        None => args["name"].as_str().map(str::to_owned),
    };
    let chosen = entity.is_none() && name.is_none();
    let Ok(objects) = commands::objects_named(session, &ObjectArgs { entity, name }) else {
        return vec![None];
    };
    let object = |entity| Some(Object { entity, chosen });
    objects.into_iter().map(object).collect()
}

/// The objects `entry` acts on: those of its command, or those of each step of a batch.
fn objects_of(session: &Session, entry: &ConfirmationEntry) -> Vec<Option<Object>> {
    let args = serde_json::from_str(&entry.args).unwrap_or(Value::Null);
    if entry.command != RUN_BATCH {
        return objects_of_call(session, &entry.command, &args);
    }
    steps_of(&args)
        .flat_map(|(command, args)| {
            // One a step gives by its name is read in the arguments: looked for in the whole scene
            // for each step, it would stop the image.
            let by_name = args["name"].is_string() && !args["entity"].is_object();
            if by_name && ACT_ON_THE_CHOSEN.contains(&command) {
                return vec![None];
            }
            objects_of_call(session, command, args)
        })
        .collect()
}

/// The names of the `objects` of `entry` in the tree of the scene, once each, as the alert says
/// them. The one chosen is not said for a batch: a step before may choose another.
fn objects_said(
    session: &Session,
    (entry, most): (&ConfirmationEntry, ShownMost),
    objects: &[Option<Object>],
) -> Vec<String> {
    let mut said = Vec::new();
    for object in objects.iter().flatten() {
        if object.chosen && entry.command == RUN_BATCH {
            continue;
        }
        if let Ok(state) = commands::object_state(session, object.entity) {
            let name = format!("« {} »", shortened(&state.name, most));
            if !said.contains(&name) {
                said.push(name);
            }
        }
    }
    said
}

/// The first of `names` the alert says, the count of the others after them, and that count.
fn listed(names: &[String], most: ShownMost) -> (String, usize) {
    let named = &names[..names.len().min(most.names)];
    let unsaid = names.len() - named.len();
    let mut said = named.join(", ");
    if unsaid > 0 {
        said.push_str(&format!(" {CUT} +{unsaid}"));
    }
    (said, unsaid)
}

/// The name a person reads for the client that names itself `client`.
fn client_words(client: &str, language: Language, most: ShownMost) -> String {
    let (start, known) = KNOWN_CLIENT;
    let said: String = client.chars().filter(|each| is_shown(*each)).collect();
    if said.to_lowercase().starts_with(start) {
        known.to_owned()
    } else if said.trim().is_empty() {
        Label::AskUnknown.text(language).to_owned()
    } else {
        shortened(&said, most)
    }
}

/// `text` as the alert shows it: no line of its own, a space in place of its ends of line, cut past
/// `most.args`, the cut marked.
fn shown_text(text: &str, most: ShownMost) -> String {
    let mut shown: String = text
        .chars()
        .map(|each| if each == '\n' { ' ' } else { each })
        .filter(|each| is_shown(*each))
        .take(most.args)
        .collect();
    if text.chars().count() > most.args {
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
fn question(
    entry: &ConfirmationEntry,
    objects: &[String],
    (language, most): (Language, ShownMost),
) -> AnswerQuestion {
    let client = client_words(&entry.client, language, most);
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
        message.push_str(&listed(objects, most).0);
        message.push('\n');
    }
    message.push_str(&entry.command);
    let mut unsaid = 0;
    if entry.command == RUN_BATCH {
        // Said first and whole: no argument pushes one out of the alert.
        let (held, more) = listed(&commands_of_steps(&args, most), most);
        message.push_str(&format!(" → {held}\n"));
        unsaid = more;
    }
    let to_read = t3dd_command::texts_to_read(&args);
    shorten_texts(&mut args, most);
    let shown = shown_text(&args.to_string(), most);
    // The places the cut would hide, said before the arguments.
    let hidden: Vec<String> = to_read
        .iter()
        .map(|text| shortened(text, most))
        .filter(|text| {
            // Between its bounds, as a whole text or in one given as a text of JSON: a longer name
            // that holds it does not show it.
            let whole = Value::from(text.as_str()).to_string();
            let within = Value::from(whole.as_str()).to_string();
            !shown.contains(&whole) && !shown.contains(within.trim_matches('"'))
        })
        .collect();
    if !hidden.is_empty() {
        let (said, more) = listed(&hidden, most);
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

/// `question`, `said` before anything else.
fn said_first(said: &str, mut question: AnswerQuestion) -> AnswerQuestion {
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
        if let Some((answer, shown)) = super::answered(&mut consent.shown) {
            self.woken = true;
            let Shown { entry, objects } = shown;
            // What is chosen may have changed under the alert: she accepted for the objects of
            // then, never for others.
            let same = objects == objects_of(&self.session, &entry);
            let told = if same { answer } else { Answer::Refuse };
            let given = consent.give(told, entry.token, entry.work);
            if given == Given::TooLate || told != answer {
                if answer == Answer::Refuse {
                    self.log.noted(
                        [Label::AskTooLate.text(language), "", ""],
                        (LogLevel::Warning, LogTopic::Shell),
                    );
                } else {
                    consent.notice = Some(too_late(
                        &mut self.log,
                        language,
                        box_window_of(&self.windows, self.alone, &self.window),
                    ));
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
        let busy = busy || self.system_box_open();
        if let Some(consent) = self.consent.get_mut().and_then(Option::as_mut)
            && let Some(entry) = consent.next_unless(busy)
        {
            let objects = objects_of(&self.session, &entry);
            let most = ShownMost::of(self.session.settings.followed().editor.now());
            let named = objects_said(&self.session, (&entry, most), &objects);
            let question = consent.asked(&entry, &named, (language, most));
            let shown = asks::answer_alert(
                &question,
                box_window_of(&self.windows, self.alone, &self.window),
            );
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
            consent.notice = Some(asks::notice(
                (title, message),
                close,
                box_window_of(&self.windows, self.alone, &self.window),
            ));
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
                left.notice = Some(too_late(
                    &mut self.log,
                    self.language,
                    box_window_of(&self.windows, self.alone, &self.window),
                ));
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

    /// What the alert shows by default.
    fn usual() -> ShownMost {
        ShownMost::of(&EditorSettings::default())
    }

    /// The request of a program that names itself `client`.
    fn entry(client: &str, command: &str) -> ConfirmationEntry {
        ConfirmationEntry {
            client: client.to_owned(),
            command: command.to_owned(),
            args: r#"{"kind":"cube"}"#.to_owned(),
            ..ConfirmationEntry::default()
        }
    }

    /// The call `args` of `name` by a program whose every change waits for the person, over `session`:
    /// the source of that program, its request kept with it, and what the person reads.
    fn asked_by_a_program(
        (host, session): (&crate::session::Host, &Session),
        (name, args): (&str, &str),
    ) -> (LocalSource, Consent) {
        use t3dd_command::Grants;
        host.say_unsaved_work(session);
        let (registry, wake) = (host.shared_registry(), HostWake::new());
        let grants = Grants::NONE
            .grant(Effect::Observe)
            .under_confirmation(Effect::Control)
            .under_confirmation(Effect::Destroy);
        let program = crate::engine_host::local_source(registry, grants, &wake);
        let mut program = program.unwrap_or_else(|why| panic!("{why}"));
        let ticket = program.call(registry, CallRequest::json(name, args));
        let CallTicket::Ready(asked) = ticket else {
            panic!("{name} asks");
        };
        assert_eq!(
            asked.error_code(),
            Some(t3dd_command::codes::NEEDS_CONFIRMATION),
            "{name} {args}"
        );
        let mut consent = Consent::open(registry, &wake).unwrap_or_else(|why| panic!("{why}"));
        consent.due = true;
        (program, consent)
    }

    /// The opening of another scene that forgets the changes of this one.
    const OPENS: (&str, &str) = (
        "editor.scene.open",
        r#"{"path":"a.scene.toml","discard":true}"#,
    );

    /// What she would lose is read before anything else, for a command and for a step of a batch,
    /// and never said when nothing is lost.
    #[test]
    fn what_would_be_lost_is_said_first() {
        let (mut host, mut session) = crate::test_kit::opened(0);
        let (name, args) = OPENS;
        let batch = format!(r#"{{"atomic":false,"steps":[{{"name":"{name}","args":{args}}}]}}"#);
        let kept = args.replace("true", "false");
        for changed in [false, true] {
            if changed {
                crate::test_kit::box_made(&mut host, &mut session);
            }
            for (call, forgets) in [
                (OPENS, true),
                ((RUN_BATCH, batch.as_str()), true),
                ((name, kept.as_str()), false),
            ] {
                let (_program, mut consent) = asked_by_a_program((&host, &session), call);
                let entry = consent.next().unwrap_or_default();
                assert_eq!(entry.command, call.0);
                assert_eq!(entry.work != 0, changed && forgets, "{call:?}");
                let said = consent
                    .asked(&entry, &[], (Language::French, usual()))
                    .message;
                let first = said.starts_with("Si vous acceptez");
                assert_eq!(first, changed && forgets, "{said}");
            }
        }
    }

    /// The export that takes the actions of the other players says so before anything else, and offers
    /// no accord for the session; the one that leaves them out waits for nobody here.
    #[test]
    fn the_actions_of_the_other_players_are_said_first() {
        let (host, session) = crate::test_kit::opened(0);
        let export = "session.export_script";
        let call = (export, r#"{"other_players":true}"#);
        let (_program, mut consent) = asked_by_a_program((&host, &session), call);
        let entry = consent.next().unwrap_or_default();
        assert_eq!((entry.command.as_str(), entry.session), (export, false));
        let said = consent.asked(&entry, &[], (Language::French, usual()));
        let first = Label::AskOtherPlayers.text(Language::French);
        assert!(said.message.starts_with(first), "{}", said.message);
        assert!(said.session.is_none());
        let plain = ConfirmationEntry {
            args: r#"{"other_players":false}"#.to_owned(),
            ..entry
        };
        let said = consent
            .asked(&plain, &[], (Language::French, usual()))
            .message;
        assert!(!said.contains(first), "{said}");
    }

    /// She reads, in her language, what a command erases and that it cannot be undone, or that she
    /// can undo it, alone or as a step of a batch.
    /// Fault caught: the alert gave the name of the command and nothing of what it loses.
    #[test]
    fn what_is_erased_and_whether_it_can_be_undone_is_read() {
        let (mut host, mut session) = crate::test_kit::opened(0);
        crate::test_kit::box_made(&mut host, &mut session);
        let clear = commands::HistoryClearCommand::REF.name;
        let remove = commands::EntityRemoveCommand::REF.name;
        let create = commands::EntityCreateCommand::REF.name;
        let lost = |language: Language| {
            [Label::HistoryClearHelp, Label::CannotBeUndone]
                .map(|label| label.text(language))
                .join("\n")
        };
        let step = |name: &str| serde_json::json!({"name": name, "args": {}});
        let batch = |steps: &[&str]| {
            let steps: Vec<Value> = steps.iter().map(|name| step(name)).collect();
            serde_json::json!({"atomic": false, "steps": steps}).to_string()
        };
        let (removes, mixed) = (batch(&[create, remove]), batch(&[remove, clear]));
        for language in Language::ALL {
            let undoable = Label::AskUndoable.text(language).to_owned();
            for (call, first) in [
                ((clear, "{}"), lost(language)),
                ((remove, "{}"), undoable.clone()),
                ((RUN_BATCH, removes.as_str()), undoable),
                ((RUN_BATCH, mixed.as_str()), lost(language)),
            ] {
                let (_program, mut consent) = asked_by_a_program((&host, &session), call);
                let entry = consent.next().unwrap_or_default();
                assert_eq!(entry.command, call.0);
                let said = consent.asked(&entry, &[], (language, usual())).message;
                assert!(said.starts_with(&format!("{first}\n\n")), "{said}");
            }
        }
    }

    /// Each command that shows something by the system, a message, a menu, a file to choose, is asked in
    /// plain words, never by its name. Fault this test is made to see: a command without its words.
    #[test]
    fn what_a_program_shows_by_the_system_is_asked_in_plain_words() {
        // The module runs: declared alone, it has no command.
        let shows = crate::app::hosted::tests::beside_the_conductor(&[], |link, _| {
            let (engine, source) = link.source_beside()?;
            let of_module = engine.decls().filter(|decl| {
                decl.name.starts_with("system_ui.") && decl.effect() != Effect::Observe
            });
            let shows: Vec<&'static str> = of_module.map(|decl| decl.name).collect();
            let _closed = source.close(&engine);
            Ok::<_, String>(shows)
        });
        let shows = shows.unwrap_or_else(|why| panic!("{why}"));
        assert!(!shows.is_empty(), "the module is in the host");
        for name in &shows {
            for language in Language::ALL {
                let title = question(&entry("claude", name), &[], (language, usual())).title;
                assert!(!title.contains(name), "{title}");
                assert!(title.contains("Claude"), "{title}");
            }
        }
        let (host, _session) = crate::test_kit::opened(0);
        for (name, _) in PLAIN_WORDS {
            let known = shows.contains(&name) || host.shared_registry().find(name).is_some();
            assert!(known, "{name} is a command");
        }
    }

    /// Each command of the engine that loses something for good says what in plain words; one of a
    /// game, that nothing here knows, says it erases, with its own plan.
    #[test]
    fn each_command_that_loses_something_says_what() {
        let (host, session) = crate::test_kit::opened(0);
        let (_program, mut consent) = asked_by_a_program((&host, &session), OPENS);
        let registry = Arc::clone(host.shared_registry());
        let mut seen = 0;
        for decl in registry.decls() {
            if decl.effect() != Effect::Destroy {
                continue;
            }
            seen += 1;
            assert!(
                LOSSES.iter().any(|(name, _)| *name == decl.name),
                "{} says what it loses",
                decl.name
            );
            let mut asked = entry("claude", decl.name);
            asked.plan = "3 results\nremoved".to_owned();
            let said = consent
                .asked(&asked, &[], (Language::English, usual()))
                .message;
            assert!(said.contains(Label::CannotBeUndone.text(Language::English)));
            let of_the_engine = !decl.name.starts_with(OF_THE_EDITOR);
            assert_eq!(said.contains("3 results removed"), of_the_engine, "{said}");
            let of_a_game = loss_of("game.level.erase", Some(decl));
            assert_eq!(of_a_game, Some(Label::AskLosesOther));
        }
        assert!(seen >= 2, "the history and the rescue copy at least");
    }

    /// A setting that bounds what is kept, lowered by its name, or by a file nobody reads here: she
    /// reads that steps of undo or copies may go. Fault caught: the alert said nothing of it.
    #[test]
    fn a_call_that_bounds_what_is_kept_says_so() {
        let (host, session) = crate::test_kit::opened(0);
        let (_program, mut consent) = asked_by_a_program((&host, &session), OPENS);
        let lowers = r#"{"name": "editor.history.depth", "value": 1}"#;
        let batch = format!(r#"{{"steps":[{{"name":"setting.set","args":{lowers}}}]}}"#);
        for language in Language::ALL {
            let told = Label::AskMayLoseKept.text(language);
            for (command, args, says) in [
                ("setting.set", lowers, true),
                (RUN_BATCH, batch.as_str(), true),
                ("setting.file.reload", "{}", true),
                (
                    "setting.set",
                    r#"{"name": "render.scale", "value": 1}"#,
                    false,
                ),
            ] {
                let mut asked = entry("claude", command);
                asked.args = args.to_owned();
                let said = consent.asked(&asked, &[], (language, usual())).message;
                assert_eq!(said.contains(told), says, "{command} {args}: {said}");
            }
        }
    }

    /// What a command puts aside comes back: she does not read that it cannot be undone, unless
    /// another step of the batch loses something. Fault caught: said of every loss.
    #[test]
    fn what_comes_back_is_not_said_lost_for_good() {
        let (_turn, host, session, link) = crate::test_kit::opened_on_host(0);
        let (_program, mut consent) = asked_by_a_program((&host, &session), OPENS);
        let Ok((engine, _source)) = link.source_beside() else {
            panic!("the registry of the engine");
        };
        consent.registry = engine;
        for (command, args, lost) in [
            ("backup.restore", "{}", false),
            (
                RUN_BATCH,
                r#"{"steps":[{"name":"backup.restore"},{"name":"journal.clear"}]}"#,
                true,
            ),
        ] {
            let mut asked = entry("claude", command);
            asked.args = args.to_owned();
            let said = consent
                .asked(&asked, &[], (Language::English, usual()))
                .message;
            assert!(said.contains(Label::AskMayLoseKept.text(Language::English)));
            let for_good = said.contains(Label::CannotBeUndone.text(Language::English));
            assert_eq!(for_good, lost, "{said}");
        }
    }

    /// A command that reads such a setting forgets nothing: nothing is said of it.
    #[test]
    fn a_reading_of_what_bounds_is_not_said_to_lose() {
        let (host, _session) = crate::test_kit::opened(0);
        let args = serde_json::json!({"name": "history.max_steps"});
        let registry = host.shared_registry();
        let mut seen = [0, 0];
        for decl in registry.decls() {
            let reads = decl.effect() == Effect::Observe;
            seen[usize::from(reads)] += 1;
            let said = kept_loss_of(("setting.get", &args), Some(decl)).is_some();
            assert_eq!(said, !reads, "{}", decl.name);
        }
        assert!(seen.iter().all(|count| *count > 0));
    }

    /// What the alert says she can undo makes a step of undo. Fault this test is made to see: a
    /// command that makes none added to the list.
    #[test]
    fn what_is_said_undoable_makes_a_step() {
        for name in UNDOABLE {
            let (mut host, mut session) = crate::test_kit::opened(0);
            let chosen = crate::test_kit::box_made(&mut host, &mut session);
            let entity = crate::command::entity_args(chosen);
            let on = format!(
                r#""entity": {{"index": {}, "generation": {}}}"#,
                entity.index, entity.generation
            );
            let args = if name == commands::EntityCreateCommand::REF.name {
                "{}".to_owned()
            } else if name == commands::VisibilitySetChosenCommand::REF.name {
                r#"{"on": false}"#.to_owned()
            } else {
                let more = if name == commands::EntityMoveCommand::REF.name {
                    r#", "to_x": 3, "to_y": 3, "to_z": 3"#
                } else if [
                    commands::PositionSetCommand::REF.name,
                    commands::RotationSetCommand::REF.name,
                    commands::ScaleSetCommand::REF.name,
                ]
                .contains(&name)
                {
                    r#", "x": 3, "y": 3, "z": 3"#
                } else if name == commands::VisibilitySetCommand::REF.name {
                    r#", "shown": false"#
                } else if name == commands::EntityNameSetCommand::REF.name {
                    r#", "name": "Table""#
                } else if name == commands::EntityRemoveCommand::REF.name {
                    ""
                } else {
                    r#", "red": 1, "green": 2, "blue": 3"#
                };
                format!("{{{on}{more}}}")
            };
            let (before, _) = session.editor.history.depths();
            assert!(host.call_json(name, &args).is_none(), "{name} {args}");
            host.boundary(&mut session);
            assert_eq!(session.editor.history.depths().0, before + 1, "{name}");
        }
    }

    /// Fixed (structure): the last word of the name of a command that takes something away.
    const TAKES_AWAY: [&str; 6] = ["clear", "close", "destroy", "remove", "restore", "trim"];

    /// Read one by one: they lose nothing for good.
    const LOSE_NOTHING: [&str; 20] = [
        "confirmation.session.remove",
        "editor.calibrator.close",
        "editor.camera.restore",
        "editor.document.close",
        "editor.entity.remove",
        "editor.sample.clear",
        // The version it replaces is kept in its turn, and its answer names what puts it back.
        "editor.scene_file.restore",
        "editor.selection.clear",
        "editor.selection.remove",
        "editor.settings.close",
        "gesture.close",
        // Its steps are set aside, and come back by `history.restore`.
        "history.clear",
        "history.restore",
        "memory.trim",
        // The value taken away is in the plan the alert shows: given again, it is back.
        "setting.all_projects.clear",
        "setting.clear",
        "setting.platform.clear",
        "setting.profile.clear",
        "setting.project.clear",
        "setting.user.clear",
    ];

    /// A command that takes something away is read by who adds it: its loss is said, or it loses
    /// nothing. Fault this test is made to see: a command left out of both, the alert silent.
    #[test]
    fn a_command_that_takes_away_is_read_one_by_one() {
        let (_turn, host, _session, link) = crate::test_kit::opened_on_host(0);
        let Ok((engine, _source)) = link.source_beside() else {
            panic!("the registry of the engine");
        };
        let mut unread = Vec::new();
        for decl in host.shared_registry().decls().chain(engine.decls()) {
            let last = decl.name.rsplit('.').next().unwrap_or_default();
            if decl.effect() != Effect::Observe && TAKES_AWAY.contains(&last) {
                let read = loss_of(decl.name, Some(decl)).is_some();
                if read == LOSE_NOTHING.contains(&decl.name) {
                    unread.push(decl.name);
                }
            }
            let of_its_own = LOSSES.iter().any(|(name, _)| *name == decl.name);
            if decl.effect() == Effect::Destroy && !of_its_own {
                unread.push(decl.name);
            }
        }
        assert!(unread.is_empty(), "{unread:?}");
        assert!(
            engine.find("task.counter.clear").is_some(),
            "the engine is read"
        );
    }

    /// A request that comes while she is busy with something else is asked next: its caller is told
    /// to wait for her, and no longer once none waits. Fault this test is made to see: a caller told
    /// at the opening of the alert alone, who leaves while she names a file to save.
    #[test]
    fn a_request_behind_another_box_is_waited_for() {
        let (host, session) = crate::test_kit::opened(0);
        let (_program, mut consent) = asked_by_a_program((&host, &session), OPENS);
        let registry = host.shared_registry();
        assert!(!registry.request_on_screen(), "nobody said anything yet");
        assert_eq!(consent.next_unless(true), None);
        assert!(registry.request_on_screen(), "she is asked next");
        let asked = consent.next_unless(false).unwrap_or_default();
        assert_eq!(asked.command, OPENS.0);
        assert!(registry.request_on_screen(), "its alert is open");
        let given = consent.give(Answer::Refuse, asked.token, asked.work);
        assert_eq!(given, Given::Taken);
        for busy in [true, false] {
            consent.due = true;
            assert_eq!(consent.next_unless(busy), None);
            assert!(!registry.request_on_screen(), "nothing waits for her");
        }
    }

    /// The scene changed under the alert asks her again: she accepted to lose the changes of then.
    /// Told of those of now, her answer is taken; saved meanwhile, it stands. The alert that comes back
    /// says why, that one alone. Faults this test is made to see: her answer given whatever the scene
    /// became; the same question asked twice without a word.
    #[test]
    fn a_scene_changed_under_the_alert_is_asked_again() {
        let (mut host, mut session) = crate::test_kit::opened(0);
        crate::test_kit::box_made(&mut host, &mut session);
        let (_program, mut consent) = asked_by_a_program((&host, &session), OPENS);
        let said = consent.next().unwrap_or_default();
        let changed = Label::AskSceneChanged.text(Language::French);
        let tells = |consent: &mut Consent, entry: &ConfirmationEntry| {
            let asked = consent.asked(entry, &[], (Language::French, usual()));
            asked.message.starts_with(changed)
        };
        assert!(!tells(&mut consent, &said), "asked for the first time");
        crate::test_kit::box_made(&mut host, &mut session);
        host.say_unsaved_work(&session);
        let given = consent.give(Answer::Accept, said.token.clone(), said.work);
        assert_eq!(given, Given::AskedAgain);
        let again = consent.next().unwrap_or_default();
        assert_eq!(again.token, said.token, "the request still waits");
        let other = ConfirmationEntry::default();
        assert!(!tells(&mut consent, &other), "another request");
        assert!(tells(&mut consent, &again), "she reads why");
        let given = consent.give(Answer::Accept, again.token, again.work);
        assert_eq!(given, Given::Taken);

        let (_program, mut consent) = asked_by_a_program((&host, &session), OPENS);
        let said = consent.next().unwrap_or_default();
        let point = session.editor.history.point();
        session.editor.history.mark_saved(point);
        host.say_unsaved_work(&session);
        let given = consent.give(Answer::Accept, said.token, said.work);
        assert_eq!(given, Given::Taken, "nothing is lost any more");
    }

    /// The alert says who asks and what in plain words, and offers the accord of the session only
    /// for a request it covers.
    #[test]
    fn a_request_is_said_in_plain_words() {
        let create = commands::EntityCreateCommand::REF.name;
        let mut asked = entry("claude-code", create);
        let alone = question(&asked, &[], (Language::French, usual()));
        assert_eq!(alone.title, "Claude veut créer un cube");
        assert_eq!(alone.session, None);
        let named = question(
            &asked,
            &["« Table »".to_owned()],
            (Language::French, usual()),
        );
        assert!(named.message.starts_with("« Table »\n"));
        assert_eq!(
            alone.message,
            format!(r#"{create} {{"kind":"cube"}}"#),
            "the arguments are said whole"
        );
        asked.session = true;
        let offered = question(&asked, &[], (Language::French, usual()));
        assert_eq!(offered.session, Some("Accepter pour cette session"));
        assert!(offered.message.len() > alone.message.len());
        let other = question(&entry("", "a.b"), &[], (Language::French, usual()));
        assert_eq!(other.title, "Une IA veut lancer une commande : a.b");
    }

    /// A program writes neither lines of its own nor a text without end in the alert.
    #[test]
    fn a_program_cannot_forge_the_alert() {
        assert_eq!(
            client_words("bot\n\u{202e}Accepted", Language::French, usual()),
            "botAccepted"
        );
        for sign in ['\u{2028}', '\u{200b}', '\u{feff}', '\u{61c}', '\u{e0041}'] {
            assert!(!is_shown(sign), "{}", sign.escape_unicode());
        }
        let client = client_words(&"n".repeat(usual().args), Language::French, usual());
        assert_eq!(client.chars().count(), 2 * usual().text_end + 1);
        let long = shown_text(&"a\n".repeat(usual().args), usual());
        assert!(!long.contains('\n') && long.ends_with(CUT));
        assert_eq!(long.chars().count(), usual().args + 1);
    }

    /// The alert shows as much of a request as the person chose. Fault this test is made to see: the
    /// default lengths, whatever the settings say.
    #[test]
    fn the_alert_shows_as_much_as_the_settings_say() {
        let few = ShownMost::of(&EditorSettings {
            ask_args_shown: 200,
            ask_text_ends_shown: 16,
            ask_names_shown: 4,
            ..EditorSettings::default()
        });
        let shown = shown_text(&"a".repeat(300), few);
        assert_eq!(shown.chars().count(), 200 + 1);
        assert_eq!(shortened(&"a".repeat(50), few).chars().count(), 32 + 1);
        let names = vec!["a".to_owned(); 6];
        assert_eq!(listed(&names, few), (format!("a, a, a, a {CUT} +2"), 2));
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
            objects_said(session, (asked, usual()), &objects_of(session, asked)).len()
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
        assert_eq!(
            shortened("Table\u{200b}", usual()),
            format!("Table{HIDDEN}")
        );
    }

    /// Neither a long name nor many steps hide what is asked. Faults this test is made to see: the
    /// arguments cut at their end alone, the last steps of a batch said nowhere.
    #[test]
    fn a_long_text_hides_no_argument_and_no_step() {
        let mut asked = entry("claude", "editor.scene.open");
        asked.args =
            serde_json::json!({"path": "a".repeat(usual().args) + "/end.t3d", "discard": true})
                .to_string();
        let message = question(&asked, &[], (Language::French, usual())).message;
        assert!(message.contains(r#"/end.t3d","discard":true"#), "{message}");
        // A long list hides no field after it.
        let names = vec!["a.b"; usual().args];
        asked.args = serde_json::json!({"names": names, "to": "user"}).to_string();
        let message = question(&asked, &[], (Language::French, usual())).message;
        assert!(message.contains(r#""to":"user""#), "{message}");
        asked.command = RUN_BATCH.to_owned();
        let mut steps = vec![serde_json::json!({"name": "a.b", "args": {}}); usual().args];
        steps.push(serde_json::json!({"name": "editor.entity.remove"}));
        asked.args = serde_json::json!({ "steps": steps }).to_string();
        let message = question(&asked, &[], (Language::French, usual())).message;
        assert!(
            message.contains("→ a.b, editor.entity.remove\n"),
            "{message}"
        );
        steps.push(serde_json::json!({"name": "editor.scene.open", "args": {"discard": true}}));
        asked.args = serde_json::json!({ "steps": steps }).to_string();
        let message = question(&asked, &[], (Language::French, usual())).message;
        assert!(
            message.contains("editor.scene.open (discard)\n"),
            "{message}"
        );
        // A place far in the arguments is said before them.
        let save = serde_json::json!({"name": "a.save", "args": {"path": "scenes/last.t3d"}});
        steps.push(save);
        asked.args = serde_json::json!({ "steps": steps }).to_string();
        let message = question(&asked, &[], (Language::French, usual())).message;
        assert!(message.contains(" → scenes/last.t3d\n"), "{message}");
        // A longer name shown does not show it.
        steps[0]["args"] = serde_json::json!({"path": "scenes/last.t3d.bak"});
        asked.args = serde_json::json!({ "steps": steps }).to_string();
        let message = question(&asked, &[], (Language::French, usual())).message;
        assert!(message.contains(" → scenes/last.t3d\n"), "{message}");
        steps
            .extend((0..usual().args).map(|rank| serde_json::json!({"name": format!("a.{rank}")})));
        asked.args = serde_json::json!({ "steps": steps }).to_string();
        asked.session = true;
        let many = question(&asked, &[], (Language::French, usual()));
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
