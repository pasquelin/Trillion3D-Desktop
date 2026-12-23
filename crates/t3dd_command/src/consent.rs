//! The accord a person gives a program for the session (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/006-commandes-securite.md §3.9.2, « Choix du mainteneur » of 2026-12-23): the calls of the classes
//! `control`, `edit` and `persist`, in the project, no longer wait for a person, for one client
//! alone, until it is taken back or the host stops. Kept in memory: no setting nor file holds it.
//!
//! It never covers a class `destroy` or `external`, what asks the scope `admin` (a write of a
//! setting marked `admin` included), a tool newer than what the client saw, a command of
//! [`ASKED_EACH_TIME`], a call that names a place out of the project, nor one that forgets work not
//! saved. Only a source that holds the scope `approve` gives it or takes it back.

use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use arc_swap::ArcSwapOption;
use serde_json::Value;
use t3dd_base::sync::MutexThroughPoison as _;

use crate::commands::AccordEntry;
use crate::decl::{CommandDecl, Effect};
use crate::endpoint::{CallSource, Grants};
use crate::gate::{CallArgs, CallRequest};
use crate::persist::{StoragePath, StorageRoot};
use crate::registry::Registry;

/// Fixed (structure): the classes an accord covers, the choice of the maintainer.
const COVERED: [Effect; 3] = [Effect::Control, Effect::Edit, Effect::Persist];

/// Fixed (structure): the commands no accord covers though their class is, by their name, or by the
/// start of their names (up to a dot): the replay of a script, whose lines are not read here; what
/// writes out of the project (the files of the person, those of all her projects, another project
/// opened); what replaces or forgets for good (another scene saved over, the steps of undo).
const ASKED_EACH_TIME: [&str; 12] = [
    "script.run",
    "setting.user.",
    "setting.all_projects.",
    // Its file is that of the person when the call names none.
    "setting.save",
    "shader_build.key.create",
    // It ends the writings a stop cut, of any folder.
    "persist.pending.resume",
    "editor.project.open",
    "editor.recent_project.remove",
    "editor.shortcut.",
    "editor.scene.save_as",
    "history.clear",
    // It may forget what was not saved (its own word for it is `discard_unsaved`).
    "engine.stop",
];

/// Whether `name` is one of [`ASKED_EACH_TIME`].
fn asked_each_time(name: &str) -> bool {
    ASKED_EACH_TIME.iter().any(|asked| {
        if asked.ends_with('.') {
            name.starts_with(asked)
        } else {
            name == *asked
        }
    })
}

/// What tells the client that makes the calls of a source from any other, as its connection says it.
/// Its `Debug` says nothing of the secret.
#[derive(Clone, PartialEq, Eq)]
pub struct ClientSession {
    /// The secret the client drew when it started, the same on each of its connections: known by
    /// it alone, so that no other client takes its accord. Never shown nor written.
    pub key: Arc<str>,
}

impl core::fmt::Debug for ClientSession {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("ClientSession(…)")
    }
}

/// An accord given to a client.
struct Accord {
    number: u32,
    key: Arc<str>,
    client: String,
}

/// What a host that shows the confirmations to a person hears.
struct PersonBell(Box<dyn Fn() + Send + Sync>);

/// The accords of a registry, and who shows its confirmations to a person.
#[derive(Default)]
pub(crate) struct Accords {
    given: std::sync::Mutex<Vec<Accord>>,
    /// How many there are: the gate reads it alone while there is none.
    count: AtomicU32,
    next: AtomicU32,
    bell: ArcSwapOption<PersonBell>,
}

impl Accords {
    /// Whether the client of `key` has one.
    fn holds(&self, key: &str) -> bool {
        self.count.load(Ordering::Acquire) > 0
            && self.given.locked().iter().any(|accord| *accord.key == *key)
    }

    /// Gives one to the client of `key`, said `client`; the one it has already is kept.
    pub(crate) fn give(&self, key: &Arc<str>, client: &str) {
        let mut given = self.given.locked();
        if given.iter().any(|accord| accord.key == *key) {
            return;
        }
        given.push(Accord {
            number: self.next.fetch_add(1, Ordering::Relaxed).wrapping_add(1),
            key: Arc::clone(key),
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

/// Whether `text` names a place out of the project, or a command that writes there: a path from
/// the root of the machine or of the user, one that climbs, one of another root of the storage.
/// Asks once too often, never once too few.
fn leaves_project(text: &str) -> bool {
    let drive = text.as_bytes().get(1) == Some(&b':') && text.as_bytes()[0].is_ascii_alphabetic();
    text.starts_with(['/', '\\', '~'])
        || drive
        || text.split(['/', '\\']).any(|part| part == "..")
        // The command a call by name or a step of a batch holds.
        || asked_each_time(text)
        || StoragePath::parse(text).is_some_and(|path| path.root != StorageRoot::Project)
        // The arguments of a step may be given as a text of JSON.
        || serde_json::from_str::<Value>(text)
            .is_ok_and(|value| !value.is_string() && asks_each_time(&value))
}

/// The argument by which a command forgets changes not saved (`editor.app.close`,
/// `editor.document.open`…): what loses the work of a person is never agreed to in advance.
///
/// Fixed (format): the name every command that loses work gives it.
pub const FORGETS_WORK: &str = "discard";

/// Whether the arguments `value` ask a person each time, whatever the accord: a text leaves the
/// project ([`leaves_project`]), or work not saved is forgotten ([`FORGETS_WORK`]) — or may be: a
/// step of a batch may cite there the result of another, known only once it is played.
fn asks_each_time(value: &Value) -> bool {
    match value {
        Value::String(text) => leaves_project(text),
        Value::Array(items) => items.iter().any(asks_each_time),
        Value::Object(fields) => {
            fields
                .get(FORGETS_WORK)
                .is_some_and(|forgets| *forgets != Value::Bool(false))
                || fields.values().any(asks_each_time)
        }
        Value::Null | Value::Bool(_) | Value::Number(_) => false,
    }
}

impl Registry {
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
        let stays = !decl.admin
            && !asked_each_time(decl.name)
            && (text.trim().is_empty()
                || serde_json::from_str::<Value>(text).is_ok_and(|args| !asks_each_time(&args)));
        stays.then(|| covered(source.grants))
    }

    /// Whether the client of `source` has an accord. One atomic read while none was given.
    pub(crate) fn has_accord(&self, source: &CallSource) -> bool {
        source
            .session
            .as_ref()
            .is_some_and(|session| self.accords.holds(&session.key))
    }

    /// Says that a person is in front of this host and sees the confirmations that wait: `rings`
    /// is called each time one comes, is resolved, or an accord changes, from any thread, never on
    /// a frame. A caller that asked for it then waits for the answer of the person instead of
    /// `needs_confirmation`.
    pub fn show_confirmations(&self, rings: Box<dyn Fn() + Send + Sync>) {
        self.accords.bell.store(Some(Arc::new(PersonBell(rings))));
    }

    /// Says that no person sees the confirmations any more.
    pub fn hide_confirmations(&self) {
        self.accords.bell.store(None);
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
    /// project are not. Faults this test is made to see: a path in a step given as a text, a root
    /// of the storage other than the project, a path that climbs, a command that writes out of the
    /// project held by another, work forgotten by a value a step cites.
    #[test]
    fn a_place_out_of_the_project_is_seen() {
        for out in [
            r#"{"path": "/tmp/a"}"#,
            r#"{"path": "~/a"}"#,
            r#"{"path": "a/../../b"}"#,
            r#"{"path": "user:a"}"#,
            r#"{"path": "C:\\a"}"#,
            r#"{"steps": [{"name": "x.y", "args": "{\"path\": \"/tmp/a\"}"}]}"#,
            r#"{"name": "setting.user.set", "args": {}}"#,
            r#"{"name": "setting.save", "args": {"all": true}}"#,
            r#"{"steps": [{"name": "editor.scene.save_as", "args": {"path": "a"}}]}"#,
        ] {
            let args = serde_json::from_str::<Value>(out).unwrap_or_default();
            assert!(asks_each_time(&args), "{out}");
        }
        let kept = r#"{"name": "Table: a/b", "path": "project:scenes/a", "at": [1, true, null]}"#;
        let args = serde_json::from_str::<Value>(kept).unwrap_or_default();
        assert!(args.is_object() && !asks_each_time(&args));
        let cited = serde_json::json!({"$step": 0, "pointer": "/chosen"});
        for (forgets, asked) in [(true.into(), true), (false.into(), false), (cited, true)] {
            let args = serde_json::json!({"steps": [{"args": {"discard": forgets}}]});
            assert_eq!(asks_each_time(&args), asked, "{args}");
        }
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
