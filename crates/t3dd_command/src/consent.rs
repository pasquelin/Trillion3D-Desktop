//! The accord a person gives a program for the session (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/006-commandes-securite.md §3.9.2, « Choix du mainteneur » of 2026-12-23): the calls of the classes
//! `control`, `edit` and `persist`, in the project, no longer wait for a person, for one client
//! alone, until it is taken back, the host stops or another project opens. Kept in memory: no setting nor file holds it.
//!
//! It never covers a class `destroy` or `external`, what asks the scope `admin` (a write of a
//! setting marked `admin` included), a tool newer than what the client saw, a command that is not
//! one of [`COVERED_COMMANDS`], a call that names a place out of the project or a setting that
//! bounds what can be undone, nor one that forgets work not saved or reads the actions of the other players. Only a source that holds the scope `approve` gives it or takes it back.

use std::hash::{Hash as _, Hasher as _};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};

use arc_swap::ArcSwapOption;
use serde_json::Value;
use t3dd_base::sync::MutexThroughPoison as _;
use t3dd_reflect::Reflect;

use crate::batch::{RUN_BATCH, STEP_KEY};
use crate::codes;
use crate::commands::AccordEntry;
use crate::decl::{CommandDecl, Effect};
use crate::endpoint::{CallSource, Grants};
use crate::error::{CommandError, built};
use crate::gate::{CallArgs, CallRequest};
use crate::persist::{StoragePath, StorageRoot};
use crate::registry::Registry;

/// Fixed (structure): the classes an accord covers, the choice of the maintainer.
const COVERED: [Effect; 3] = [Effect::Control, Effect::Edit, Effect::Persist];

/// Fixed (structure): the commands an accord covers, sorted, each read before its name was written
/// here: it acts in the project or in the running engine, and what it changes is undone, kept or
/// made again. Any other asks a person each time, a command added since first: what writes out of
/// the project (the files of the person, the clipboard, a provider outside the host, another
/// project opened, an input injected as if a person gave it); what loses something for good
/// (another scene saved over, the steps of undo, which another scene opened or the editor closed
/// loses after a saving, the value of a relation, an entity destroyed, a track closed); the replay
/// of a script, and what applies, writes or puts back a file of settings, whose lines are not read
/// here; the facts of the machine simulated or given back, which bound the steps of undo kept; what
/// nothing undoes (a counter emptied, a collection made); the choice of the player played for, whose
/// actions an export then gives.
const COVERED_COMMANDS: [&str; 143] = [
    "command.provider.disable",
    "command.run_batch",
    "component.disable",
    "component.enable",
    "debug_panel.visibility.set",
    "editor.app.cancel_close",
    "editor.calibrator.close",
    "editor.calibrator.layout.set",
    "editor.calibrator.open",
    "editor.calibrator.program.launch",
    "editor.calibrator.set_chosen",
    "editor.calibrator.settings.open",
    "editor.calibrator.split.set",
    "editor.calibrator.view.move",
    "editor.camera.move",
    "editor.camera.move_across",
    "editor.camera.move_head",
    "editor.camera.restore",
    "editor.camera.step",
    "editor.camera_speed.set",
    "editor.camera_target.set",
    "editor.camera_target.set_chosen",
    "editor.colour.set",
    "editor.colour_shown.set",
    "editor.debug.set",
    "editor.document.close",
    "editor.document.open",
    "editor.document.set_chosen",
    "editor.edit.redo",
    "editor.edit.undo",
    "editor.entity.create",
    "editor.entity.move",
    "editor.entity.remove",
    "editor.entity_name.set",
    "editor.field.set",
    "editor.files_view.set",
    "editor.filter.set",
    "editor.fold.set",
    "editor.folder.set",
    "editor.folder_branch.set",
    "editor.fullscreen.set",
    "editor.history_step.set",
    "editor.layout.restore",
    "editor.layout.size.set",
    "editor.log_filter.set",
    "editor.module.set",
    "editor.panel.move",
    "editor.panel.open",
    "editor.panel.set",
    "editor.panel_rail.set",
    "editor.position.set",
    "editor.readout.set",
    "editor.rotation.set",
    "editor.sample.clear",
    "editor.sample.set",
    "editor.scale.set",
    "editor.scene.save",
    "editor.scene_part.set",
    "editor.scene_root.set",
    "editor.scroll.move",
    "editor.selection.clear",
    "editor.selection.set",
    "editor.settings.close",
    "editor.settings.open",
    "editor.snapping.set",
    "editor.sort.set",
    "editor.tool.set",
    "editor.view_maximized.set",
    "editor.view_tool.set",
    "editor.visibility.set",
    "editor.visibility.set_chosen",
    "editor.window.set",
    "editor.world.pause",
    "editor.world.resume",
    "engine.loading.open",
    "entity.set_parent",
    "frame.idle.check",
    "frame.output.request_image",
    "frame.pause",
    "frame.resume",
    "frame.step",
    "gesture.close",
    "gesture.open",
    "gpu.adapter.reread",
    "gpu.memory.trim",
    "gpu.surface.export",
    "gpu.texture.export",
    "gpu.validate.clear",
    "history.redo",
    "history.restore",
    "history.undo",
    "job.cancel",
    "job.pause",
    "job.resume",
    "journal.clear",
    "module.background.cancel",
    "module.disable",
    "module.enable",
    "play.player.add",
    "present.output.reread",
    "present.output.run",
    "render.helpers.add",
    "render.helpers.clear",
    "render.view.open",
    "render.view.set",
    "render_graph.memory.trim",
    "render_graph.pass.disable",
    "render_graph.pass.enable",
    "render_graph.policy.set",
    "session.export_script",
    "setting.clear",
    "setting.export",
    "setting.import",
    "setting.platform.clear",
    "setting.platform.set",
    "setting.profile.clear",
    "setting.profile.create",
    "setting.profile.remove",
    "setting.profile.set",
    "setting.project.clear",
    "setting.project.set",
    "setting.schema.generate",
    "setting.set",
    "shader.inventory.export",
    "shader.package.load",
    "shader.package.unload",
    "shader.prepare.pause",
    "shader.prepare.resume",
    "shader.prepare.run",
    "shader.trim",
    "shader_build.artifact.export",
    "shader_build.bindings.generate",
    "shader_build.cancel",
    "system.disable",
    "system.enable",
    "system_ui.buttons.set",
    "task.topology.reread",
    "window.create",
    "window.display.reread",
    "window.set",
    "world.random.set",
    "world.track.open",
    "world.types.reload",
];

/// Whether an accord covers the command `decl`, its arguments aside: one of [`COVERED_COMMANDS`],
/// or one that only reads, whatever its arguments.
fn covers(decl: &CommandDecl) -> bool {
    let reads = decl.effect() == Effect::Observe && decl.gate_check.is_none();
    !decl.admin
        && !decl.loses_work()
        && (reads || COVERED_COMMANDS.binary_search(&decl.name).is_ok())
}

/// What tells the client that makes the calls of a source from any other, as its connection says it.
/// Its `Debug` says nothing of the secret, and its `==` takes the same time wherever two differ
/// ([`same_secret`]).
#[derive(Clone)]
pub struct ClientSession {
    /// The secret the client drew when it started, the same on each of its connections: known by
    /// it alone, so that no other client takes its accord. Never shown nor written.
    pub key: Arc<str>,
}

/// Whether the texts `one` and `other` of two secrets are the same, in a time that does not depend on
/// where they differ: every byte is read, whatever the first difference. Their lengths alone are told.
/// The one comparison of the secrets a client sends: the token of a host, the session of a client.
pub fn same_secret(one: &[u8], other: &[u8]) -> bool {
    if one.len() != other.len() {
        return false;
    }
    let differ = one.iter().zip(other).fold(0_u8, |differ, (a, b)| {
        #[cfg(test)]
        crate::probe::count(crate::probe::Probe::SecretByte);
        differ | (a ^ b)
    });
    core::hint::black_box(differ) == 0
}

impl PartialEq for ClientSession {
    fn eq(&self, other: &Self) -> bool {
        same_secret(self.key.as_bytes(), other.key.as_bytes())
    }
}

impl Eq for ClientSession {}

impl ClientSession {
    /// The word that tells its client from another where a text has no place (`Envelope::client`):
    /// never 0, which says no client. Drawn from the secret, never shown.
    fn word(&self) -> u64 {
        let mut hasher = std::hash::DefaultHasher::new();
        self.key.hash(&mut hasher);
        hasher.finish().max(1)
    }
}

/// The word of the client of `source`, 0 when its connection does not say it.
pub(crate) fn client_word(source: &CallSource) -> u64 {
    source.session.as_ref().map_or(0, ClientSession::word)
}

impl core::fmt::Debug for ClientSession {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("ClientSession(…)")
    }
}

/// An accord given to a client.
struct Accord {
    number: u32,
    session: ClientSession,
    client: String,
}

/// What a host that shows the confirmations to a person hears.
struct PersonBell(Box<dyn Fn() + Send + Sync>);

/// Fixed (structure): the host holds no work not saved.
const NO_WORK: u64 = 0;

/// The accords of a registry, and who shows its confirmations to a person.
#[derive(Default)]
pub(crate) struct Accords {
    given: std::sync::Mutex<Vec<Accord>>,
    /// How many there are: the gate reads it alone while there is none.
    count: AtomicU32,
    next: AtomicU32,
    bell: ArcSwapOption<PersonBell>,
    /// Whether a person has a request in front of her, or next ([`Registry::say_request_on_screen`]).
    on_screen: AtomicBool,
    /// The state of the work not saved of the host ([`Registry::say_unsaved_work`]), from 1;
    /// [`NO_WORK`] when there is none.
    unsaved_work: AtomicU64,
}

impl Accords {
    /// Whether the client `session` tells has one.
    fn holds(&self, session: &ClientSession) -> bool {
        self.count.load(Ordering::Acquire) > 0
            && self
                .given
                .locked()
                .iter()
                .any(|accord| accord.session == *session)
    }

    /// Gives one to the client `session` tells, said `client`; the one it has already is kept.
    pub(crate) fn give(&self, session: &ClientSession, client: &str) {
        let mut given = self.given.locked();
        if given.iter().any(|accord| accord.session == *session) {
            return;
        }
        given.push(Accord {
            number: self.next.fetch_add(1, Ordering::Relaxed).wrapping_add(1),
            session: session.clone(),
            client: client.to_owned(),
        });
        self.count
            .store(t3dd_base::saturated_u32(given.len()), Ordering::Release);
    }

    /// Takes back the one of `number`, or every one without a number; how many went.
    pub(crate) fn take_back(&self, number: Option<u32>) -> usize {
        let mut given = self.given.locked();
        let before = given.len();
        given.retain(|accord| number.is_some_and(|number| accord.number != number));
        self.count
            .store(t3dd_base::saturated_u32(given.len()), Ordering::Release);
        before - given.len()
    }

    /// Those given, in their order.
    pub(crate) fn list(&self) -> Vec<AccordEntry> {
        self.given
            .locked()
            .iter()
            .map(|accord| AccordEntry {
                number: accord.number,
                client: accord.client.clone(),
            })
            .collect()
    }
}

/// The scopes of a call under an accord, from `grants`, those of its source: the classes an accord
/// covers granted, those alone that waited for a person; a class refused stays refused, and
/// `admin` never comes with an accord.
fn covered(grants: Grants) -> Grants {
    Effect::ALL
        .iter()
        .fold(Grants::NONE, |under, effect| match grants.admits(*effect) {
            Some(false) => under.grant(*effect),
            Some(true) if COVERED.contains(effect) => under.grant(*effect),
            Some(true) => under.under_confirmation(*effect),
            None => under,
        })
}

/// Whether `text` names a place out of the project: a path from the root of the machine or of the
/// user, one that climbs, one of another root of the storage.
/// Asks once too often, never once too few.
fn leaves_project(text: &str) -> bool {
    let drive = text.as_bytes().get(1) == Some(&b':') && text.as_bytes()[0].is_ascii_alphabetic();
    text.starts_with(['/', '\\', '~'])
        || drive
        || text.split(['/', '\\']).any(|part| part == "..")
        || StoragePath::parse(text).is_some_and(|path| path.root != StorageRoot::Project)
        // The arguments of a step may be given as a text of JSON, the value of a setting too.
        || serde_json::from_str::<Value>(text).is_ok_and(|value| asks_each_time(&value))
}

/// The argument by which a command forgets changes not saved (`editor.app.close`,
/// `editor.document.open`…): what loses the work of a person is never agreed to in advance.
///
/// Fixed (format): the name every command that loses work gives it.
pub const FORGETS_WORK: &str = "discard";

/// The argument by which an export takes the game actions of the other players
/// (`session.export_script`): an accord given on a plain export never covers it.
///
/// Fixed (format): its name.
pub const OTHER_PLAYERS: &str = "other_players";

/// Whether the value `held` of [`FORGETS_WORK`] forgets work, or may: the one reading of it in a call
/// written in JSON, by the gate, the tool and the alert of a host. All but `false` does: the result
/// of another step it cites is known only once that step is played, and a value no command reads
/// (`null`, refused before anything is done) is never said harmless.
pub fn may_forget(held: &Value) -> bool {
    *held != Value::Bool(false)
}

/// Fixed (format): how the names start of the settings that bound what can be undone or given back:
/// one lowered forgets the oldest steps at once, or the copies kept of the files.
const BOUNDS_WHAT_IS_KEPT: [&str; 4] = [
    "editor.history.depth",
    "history.max_",
    "history.total_",
    "persist.backup",
];

/// Whether `text` names a setting that bounds what can be undone or given back.
fn bounds_what_is_kept(text: &str) -> bool {
    BOUNDS_WHAT_IS_KEPT
        .iter()
        .any(|start| text.starts_with(start))
}

/// Fixed (format): the arguments by which a command takes every setting, or those of a prefix.
const EVERY_SETTING: &str = "all";
const SETTINGS_OF: &str = "prefix";

/// Whether the settings of the prefix `held` have one that bounds what can be undone or given back.
fn covers_a_bound(held: &Value) -> bool {
    held.as_str().is_some_and(|prefix| {
        bounds_what_is_kept(prefix)
            || BOUNDS_WHAT_IS_KEPT
                .iter()
                .any(|start| start.starts_with(prefix))
    })
}

/// Whether the argument `name`, given `held`, takes a setting that bounds what can be undone or given
/// back: named by it, among those of a prefix, or every one.
fn takes_a_bound(name: &str, held: &Value) -> bool {
    match name {
        EVERY_SETTING if *held == Value::Bool(true) => true,
        SETTINGS_OF if covers_a_bound(held) => true,
        _ => bounds_what_is_kept(name),
    }
}

/// Whether the arguments `value` take a setting that bounds what can be undone or given back, or may:
/// the result of another step they cite is known only once that step is played.
fn takes_bounds(value: &Value) -> bool {
    match value {
        // The arguments of a step may be given as a text of JSON, the value of a setting too.
        Value::String(text) => {
            bounds_what_is_kept(text)
                || serde_json::from_str::<Value>(text).is_ok_and(|value| takes_bounds(&value))
        }
        Value::Array(items) => items.iter().any(takes_bounds),
        Value::Object(fields) => {
            is_cited(value)
                || fields
                    .iter()
                    .any(|(name, held)| takes_a_bound(name, held) || takes_bounds(held))
        }
        Value::Null | Value::Bool(_) | Value::Number(_) => false,
    }
}

/// Fixed (format): how the names of the commands of the settings start.
const OF_THE_SETTINGS: &str = "setting.";
/// Fixed (structure): those of them that only read the settings they name.
const READ_SETTINGS: [&str; 2] = ["setting.export", "setting.schema.generate"];

/// Whether the call of `command` with `args` may forget steps of undo or copies kept, by the settings
/// that bound them: what the alert of a host says before the person accepts.
pub fn may_forget_steps(command: &str, args: &Value) -> bool {
    command.starts_with(OF_THE_SETTINGS)
        && !READ_SETTINGS.contains(&command)
        && (takes_bounds(args) || poses_a_file(command, args))
}

/// Fixed (format): the argument that names an object of the scene by its handle, the one a step of
/// a batch may cite under an accord: a handle names no place, and forgets nothing.
const OBJECT_ARG: &str = "entity";

/// Whether the arguments `value` ask a person each time, whatever the accord: a text leaves the
/// project ([`leaves_project`]), a setting that bounds what can be undone is named, or work not
/// saved is forgotten ([`FORGETS_WORK`]), the actions of the other players are read
/// ([`OTHER_PLAYERS`]) — or may be: the result of another step a step of a batch
/// cites is known only once it is played.
fn asks_each_time(value: &Value) -> bool {
    match value {
        Value::String(text) => leaves_project(text) || bounds_what_is_kept(text),
        Value::Array(items) => items.iter().any(asks_each_time),
        Value::Object(fields) => {
            is_cited(value)
                || fields.iter().any(|(name, held)| match name.as_str() {
                    FORGETS_WORK => may_forget(held),
                    OTHER_PLAYERS => *held != Value::Bool(false),
                    OBJECT_ARG if is_cited(held) => false,
                    _ => takes_a_bound(name, held) || asks_each_time(held),
                })
        }
        Value::Null | Value::Bool(_) | Value::Number(_) => false,
    }
}

/// Fixed (format): the command that poses the settings of a file, and the argument that names it.
const IMPORT: (&str, &str) = ("setting.import", "path");

/// Whether the call of `command` with `args` poses settings from a file: what it holds is not read
/// here, one that bounds what can be undone may be in it.
fn poses_a_file(command: &str, args: &Value) -> bool {
    let (import, path) = IMPORT;
    let named = |args: &Value| args.get(path).is_some_and(|held| !held.is_null());
    command == import
        && match args {
            // The arguments of a step may be given as a text of JSON.
            Value::String(text) => serde_json::from_str(text).is_ok_and(|read| named(&read)),
            _ => named(args),
        }
}

/// The texts of `args` a person reads before any other when all do not fit in front of her, once
/// each: those that name a place, and the settings that bound what can be undone.
pub fn texts_to_read(args: &Value) -> Vec<String> {
    let mut found = Vec::new();
    read_texts(args, &mut found);
    found
}

/// Adds to `found` those of `value` ([`texts_to_read`]).
fn read_texts(value: &Value, found: &mut Vec<String>) {
    let mut add = |text: &str| {
        let read = text.contains(['/', '\\']) || leaves_project(text) || bounds_what_is_kept(text);
        if read && !found.iter().any(|held| held == text) {
            found.push(text.to_owned());
        }
    };
    match value {
        // The arguments of a step may be given as a text of JSON.
        Value::String(text) => match serde_json::from_str::<Value>(text) {
            Ok(held) if held.is_object() || held.is_array() => read_texts(&held, found),
            _ => add(text),
        },
        Value::Array(items) => items.iter().for_each(|item| read_texts(item, found)),
        Value::Object(fields) => {
            for name in fields.keys() {
                if bounds_what_is_kept(name) {
                    add(name);
                }
            }
            fields.values().for_each(|held| read_texts(held, found));
        }
        Value::Null | Value::Bool(_) | Value::Number(_) => {}
    }
}

/// Whether `value` stands for the result of another step of its batch.
fn is_cited(value: &Value) -> bool {
    value.get(STEP_KEY).is_some()
}

/// Whether `args`, those of a call of `decl`, forget work not saved ([`FORGETS_WORK`]).
fn forgets_work(decl: &CommandDecl, args: &dyn Reflect) -> bool {
    decl.args
        .field_rank(FORGETS_WORK)
        .and_then(|rank| args.field(rank))
        .and_then(t3dd_reflect::value_as::<bool>)
        .is_some_and(|forgets| *forgets)
}

/// The refusal of a call of `command` that forgets work not saved, for a caller refused the class
/// `destroy`.
fn work_kept(command: &str) -> CommandError {
    built(
        codes::PERMISSION_DENIED,
        format!(
            "{command} with `{FORGETS_WORK}` loses work not saved, and this connection is refused the class destroy: save the work first, then call without `{FORGETS_WORK}`"
        ),
    )
}

impl Registry {
    /// Says whether the host holds work not saved, which a call with [`FORGETS_WORK`] would lose:
    /// such a call then waits for a person (`admit_loss`). `work` is a number that differs
    /// for each state of that work, under 2⁵² (JSON says it), `None` when there is none: a call made again over another state
    /// asks her anew. One atomic write: a host says it at each turn.
    pub fn say_unsaved_work(&self, work: Option<u64>) {
        let state = work.map_or(NO_WORK, |state| state.saturating_add(1));
        self.accords.unsaved_work.store(state, Ordering::Release);
    }

    /// Whether the host holds work not saved ([`Self::say_unsaved_work`]).
    pub(crate) fn holds_unsaved_work(&self) -> bool {
        self.unsaved_work().is_some()
    }

    /// The state of the work not saved of the host; `None` when there is none.
    pub(crate) fn unsaved_work(&self) -> Option<u64> {
        let state = self.accords.unsaved_work.load(Ordering::Acquire);
        (state != NO_WORK).then_some(state)
    }

    /// Whether the call of `decl` with `args`, itself or a step of its batch, forgets work not saved.
    fn forgets(&self, decl: &CommandDecl, args: &dyn Reflect) -> Result<bool, CommandError> {
        if decl.name == RUN_BATCH {
            crate::batch::forgets_work(self, args)
        } else {
            Ok(forgets_work(decl, args))
        }
    }

    /// Whether the call of `decl` with `args`, itself or a step of its batch, always loses the work
    /// of a person, as the declaration says ([`CommandDecl::loses_work`]).
    fn loses_work(&self, decl: &CommandDecl, args: &dyn Reflect) -> Result<bool, CommandError> {
        if decl.name == RUN_BATCH {
            crate::batch::loses_work(self, args)
        } else {
            Ok(decl.loses_work())
        }
    }

    /// The state of the work not saved now, for a call of `decl` with `args` that forgets it, the
    /// one of no work included; `None` for a call that forgets none.
    pub(crate) fn work_forgotten(&self, decl: &CommandDecl, args: &dyn Reflect) -> Option<u64> {
        self.forgets(decl, args)
            .is_ok_and(|forgets| forgets)
            .then(|| self.unsaved_work().unwrap_or(NO_WORK))
    }

    /// Whether the call of `decl` with `args` waits for a person because it loses her work: always,
    /// as its declaration says, or what is not saved. The one rule of every command that does, by
    /// every way in: she agrees each time, a caller granted the class `destroy` too (DEC-270,
    /// DEC-274); a caller refused that class is refused. Nothing to lose, nothing asked: one atomic
    /// read.
    pub(crate) fn admit_loss(
        &self,
        decl: &CommandDecl,
        args: &dyn Reflect,
        grants: Grants,
    ) -> Result<bool, CommandError> {
        let always = self.loses_work(decl, args)?;
        if !always && !(self.holds_unsaved_work() && self.forgets(decl, args)?) {
            return Ok(false);
        }
        match grants.admits(Effect::Destroy) {
            Some(_) => Ok(true),
            None if always => Err(built(
                codes::PERMISSION_DENIED,
                format!(
                    "{} loses the work of a person, and this connection is refused the class destroy",
                    decl.name
                ),
            )),
            None => Err(work_kept(decl.name)),
        }
    }

    /// The scopes the call `request` of `source` would be judged by under an accord; `None` for a
    /// call no accord covers, whatever its class.
    pub(crate) fn grants_under_accord(
        &self,
        source: &CallSource,
        decl: &CommandDecl,
        request: &CallRequest<'_>,
    ) -> Option<Grants> {
        source.session.as_ref()?;
        let CallArgs::Json(text) = &request.args else {
            return None;
        };
        let args = if text.trim().is_empty() {
            Value::Null
        } else {
            serde_json::from_str::<Value>(text).ok()?
        };
        let stays = covers(decl)
            && !asks_each_time(&args)
            && !poses_a_file(decl.name, &args)
            && (decl.name != RUN_BATCH || self.covers_steps(&args));
        stays.then(|| covered(source.grants))
    }

    /// Whether an accord covers the command of each step of the batch `args`.
    fn covers_steps(&self, args: &Value) -> bool {
        args["steps"].as_array().is_none_or(|steps| {
            steps.iter().all(|step| {
                step["name"]
                    .as_str()
                    .and_then(|name| self.decl(self.find(name)?))
                    .is_some_and(|decl| covers(decl) && !poses_a_file(decl.name, &step["args"]))
            })
        })
    }

    /// Whether the client of `source` has an accord. One atomic read while none was given.
    pub(crate) fn has_accord(&self, source: &CallSource) -> bool {
        source
            .session
            .as_ref()
            .is_some_and(|session| self.accords.holds(session))
    }

    /// Says that a person is in front of this host and sees the confirmations that wait: `rings`
    /// is called each time one comes, is resolved, or an accord changes, from any thread, never on
    /// a frame. A caller that asked for it then waits for the answer of the person instead of
    /// `needs_confirmation`.
    pub fn show_confirmations(&self, rings: Box<dyn Fn() + Send + Sync>) {
        self.accords.bell.store(Some(Arc::new(PersonBell(rings))));
    }

    /// Takes back every accord given for the session, as its project is left by a host that goes on
    /// with this registry.
    pub fn end_accords(&self) {
        if self.accords.take_back(None) > 0 {
            self.ring_person();
        }
    }

    /// Says that no person sees the confirmations any more.
    pub fn hide_confirmations(&self) {
        self.accords.bell.store(None);
        self.say_request_on_screen(false);
    }

    /// Says whether a person has a request in front of her, or one that comes next once she is done
    /// with what holds her: a host says it each time that changes. A program that waits for her is told, and waits for as long as she may
    /// take; a host that says nothing, being stuck, is waited for as any host is.
    pub fn say_request_on_screen(&self, shown: bool) {
        let before = self.accords.on_screen.swap(shown, Ordering::AcqRel);
        if shown && !before {
            self.wake();
        }
    }

    /// Whether a person has a request in front of her, or next ([`Self::say_request_on_screen`]).
    pub fn request_on_screen(&self) -> bool {
        self.accords.on_screen.load(Ordering::Acquire)
    }

    /// How long a call waits for a person at most (`confirmation.ttl_ms`); `None` when no person
    /// sees the confirmations of this host ([`Registry::show_confirmations`]).
    pub fn person_wait(&self) -> Option<core::time::Duration> {
        self.accords
            .bell
            .load()
            .is_some()
            .then(|| core::time::Duration::from_millis(u64::from(self.confirmation_ttl_ms())))
    }

    /// Rings the bell of the person.
    pub(crate) fn ring_person(&self) {
        if let Some(bell) = self.accords.bell.load().as_ref() {
            (bell.0)();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A place out of the project, however written, is seen; a name, a sentence and a path of the
    /// project are not. Faults this test is made to see: a path in a step or in a value given as a
    /// text, a root of the storage other than the project, a path that climbs, work forgotten by a value a step
    /// cites, the arguments of a step cited whole, a setting that shortens the undo.
    #[test]
    fn a_place_out_of_the_project_is_seen() {
        for out in [
            r#"{"path": "/tmp/a"}"#,
            r#"{"path": "~/a"}"#,
            r#"{"path": "a/../../b"}"#,
            r#"{"path": "user:a"}"#,
            r#"{"path": "C:\\a"}"#,
            r#"{"steps": [{"name": "x.y", "args": "{\"path\": \"/tmp/a\"}"}]}"#,
            r#"{"steps": [{"name": "x.y", "args": {"path": {"$step": 0, "pointer": "/a"}}}]}"#,
            r#"{"steps": [{"name": "x.y", "args": {"$step": 0}}]}"#,
            r#"{"value": "\"/tmp/a\""}"#,
            r#"{"name": "editor.history.depth", "value": "1"}"#,
            r#"{"values": {"history.max_steps": 1}}"#,
            r#"{"prefix": "history."}"#,
            r#"{"prefix": "editor"}"#,
            r#"{"all": true}"#,
        ] {
            let args = serde_json::from_str::<Value>(out).unwrap_or_default();
            assert!(asks_each_time(&args), "{out}");
        }
        let kept = r#"{"name": "Table: a/b", "path": "project:scenes/a", "at": [1, true, null]}"#;
        let args = serde_json::from_str::<Value>(kept).unwrap_or_default();
        assert!(args.is_object() && !asks_each_time(&args));
        let undone = serde_json::json!({"steps": [{"name": "history.undo", "args": {}}]});
        assert!(!asks_each_time(&undone), "a command, no setting");
        let some = serde_json::json!({"prefix": "render.", "all": false});
        assert!(!asks_each_time(&some), "settings that bound nothing kept");
        let cited = serde_json::json!({"$step": 0, "pointer": "/entity"});
        let object = serde_json::json!({"steps": [{"args": {"entity": cited}}]});
        assert!(!asks_each_time(&object), "the object a step before made");
        for (forgets, asked) in [(true.into(), true), (false.into(), false), (cited, true)] {
            let args = serde_json::json!({"steps": [{"args": {"discard": forgets}}]});
            assert_eq!(asks_each_time(&args), asked, "{args}");
        }
    }

    /// Two sessions are compared to the last byte wherever they differ, so that the time taken tells
    /// nothing of the secret. Fault this test is made to see: the comparison of texts, which stops at
    /// the first difference.
    #[test]
    fn a_session_is_compared_to_its_last_byte() {
        let session = |key: &str| ClientSession { key: key.into() };
        let known = session("0123456789abcdef");
        let accords = Accords::default();
        accords.give(&known, "one");
        for (given, same) in [
            ("0123456789abcdef", true),
            ("x123456789abcdef", false),
            ("0123456789abcdex", false),
        ] {
            let given = session(given);
            let read = |compared: &dyn Fn() -> bool| {
                let before = crate::probe::counted(crate::probe::Probe::SecretByte);
                assert_eq!(compared(), same);
                crate::probe::counted(crate::probe::Probe::SecretByte) - before
            };
            assert_eq!(read(&|| known == given), 16, "{same}");
            assert_eq!(read(&|| accords.holds(&given)), 16, "{same}");
        }
        assert!(known != session("0123456789abcde"));
    }

    /// The settings of a file, which nobody reads here, are asked each time; those given in the
    /// call are read. Faults this test is made to see: a file posed under an accord, in a step whose
    /// arguments are a text too; the files of settings read again among the commands covered.
    #[test]
    fn the_settings_of_a_file_are_asked_each_time() {
        let file = serde_json::json!({"path": "project:a.json"});
        assert!(poses_a_file("setting.import", &file));
        assert!(poses_a_file(
            "setting.import",
            &Value::String(file.to_string())
        ));
        let given = serde_json::json!({"path": null, "values": []});
        assert!(!poses_a_file("setting.import", &given));
        assert!(!poses_a_file("setting.export", &file));
    }

    /// A call that may lower what is kept is told apart, however it takes the setting. Fault this test
    /// is made to see: one of the ways left out, the person never told.
    #[test]
    fn a_call_that_may_forget_steps_is_seen() {
        for (command, args, forgets) in [
            (
                "setting.set",
                r#"{"name": "editor.history.depth", "value": 1}"#,
                true,
            ),
            (
                "setting.set",
                r#"{"name": "render.scale", "value": 1}"#,
                false,
            ),
            ("setting.clear", r#"{"all": true}"#, true),
            ("setting.clear", r#"{"all": false}"#, false),
            ("setting.clear", r#"{"prefix": "editor."}"#, true),
            (
                "setting.import",
                r#"{"values": {"history.max_steps": 1}}"#,
                true,
            ),
            ("setting.import", r#"{"path": "project:a.json"}"#, true),
            (
                "setting.import",
                r#""{\"values\": {\"persist.backup.count\": 1}}""#,
                true,
            ),
            ("setting.set", r#"{"name": {"$step": 0}, "value": 1}"#, true),
            ("setting.export", r#"{"all": true}"#, false),
            (
                "editor.entity.create",
                r#"{"name": "editor.history.depth"}"#,
                false,
            ),
        ] {
            let read = serde_json::from_str(args).unwrap_or(Value::Null);
            assert_eq!(
                may_forget_steps(command, &read),
                forgets,
                "{command} {args}"
            );
        }
    }

    /// What would lose steps of undo by a way the arguments do not show, or what nothing undoes, is
    /// asked each time. Fault this test is made to see: one of them written in the list again.
    #[test]
    fn what_the_arguments_do_not_show_is_never_covered() {
        let asked = [
            // A fact lowered (the memory allowed) lowers the bytes of undo kept, derived from it.
            "setting.fact.clear",
            "setting.fact.simulate",
            // A file of settings nobody reads here is applied, written or put back.
            "backup.restore",
            "setting.file.merge",
            "setting.file.migrate",
            "setting.file.reload",
            "setting.platform.create",
            "setting.platform.match.clear",
            "setting.platform.match.set",
            "setting.platform.order.set",
            "setting.platform.remove",
            // Neither undone, kept nor made again.
            "editor.collection.create",
            "task.counter.clear",
            // Played with the rights of the person in front of the editor.
            "editor.window.part.run",
            // An export then gives the actions of that player.
            "play.binding.set",
        ];
        for name in asked {
            assert!(COVERED_COMMANDS.binary_search(&name).is_err(), "{name}");
        }
    }

    /// The places and the settings that bound what can be undone are read first, wherever they are.
    /// Faults this test is made to see: a step whose arguments are a text; the name of a field.
    #[test]
    fn the_texts_to_read_first_are_found() {
        let text = r#"{"path": "scenes/a.t3d", "to": "scenes/a.t3d"}"#;
        let args = serde_json::json!({"steps": [
            {"name": "a.b", "args": text},
            {"name": "a.b", "args": {"values": {"history.max_steps": 1}, "name": "Table"}},
        ]});
        assert_eq!(texts_to_read(&args), ["scenes/a.t3d", "history.max_steps"]);
    }

    /// The list is sorted, as its search reads it. Fault this test is made to see: a name written
    /// out of its place, never found.
    #[test]
    fn the_commands_covered_are_sorted() {
        assert!(COVERED_COMMANDS.is_sorted());
    }

    /// An accord grants what waited for a person among its three classes, nothing else.
    #[test]
    fn an_accord_grants_its_three_classes_alone() {
        let grants = Grants::NONE
            .grant(Effect::Observe)
            .under_confirmation(Effect::Control)
            .under_confirmation(Effect::Persist)
            .under_confirmation(Effect::Destroy)
            .under_confirmation(Effect::External)
            .grant_admin();
        let given = covered(grants);
        assert!(given.grants(Effect::Control) && given.grants(Effect::Persist));
        assert_eq!(given.admits(Effect::Edit), None, "refused, still refused");
        assert_eq!(given.admits(Effect::Destroy), Some(true));
        assert_eq!(given.admits(Effect::External), Some(true));
        assert!(!given.admin() && !given.approve());
    }
}
