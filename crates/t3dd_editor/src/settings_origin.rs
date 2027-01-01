//! What a line of the window of settings says of where its value comes from and of what holds it
//! (docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/002-editeur-reglages-architecture.md §3.5, lot L3): the mark of its level, its whole provenance in
//! the bubble of that mark, a value that waits for a reload with both values and its target, a value
//! a limit of the device brought within it, a module off, a setting the build fixes and why, the
//! lock of a setting only an administrator decides of, and the unit of its value in the words of the
//! language.
//!
//! - **What a line declares** ([`Declared`]) is read once, at the opening, from its schema
//!   (`x-t3dd-unit`, `x-t3dd-admin`, `x-t3dd-takes-effect`, `x-t3dd-module`) and from the
//!   declaration of its set the editor links (its title, its form of display: demand B is not in
//!   the schema yet, as the categories, `engine_settings::own_category`).
//! - **What the host says of it now** ([`Live`]) is read from the states the window already reads
//!   (`setting.list`, `setting.get`, the answers of its writes) and from `setting.pending.list` at
//!   the opening and at `setting.pending.changed`: nothing more is asked at rest. Its whole
//!   provenance ([`Origin`]) is asked once when the pointer rests on its mark
//!   (`setting.source.list`), kept until its value or its origin moves.
//! - **What it says** is the window's own note first (a write masked, refused, a file changed on
//!   the disk: they are born of a gesture), else the state of the value ([`StateNote`]): a reload
//!   awaited, a module off, a limit. Words of the host (a value, a position, a file) are shown as
//!   text, never played (T-PIL-5).

use std::borrow::Cow;

use t3dd_reflect::EditorDisplay;
use t3dd_settings::SettingValue;
use t3dd_settings::commands::forms::{PendingRow, ProvenanceOut, SettingRow, SettingState};

use crate::engine_settings::Given;
use crate::labels::{Label, Language};
use crate::settings_target::Level;

/// Fixed (structure): the values a limit writes, its least and its greatest (an end left empty
/// when the limit has none).
const LIMIT_ENDS: usize = 2;

/// When a new value of a setting takes effect, as its declaration says it
/// (`x-t3dd-takes-effect`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) enum Effect {
    /// At the next step of the host.
    #[default]
    Now,
    /// Once its target reloads.
    Reload(Reload),
    /// Fixed by the build, with the reason its declaration gives.
    Build(Box<str>),
}

/// What reloads for a value to take effect.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Reload {
    /// Its module: the window offers to reload it.
    Module,
    /// The host: the next launch of the editor.
    Host,
    /// The scene.
    Scene,
    /// A resource, by its name.
    Resource(Box<str>),
}

impl Effect {
    /// The effect `effect` of a schema says: `"next_boundary"`, `{"reload": …, "reason": …}`,
    /// `{"build": reason}`.
    pub(crate) fn of(effect: Option<&serde_json::Value>) -> Self {
        let Some(effect) = effect else {
            return Self::Now;
        };
        if let Some(reason) = effect.get("build") {
            return Self::Build(Box::from(reason.as_str().unwrap_or_default()));
        }
        let reload = match effect.get("reload").and_then(serde_json::Value::as_str) {
            Some("module") => Reload::Module,
            Some("host") => Reload::Host,
            Some("scene") => Reload::Scene,
            Some(other) => Reload::Resource(Box::from(
                other
                    .strip_prefix("resource(")
                    .and_then(|name| name.strip_suffix(')'))
                    .unwrap_or(other),
            )),
            None => return Self::Now,
        };
        Self::Reload(reload)
    }
}

/// What a line of the engine declares beyond its kind and its bounds, read once at the opening.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Declared {
    /// Its short title, in the English of its declaration (its words in the language of the
    /// editor wait for the demand G); none when it declares none: the line shows its name.
    pub(crate) title: Option<&'static str>,
    /// The form its declaration asks it shown in.
    pub(crate) display: Option<EditorDisplay>,
    /// The text of its unit in the schema (`ms`, `count(rows)`), empty without one.
    pub(crate) unit: Box<str>,
    /// Whether only an administrator decides of it (`admin`): what an agent may do, where the
    /// files come from.
    pub(crate) admin: bool,
    /// When a new value takes effect.
    pub(crate) effect: Effect,
    /// The module that declares it.
    pub(crate) module: Box<str>,
}

/// A value that waits for its target to reload: the one that runs, the one that waits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Waiting {
    pub(crate) running: Box<str>,
    pub(crate) waiting: Box<str>,
}

/// The limit of the device on a value, least and greatest (either may be empty), and the value
/// taken when it brought the value within it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Limit {
    pub(crate) least: Box<str>,
    pub(crate) most: Box<str>,
    pub(crate) clamped: Option<Box<str>>,
}

/// One position that gives a value, as the provenance says it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Candidate {
    /// What gives it, as the host says it.
    pub(crate) position: Box<str>,
    /// Its value.
    pub(crate) value: Box<str>,
    /// Where it was posed: a line of a file, a call, an argument.
    pub(crate) origin: Box<str>,
    /// Whether a stronger position wins over it.
    pub(crate) masked: bool,
}

impl Candidate {
    /// The candidate the host gives.
    fn of(row: &t3dd_settings::commands::forms::CandidateRow) -> Self {
        Self {
            position: Box::from(row.position.as_str()),
            value: Box::from(row.value.as_str()),
            origin: Box::from(row.origin.as_str()),
            masked: row.masked,
        }
    }
}

/// The whole provenance of a value (`setting.source.list`): every position that has a value,
/// from the strongest, what would come back, what the rule of its default reads, the setting that
/// acts in its place.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Origin {
    pub(crate) candidates: Box<[Candidate]>,
    pub(crate) would_return: Option<Candidate>,
    pub(crate) reads: Box<[Box<str>]>,
    pub(crate) outweighed_by: Option<Box<str>>,
}

impl Origin {
    /// The provenance of the common value `row` gives.
    pub(crate) fn of(row: &ProvenanceOut) -> Self {
        Self {
            candidates: row.candidates.iter().map(Candidate::of).collect(),
            would_return: row.would_return.as_ref().map(Candidate::of),
            reads: row
                .state
                .derived_reads
                .iter()
                .map(|read| Box::from(read.as_str()))
                .collect(),
            outweighed_by: row.state.outweighed_by.as_deref().map(Box::from),
        }
    }
}

/// What the host says of a line now beyond its value, read from what the window reads anyway.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Live {
    /// Whether its module is on.
    pub(crate) module_on: bool,
    /// The value that waits for a reload, and the one that runs.
    pub(crate) waiting: Option<Waiting>,
    /// The limit of the device on it.
    pub(crate) limit: Option<Limit>,
    /// The last number the window wrote of it: what a limit brought within it was.
    pub(crate) asked: Option<SettingValue>,
    /// Its whole provenance, once asked; gone when its value moves ([`Self::set_origin`],
    /// [`Self::forget_origin`]).
    origin: Option<Origin>,
    /// Whether its provenance is asked and not answered yet.
    origin_asked: bool,
    /// How many times its provenance or its limit changed.
    origin_count: u32,
    /// What its line says of the state of its value, made again only when that state moves.
    pub(crate) note: Option<StateNote>,
    /// Whether its module may be reloaded, as the description of that module says once read: the
    /// one source the note of a reload awaited reads ([`StateNote::of`]).
    module_reloadable: bool,
    /// The reading of `setting.pending.list` that last named its value: a line that waited and
    /// that a newer reading does not name waits no more ([`Self::take_pending`]).
    pending_read: u64,
}

impl Default for Live {
    fn default() -> Self {
        Self {
            module_on: true,
            waiting: None,
            limit: None,
            asked: None,
            origin: None,
            origin_asked: false,
            origin_count: 0,
            note: None,
            module_reloadable: false,
            pending_read: 0,
        }
    }
}

impl Live {
    /// Takes what `state` says beyond the value of a line of `declared`: its module, a value that
    /// waits for a reload, the limit of the device. Whether that moved; nothing allocated when it
    /// did not.
    pub(crate) fn take_state(&mut self, state: &SettingState, declared: &Declared) -> bool {
        let mut moved = self.set_module_on(state.module_on);
        moved |= self.set_waiting(
            state
                .running
                .as_deref()
                .map(|running| (running, state.value.as_str())),
        );
        let [least, most] = t3dd_settings::commands::limit_bounds(&state.limit);
        let clamped = state.clamped.then_some(state.value.as_str());
        let same_limit = match &self.limit {
            None => least.is_empty() && most.is_empty(),
            Some(limit) => {
                *limit.least == *least
                    && *limit.most == *most
                    && limit.clamped.as_deref() == clamped
            }
        };
        if !same_limit {
            self.limit = (!least.is_empty() || !most.is_empty()).then(|| Limit {
                least: Box::from(least),
                most: Box::from(most),
                clamped: clamped.map(Box::from),
            });
            // The bubble of its provenance says the limit too: composed again.
            self.origin_count = self.origin_count.wrapping_add(1);
            moved = true;
        }
        // What moved is told, the note made again with it: a limit changed alone moves the
        // bubble, not the note.
        if moved {
            self.settle(declared);
        }
        moved
    }

    /// Takes what a row of `setting.list` says beyond the value of a line of `declared`: its
    /// module, and whether a value waits. Whether that moved, and whether a value waits that the
    /// line does not know yet (read by `setting.pending.list`).
    pub(crate) fn take_row(&mut self, row: &SettingRow, declared: &Declared) -> (bool, bool) {
        let mut moved = self.set_module_on(row.module_on);
        if !row.pending {
            moved |= self.set_waiting(None);
        }
        let unknown = row.pending && self.waiting.is_none();
        (moved && self.settle(declared), unknown)
    }

    /// Takes the row of `setting.pending.list` of the value of a line of `declared`, or none when
    /// no value of it waits any more. Whether it moved.
    fn take_pending(&mut self, row: Option<&PendingRow>, declared: &Declared) -> bool {
        self.set_waiting(row.map(|row| (row.running.as_str(), row.waiting.as_str())))
            && self.settle(declared)
    }

    /// Takes the row of the reading `read` of `setting.pending.list` that names its value: a line
    /// named is marked by that reading. Whether it moved.
    pub(crate) fn take_pending_of(
        &mut self,
        (row, read): (&PendingRow, u64),
        declared: &Declared,
    ) -> bool {
        self.pending_read = read;
        self.take_pending(Some(row), declared)
    }

    /// After the reading `read` of `setting.pending.list`: a value that waited and that it did
    /// not name waits no more. Whether it moved; nothing to do for a line that did not wait.
    pub(crate) fn pending_read(&mut self, read: u64, declared: &Declared) -> bool {
        self.waiting.is_some() && self.pending_read != read && self.take_pending(None, declared)
    }

    /// Its provenance, once read.
    pub(crate) fn origin(&self) -> Option<&Origin> {
        self.origin.as_ref()
    }

    /// Whether its provenance is to be asked: neither read for its value nor asked already (one
    /// question in flight, until its answer or until the value moves). Marks it asked.
    pub(crate) fn ask_origin(&mut self) -> bool {
        let ask = self.origin.is_none() && !self.origin_asked;
        self.origin_asked |= ask;
        ask
    }

    /// The question of its provenance answered, a provenance or a refusal: it may be asked again.
    pub(crate) fn origin_answered(&mut self) {
        self.origin_asked = false;
    }

    /// Its provenance came: `origin`. Whether it is another than the one it held, and then its
    /// count of provenances moves (what a bubble composed from it reads, [`Self::origin_count`]).
    pub(crate) fn set_origin(&mut self, origin: Origin) -> bool {
        self.origin_asked = false;
        if self.origin.as_ref() == Some(&origin) {
            return false;
        }
        self.origin = Some(origin);
        self.origin_count = self.origin_count.wrapping_add(1);
        true
    }

    /// Its value moved: its provenance, read for the value before, goes, and is to be asked
    /// again. Whether it held one.
    pub(crate) fn forget_origin(&mut self) -> bool {
        self.origin_asked = false;
        let held = self.origin.take().is_some();
        if held {
            self.origin_count = self.origin_count.wrapping_add(1);
        }
        held
    }

    /// How many times its provenance or its limit changed: a bubble composed for one count is not
    /// composed again for it.
    pub(crate) fn origin_count(&self) -> u32 {
        self.origin_count
    }

    /// Its module may be reloaded, or not, as its description says: what its note of a reload
    /// awaited offers made again. Whether that note moved.
    pub(crate) fn set_module_reloadable(&mut self, reloadable: bool, declared: &Declared) -> bool {
        if self.module_reloadable == reloadable {
            return false;
        }
        self.module_reloadable = reloadable;
        self.settle(declared)
    }

    /// The last number the window wrote of it becomes `asked`: what its note says of a value a
    /// limit brought within it made again. Whether that note moved.
    pub(crate) fn set_asked(&mut self, asked: Option<SettingValue>, declared: &Declared) -> bool {
        if self.asked == asked {
            return false;
        }
        self.asked = asked;
        self.settle(declared)
    }

    /// Its module is on when `on`: whether that moved.
    fn set_module_on(&mut self, on: bool) -> bool {
        let moved = self.module_on != on;
        self.module_on = on;
        moved
    }

    /// The value that waits for a reload becomes `pair` (the one that runs, the one that waits):
    /// whether that moved; nothing allocated when it did not.
    fn set_waiting(&mut self, pair: Option<(&str, &str)>) -> bool {
        let same = match (&self.waiting, pair) {
            (None, None) => true,
            (Some(now), Some((running, waiting))) => {
                *now.running == *running && *now.waiting == *waiting
            }
            _ => false,
        };
        if !same {
            self.waiting = pair.map(|(running, waiting)| Waiting {
                running: Box::from(running),
                waiting: Box::from(waiting),
            });
        }
        !same
    }

    /// Makes again what the line of `declared` says of the state of its value, the state having
    /// moved: whether it says something else.
    pub(crate) fn settle(&mut self, declared: &Declared) -> bool {
        let note = StateNote::of(declared, self);
        if note == self.note {
            return false;
        }
        self.note = note;
        true
    }
}

/// What a line says of the state of its value, under its sentence, when the window has no note of
/// its own for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum StateNote {
    /// A value waits for a reload: the one that runs, the one that waits, what reloads, the
    /// module that declares it, and whether that module may be reloaded (its description read:
    /// the button « Reload the module » only then).
    Waiting {
        running: Box<str>,
        waiting: Box<str>,
        reload: Reload,
        module: Box<str>,
        reloadable: bool,
    },
    /// Its module is off: its value takes effect once the module is on.
    ModuleOff(Box<str>),
    /// A limit of the device brought the value within it: the value the window asked, if it
    /// wrote one, the value taken, the limit.
    Clamped {
        asked: Option<Box<str>>,
        taken: Box<str>,
        least: Box<str>,
        most: Box<str>,
    },
}

/// What the button of a note of the state of a value does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum StateAct {
    /// Reloads the module of the setting with those that require it (`module.disable`, then
    /// `module.enable` of each).
    ReloadModule,
    /// Turns the module of the setting on (`module.enable`).
    TurnOn,
}

impl StateNote {
    /// What a line of `declared` whose host says `live` says of the state of its value, if
    /// anything: a reload awaited first, then a module off, then a limit.
    pub(crate) fn of(declared: &Declared, live: &Live) -> Option<Self> {
        if let (Some(waiting), Effect::Reload(reload)) = (&live.waiting, &declared.effect) {
            return Some(Self::Waiting {
                running: waiting.running.clone(),
                waiting: waiting.waiting.clone(),
                reload: reload.clone(),
                module: declared.module.clone(),
                // Told by the description of its module, once read ([`Live::module_reloadable`]).
                reloadable: matches!(reload, Reload::Module) && live.module_reloadable,
            });
        }
        if !live.module_on {
            return Some(Self::ModuleOff(declared.module.clone()));
        }
        let limit = live.limit.as_ref()?;
        let taken = limit.clamped.as_ref()?;
        // A scalar, in the canonical words the host writes the value taken in.
        let asked = live
            .asked
            .as_ref()
            .map(|asked| Box::from(asked.to_string()));
        Some(Self::Clamped {
            asked,
            taken: taken.clone(),
            least: limit.least.clone(),
            most: limit.most.clone(),
        })
    }

    /// Its words in `language`, those of its button (none when empty), and what that button does.
    pub(crate) fn said(&self, language: Language) -> (String, &'static str, Option<StateAct>) {
        let mut words = String::new();
        let sign = crate::labels::decimal_sign();
        // A value of the host, written as the window writes it: a number in its shortest form, its
        // decimal sign the regional one; a switch by the words of its state.
        let read = |value: &str| said_value(value, sign, language);
        let fill = |out: &mut String, label: Label, values: &[&str]| {
            crate::labels::fill(out, label.text(language), values);
        };
        let act = match self {
            Self::Waiting {
                running,
                waiting,
                reload,
                module,
                reloadable,
            } => {
                let (running, waiting) = (read(running), read(waiting));
                let (label, act, last) = match reload {
                    Reload::Module => (
                        Label::NoteWaitsModule,
                        reloadable.then_some(StateAct::ReloadModule),
                        Some(&**module),
                    ),
                    Reload::Host => (Label::NoteWaitsHost, None, None),
                    Reload::Scene => (Label::NoteWaitsScene, None, None),
                    Reload::Resource(name) => (Label::NoteWaitsResource, None, Some(&**name)),
                };
                fill(&mut words, label, &[&running, &waiting, last.unwrap_or("")]);
                act
            }
            Self::ModuleOff(module) => {
                fill(&mut words, Label::NoteModuleOff, &[module]);
                Some(StateAct::TurnOn)
            }
            Self::Clamped {
                asked,
                taken,
                least,
                most,
            } => {
                let limit = limit_words(least, most, language);
                let taken = read(taken);
                match asked {
                    Some(asked) => fill(
                        &mut words,
                        Label::NoteClampedAsked,
                        &[&read(asked), &taken, &limit],
                    ),
                    None => fill(&mut words, Label::NoteClamped, &[&taken, &limit]),
                }
                None
            }
        };
        let action = match act {
            Some(StateAct::ReloadModule) => Label::ActionReloadModule.text(language),
            Some(StateAct::TurnOn) => Label::ActionTurnOn.text(language),
            None => "",
        };
        (words, action, act)
    }
}

/// A limit, least and greatest, in `language`: « 1 to 16 », « at least 1 », « at most 16 ».
fn limit_words(least: &str, most: &str, language: Language) -> String {
    let sign = crate::labels::decimal_sign();
    let (least, most) = (readable(least, sign), readable(most, sign));
    let (least, most) = (least.as_ref(), most.as_ref());
    let mut words = String::new();
    let (label, values): (Label, [&str; LIMIT_ENDS]) = match (least.is_empty(), most.is_empty()) {
        (false, false) => (Label::LimitBetween, [least, most]),
        (false, true) => (Label::LimitAtLeast, [least, ""]),
        _ => (Label::LimitAtMost, [most, ""]),
    };
    crate::labels::fill(&mut words, label.text(language), &values);
    words
}

/// Fixed (format): the ends of the storage of a whole number of 32 bits: bounds of the number, not
/// of the setting, they are not said.
const STORAGE_ENDS: [f64; 3] = [i32::MIN as f64, i32::MAX as f64, u32::MAX as f64];

/// Fixed (format): the whole numbers a decimal holds each end here (2^53): a bound at or past it is
/// that of the storage too.
const WHOLE_END: f64 = 9_007_199_254_740_992.0;

/// The bounds a person may give a value within, said beside its field in `language`: those of its
/// numbers (« 1 to 16 »), then how many values it holds (« 1 to 8 values »); empty for what has
/// neither. A fixed count is shown by the lines themselves.
pub(crate) fn bounds_words(
    numbers: Option<(f64, f64)>,
    count: Option<(usize, usize)>,
    language: Language,
) -> String {
    let said = |(least, most): (f64, f64)| {
        let end = |bound: f64| {
            if bound.abs() < WHOLE_END && !STORAGE_ENDS.contains(&bound) {
                bound.to_string()
            } else {
                String::new()
            }
        };
        let (least, most) = (end(least), end(most));
        (!least.is_empty() || !most.is_empty()).then(|| limit_words(&least, &most, language))
    };
    let count = count
        .filter(|(least, most)| least != most)
        .and_then(|(least, most)| {
            let least = if least == 0 {
                f64::NEG_INFINITY
            } else {
                least as f64
            };
            said((least, most as f64))
        })
        .map(|limit| {
            let mut words = String::new();
            crate::labels::fill(&mut words, Label::LimitValues.text(language), &[&limit]);
            words
        });
    let numbers = numbers.and_then(said);
    let parts: Vec<String> = numbers.into_iter().chain(count).collect();
    parts.join(crate::labels::list_sign(crate::labels::decimal_sign()))
}

/// The words a person reads of `value`, a value as the host writes it (JSON), in `language`, as
/// [`write_said_value`] writes them.
pub(crate) fn said_value(value: &str, sign: char, language: Language) -> String {
    let mut words = String::new();
    write_said_value(&mut words, value, sign, language);
    words
}

/// Writes after `out` the words a person reads of `value`, a value as the host writes it (JSON),
/// in `language`: a number as [`readable`] writes it, every other value as [`write_said`] says
/// it; words that are not JSON as they are. The one writing of a value of the host for a person:
/// no allocation once `out` is large enough, but the reading of a value that is not a number.
pub(crate) fn write_said_value(out: &mut String, value: &str, sign: char, language: Language) {
    match serde_json::from_str::<serde_json::Value>(value) {
        // A whole number keeps all its digits, which a JSON number past 2^64 would not.
        Ok(serde_json::Value::Number(_)) | Err(_) => match number_to_rewrite(value) {
            Some(number) => write_readable_number(out, number, sign),
            None => out.push_str(value),
        },
        Ok(said) => write_said(out, &said, sign, language),
    }
}

/// Writes after `out` the words a person reads of `value`, a value the host wrote, in `language`:
/// a switch by the words of its state, an empty or absent value, an empty list or an empty object,
/// by the word that says it is empty, a number as the window writes it, a text without its quotes,
/// a list by its items ([`write_said_items`]), an object by its members ([`write_said_members`]).
fn write_said(out: &mut String, value: &serde_json::Value, sign: char, language: Language) {
    use serde_json::Value;
    use std::fmt::Write as _;
    match value {
        Value::Null => out.push_str(Label::ValueEmpty.text(language)),
        Value::Bool(on) => out.push_str(switch_words(*on, language)),
        // A whole number past 2^64 is read as a decimal, and rounded: no setting holds one past
        // `u64`, which is written with all its digits.
        Value::Number(number) => match number.as_f64() {
            Some(decimal) if number.is_f64() => write_readable_number(out, decimal, sign),
            _ => {
                let _ = write!(out, "{number}");
            }
        },
        Value::String(text) if text.is_empty() => out.push_str(Label::ValueEmpty.text(language)),
        Value::String(text) => out.push_str(text),
        Value::Array(items) if items.is_empty() => out.push_str(Label::ValueEmpty.text(language)),
        Value::Array(items) => write_said_items(out, items, sign, language),
        Value::Object(members) if members.is_empty() => {
            out.push_str(Label::ValueEmpty.text(language));
        }
        Value::Object(members) => write_said_members(out, members, sign, language),
    }
}

/// Writes after `out` a value inside a list or an object, in `language`: a list between brackets
/// and an object between braces, so that their items are never read as those of the list or the
/// object around them (« [1, 2], [3] », not « 1, 2, 3 »); any other value as [`write_said`] says
/// it.
fn write_said_inside(out: &mut String, value: &serde_json::Value, sign: char, language: Language) {
    match value {
        serde_json::Value::Array(items) => {
            out.push('[');
            write_said_items(out, items, sign, language);
            out.push(']');
        }
        serde_json::Value::Object(members) => {
            out.push('{');
            write_said_members(out, members, sign, language);
            out.push('}');
        }
        other => write_said(out, other, sign, language),
    }
}

/// Writes after `out` the members of an object the host wrote, in `language`: each its name and
/// its value as the language writes them (« clé : valeur », [`Label::NameAndValue`]), parted by
/// the sign of a list of the region ([`crate::labels::list_sign`]). The one writing of an object
/// for a person.
fn write_said_members(
    out: &mut String,
    members: &serde_json::Map<String, serde_json::Value>,
    sign: char,
    language: Language,
) {
    let pair = Label::NameAndValue.text(language);
    for (rank, (name, value)) in members.iter().enumerate() {
        if rank > 0 {
            out.push_str(crate::labels::list_sign(sign));
        }
        // The words of the pair, the name and the value in their places, written straight after
        // `out`: no intermediate text.
        let mut parts = pair.split("{}");
        out.push_str(parts.next().unwrap_or_default());
        out.push_str(name);
        out.push_str(parts.next().unwrap_or_default());
        write_said_inside(out, value, sign, language);
        for part in parts {
            out.push_str(part);
        }
    }
}

/// Writes after `out` the items of a list the host wrote, in `language`, parted by the sign of a
/// list of the region ([`crate::labels::list_sign`]), so that the decimals of a number are never
/// read as two; a list or an object inside the list between its brackets or its braces
/// ([`write_said_inside`]). The one writing of a list for a person.
fn write_said_items(out: &mut String, items: &[serde_json::Value], sign: char, language: Language) {
    for (rank, item) in items.iter().enumerate() {
        if rank > 0 {
            out.push_str(crate::labels::list_sign(sign));
        }
        write_said_inside(out, item, sign, language);
    }
}

/// The words of a switch on (`on`) or off, in `language`.
pub(crate) fn switch_words(on: bool, language: Language) -> &'static str {
    if on {
        Label::ValueOn.text(language)
    } else {
        Label::ValueOff.text(language)
    }
}

/// The words a person reads of `value`, a number as the host writes it (JSON): as
/// [`write_readable_number`] writes it; a whole number as it is, whatever its size; other words as
/// they are.
pub(crate) fn readable(value: &str, sign: char) -> Cow<'_, str> {
    match number_to_rewrite(value) {
        Some(number) => {
            let mut words = String::new();
            write_readable_number(&mut words, number, sign);
            Cow::Owned(words)
        }
        None => Cow::Borrowed(value),
    }
}

/// The number `value` writes, when a person reads it otherwise than the host wrote it: none for
/// a whole number, which keeps all its digits (an `f64` would lose those past 2^53), nor for words
/// that are no finite number.
fn number_to_rewrite(value: &str) -> Option<f64> {
    if value.parse::<i128>().is_ok() {
        return None;
    }
    value
        .parse::<f64>()
        .ok()
        .filter(|number| number.is_finite())
}

/// Writes after `out` the number `number` as a person reads it, as the window writes a number: its
/// shortest form that reads back as the same number (`64`, not `64.0`; `0.25`), its decimal sign
/// `sign`. The one writing of a number for a person in the words of a bubble or a note; no
/// allocation once `out` is large enough.
pub(crate) fn write_readable_number(out: &mut String, number: f64, sign: char) {
    use std::fmt::Write as _;
    let start = out.len();
    // `Display` of `f64` writes the shortest decimal that reads back as the same number.
    let _ = write!(out, "{number}");
    if sign != '.'
        && let Some(at) = out.get(start..).and_then(|written| written.find('.'))
    {
        let at = start + at;
        out.replace_range(at..=at, sign.encode_utf8(&mut [0; char::MAX_LEN_UTF8]));
    }
}

/// The ink of the mark of a level.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Ink {
    /// The default: nothing set it.
    Muted,
    /// A file shared by the project, a platform, a scene, a level of quality, the player.
    Text,
    /// What lives on this machine only, or is lost at the close: Global and the trial.
    Accent,
}

/// The mark of the level that gives a value, `given`, in `language`, and its ink: Default, Global,
/// Project, Player, Trial, Platform « name », Scene, Level « selector »; the host's own words for a
/// value imposed.
pub(crate) fn level_mark(given: &Given, language: Language) -> (Cow<'static, str>, Ink) {
    match given {
        Given::Default => (
            Cow::Borrowed(Label::SourceDefault.text(language)),
            Ink::Muted,
        ),
        Given::Level(level @ (Level::AllProjects | Level::Trial)) => {
            (Cow::Borrowed(level_words(*level, language)), Ink::Accent)
        }
        Given::Level(level) => (Cow::Borrowed(level_words(*level, language)), Ink::Text),
        Given::Platform(_) => (
            named(
                Label::SourcePlatform,
                given.platform().unwrap_or_default(),
                language,
            ),
            Ink::Text,
        ),
        Given::Scene => (Cow::Borrowed(Label::SourceScene.text(language)), Ink::Text),
        Given::Profile(_) => (
            named(
                Label::SourceProfile,
                given.selector().unwrap_or_default(),
                language,
            ),
            Ink::Text,
        ),
        Given::Other(words) => (Cow::Owned(words.to_string()), Ink::Text),
    }
}

/// `label` followed by `name`, in `language`.
fn named(label: Label, name: &str, language: Language) -> Cow<'static, str> {
    let mut words = String::new();
    crate::labels::fill(
        &mut words,
        Label::Named.text(language),
        &[label.text(language), name],
    );
    Cow::Owned(words)
}

/// The name of the level `level` in `language`, as a line names what gives its value.
pub(crate) fn level_words(level: Level, language: Language) -> &'static str {
    match level {
        Level::AllProjects => Label::TargetAllProjects,
        Level::Project => Label::SourceProject,
        Level::Player => Label::SourcePlayer,
        Level::Trial => Label::TargetTrial,
    }
    .text(language)
}

/// The name of what the position `position` names, as the host says it, in `language`: the
/// default, a level, a platform by its name, a scene, a level of quality by its selector; the
/// host's own words for a value imposed.
pub(crate) fn source_words(position: &str, language: Language) -> Cow<'static, str> {
    level_mark(&Given::of(position), language).0
}

/// Writes after `out` the whole provenance `origin` of a value in `language`: each position that
/// has a value, from the strongest, with where it was posed and whether it is masked; what would
/// come back; the limit of the device `limit`; what the rule of its default reads; the setting that
/// acts in its place. One paragraph, which the bubble wraps.
pub(crate) fn write_origin(
    out: &mut String,
    origin: &Origin,
    limit: Option<&Limit>,
    language: Language,
) {
    let parts = Label::OriginParts.text(language);
    let mut first = true;
    let mut part = |out: &mut String| {
        if !first {
            out.push_str(parts);
        }
        first = false;
    };
    // A value as the window writes it, not as the host writes it in JSON.
    let sign = crate::labels::decimal_sign();
    for candidate in &origin.candidates {
        part(out);
        let source = source_words(&candidate.position, language);
        crate::labels::fill(
            out,
            Label::NameAndValue.text(language),
            &[&source, &said_value(&candidate.value, sign, language)],
        );
        if !candidate.origin.is_empty() {
            crate::labels::fill(out, Label::OriginWhere.text(language), &[&candidate.origin]);
        }
        if candidate.masked {
            out.push_str(parts);
            out.push_str(Label::OriginMasked.text(language));
        }
    }
    if let Some(back) = &origin.would_return {
        part(out);
        crate::labels::fill(
            out,
            Label::TipComesBack.text(language),
            &[
                &source_words(&back.position, language),
                &said_value(&back.value, sign, language),
            ],
        );
    }
    if let Some(limit) = limit {
        part(out);
        let words = limit_words(&limit.least, &limit.most, language);
        crate::labels::fill(out, Label::OriginLimit.text(language), &[&words]);
    }
    if !origin.reads.is_empty() {
        part(out);
        let reads: Vec<&str> = origin.reads.iter().map(|read| &**read).collect();
        crate::labels::fill(
            out,
            Label::OriginReads.text(language),
            &[&reads.join(Label::ListComma.text(language))],
        );
    }
    if let Some(by) = &origin.outweighed_by {
        part(out);
        crate::labels::fill(out, Label::OriginOutweighed.text(language), &[by]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use t3dd_settings::commands::forms::{CandidateRow, SettingState};

    fn english() -> Language {
        Language::English
    }

    /// The bounds beside a field are those of the setting, large ones too. Fault caught: a bound
    /// past 32 bits left out, or the end of the storage said as a bound.
    #[test]
    fn the_bounds_said_are_those_of_the_setting() {
        let said = |numbers, count| bounds_words(numbers, count, english());
        let ends = |least: f64, most: f64| Some((least, most));
        assert_eq!(said(ends(1.0, 8e9), None), "1 to 8000000000");
        assert_eq!(said(ends(1.0, f64::from(u32::MAX)), None), "at least 1");
        let whole = ends(f64::from(i32::MIN), f64::from(i32::MAX));
        assert_eq!(said(whole, None), "");
        assert_eq!(said(None, Some((3, 3))), "");
        assert_eq!(said(None, Some((0, usize::MAX))), "");
        assert_eq!(said(None, Some((1, 8))), "1 to 8 values");
    }

    /// A state of a value of `value`, brought within the limit `least`..`most` when `clamped`.
    fn limited(value: &str, (least, most): (&str, &str), clamped: bool) -> SettingState {
        SettingState {
            name: String::from("task.workers"),
            value: String::from(value),
            position: String::from("project"),
            limit: vec![
                format!("min {least} (platform low_end, line 2)"),
                format!("max {most} (fact cpu.cores)"),
            ],
            clamped,
            module_on: true,
            ..SettingState::default()
        }
    }

    #[test]
    fn a_module_off_is_said_with_its_button_that_turns_it_on() {
        // The fault: a value of a module off written in silence.
        let declared = Declared {
            module: Box::from("link"),
            ..Declared::default()
        };
        let mut live = Live::default();
        let off = SettingState {
            module_on: false,
            ..SettingState::default()
        };
        assert!(live.take_state(&off, &declared));
        assert_eq!(live.note, Some(StateNote::ModuleOff(Box::from("link"))));
        let Some(note) = &live.note else {
            return;
        };
        let (words, action, act) = note.said(english());
        assert!(words.contains("link"), "{words}");
        assert_eq!((action, act), ("Turn on", Some(StateAct::TurnOn)));
    }

    /// The mark of each level a value may come from: Global and the trial in the accent, the
    /// player, a platform by its name, a scene, a level of quality by its selector. Fault caught: a
    /// level said as another, or a name lost.
    #[test]
    fn each_level_has_its_mark() {
        let mark = |position: &str| level_mark(&Given::of(position), english());
        assert_eq!(mark("all_projects"), (Cow::Borrowed("Global"), Ink::Accent));
        assert_eq!(mark("session"), (Cow::Borrowed("Trial"), Ink::Accent));
        assert_eq!(mark("user"), (Cow::Borrowed("Player"), Ink::Text));
        assert_eq!(
            mark("platform phone"),
            (Cow::Borrowed("Platform phone"), Ink::Text)
        );
        assert_eq!(mark("scene"), (Cow::Borrowed("Scene"), Ink::Text));
        assert_eq!(
            mark("profile chosen by render.quality in the project"),
            (Cow::Borrowed("Level render.quality"), Ink::Text)
        );
    }

    /// A limit of the device changed alone moves the count a bubble of the provenance is composed
    /// for, the note left as it was. Fault caught: the bubble open that keeps the limit of before.
    #[test]
    fn a_limit_changed_alone_moves_the_count_of_the_provenance() {
        let declared = Declared::default();
        let mut live = Live::default();
        assert!(live.take_state(&limited("8", ("1", "16"), false), &declared));
        let before = live.origin_count();
        assert!(live.take_state(&limited("8", ("1", "32"), false), &declared));
        assert_ne!(live.origin_count(), before, "the bubble is composed again");
        assert_eq!(live.note, None, "within its limit: no note");
    }

    #[test]
    fn a_clamped_value_names_its_limit() {
        // The fault: a value a limit of the device changed, said nowhere on its line.
        let declared = Declared::default();
        let mut live = Live {
            asked: Some(SettingValue::Unsigned(64)),
            ..Live::default()
        };
        assert!(live.take_state(&limited("16", ("1", "16"), true), &declared));
        let note = live.note.clone();
        assert_eq!(
            note,
            Some(StateNote::Clamped {
                asked: Some(Box::from("64")),
                taken: Box::from("16"),
                least: Box::from("1"),
                most: Box::from("16"),
            })
        );
        let Some(note) = note else {
            return;
        };
        let (words, action, act) = note.said(english());
        for part in ["64", "16", "1 to 16"] {
            assert!(words.contains(part), "{words} names {part}");
        }
        assert_eq!((action, act), ("", None));
        // The same state read again moves nothing.
        assert!(!live.take_state(&limited("16", ("1", "16"), true), &declared));
        // Within the limit, not brought: nothing said on the line; the provenance still names it.
        assert!(live.take_state(&limited("8", ("1", "16"), false), &declared));
        assert_eq!(live.note, None);
        let origin = Origin {
            candidates: Box::new([]),
            would_return: None,
            reads: Box::new([]),
            outweighed_by: None,
        };
        let mut bubble = String::new();
        write_origin(&mut bubble, &origin, live.limit.as_ref(), english());
        assert!(bubble.contains("1 to 16"), "{bubble}");
    }

    #[test]
    fn the_words_of_a_provenance_name_every_position_where_it_was_posed_and_what_comes_back() {
        let candidate = |position: &str, value: &str, origin: &str, masked| CandidateRow {
            position: String::from(position),
            value: String::from(value),
            origin: String::from(origin),
            masked,
        };
        let line = format!("{}:4", t3dd_settings::PROJECT_FILE);
        let row = ProvenanceOut {
            state: SettingState {
                derived_reads: vec![String::from("cpu.cores")],
                ..SettingState::default()
            },
            // The values as the host writes them, in JSON: what the bubble writes as a number.
            candidates: vec![
                candidate("session", "12.0", "setting.set", false),
                candidate("project", "8.0", &line, true),
                candidate("default, by its rule", "4", "", true),
            ],
            would_return: Some(candidate("project", "8.0", &line, true)),
        };
        let mut bubble = String::new();
        write_origin(&mut bubble, &Origin::of(&row), None, english());
        for part in [
            "Trial: 12 (setting.set)",
            &format!("Project: 8 ({line}) · masked"),
            "Default: 4 · masked",
            "Comes back: Project (8)",
            "cpu.cores",
        ] {
            assert!(bubble.contains(part), "{bubble} says {part}");
        }
    }

    /// A number of the note of a limit reads as the window writes a number: a decimal that is
    /// whole without its « .0 », its decimal sign the regional one; a whole number with all its
    /// digits; other words as the host wrote them. A value said in a bubble or a note is said as a
    /// person reads it.
    #[test]
    fn a_number_of_a_note_reads_as_the_window_writes_it() {
        // The fault: « Demandé 64.0, pris 16.0 », the canonical words of the host shown as they are.
        assert_eq!(readable("64.0", '.'), "64");
        assert_eq!(readable("0.25", ','), "0,25");
        assert_eq!(readable("1e-7", '.'), "0.0000001");
        assert_eq!(
            readable("18446744073709551615", ','),
            "18446744073709551615"
        );
        assert_eq!(readable("\"fast\"", ','), "\"fast\"");
        assert_eq!(readable("true", ','), "true");
        // A switch, an empty or absent value are said in words, a number as above, a text without
        // the quotes of the host (« Défaut ("fast") » once), a list by its items, parted so that a
        // decimal comma never reads as two numbers.
        let french = Language::French;
        assert_eq!(said_value("false", ',', french), "Désactivé");
        assert_eq!(said_value("true", ',', french), "Activé");
        assert_eq!(said_value("\"\"", ',', french), "Vide");
        assert_eq!(said_value("null", ',', french), "Vide");
        assert_eq!(said_value("0.25", ',', french), "0,25");
        assert_eq!(said_value("\"fast\"", ',', french), "fast");
        assert_eq!(
            said_value("[0.01,0.1,1,10.0]", ',', french),
            "0,01; 0,1; 1; 10"
        );
        assert_eq!(
            said_value("[0.01,true,\"\"]", '.', french),
            "0.01, Activé, Vide"
        );
        // An empty list is said empty; a list inside a list keeps its brackets.
        assert_eq!(said_value("[]", ',', french), "Vide");
        assert_eq!(said_value("[[1,2],[3],[]]", '.', french), "[1, 2], [3], []");
        // An object is said by its members, « name : value », parted as a list; an object or a
        // list inside it between its braces or its brackets; an empty object is said empty.
        assert_eq!(
            said_value(
                r#"{"far":0.5,"on":true,"near":{"a":1},"steps":[1,2]}"#,
                ',',
                french
            ),
            "far : 0,5; on : Activé; near : {a : 1}; steps : [1; 2]"
        );
        assert_eq!(
            said_value(r#"{"far":0.5,"on":false}"#, '.', english()),
            "far: 0.5, on: Off"
        );
        assert_eq!(said_value("{}", ',', french), "Vide");
        assert_eq!(said_value(r#"[{"a":1},{}]"#, '.', french), "{a : 1}, {}");
        assert_eq!(
            said_value("18446744073709551615", ',', french),
            "18446744073709551615"
        );
        let mut words = String::from("x ");
        write_said_value(&mut words, "[0.5,false]", ',', french);
        assert_eq!(words, "x 0,5; Désactivé", "written after what it holds");
        let mut words = String::from("x ");
        write_readable_number(&mut words, 1.5, ',');
        assert_eq!(words, "x 1,5", "written after what it holds");
        // A decimal asked and taken, through the note the line shows.
        let declared = Declared::default();
        let mut live = Live {
            asked: Some(SettingValue::Float(64.0)),
            ..Live::default()
        };
        assert!(live.take_state(&limited("16.0", ("1.0", "16.5"), true), &declared));
        let Some(note) = &live.note else {
            panic!("a value brought within its limit says so");
        };
        let (words, ..) = note.said(english());
        let sign = crate::labels::decimal_sign();
        assert_eq!(
            words,
            format!("Asked 64, taken 16: the limit of this device is 1 to 16{sign}5.")
        );
    }

    #[test]
    fn a_unit_is_a_symbol_in_every_language_and_a_word_translated() {
        use crate::labels::unit_words;
        for language in [Language::French, Language::Russian, Language::Japanese] {
            assert_eq!(unit_words("ms", language), "ms");
            assert_eq!(unit_words("us", language), "µs");
            assert_eq!(unit_words("count(rows)", language), "");
        }
        assert_eq!(unit_words("percent", Language::English), "%");
        assert_ne!(
            unit_words("bytes", Language::French),
            unit_words("bytes", Language::English)
        );
    }
}
