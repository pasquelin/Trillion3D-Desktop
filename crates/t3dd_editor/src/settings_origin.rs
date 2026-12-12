//! What a line of the window of settings says of where its value comes from and of what holds it
//! (docs/design/editeur-reglages.md §3.5, lot L3): the mark of its level, its whole provenance in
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
//!   (`setting.source.list`), kept until its value moves.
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
    /// Its whole provenance, once asked; gone when its value moves.
    pub(crate) origin: Option<Origin>,
    /// What its line says of the state of its value, made again only when that state moves.
    pub(crate) note: Option<StateNote>,
}

impl Default for Live {
    fn default() -> Self {
        Self {
            module_on: true,
            waiting: None,
            limit: None,
            asked: None,
            origin: None,
            note: None,
        }
    }
}

impl Live {
    /// Takes what `state` says beyond the value of a line of `declared`: its module, a value that
    /// waits for a reload, the limit of the device. Whether that moved; nothing allocated when it
    /// did not.
    pub(crate) fn take_state(&mut self, state: &SettingState, declared: &Declared) -> bool {
        let moved = self.took_state(state);
        moved && self.settle(declared)
    }

    /// [`Self::take_state`], the note left as it was.
    fn took_state(&mut self, state: &SettingState) -> bool {
        let mut moved = self.module_on != state.module_on;
        self.module_on = state.module_on;
        let same_waiting = match (&self.waiting, &state.running) {
            (None, None) => true,
            (Some(now), Some(running)) => *now.running == **running && *now.waiting == *state.value,
            _ => false,
        };
        if !same_waiting {
            self.waiting = state.running.as_deref().map(|running| Waiting {
                running: Box::from(running),
                waiting: Box::from(state.value.as_str()),
            });
            moved = true;
        }
        let bound = |rank: usize| state.limit.get(rank).map_or("", String::as_str);
        let (least, most) = (bound(0), bound(1));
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
            moved = true;
        }
        moved
    }

    /// Takes what a row of `setting.list` says beyond the value of a line of `declared`: its
    /// module, and whether a value waits. Whether that moved, and whether a value waits that the
    /// line does not know yet (read by `setting.pending.list`).
    pub(crate) fn take_row(&mut self, row: &SettingRow, declared: &Declared) -> (bool, bool) {
        let mut moved = self.module_on != row.module_on;
        self.module_on = row.module_on;
        if !row.pending && self.waiting.is_some() {
            self.waiting = None;
            moved = true;
        }
        let unknown = row.pending && self.waiting.is_none();
        (moved && self.settle(declared), unknown)
    }

    /// Takes the row of `setting.pending.list` of the value of a line of `declared`, or none when
    /// no value of it waits any more. Whether it moved.
    pub(crate) fn take_pending(&mut self, row: Option<&PendingRow>, declared: &Declared) -> bool {
        let same = match (&self.waiting, row) {
            (None, None) => true,
            (Some(now), Some(row)) => *now.running == *row.running && *now.waiting == *row.waiting,
            _ => false,
        };
        if same {
            return false;
        }
        self.waiting = row.map(|row| Waiting {
            running: Box::from(row.running.as_str()),
            waiting: Box::from(row.waiting.as_str()),
        });
        self.settle(declared)
    }

    /// Makes again what the line of `declared` says of the state of its value, the state having
    /// moved: whether it says something else.
    fn settle(&mut self, declared: &Declared) -> bool {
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
    /// A value waits for a reload: the one that runs, the one that waits, what reloads, and the
    /// module that declares it.
    Waiting {
        running: Box<str>,
        waiting: Box<str>,
        reload: Reload,
        module: Box<str>,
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
    /// Reloads the module of the setting (`module.disable`, then `module.enable`).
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
            });
        }
        if !live.module_on {
            return Some(Self::ModuleOff(declared.module.clone()));
        }
        let limit = live.limit.as_ref()?;
        let taken = limit.clamped.as_ref()?;
        let asked = live.asked.as_ref().and_then(|asked| match asked {
            SettingValue::Signed(number) => Some(number.to_string()),
            SettingValue::Unsigned(number) => Some(number.to_string()),
            SettingValue::Float(number) => Some(number.to_string()),
            _ => None,
        });
        Some(Self::Clamped {
            asked: asked.map(Box::from),
            taken: taken.clone(),
            least: limit.least.clone(),
            most: limit.most.clone(),
        })
    }

    /// Its words in `language`, those of its button (none when empty), and what that button does.
    pub(crate) fn said(&self, language: Language) -> (String, &'static str, Option<StateAct>) {
        let mut words = String::new();
        let fill = |out: &mut String, label: Label, values: &[&str]| {
            crate::labels::fill(out, label.text(language), values);
        };
        let act = match self {
            Self::Waiting {
                running,
                waiting,
                reload,
                module,
            } => match reload {
                Reload::Module => {
                    fill(
                        &mut words,
                        Label::NoteWaitsModule,
                        &[running, waiting, module],
                    );
                    Some(StateAct::ReloadModule)
                }
                Reload::Host => {
                    fill(&mut words, Label::NoteWaitsHost, &[running, waiting]);
                    None
                }
                Reload::Scene => {
                    fill(&mut words, Label::NoteWaitsScene, &[running, waiting]);
                    None
                }
                Reload::Resource(name) => {
                    fill(
                        &mut words,
                        Label::NoteWaitsResource,
                        &[running, waiting, name],
                    );
                    None
                }
            },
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
                match asked {
                    Some(asked) => {
                        fill(&mut words, Label::NoteClampedAsked, &[asked, taken, &limit])
                    }
                    None => fill(&mut words, Label::NoteClamped, &[taken, &limit]),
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
    let mut words = String::new();
    let (label, values): (Label, [&str; 2]) = match (least.is_empty(), most.is_empty()) {
        (false, false) => (Label::LimitBetween, [least, most]),
        (false, true) => (Label::LimitAtLeast, [least, ""]),
        _ => (Label::LimitAtMost, [most, ""]),
    };
    crate::labels::fill(&mut words, label.text(language), &values);
    words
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
        Given::Platform(name) => (named(Label::SourcePlatform, name, language), Ink::Text),
        Given::Scene => (Cow::Borrowed(Label::SourceScene.text(language)), Ink::Text),
        Given::Profile(selector) => (named(Label::SourceProfile, selector, language), Ink::Text),
        Given::Other(words) => (Cow::Owned(words.to_string()), Ink::Text),
    }
}

/// `label` followed by `name`, in `language`.
fn named(label: Label, name: &str, language: Language) -> Cow<'static, str> {
    Cow::Owned(format!("{} {name}", label.text(language)))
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
    let mut first = true;
    let mut part = |out: &mut String| {
        if !first {
            out.push_str(PARTS);
        }
        first = false;
    };
    for candidate in &origin.candidates {
        part(out);
        let source = source_words(&candidate.position, language);
        crate::labels::fill(
            out,
            Label::OriginCandidate.text(language),
            &[&source, &candidate.value],
        );
        if !candidate.origin.is_empty() {
            crate::labels::fill(out, ORIGIN_WHERE, &[&candidate.origin]);
        }
        if candidate.masked {
            out.push_str(PARTS);
            out.push_str(Label::OriginMasked.text(language));
        }
    }
    if let Some(back) = &origin.would_return {
        part(out);
        crate::labels::fill(
            out,
            Label::TipComesBack.text(language),
            &[&source_words(&back.position, language), &back.value],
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
        crate::labels::fill(out, Label::OriginReads.text(language), &[&reads.join(", ")]);
    }
    if let Some(by) = &origin.outweighed_by {
        part(out);
        crate::labels::fill(out, Label::OriginOutweighed.text(language), &[by]);
    }
}

/// Fixed (format): what parts two pieces of a provenance in its paragraph.
const PARTS: &str = " · ";

/// Fixed (format): where a value was posed, after its value: a path, a call, an argument, which no
/// language translates.
const ORIGIN_WHERE: &str = " ({})";

#[cfg(test)]
mod tests {
    use super::*;
    use t3dd_settings::commands::forms::{CandidateRow, SettingState};

    fn english() -> Language {
        Language::English
    }

    /// A state of a value of `value`, brought within the limit `least`..`most` when `clamped`.
    fn limited(value: &str, (least, most): (&str, &str), clamped: bool) -> SettingState {
        SettingState {
            name: String::from("task.workers"),
            value: String::from(value),
            position: String::from("project"),
            limit: vec![String::from(least), String::from(most)],
            clamped,
            module_on: true,
            ..SettingState::default()
        }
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
        // The same state read again moves nothing, and allocates nothing for it.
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
        let row = ProvenanceOut {
            state: SettingState {
                derived_reads: vec![String::from("cpu.cores")],
                ..SettingState::default()
            },
            candidates: vec![
                candidate("session", "12", "setting.set", false),
                candidate("project", "8", "settings/project.toml:4", true),
                candidate("default, by its rule", "4", "", true),
            ],
            would_return: Some(candidate("project", "8", "settings/project.toml:4", true)),
        };
        let mut bubble = String::new();
        write_origin(&mut bubble, &Origin::of(&row), None, english());
        for part in [
            "Trial: 12 (setting.set)",
            "Project: 8 (settings/project.toml:4) · masked",
            "Default: 4 · masked",
            "Comes back: Project (8)",
            "cpu.cores",
        ] {
            assert!(bubble.contains(part), "{bubble} says {part}");
        }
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
