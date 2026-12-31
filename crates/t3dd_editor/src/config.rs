//! The window of settings, as the editor of the style lays it out: a window that floats over
//! the editor, the search and the list of the pages on its left, the page chosen on its right
//! (its title, what it is for, its lines), Cancel, Apply and OK at its foot. Nothing is written
//! before Apply or OK: a value changed waits, marked, in the window; Cancel forgets it. The
//! button at the end of a line puts the default back at once.
//!
//! A line sets a setting of the engine where the engine declares one (`engine_settings.rs`: read
//! from the host of the engine, written by its commands `setting.*`), else a line of example
//! (`sample_data.rs`, written by `editor.sample.set` and `editor.sample.clear`). Every control is a component of
//! `widgets`: the frame of the window, the search, the list of pages, the head of a section, the
//! line of a setting, the switch, the list, the number, the slider, the field of text, the field of
//! a color, the button, the bar of scrolling, the empty state, the keys.
//!
//! Where a value of the engine is kept is chosen at the head of the window, « Auto · Global · This
//! project · Trial » (`settings_target.rs`, docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/002-editeur-reglages-architecture.md §3.4): written by the
//! host's commands at the end of the gesture, Apply or OK; a line says what masks its value, a
//! write refused, a file changed on the disk; its button takes the value back from the level that
//! gives it, its menu moves it to another.
//!
//! It lays itself out and measures its lines only when what it shows, its room or its look
//! changes; it reads the values of the session only once one was written. It allocates when it
//! opens, when it shows more than its storages held, and at the end of a gesture that writes or
//! warns (Apply, a shortcut held); a key typed, a move of the pointer and drawing it allocate
//! nothing.

use std::borrow::Cow;

use t3dd_settings::{SettingKey, SettingValue};
use t3dd_system_ui::TipPath;

use crate::command::{self, Action, Combination, Held, KeyContext, SLOTS};
use crate::engine_settings::{EngineSettings, Given, LineKind, LineNote};
use crate::labels::{Label, Language, unit_words};
use crate::navigation_profile::{self, NavigationProfile, Scheme};
use crate::panels::write_colour;
use crate::sample_data::{self, Choice, Initial, Kind, PageId, RENDER_GROUPS, Samples, Value};
use crate::session::Session;
use crate::settings::{
    BoostKey, EditorSettings, SettingsWindowSettings, TooltipSettings, WindowTarget,
};
use crate::settings_origin::{
    self, Effect, StateAct, StateNote, level_mark, level_words, source_words,
};
use crate::settings_target::{Level, TARGETS};
use crate::ui::Rect;
use crate::value_shape::{ABSENT, Shape, ShapedField};

/// The parts of the window Tab walks and a command presses.
mod parts;
use t3dd_controls::canvas::{Canvas, Pixel};
use t3dd_controls::icons::Icon;
use t3dd_controls::text::{Style, Text};
use t3dd_controls::widgets::{
    self, ActionLine, ActionWords, Button, ButtonKind, ButtonState, CaptureIntent, ChipRow,
    ColorField, ColorIntent, ColumnSpec, Cursor, DialogWords, EmptyState, Event, FieldKind,
    FootButton, FootRole, FootSpec, FrameSpec, Intent, Key, KeyCapture, Look, Menu, MenuEntry,
    MenuItem, Mods, NavIntent, NavList, NavPage, NumberField, NumberSpec, PageSpec, ResetButton,
    Scroller, SectionHead, SectionSpec, Select, SettingLine, Slider, SliderField, SliderSpec,
    TextField, Toggle, ValueIntent, WindowButton, WindowFrame, WindowKey, WindowPlaces, WindowStop,
};

/// The name `--open` gives the capture of a shortcut given a combination another command holds.
const HELD_SHORTCUT: &str = "shortcut.held";

/// The name `--open` gives a combination taken from the second place of another command.
const REPLACED_SHORTCUT: &str = "shortcut.replaced";

/// Fixed (structure): the words of the window: its three buttons, the placeholder of its search,
/// its results.
const WINDOW_WORDS: usize = 5;

/// Fixed (structure): the targets of the head of the window ([`TARGETS`]).
const TARGET_COUNT: usize = TARGETS.len();

/// How the numbers of the settings whose declaration says neither their step nor their decimals are
/// written and moved, as the person chose it (`editor.number_step`, `editor.number_decimals`,
/// `editor.slider_steps`).
#[derive(Debug, Clone, Copy)]
pub(crate) struct NumberWays {
    step: f64,
    decimals: usize,
    /// About how many steps a slider holds over its range.
    slider_steps: f64,
}

impl NumberWays {
    /// Those `settings` hold.
    pub(crate) fn of(settings: &EditorSettings) -> Self {
        Self {
            step: settings.number_step,
            decimals: settings.number_decimals as usize,
            slider_steps: settings.slider_steps.into(),
        }
    }

    /// The decimals a number moved by the step shows: those chosen, and never fewer than the step
    /// writes, which would hide what an arrow adds.
    fn decimals_shown(self) -> usize {
        let step = self.step.to_string();
        let written = step
            .split_once('.')
            .map_or(0, |(_, decimals)| decimals.len());
        self.decimals.max(written)
    }
}

/// Fixed (structure): the room of a text a line edits, in bytes.
pub(crate) const TEXT_BYTES: usize = 256;
/// Fixed (structure): the room of the words of the search of the window, in bytes.
const SEARCH_BYTES: usize = 64;

/// A page: what names it, on the command line (`--settings`) and in the list, what it is for, the
/// settings of the engine it shows (by the first segment of their names).
struct PageDecl {
    id: PageId,
    name: &'static str,
    title: Label,
    about: Option<Label>,
    engine: &'static [&'static str],
}

/// The settings of the engine whose domain no page names go to the page of the debug.
const FALLBACK: PageId = PageId::Debug;

/// Fixed (format): the category the bounds of the caches of the text declare
/// (`t3dd_controls::settings::TextValues`): their lines go to a section of their own, « Text
/// memory », not among the sizes and the families (`009-editeur`).
const TEXT_MEMORY: &str = "text_memory";

/// Fixed (structure): the choices of a setting the engine does not have here, each written with
/// its reason on the line (the capability blocked and said, DEC-142) and listed by
/// `editor.unbuilt.list`: the setting, the choice, the words that say it.
pub(crate) const BLOCKED_CHOICES: &[(&str, &str, Label)] = match TipPath::HERE {
    TipPath::System => &[],
    TipPath::Blocked => &[(
        TooltipSettings::HOST_NAME,
        "system",
        Label::SystemBubblesNotYet,
    )],
    TipPath::Interface => &[(
        TooltipSettings::HOST_NAME,
        "system",
        Label::SystemBubblesNone,
    )],
};

/// Fixed (structure): the lines of example greyed though their setting is read, with the reason
/// the line says: a setting with nothing to act on yet (REG-14, never without effect in silence).
pub(crate) const GREYED_LINES: [(&str, Label); 1] =
    [("appearance.reduce_motion", Label::NoMotionToReduce)];

/// Fixed (structure): the domains of the settings the editor declares itself, filed by their
/// category: its module's, and the one of the header of its window, which it serves.
const OWN_DOMAINS: [&str; 2] = [
    t3dd_command::grammar::EDITOR_MODULE.0,
    t3dd_system_ui::MODULE_NAME.0,
];

/// The page that names a setting of `domain`: for the editor's own settings, the page its
/// `category` names; for the engine's, the page whose domains hold it. None when no page names
/// it: the setting falls to `FALLBACK`.
fn named_page(domain: &str, category: Option<&str>) -> Option<PageId> {
    let own = OWN_DOMAINS.contains(&domain);
    PAGES
        .iter()
        .find(|page| {
            if own {
                category == Some(page.name)
            } else {
                page.engine.contains(&domain)
            }
        })
        .map(|page| page.id)
}

/// The page that ranges the settings of the domain `domain` of the engine (the first word of their
/// names): the page a test scene of the calibrator opens on the settings it judges
/// (`011-affichage-a-l-ecran-et-latence`, A1.2 G); the fallback page for a domain no page names.
pub(crate) fn domain_page(domain: &str) -> PageId {
    named_page(domain, None).unwrap_or(FALLBACK)
}

/// Fixed (structure): the pages, in the order of the list.
#[rustfmt::skip]
const PAGES: [PageDecl; 15] = [
    PageDecl { id: PageId::General, name: "general", title: Label::PageGeneral, about: Some(Label::PageGeneralAbout), engine: &["history", "gesture", "confirmation"] },
    PageDecl { id: PageId::Appearance, name: "appearance", title: Label::PageAppearance, about: Some(Label::PageAppearanceAbout), engine: &["controls"] },
    PageDecl { id: PageId::Account, name: "keys", title: Label::PageAccount, about: Some(Label::PageAccountAbout), engine: &[] },
    PageDecl { id: PageId::Project, name: "project", title: Label::PageProject, about: Some(Label::PageProjectAbout), engine: &["project", "scene", "engine", "id", "module", "name", "persist", "setting"] },
    PageDecl { id: PageId::Quality, name: "quality", title: Label::PageQuality, about: Some(Label::PageQualityAbout), engine: &["task", "memory", "math"] },
    PageDecl { id: PageId::Rendering, name: "rendering", title: Label::PageRendering, about: Some(Label::PageRenderingAbout), engine: &["gpu", "present", "render", "render_graph", "shader", "shader_build"] },
    PageDecl { id: PageId::World, name: "world", title: Label::PageWorld, about: Some(Label::PageWorldAbout), engine: &["ecs", "frame"] },
    PageDecl { id: PageId::Physics, name: "physics", title: Label::PagePhysics, about: Some(Label::PagePhysicsAbout), engine: &[] },
    PageDecl { id: PageId::Audio, name: "audio", title: Label::PageAudio, about: Some(Label::PageAudioAbout), engine: &[] },
    PageDecl { id: PageId::Debug, name: "debug", title: Label::PageDebug, about: Some(Label::PageDebugAbout), engine: &["debug_panel", "journal", "profiling", "reflect", "script"] },
    PageDecl { id: PageId::Compiler, name: "compiler", title: Label::PageCompiler, about: Some(Label::PageCompilerAbout), engine: &[] },
    PageDecl { id: PageId::Three, name: "view", title: Label::PageThree, about: Some(Label::PageThreeAbout), engine: &[] },
    PageDecl { id: PageId::Input, name: "devices", title: Label::PageInput, about: Some(Label::PageInputAbout), engine: &["input", "window"] },
    PageDecl { id: PageId::Shortcuts, name: "shortcuts", title: Label::PageShortcuts, about: Some(Label::PageShortcutsAbout), engine: &[] },
    PageDecl { id: PageId::Mcp, name: "mcp", title: Label::PageMcp, about: Some(Label::PageMcpAbout), engine: &["command", "event", "job", "session", "mcp", "link"] },
];

/// A page as the list shows it: its place among [`PAGES`] (or a group of the rendering), its words.
#[derive(Debug, Clone, Copy)]
struct Page {
    id: PageId,
    title: &'static str,
    about: &'static str,
    /// The group of the rendering it is, for a page under the page of the rendering.
    group: Option<usize>,
}

/// The control of a line, its state, and what it shows.
#[derive(Debug)]
enum Control {
    Toggle(Toggle, bool),
    Choice(Select, Vec<&'static str>, usize),
    Number(NumberField, NumberSpec),
    /// A slider of a line of example, its value and the words of its readout.
    Slider(Slider, SliderSpec, f64, String),
    /// A slider of a setting of the engine and the field of its number at its end, dragged or
    /// typed exactly; its field as wide as its widest value, measured with the line
    /// ([`own_width`]).
    SliderField(SliderField, NumberSpec),
    Text(TextField),
    Color(Box<ColorField>),
    /// A button that acts: it does nothing yet.
    Action(ButtonState, &'static str),
    /// A setting of the engine no plain field holds: a list, a rate, a color, a value that may be
    /// absent.
    Shaped(Box<ShapedField>),
    /// A value shown that the window does not set: its words.
    Readout(String),
    /// The capture of a shortcut and what it shows: a combination pressed goes to the shortcuts
    /// of the session by `editor.shortcut.set` ([`ConfigIntent::Shortcuts`]).
    Capture(Box<Shortcut>),
    /// Nothing at the end of the line.
    None,
}

/// The shortcut of a command, as its line of the page of the shortcuts captures it: two places,
/// each with its combination or empty.
#[derive(Debug)]
struct Shortcut {
    captures: [KeyCapture; SLOTS],
    /// What each place holds: its keys by default, or a combination given (none: empty).
    slots: [Held; SLOTS],
    /// What the shortcuts of the session hold, as last read or told: a place that differs is
    /// told by its command.
    told: [Held; SLOTS],
    /// The combinations of the keys by default of both places, which the button of the line that
    /// puts the default back gives them.
    defaults: [Option<Combination>; SLOTS],
    /// Where it plays.
    context: KeyContext,
    /// The command it plays.
    action: Action,
    /// Which places hold a combination another command of a context that may be active with it
    /// holds too: worked out again only when a place changes ([`Config::find_clashes`]).
    clash: [bool; SLOTS],
}

impl Shortcut {
    /// The place whose capture waits for a combination, if one does.
    fn waiting(&self) -> Option<usize> {
        self.captures.iter().position(KeyCapture::is_waiting)
    }

    /// Whether a place holds other than its keys by default: the button of the line that puts the
    /// defaults back plays.
    fn changed(&self) -> bool {
        self.slots != [Held::Default; SLOTS]
    }

    /// The combination each place shows (none: empty).
    fn shown(&self) -> [Option<Combination>; SLOTS] {
        command::held_combinations(self.slots, self.defaults)
    }
}

/// The two captures of a shortcut, side by side in `control`.
fn slot_rects(control: Rect, look: &Look) -> [Rect; SLOTS] {
    control.halves_apart(look.gap)
}

/// What keeps a combination a capture is given from its place: the line of another command that
/// holds it, a row of the menus of the system, which keeps it ([`crate::sysmenu::kept_by_bar`]),
/// or the flight, which takes a key alone ([`command::may_hold`]).
#[derive(Debug, Clone, Copy)]
enum Holder {
    Line(usize),
    Menu(&'static crate::shell::Line),
    KeyAlone,
}

/// A combination pressed in a capture that another command holds, or given back by the button that
/// puts the defaults back while another command holds it: shown under the line; its button that
/// replaces takes it from the other command, in the places that hold it only. One a row of the
/// menus of the system keeps is shown alone: nothing takes it from that row.
#[derive(Debug)]
struct Conflict {
    /// The line of the capture and its place, and what holds the combination.
    row: usize,
    slot: usize,
    holder: Holder,
    combination: Combination,
    /// The words of the warning (the name of the command that holds it).
    words: String,
    /// The line of the warning and its button that replaces.
    replace: ActionLine,
}

/// What the warning of a combination held by `holder` says, in `language`: `words` in the color of
/// danger, cut on one line, and the button that replaces, only when the line of another command
/// holds it (nothing takes it from a row of the menus of the system, nor gives the flight keys held
/// with a key). The one writing of the warning, for its laying, its events and its drawing.
fn warning<'a>(words: &'a str, holder: Holder, language: Language, look: &Look) -> ActionWords<'a> {
    let action = match holder {
        Holder::Line(_) => Label::ShortcutReplace.text(language),
        Holder::Menu(_) | Holder::KeyAlone => "",
    };
    ActionWords {
        words,
        action,
        ink: look.danger,
        wrap: false,
    }
}

/// What a capture of a shortcut shows, for the self-test.
#[cfg(any(test, feature = "self-test"))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CaptureSeen {
    /// It waits for a combination.
    Waiting,
    /// A combination another command holds is shown under it, waiting to replace.
    Conflict,
    /// Its two places show these combinations (none: the place is empty).
    Shows([Option<Combination>; SLOTS]),
}

/// Where the value of a line lives.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Source {
    /// A setting of the engine.
    Engine(SettingKey),
    /// A line of example, by its rank in [`sample_data::ROWS`].
    Sample(usize),
    /// Shown only: nothing to set.
    Shown,
}

/// The sentence under the name of a line: the table of the words' own, or the declaration's, shared
/// with the lines of the engine (one count more, no copy, at each opening of the window).
#[derive(Debug, Clone)]
enum Help {
    Static(&'static str),
    Shared(std::sync::Arc<str>),
}

impl std::ops::Deref for Help {
    type Target = str;

    fn deref(&self) -> &str {
        match self {
            Self::Static(words) => words,
            Self::Shared(words) => words,
        }
    }
}

/// The words of a line and its parts laid for them, kept together: the words are given once, when
/// the line is made, and are read only, so that no change of its words leaves its parts laid for
/// other words; a new note is laid again ([`said::Said::set_note`]).
mod said {
    use super::Help;
    use crate::settings_origin::Ink;
    use std::borrow::Cow;
    use t3dd_controls::icons::Icon;
    use t3dd_controls::text::Text;
    use t3dd_controls::widgets::{Look, SettingLine, SettingWords};

    /// The title and the sentence of a line, its technical name, its glyph, the mark of its level,
    /// its note, and its parts laid for them at a width.
    #[derive(Debug)]
    pub(super) struct Said {
        title: Cow<'static, str>,
        help: Help,
        /// Its technical name, in small under its sentence (empty when its title is that name).
        technical: Cow<'static, str>,
        /// The bounds of its value, under its control (none when empty).
        bounds: String,
        /// The height of a control of several lines, under its words; none for another.
        body: i64,
        /// The glyph after its title: the lock of a setting of administration.
        glyph: Option<Icon>,
        /// The mark of the level that gives its value, and its ink.
        level: Option<(Cow<'static, str>, Ink)>,
        /// Its note: its words, those of its button (none when empty), and whether it warns.
        note: Option<super::NoteWords>,
        /// Its parts, at the top left of the line ([`SettingLine::lay`]).
        line: SettingLine,
        /// The width its parts were laid at; none until they are laid, and once what measures
        /// them changed ([`Self::forget`]).
        laid_width: Option<i64>,
    }

    impl Said {
        /// The words `title` and `help`, not laid yet.
        pub(super) fn new(title: Cow<'static, str>, help: Help) -> Self {
            Self {
                title,
                help,
                technical: Cow::Borrowed(""),
                bounds: String::new(),
                body: 0,
                glyph: None,
                level: None,
                note: None,
                line: SettingLine::default(),
                laid_width: None,
            }
        }

        /// The same words with the technical name `technical` under the sentence and the glyph
        /// `glyph` after the title: given once, when the line is made.
        pub(super) fn with(mut self, technical: Cow<'static, str>, glyph: Option<Icon>) -> Self {
            self.technical = technical;
            self.glyph = glyph;
            self
        }

        /// The same words with the bounds `bounds` of its value.
        pub(super) fn bounded(mut self, bounds: String) -> Self {
            self.bounds = bounds;
            self
        }

        /// The height of its control of several lines becomes `body`: laid again when it moved.
        pub(super) fn set_body(&mut self, body: i64) {
            if self.body != body {
                self.body = body;
                self.laid_width = None;
            }
        }

        /// The bounds of its value: what a test reads.
        #[cfg(test)]
        pub(super) fn bounds(&self) -> &str {
            &self.bounds
        }

        /// Its note becomes `note` (its words, those of its button, whether it warns): laid again
        /// at the next drawing.
        pub(super) fn set_note(&mut self, note: Option<super::NoteWords>) {
            self.note = note;
            self.laid_width = None;
        }

        /// The mark of its level becomes `level`: laid again at the next drawing when its words
        /// changed (their width moves the title), redrawn only when its ink changed.
        pub(super) fn set_level(&mut self, level: Option<(Cow<'static, str>, Ink)>) {
            let before = self.level.as_ref().map(|(words, _)| words.as_ref());
            if before != level.as_ref().map(|(words, _)| words.as_ref()) {
                self.laid_width = None;
            }
            self.level = level;
        }

        /// The mark of its level, if it has one.
        pub(super) fn level(&self) -> Option<(&str, Ink)> {
            self.level.as_ref().map(|(words, ink)| (&**words, *ink))
        }

        /// Its technical name, empty when its title is that name: what a test reads.
        #[cfg(test)]
        pub(super) fn technical(&self) -> &str {
            &self.technical
        }

        /// The glyph after its title: what a test reads.
        #[cfg(test)]
        pub(super) fn glyph(&self) -> Option<Icon> {
            self.glyph
        }

        /// Its sentence: what a test reads.
        #[cfg(test)]
        pub(super) fn help(&self) -> &str {
            &self.help
        }

        /// Its note, if it has one: its words, those of its button, whether it warns.
        pub(super) fn note(&self) -> Option<(&str, &'static str, bool)> {
            self.note
                .as_ref()
                .map(|(words, action, warns)| (words.as_str(), *action, *warns))
        }

        /// The title.
        pub(super) fn title(&self) -> &str {
            &self.title
        }

        /// What its line of setting writes besides its control, its note in the ink of `look`.
        pub(super) fn setting_words(&self, look: &Look) -> SettingWords<'_> {
            SettingWords {
                name: &self.title,
                help: &self.help,
                technical: &self.technical,
                bounds: &self.bounds,
                body: self.body,
                glyph: self.glyph,
                level: self.level.as_ref().map(|(words, ink)| {
                    let ink = match ink {
                        Ink::Muted => look.muted,
                        Ink::Text => look.text,
                        Ink::Accent => look.accent,
                    };
                    (&**words, ink)
                }),
                note: self
                    .note()
                    .map(|(words, action, warns)| super::note_words(words, action, warns, look)),
            }
        }

        /// Its parts at `width`: laid again only when the width changed or they were forgotten.
        pub(super) fn laid(&mut self, (text, look): (&Text, &Look), width: i64) -> SettingLine {
            if self.laid_width != Some(width) {
                self.line = SettingLine::lay(text, look, width, &self.setting_words(look));
                self.laid_width = Some(width);
            }
            self.line
        }

        /// Its parts as last laid, at the top left of the line.
        pub(super) fn line(&self) -> SettingLine {
            self.line
        }

        /// Forgets its parts: what measures them (the look, the text) changed.
        pub(super) fn forget(&mut self) {
            self.laid_width = None;
        }
    }
}

/// What the note of a line says, as its line that acts lays it out and draws it: the ink of the
/// danger for a write refused, the text's for the rest; wrapped on its lines. The one writing of
/// the words of a note, for its laying, its events and its drawing.
fn note_words<'a>(words: &'a str, action: &'a str, warns: bool, look: &Look) -> ActionWords<'a> {
    ActionWords {
        words,
        action,
        ink: if warns { look.danger } else { look.text },
        wrap: true,
    }
}

/// The words of the note of a line, those of its button (none when empty), and whether it warns.
type NoteWords = (String, &'static str, bool);

/// What the button of the note of a line does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NoteAct {
    /// Takes the value back from the level that masks it.
    Remove(Level),
    /// Writes the value written at this level: « Write for this project » under a value of the
    /// project that masks a value of Global.
    WriteAt(Level),
    /// What the note of the state of the value does: reloads its module, turns it on.
    State(StateAct),
}

/// What the window asks the host of the engine, by its commands `setting.*`
/// (docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/002-editeur-reglages-architecture.md §3.4, §9).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum SettingsAsk {
    /// The target chosen at its head, written in the session.
    Target(WindowTarget),
    /// Values staged on lines, each by its name and in words: whether a stronger level would mask
    /// each, by a dry run.
    Foresee(Vec<(String, String)>),
    /// What would come back if the level that gives the value of a line went.
    Origin(String),
    /// The value of a line taken back from a level.
    RemoveFrom(String, Level),
    /// The value of a line moved to a level.
    MoveTo(String, Level),
    /// The words of a value written straight at a level.
    WriteAt(String, String, Level),
    /// The value of a line taken back from the file of its platform.
    RemoveFromPlatform(String),
    /// The technical name of a line put on the clipboard of the system, for a terminal (§3.5):
    /// the editor's own, asked of no host.
    CopyName(String),
    /// The module of a line switched: reloaded with those that require it, for a value that waits
    /// for it (`module.disable`, then `module.enable` of each), or turned on (`module.enable`).
    Module(String, StateAct),
    /// What a dry run foresaw of a value that waited for Apply, forgotten with it: of a line, or
    /// of every line (Cancel).
    Forget(Option<String>),
}

impl SettingsAsk {
    /// The one setting it asks about, the one of the target for [`Self::Target`]; none for what
    /// asks about several lines (each dry run, every line forgotten).
    pub(crate) fn name(&self) -> Option<&str> {
        match self {
            Self::Target(_) => Some(SettingsWindowSettings::SAVE_TARGET_NAME),
            Self::Origin(name)
            | Self::RemoveFrom(name, _)
            | Self::MoveTo(name, _)
            | Self::WriteAt(name, _, _)
            | Self::RemoveFromPlatform(name)
            | Self::Module(name, _)
            | Self::CopyName(name)
            | Self::Forget(Some(name)) => Some(name),
            Self::Foresee(_) | Self::Forget(None) => None,
        }
    }
}

/// The menu of a line, open at a right click on it, and its lines.
#[derive(Debug)]
struct LineMenu {
    menu: Menu,
    lines: MenuLines,
}

/// The lines of the menu of a line, each its words and what it asks.
#[derive(Debug)]
struct MenuLines(Vec<(String, SettingsAsk)>);

impl widgets::Lines for MenuLines {
    fn count(&self) -> usize {
        self.0.len()
    }

    fn entry(&self, index: usize) -> MenuEntry<'_> {
        MenuEntry::Item(MenuItem::new(
            self.0.get(index).map_or("", |(words, _)| words.as_str()),
        ))
    }

    fn plain(&self) -> bool {
        true
    }
}

/// A line of a page.
#[derive(Debug)]
struct Row {
    page: PageId,
    section: Option<usize>,
    /// The name its commands give it.
    name: Cow<'static, str>,
    /// Its title and its sentence, and its parts laid for them: the one place they change.
    said: said::Said,
    /// Its title and name, for the search ([`widgets::holds`], letters of either case alike).
    words: String,
    source: Source,
    control: Control,
    /// The value changed, waiting for Apply.
    staged: Option<Value>,
    /// Whether its value now is not its default.
    differs: bool,
    reset: ResetButton,
    /// Whether its setting is a whole number (written without decimals).
    whole: bool,
    /// Why the window shows it greyed, its control inactive, if it does: a setting only the files of
    /// the project set, a setting or a line of example the editor does not apply yet. Said by its
    /// tooltip.
    greyed: Option<&'static str>,
    /// Whether it is a setting only the files of the project, or the build, set: the window writes
    /// nothing to it, not even its default.
    fixed: bool,
    /// Whether its setting is marked `admin`: no program plays its parts, nor writes it.
    guarded: bool,
    /// The width of its control ([`own_width`]), measured when the page area shows it.
    width: Option<i64>,
    /// Where the host keeps its value: for a setting of the engine alone.
    kept: Kept,
}

/// Where the host keeps the value of a line of the engine, as the window last read it.
#[derive(Debug, Default)]
struct Kept {
    /// The level that gives its value, which its button takes it back from; none at its default,
    /// or for a value of a platform, a scene, a profile.
    back: Option<Level>,
    /// Where a value written goes, when it is not where the target chosen means: said by its
    /// tooltip.
    goes: Option<Level>,
    /// What gives its value, as the host last said it: its mark made again only when it moves.
    given: Option<Given>,
    /// The note under its sentence, as the host last said it, what its button does, and the press
    /// of that button.
    note: Option<LineNote>,
    /// What it says of the state of its value (a reload awaited, its module off, a limit) when
    /// the window has no note of its own for it, as the host last said it.
    state: Option<StateNote>,
    note_act: Option<NoteAct>,
    note_line: ActionLine,
    /// The words of the value waiting a dry run was last asked for: asked again when they change.
    foreseen: Option<String>,
    /// Whether the line is greyed for the trial chosen, which never writes a file in its place.
    trial_closed: bool,
}

impl Row {
    /// Whether the window sets it: not greyed.
    fn settable(&self) -> bool {
        self.greyed.is_none()
    }

    /// Whether its button that puts the default back plays, if it has one: a value of the window,
    /// not at its default (waiting for Apply or written), a setting or a line the editor does not
    /// apply yet included, which goes back to its default as any other; a shortcut, either place
    /// not at its default. None for a button that acts, for what is only shown, and for a setting
    /// only the files of the project set.
    fn reset_differs(&self) -> Option<bool> {
        match &self.control {
            Control::Capture(shortcut) => Some(shortcut.changed()),
            Control::Action(..) => None,
            _ if self.source == Source::Shown => None,
            _ if self.fixed => None,
            // A setting of the engine: its button takes the value back from the level that gives it.
            _ if matches!(self.source, Source::Engine(_)) => {
                Some(self.kept.back.is_some() || self.staged.is_some())
            }
            _ => Some(self.differs || self.staged.is_some()),
        }
    }
}

/// A section of a page: a domain of the settings of the engine; only the first of a page unfolded
/// at first.
#[derive(Debug)]
struct Section {
    page: PageId,
    title: Cow<'static, str>,
    /// The count of its lines.
    count: String,
    head: SectionHead,
}

/// What the page area shows, in order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Item {
    /// The head of a section.
    Section(usize),
    Row(usize),
    /// The warning of a combination another command holds, under its line.
    Conflict,
    /// The empty state of the page.
    Empty,
}

/// What has the keys.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Focus {
    Search,
    Row(usize),
}

/// What the editor is to do for the window.
#[derive(Debug, PartialEq)]
pub(crate) enum ConfigIntent {
    /// Nothing (the window may have changed: draw it again).
    None,
    /// Close it.
    Close,
    /// Play these calls: a setting given a value in words (`Some`), or put back to its default
    /// (`None`); then close it if `close`.
    Calls(Vec<(String, Option<String>)>, bool),
    /// Ask this question in a dialog, a window of the system over this one; its answer comes
    /// back by [`Config::answer`].
    Ask(DialogWords<'static>),
    /// Play these calls of `editor.shortcut.set`: a place of the shortcut of an action given a
    /// combination, emptied, or given back its keys by default.
    Shortcuts(Vec<(Action, usize, Held)>),
    /// Ask this of the host of the engine.
    Settings(SettingsAsk),
}

/// The window of settings, kept by the editor while it is open.
pub(crate) struct Config {
    /// The whole of its window of the system, in pixels: the system draws its frame and its bar
    /// of title, so it is all content.
    room: Rect,
    language: Language,
    search: TextField,
    nav: NavList,
    pages: Vec<Page>,
    /// The lines of the list of pages shown (the pages under a folded page left out), and the
    /// page of each.
    nav_pages: Vec<NavPage<'static>>,
    nav_map: Vec<usize>,
    /// Whether the pages under the page of the rendering are shown.
    groups_open: bool,
    page: usize,
    rows: Vec<Row>,
    sections: Vec<Section>,
    items: Vec<Item>,
    /// The height of each item, and of them all: measured when the items are made.
    heights: Vec<i64>,
    content: i64,
    /// Where its parts lie, laid out when what they show or the room changes, and the look it
    /// was laid out with (a look changed lays it out again).
    layout: WindowPlaces,
    laid_for: Option<Look>,
    /// The version of the schema of the host its lines of the engine were made from: a schema
    /// come after the window opened makes them again ([`Config::schema_moved`]).
    schema_seen: u64,
    /// The items the view shows, whole or in part, with their rectangles, in their own storage;
    /// and the scroll they were placed at, none once the items or the layout changed.
    visible: Vec<(Item, Rect)>,
    placed: Option<i64>,
    /// Where the page is scrolled to, and its bar.
    scroll: Scroller,
    focus: Option<Focus>,
    /// Its frame: its head, its foot, the part the keys are on.
    frame: WindowFrame,
    /// The parts Tab walks, as last listed ([`Config::list_stops`]), in their own storage.
    stops: Vec<WindowStop>,
    /// The words of the footer, of the search's placeholder, of the results.
    words: [&'static str; WINDOW_WORDS],
    /// The question before closing on values not applied is asked, in its own window: this one
    /// takes no input meanwhile.
    asking: bool,
    /// The words of that question.
    discard: DialogWords<'static>,
    /// Where the values are kept, as the host holds it, and whether the host has Global; whether a
    /// host serves the window (the head shows the targets); the targets' buttons, their words and
    /// what each does.
    target: WindowTarget,
    all_projects: bool,
    hosted: bool,
    target_chips: ChipRow,
    target_words: [(&'static str, &'static str); TARGET_COUNT],
    /// The words of the tooltip of what the pointer is over, when they are composed (where a value
    /// goes, what a button takes back): written in place.
    tip_words: (String, String),
    /// The dry runs asked of the values waiting, not sent yet: one question, played with an event.
    dry_runs: Vec<(String, String)>,
    /// The provenance the pointer asked meanwhile (what a button would bring back), the last
    /// bubble's: played with an event.
    origin_asked: Option<String>,
    /// What the bubble open of a mark or of a button that takes a value back was last composed
    /// for, read again: its identity, the count of the provenance of its line, the level it takes
    /// back. Composed again only when it moved.
    tip_said: Option<(u64, u32, Option<Level>)>,
    /// The menu of a line, while it is open.
    menu: Option<LineMenu>,
    /// What the pointer is over that has a tooltip: its identity and its rectangle.
    tip: Option<(u64, Rect)>,
    /// A combination captured that another command holds, while its warning shows.
    conflict: Option<Conflict>,
    /// The line whose capture of a shortcut waits for a combination, if one does: noted where a
    /// capture starts or ends ([`Config::capture_event`]), read for nothing at each pass of the
    /// loop ([`Config::capture_waits`]).
    waiting_row: Option<usize>,
    /// The key of the boost of a flight (`editor.navigation.boost_key`): a way of the flight is
    /// never given it ([`command::may_hold`]).
    boost: BoostKey,
    /// What the keys type under the layout of the keyboard, as the shortcuts of the session say it.
    signs: t3dd_platform::KeySigns,
    /// The choices of the lines of the navigation what is said of them was last written for
    /// ([`Self::describe_navigation`]).
    navigation_said: Option<[usize; navigation_profile::LINES.len()]>,
    /// The swatch of a colour was clicked since the host last looked: its picker opens, or its
    /// window comes to the front.
    colour_clicked: bool,
    /// The line whose colour its picker changes, and what that line waited for Apply before:
    /// what giving the picker up puts back.
    colour_before: Option<(usize, Option<Value>)>,
    /// The line whose text is typed, and whether a text waited for Apply on it before the edit:
    /// what Escape, or the edit validated as it began, puts back.
    typing: Option<(usize, bool)>,
    /// That text, in one room as large as a field's: it trades places with the text waiting when
    /// it is put back; with nothing waiting, the text typed waits in it, given back by Escape. An
    /// edit allocates nothing; a text typed from nothing waiting that stays waiting reserves
    /// another, once.
    typed_before: String,
    /// How many times the values of the session were written when it last read them
    /// ([`Config::follow`]).
    synced: (u64, u64, u64),
    /// A place of a shortcut changed since the session was last told ([`Config::shortcuts_told`]).
    untold: bool,
    /// The line whose field was edited when the values of the session were last read, which
    /// kept what it showed: read once its edit ends with nothing waiting.
    skipped: Option<usize>,
    /// The line a gesture of the pointer holds, from the press that began it to its end by any
    /// way (released, the keys gone, a press away, the window closed): it captures the pointer.
    held: Option<HeldLine>,
}

/// The line a gesture of the pointer holds: its rank, and the rectangle
/// of its control taken at the press, which the view keeps (it does not scroll meanwhile).
#[derive(Debug, Clone, Copy, PartialEq)]
struct HeldLine {
    index: usize,
    rect: Rect,
}

/// Fixed (structure): the identity of the tooltip of a target of where the values are kept; of a
/// line, from it; of the mark of a combination two commands hold, from it; of the button that takes
/// the value of a line back, from it.
const TIP_TARGET: u64 = 1;
/// Fixed (structure): the identity of the tooltip of the first line, past those of the choices of
/// where the values are written; that of the mark of a combination, past every line.
const TIP_ROW: u64 = 16;
const TIP_CLASH: u64 = 1 << 32;
const TIP_BACK: u64 = 1 << 33;
/// Fixed (structure): the identity of the tooltip of the mark of the level of a line, from it; of
/// its lock, from it.
const TIP_LEVEL: u64 = 1 << 34;
const TIP_LOCK: u64 = 1 << 35;

/// Where the mark of a combination two commands hold lies, before the buttons of the line at
/// `control`: a glyph of a row, centred across it.
fn clash_mark(look: &Look, control: Rect) -> Rect {
    let glyph = look.glyph_row;
    Rect::new(
        control.x - look.gap - glyph,
        control.centred_y(glyph),
        glyph,
        glyph,
    )
}

impl std::fmt::Debug for Config {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Config")
            .field("page", &self.page)
            .field("rows", &self.rows.len())
            .finish_non_exhaustive()
    }
}

/// The words of the window in `language`: its three buttons, the placeholder of its search, its
/// results.
fn window_words(language: Language) -> [&'static str; WINDOW_WORDS] {
    [
        Label::SetCancel,
        Label::SetApply,
        Label::SetOk,
        Label::SetSearch,
        Label::SetResults,
    ]
    .map(|label| label.text(language))
}

/// Fixed (structure): the buttons of the foot of the window: Cancel, Apply, OK.
const FOOT_BUTTONS: usize = 3;

/// The buttons of the foot of the window, of the words `words`: Cancel, Apply, OK.
fn foot_buttons(words: &[&'static str; WINDOW_WORDS]) -> [FootButton<'static>; FOOT_BUTTONS] {
    let button = |role, words, kind| FootButton {
        role,
        words,
        glyph: None,
        kind,
    };
    let [cancel, apply, ok, ..] = *words;
    [
        button(FootRole::Cancel, cancel, ButtonKind::Neutral),
        button(FootRole::Apply, apply, ButtonKind::Neutral),
        button(FootRole::Act, ok, ButtonKind::Primary),
    ]
}

/// The words of `choices` in `language`.
fn choice_words(choices: &[Choice], language: Language) -> Vec<&'static str> {
    choices.iter().map(|choice| choice.text(language)).collect()
}

/// Fixed (structure): the decimals a slider writes its value with.
const SLIDER_DECIMALS: usize = 2;

/// `words` become those of the value `value` of a slider, its decimal sign the one of the regional
/// formats: written in their room, which a drag reuses at each step.
fn write_slider_words(words: &mut String, value: f64) {
    words.clear();
    let _ = widgets::write_number(words, value, SLIDER_DECIMALS, crate::labels::decimal_sign());
}

/// The words of a value a command carries.
fn value_words(value: &Value, whole: bool) -> Option<String> {
    Some(match value {
        Value::Bool(on) => on.to_string(),
        Value::Choice(rank) => rank.to_string(),
        Value::Number(number) if whole => format!("{number:.0}"),
        Value::Number(number) => number.to_string(),
        Value::Text(text) => text.clone(),
        Value::Color(color) => {
            let mut words = String::new();
            write_colour(&mut words, *color);
            words
        }
        Value::None => return None,
    })
}

/// Writes after `out` the default of the line of example `row` as a person reads it in
/// `language`, from its declaration alone ([`sample_data::SampleRow::default`]), with no storage
/// of its own: a number as the window writes it ([`settings_origin::write_readable_number`]; its
/// unit stands in its field), a choice by its words, a switch by the words of its state, an empty
/// text by the word that says it, a text and a colour as they are. Whether it has one: not a
/// button that acts.
fn write_default_words(out: &mut String, row: &sample_data::SampleRow, language: Language) -> bool {
    match (row.default, row.kind) {
        (Initial::Choice(rank), Kind::Choice(choices)) => {
            let Some(choice) = choices.get(usize::from(rank)) else {
                return false;
            };
            out.push_str(choice.text(language));
        }
        (Initial::Number(number), _) => {
            settings_origin::write_readable_number(out, number, crate::labels::decimal_sign());
        }
        (Initial::Bool(on), _) => out.push_str(settings_origin::switch_words(on, language)),
        (Initial::Text(""), _) => out.push_str(Label::ValueEmpty.text(language)),
        (Initial::Text(text), _) => out.push_str(text),
        (Initial::Color(color), _) => write_colour(out, color),
        (Initial::Choice(_) | Initial::None, _) => return false,
    }
    true
}

impl Config {
    /// The window, open on `page` (the first when none), over an editor of `bounds`, its lines
    /// read from `session`. Off the images: it allocates.
    pub(crate) fn open(
        session: &Session,
        (language, look, text): (Language, &Look, &Text),
        bounds: Rect,
        page: Option<PageId>,
    ) -> Self {
        let mut pages = Vec::new();
        for decl in &PAGES {
            pages.push(Page {
                id: decl.id,
                title: decl.title.text(language),
                about: decl.about.map_or("", |about| about.text(language)),
                group: None,
            });
            // The groups of the rendering, each a page under it.
            if decl.id == PageId::Rendering {
                for (group, label) in RENDER_GROUPS.iter().enumerate() {
                    pages.push(Page {
                        id: PageId::Rendering,
                        title: label.text(language),
                        about: "",
                        group: Some(group),
                    });
                }
            }
        }
        let mut config = Self {
            boost: session.settings.followed().navigation.now().boost_key,
            signs: *session.shortcuts.signs(),
            navigation_said: None,
            room: bounds,
            language,
            search: TextField::new(FieldKind::WindowSearch, "", SEARCH_BYTES),
            nav: NavList::default().with_wide_lines(),
            page: page
                .and_then(|id| pages.iter().position(|known| known.id == id))
                .unwrap_or(0),
            pages,
            nav_pages: Vec::new(),
            nav_map: Vec::new(),
            groups_open: false,
            rows: Vec::new(),
            sections: Vec::new(),
            items: Vec::new(),
            heights: Vec::new(),
            content: 0,
            layout: WindowPlaces::default(),
            laid_for: None,
            visible: Vec::new(),
            placed: None,
            scroll: Scroller::default(),
            focus: None,
            frame: WindowFrame::WINDOW,
            stops: Vec::new(),
            words: window_words(language),
            asking: false,
            discard: DialogWords {
                title: Label::SetDiscardTitle.text(language),
                message: Label::SetDiscardBody.text(language),
                confirm: Label::SetDiscard.text(language),
                cancel: Label::SetCancel.text(language),
            },
            target: WindowTarget::Auto,
            all_projects: false,
            hosted: session.settings.absent().is_none(),
            target_chips: ChipRow::new(TARGET_COUNT),
            target_words: TARGETS.map(|target| target_label(target, language)),
            tip_words: (String::new(), String::new()),
            dry_runs: Vec::new(),
            origin_asked: None,
            tip_said: None,
            menu: None,
            tip: None,
            conflict: None,
            waiting_row: None,
            colour_clicked: false,
            colour_before: None,
            typing: None,
            typed_before: text_room(),
            synced: (0, 0, 0),
            untold: false,
            skipped: None,
            held: None,
            schema_seen: session.settings.schema_version(),
        };
        config.add_samples(&session.samples, &session.settings);
        config.add_specials();
        config.add_engine(&session.settings);
        config.list_pages();
        config.sync(session);
        // Opened on its page as when its line is chosen: the page of the rendering with its groups.
        config.choose(config.page, text, look);
        config
    }

    /// Makes the lines of the list of pages: every page, those under the page of the rendering
    /// only while it is open.
    fn list_pages(&mut self) {
        self.nav_pages.clear();
        self.nav_map.clear();
        for (index, page) in self.pages.iter().enumerate() {
            if page.group.is_some() && !self.groups_open {
                continue;
            }
            let fold =
                (page.id == PageId::Rendering && page.group.is_none()).then_some(self.groups_open);
            self.nav_pages.push(NavPage {
                answer: (None, page.title),
                depth: usize::from(page.group.is_some()),
                fold,
            });
            self.nav_map.push(index);
        }
    }

    /// The line of the list that shows the page chosen; none while a search shows its results.
    fn nav_chosen(&self) -> usize {
        if self.searching() {
            return usize::MAX;
        }
        self.nav_map
            .iter()
            .position(|page| *page == self.page)
            .unwrap_or(usize::MAX)
    }

    /// What the list of pages meant: a page chosen, or the pages under one shown or folded.
    fn nav_intent(&mut self, intent: NavIntent, text: &Text, look: &Look) -> bool {
        match intent {
            NavIntent::Chosen(line) => {
                if let Some(page) = self.nav_map.get(line).copied() {
                    self.choose(page, text, look);
                }
                true
            }
            NavIntent::Fold(_, open) => {
                self.groups_open = open;
                // Folded while one of its groups shows: its page is chosen, as in a tree of files.
                let group = self
                    .pages
                    .get(self.page)
                    .is_some_and(|page| page.group.is_some());
                if !open
                    && group
                    && let Some(parent) = self
                        .pages
                        .iter()
                        .position(|page| page.id == PageId::Rendering && page.group.is_none())
                {
                    self.show_line(parent, text, look);
                }
                self.list_pages();
                true
            }
            NavIntent::None => false,
        }
    }

    /// The lines of example.
    fn add_samples(&mut self, samples: &Samples, settings: &EngineSettings) {
        let language = self.language;
        for (rank, row) in sample_data::ROWS.iter().enumerate() {
            let mut control = match row.kind {
                Kind::Toggle => Control::Toggle(Toggle::new(), false),
                Kind::Choice(choices) => {
                    Control::Choice(Select::default(), choice_words(choices, language), 0)
                }
                Kind::Number {
                    min,
                    max,
                    step,
                    decimals,
                    unit,
                } => Control::Number(
                    NumberField::new(0.0),
                    NumberSpec {
                        min,
                        max,
                        // Its unit, declared with its line, written by its field.
                        ..NumberSpec::new(step, decimals).unit(unit.words(language))
                    },
                ),
                Kind::Slider { min, max, step } => Control::Slider(
                    Slider::default(),
                    SliderSpec::new(min, max, step),
                    0.0,
                    String::new(),
                ),
                Kind::Text => Control::Text(TextField::new(FieldKind::Text, "", TEXT_BYTES)),
                Kind::Color => {
                    let color = match row.default {
                        sample_data::Initial::Color(color) => color,
                        _ => Pixel::default(),
                    };
                    // The line has the button that puts the default back: not the field. Its
                    // swatch alone, as the web editor's.
                    let mut field = ColorField::new(color, None);
                    field.swatch_only = true;
                    Control::Color(Box::new(field))
                }
                Kind::Action(words) => {
                    let mut state = ButtonState::default();
                    state.set_disabled(true);
                    Control::Action(state, words.text(language))
                }
            };
            let title = row.title.text(language);
            // A line whose setting has nothing to act on yet is greyed, its reason said.
            let greyed = GREYED_LINES
                .iter()
                .find(|(line, _)| *line == row.name)
                .map(|(_, why)| why.text(language));
            if greyed.is_some() {
                disable(&mut control);
            }
            self.rows.push(Row {
                page: row.page,
                section: None,
                name: Cow::Borrowed(row.name),
                said: said::Said::new(
                    Cow::Borrowed(title),
                    Help::Static(row.help.map_or("", |help| help.text(language))),
                ),
                // The setting of the engine it writes, if any, found by its name too.
                words: match Samples::setting_of(rank) {
                    Some(setting) => format!("{title} {} {setting}", row.name),
                    None => format!("{title} {}", row.name),
                },
                source: Source::Sample(rank),
                control,
                staged: None,
                differs: samples.changed_in(rank, settings),
                reset: ResetButton::default(),
                whole: false,
                greyed,
                fixed: false,
                guarded: false,
                width: None,
                kept: Kept::default(),
            });
        }
    }

    /// The lines of the pages of the accounts, of the devices and of the shortcuts: shown, not set.
    fn add_specials(&mut self) {
        let language = self.language;
        let mut shown = |page, title: Cow<'static, str>, help: &'static str, control| {
            let words = title.to_string();
            self.rows.push(Row {
                page,
                section: None,
                name: Cow::Borrowed(""),
                said: said::Said::new(title, Help::Static(help)),
                words,
                source: Source::Shown,
                control,
                staged: None,
                differs: false,
                reset: ResetButton::default(),
                whole: false,
                greyed: None,
                fixed: false,
                guarded: false,
                width: None,
                kept: Kept::default(),
            });
        };
        for account in sample_data::ACCOUNTS {
            let state = if account.active {
                Label::AccountActive
            } else {
                Label::AccountOff
            };
            let mut button = ButtonState::default();
            button.set_disabled(true);
            shown(
                PageId::Account,
                Cow::Owned(format!("{} · {}", account.service, account.name)),
                state.text(language),
                Control::Action(button, Label::AccountUse.text(language)),
            );
        }
        for device in sample_data::DEVICES {
            shown(
                PageId::Input,
                Cow::Borrowed(device.text(language)),
                Label::DevicesDetected.text(language),
                Control::None,
            );
        }
        shown(
            PageId::Input,
            Cow::Borrowed(Label::DeviceNoGamepad.text(language)),
            "",
            Control::None,
        );
        shown(
            PageId::Input,
            Cow::Borrowed(Label::GameControls.text(language)),
            Label::GameControlsHelp.text(language),
            Control::None,
        );
        // The keys of the profile of the navigation given back to every action.
        shown(
            PageId::Shortcuts,
            Cow::Borrowed(Label::ShortcutsRestore.text(language)),
            Label::ShortcutsRestoreHelp.text(language),
            Control::Action(
                ButtonState::default(),
                Label::ShortcutsRestoreButton.text(language),
            ),
        );
        // Each action a key plays, its places as their defaults until the session is read.
        for action in command::BOUND {
            let context = action.context();
            let scope = match context {
                KeyContext::View => Label::ScopeScene,
                KeyContext::Everywhere => Label::ScopeGlobal,
                KeyContext::Flight => Label::ScopeFlight,
            };
            shown(
                PageId::Shortcuts,
                Cow::Borrowed(action.label().text(language)),
                scope.text(language),
                Control::Capture(Box::new(Shortcut {
                    captures: [KeyCapture::default(); SLOTS],
                    slots: [Held::Default; SLOTS],
                    told: [Held::Default; SLOTS],
                    defaults: command::defaults(action),
                    context,
                    action,
                    clash: [false; SLOTS],
                })),
            );
        }
        self.find_clashes();
    }

    /// The settings of the engine, a section per domain, on the page that names their domain; the
    /// bounds of the caches of the text in a section of their own. A setting a line of example
    /// writes and shows (the scale of the text, by « Text size ») has no line of its own.
    fn add_engine(&mut self, settings: &EngineSettings) {
        // Without the host of the engine, the window says it, and why, at the head of its first
        // page: never an empty page in silence (D11).
        let unavailable = settings
            .absent()
            .map(|why| (Label::EngineHostAbsent, why))
            .or_else(|| {
                settings
                    .unreadable()
                    .map(|why| (Label::EngineSettingsUnreadable, why))
            });
        if let Some((said, why)) = unavailable {
            let title = said.text(self.language);
            self.rows.push(Row {
                page: PageId::General,
                section: None,
                name: Cow::Borrowed(""),
                said: said::Said::new(
                    Cow::Borrowed(title),
                    Help::Shared(std::sync::Arc::from(why)),
                ),
                words: title.to_owned(),
                source: Source::Shown,
                control: Control::None,
                staged: None,
                differs: false,
                reset: ResetButton::default(),
                whole: false,
                greyed: None,
                fixed: false,
                guarded: false,
                width: None,
                kept: Kept::default(),
            });
        }
        let ways = NumberWays::of(settings.followed().editor.now());
        // The lines of each section, counted as they come.
        let mut counts = vec![0_usize; self.sections.len()];
        let written_by_a_line: Vec<&str> = (0..sample_data::ROWS.len())
            .filter_map(Samples::engine_setting)
            .collect();
        // The editor's own lines first: on the page General, its section comes first, open.
        let own_first = |own: bool| {
            settings.names().filter(move |name| {
                OWN_DOMAINS.contains(&name.split('.').next().unwrap_or_default()) == own
            })
        };
        for name in own_first(true).chain(own_first(false)) {
            let Some(key) = settings.key(name) else {
                continue;
            };
            let mirrored = sample_data::MIRRORED
                .iter()
                .any(|(_, setting, _)| *setting == name);
            if written_by_a_line.contains(&name) || mirrored {
                continue;
            }
            let domain = name.split('.').next().unwrap_or_default();
            // The editor's own settings are filed by the category their declaration gives (a
            // page of the window), each set a section; the engine's by their domain.
            let category = settings.category(key);
            let own = OWN_DOMAINS.contains(&domain);
            let page = named_page(domain, category).unwrap_or(FALLBACK);
            let title = if category == Some(TEXT_MEMORY) {
                Label::SectionTextMemory.text(self.language)
            } else if own {
                let set = name.rsplit_once('.').map_or(domain, |(set, _)| set);
                EngineSettings::set_title(set).unwrap_or(set)
            } else {
                domain
            };
            let section = match self
                .sections
                .iter()
                .position(|section| section.page == page && section.title == title)
            {
                Some(found) => found,
                None => {
                    // The first section of a page opens unfolded, the others folded.
                    let first = !self.sections.iter().any(|section| section.page == page);
                    self.sections.push(Section {
                        page,
                        title: Cow::Owned(title.to_owned()),
                        count: String::new(),
                        head: SectionHead::new(first),
                    });
                    counts.push(0);
                    self.sections.len() - 1
                }
            };
            if let Some(count) = counts.get_mut(section) {
                *count += 1;
            }
            let declared = settings.declared(key);
            // The unit of its value, in the words of the language: written by its field or its
            // slider, never by the window.
            let unit = declared.map_or("", |declared| unit_words(&declared.unit, self.language));
            let slider = declared.and_then(|declared| declared.display)
                == Some(t3dd_reflect::EditorDisplay::Slider);
            // Its bounds, when both are finite: what a slider runs between.
            let bounded = settings
                .range(key)
                .filter(|(min, max)| min.is_finite() && max.is_finite());
            let (mut control, whole) = match settings.kind(key) {
                Some(LineKind::Bool) => (Control::Toggle(Toggle::new(), false), false),
                Some(LineKind::Choice | LineKind::MaybeChoice) => {
                    // A choice the engine has not yet says so on its line.
                    let options = settings
                        .choices(key)
                        .iter()
                        .map(|variant| match *variant {
                            ABSENT => Label::ValueAbsent.text(self.language),
                            "true" => settings_origin::switch_words(true, self.language),
                            "false" => settings_origin::switch_words(false, self.language),
                            _ => BLOCKED_CHOICES
                                .iter()
                                .find(|(setting, choice, _)| *setting == name && choice == variant)
                                .map_or(*variant, |(.., said)| said.text(self.language)),
                        })
                        .collect();
                    (Control::Choice(Select::default(), options, 0), false)
                }
                // A whole number its declaration shows as a slider, between its bounds.
                Some(LineKind::Whole { .. }) if slider && bounded.is_some() => {
                    let (min, max) = bounded.unwrap_or_default();
                    (engine_pair((min, max), true, (unit, ways)), true)
                }
                Some(LineKind::Whole { .. }) => {
                    let (min, max) = settings.range(key).unwrap_or((0.0, f64::from(u32::MAX)));
                    let spec = NumberSpec {
                        min,
                        max,
                        exact_typing: true,
                        ..NumberSpec::new(1.0, 0).unit(unit)
                    };
                    (Control::Number(NumberField::new(0.0), spec), true)
                }
                // A decimal between two bounds: a slider (§3.5) and the field its value is typed
                // in exactly, as wide as its widest value.
                Some(LineKind::Decimal) if bounded.is_some() => {
                    let (min, max) = bounded.unwrap_or_default();
                    (engine_pair((min, max), false, (unit, ways)), false)
                }
                Some(LineKind::Decimal) => {
                    let range = settings
                        .range(key)
                        .unwrap_or((f64::NEG_INFINITY, f64::INFINITY));
                    let spec = decimal_spec(range, (unit, ways));
                    (Control::Number(NumberField::new(0.0), spec), false)
                }
                Some(LineKind::Text | LineKind::WideWhole { .. }) => (
                    Control::Text(TextField::new(FieldKind::Text, "", TEXT_BYTES)),
                    false,
                ),
                Some(LineKind::Shaped) if let Some(shape) = settings.shape(key) => {
                    let field = ShapedField::new(shape, (unit, ways), self.language);
                    (Control::Shaped(Box::new(field)), false)
                }
                _ => (Control::Readout(String::new()), false),
            };
            let (numbers, count) = match settings.kind(key) {
                Some(LineKind::Whole { .. } | LineKind::Decimal) => (settings.range(key), None),
                _ => settings.shape(key).map_or((None, None), Shape::bounds),
            };
            let bounds = settings_origin::bounds_words(numbers, count, self.language);
            // Only the files of the project set it, or the editor does not read it: said, never in
            // silence.
            let why = settings.greyed(key);
            let fixed = matches!(
                why,
                Some(Label::SetByPlatformOrScene | Label::SetFixedByBuild)
            );
            let greyed = why.map(|why| why.text(self.language));
            if greyed.is_some() {
                disable(&mut control);
            }
            let help = Help::Shared(settings.help(key));
            // Its title, its technical name in small under its sentence (none when the title is
            // that name: a declaration without a title), the lock of a setting of administration.
            let title = declared.and_then(|declared| declared.title);
            let technical = Cow::Owned(title.map_or_else(String::new, |_| name.to_owned()));
            let glyph = declared
                .is_some_and(|declared| declared.admin)
                .then_some(Icon::Padlock);
            let said = said::Said::new(
                title.map_or_else(|| Cow::Owned(name.to_owned()), Cow::Borrowed),
                help,
            )
            .with(technical, glyph)
            .bounded(bounds);
            self.rows.push(Row {
                page,
                section: Some(section),
                words: match title {
                    Some(title) => format!("{title} {name}"),
                    None => name.to_owned(),
                },
                said,
                name: Cow::Owned(name.to_owned()),
                source: Source::Engine(key),
                control,
                staged: None,
                differs: false,
                reset: ResetButton::default(),
                whole,
                greyed,
                fixed,
                guarded: declared.is_some_and(|declared| declared.admin),
                width: None,
                kept: Kept::default(),
            });
        }
        for (section, count) in self.sections.iter_mut().zip(counts) {
            section.count = count.to_string();
        }
    }

    /// Whether the schema of the host came, or could not be read, since the lines of the engine
    /// were made: the window is then made again, what waits in it kept ([`Config::in_language`]).
    pub(crate) fn schema_moved(&self, session: &Session) -> bool {
        self.schema_seen != session.settings.schema_version()
    }

    /// Reads the values again from `session` if a value was written there since it last read
    /// them (a command of the terminal, of MCP, of the window); whether it did: the window then
    /// shows them. Nothing when other commands played.
    pub(crate) fn follow(&mut self, session: &Session) -> bool {
        if self.synced == Self::versions(session) {
            return false;
        }
        self.sync(session);
        true
    }

    /// How many times the values of `session` were written: of example, of the engine, of the
    /// shortcuts.
    fn versions(session: &Session) -> (u64, u64, u64) {
        (
            session.samples.version(),
            session.settings.version(),
            session.shortcuts.version(),
        )
    }

    /// Reads the value of every line from `session`, but those changed and waiting, and the one
    /// being edited, which is read once its edit ends ([`Config::read_skipped`]).
    pub(crate) fn sync(&mut self, session: &Session) {
        self.boost = session.settings.followed().navigation.now().boost_key;
        self.signs = *session.shortcuts.signs();
        let shortcuts_moved = self.synced.2 != session.shortcuts.version();
        self.synced = Self::versions(session);
        self.skipped = None;
        self.read_targets(session);
        for (index, row) in self.rows.iter_mut().enumerate() {
            // A line edited or in a gesture (a field typed, a rail or a box dragged) keeps what
            // it shows: read once the gesture ends ([`Self::read_skipped`]).
            if self.held.is_some_and(|held| held.index == index) || typing(&row.control) {
                self.skipped = Some(index);
                continue;
            }
            if row.staged.is_none() && read_row(row, session, self.language) {
                self.laid_for = None;
            }
        }
        if shortcuts_moved {
            self.find_clashes();
        }
        self.compose_open_tip(session);
    }

    /// Reads from `session` where the values are kept, and for each line of the engine the level
    /// that gives its value, where a value written goes, and its note: a line whose note changed
    /// takes new words, laid again at the next drawing.
    fn read_targets(&mut self, session: &Session) {
        let settings = &session.settings;
        let head = (
            settings.target(),
            settings.has_all_projects(),
            settings.absent().is_none(),
        );
        if head != (self.target, self.all_projects, self.hosted) {
            let moved = head.0 != self.target;
            (self.target, self.all_projects, self.hosted) = head;
            self.laid_for = None;
            if moved {
                self.foresee_again();
            }
        }
        for row in &mut self.rows {
            let Source::Engine(key) = row.source else {
                continue;
            };
            let given = settings.given(key);
            row.kept.back = match given {
                Some(Given::Level(level)) => Some(*level),
                _ => None,
            };
            // The mark of the level that gives its value: made again only when what gives it
            // moved, laid again only when its words moved.
            if given != row.kept.given.as_ref() {
                row.kept.given = given.cloned();
                let mark = given.map(|given| level_mark(given, self.language));
                if mark.as_ref().map(|(words, ink)| (words.as_ref(), *ink)) != row.said.level() {
                    row.said.set_level(mark);
                    self.laid_for = None;
                }
            }
            row.kept.goes = settings
                .placed_for(key, head.0)
                .filter(|placed| !placed.as_chosen)
                .map(|placed| placed.level);
            // The trial chosen greys a line the session does not hold, with why; another target
            // gives it back.
            let closed = head.0 == WindowTarget::Trial
                && settings.settable(key)
                && settings.placed_for(key, head.0).is_none();
            if closed != row.kept.trial_closed && (row.greyed.is_none() || row.kept.trial_closed) {
                row.kept.trial_closed = closed;
                row.greyed = closed.then(|| Label::TrialNotTaken.text(self.language));
                set_disabled(&mut row.control, closed);
                self.navigation_said = None;
                self.laid_for = None;
            }
            // The window's own note first (born of a gesture, gone at the next), else what the
            // host says of the state of the value.
            let note = settings.note(key);
            let state = settings.state_note(key);
            if note == row.kept.note.as_ref() && state == row.kept.state.as_ref() {
                continue;
            }
            row.kept.note = note.cloned();
            row.kept.state = state.cloned();
            let language = self.language;
            let said = line_note(row.kept.note.as_ref(), row.kept.state.as_ref(), language);
            let (words, act) = said.map_or((None, None), |(words, act)| (Some(words), act));
            // A line with nothing more to say takes back what the navigation says under it.
            if words.is_none() {
                self.navigation_said = None;
            }
            row.said.set_note(words);
            row.kept.note_act = act;
            row.kept.note_line = ActionLine::default();
            self.laid_for = None;
        }
    }

    /// The line a reading of `session` skipped while it was edited shows its value there, once
    /// its edit ended with nothing waiting (given up, or left as it was).
    fn read_skipped(&mut self, session: &Session) {
        let Some(index) = self.skipped else {
            return;
        };
        // Still held by the pointer, or typed in: read at its end. A focus alone keeps nothing.
        let typed = self.rows.get(index).is_some_and(|row| typing(&row.control));
        if self.held.is_some_and(|held| held.index == index) || typed {
            return;
        }
        self.skipped = None;
        if let Some(row) = self.rows.get_mut(index)
            && row.staged.is_none()
            && read_row(row, session, self.language)
        {
            self.laid_for = None;
        }
    }

    /// Whether the search holds words.
    fn searching(&self) -> bool {
        !self.search.text().trim().is_empty()
    }

    /// Makes the list of what the page area shows (the page chosen, or what the search finds),
    /// measures it and lays the window out: the one place they change. In the storage they
    /// already have.
    fn show(&mut self, text: &Text, look: &Look) {
        self.items.clear();
        if self.searching() {
            let searched = self.search.text();
            for (index, row) in self.rows.iter().enumerate() {
                if row.source != Source::Shown && widgets::holds(&row.words, searched) {
                    self.items.push(Item::Row(index));
                }
            }
        } else if let Some(page) = self.pages.get(self.page).copied() {
            for (index, row) in self.rows.iter().enumerate() {
                if row.page == page.id && row.section.is_none() {
                    self.items.push(Item::Row(index));
                }
            }
            for (index, section) in self.sections.iter().enumerate() {
                // The sections of the engine of the page of the rendering are on it, not on the
                // pages of its groups.
                if section.page != page.id || page.group.is_some() {
                    continue;
                }
                self.items.push(Item::Section(index));
                if section.head.open {
                    let before = self.items.len();
                    for (rank, row) in self.rows.iter().enumerate() {
                        if row.section == Some(index) {
                            self.items.push(Item::Row(rank));
                        }
                    }
                    // A section with nothing the engine has yet says so.
                    if self.items.len() == before {
                        self.items.push(Item::Empty);
                    }
                }
            }
        }
        // A page with nothing yet, or a search that finds nothing, says so.
        if self.items.is_empty() {
            self.items.push(Item::Empty);
        }
        // The warning of a combination another command holds, under the line of its capture.
        if let Some(conflict) = &self.conflict
            && let Some(at) = self
                .items
                .iter()
                .position(|item| *item == Item::Row(conflict.row))
        {
            self.items.insert(at + 1, Item::Conflict);
        }
        // The width of a control holds for one look and one text: measured once for them.
        if self.laid_for.as_ref() != Some(look) {
            self.forget_measures();
        }
        // The lines are laid at the width of the view, laid out first.
        self.layout = self.framed(|spec| self.frame.places((text, look), self.room, spec));
        let width = self.line_width(look);
        self.heights.clear();
        for rank in 0..self.items.len() {
            let item = self.items[rank];
            let height = match item {
                Item::Section(_) => look.control,
                Item::Row(index) => self.rows.get_mut(index).map_or(0, |row| {
                    if row.width.is_none() {
                        row.width = own_width(&mut row.control, (text, look));
                    }
                    if let Control::Shaped(shaped) = &row.control
                        && shaped.field.is_tall()
                    {
                        row.said.set_body(shaped.field.height(look));
                    }
                    row.said.laid((text, look), width).row.h
                }),
                Item::Conflict => look.control + look.setting_padding,
                Item::Empty => look.empty_width,
            };
            self.heights.push(height);
        }
        self.content = self.heights.iter().sum();
        self.laid_for = Some(*look);
        self.placed = None;
        self.scroll_to(self.scroll.offset);
    }

    /// Scrolls the page to `offset`, brought within its lines.
    fn scroll_to(&mut self, offset: i64) {
        self.scroll.offset = widgets::scroll_bounded(offset, self.content, self.layout.content.h);
    }

    /// Forgets what was measured of every line, the width of its control and its parts: measured
    /// and laid again when shown.
    fn forget_measures(&mut self) {
        for row in &mut self.rows {
            row.width = None;
            row.said.forget();
        }
    }

    /// Lays the window out again if `look` is not the one it was laid out with.
    fn laid(&mut self, text: &Text, look: &Look) {
        if self.laid_for.as_ref() != Some(look) {
            self.show(text, look);
        }
    }

    /// The width of the lines: the view's, less the room of its bar of scrolling (it is drawn over
    /// the content: what scrolls keeps its place).
    fn line_width(&self, look: &Look) -> i64 {
        let view = self.layout.content;
        (view.w - look.scroll_thumb.0 - crate::numbers::TWICE * look.scroll_inset).max(0)
    }

    /// The parts of the line `index` drawn at `rect`: those laid when the page was shown, moved
    /// there, nothing measured again.
    fn line_at(&self, index: usize, rect: Rect) -> SettingLine {
        self.rows
            .get(index)
            .map_or_else(SettingLine::default, |row| {
                row.said.line().at((rect.x, rect.y))
            })
    }

    /// What its frame holds, given to `play`: its title, its column, the title of the page (or that
    /// of the results of the search) with the choices of where the values go and what the page is
    /// for, its buttons.
    fn framed<T>(&self, play: impl FnOnce(&FrameSpec<'_>) -> T) -> T {
        let (title, about) = if self.searching() {
            (self.words[4], "")
        } else {
            self.pages
                .get(self.page)
                .map_or(("", ""), |page| (page.title, page.about))
        };
        let actions: [_; TARGET_COUNT] = std::array::from_fn(|index| {
            (self.hosted && self.target_shown(index)).then_some(self.target_words[index].0)
        });
        let buttons = foot_buttons(&self.words);
        play(&FrameSpec {
            title: Label::SetTitle.text(self.language),
            column: Some(ColumnSpec::default()),
            page: Some(PageSpec {
                title,
                actions: &actions,
                help: &[about],
            }),
            foot: Some(FootSpec {
                note: "",
                buttons: &buttons,
            }),
        })
    }

    /// Takes `event` for its head: the button of the window drawn there that is pressed, where the
    /// system draws none.
    pub(crate) fn head_button(&mut self, event: Event<'_>, look: &Look) -> Option<WindowButton> {
        self.frame.event_head(event, look, &self.layout)
    }

    /// Where its parts lie, for the test that compares every window.
    #[cfg(test)]
    pub(crate) const fn places(&self) -> &widgets::WindowPlaces {
        &self.layout
    }

    /// The least size its window needs for its frame in `language`, in pixels: its column, every
    /// button of its foot.
    pub(crate) fn least_size(language: Language, setup: (&Text, &Look)) -> (i64, i64) {
        let spec = FrameSpec {
            title: "",
            column: Some(ColumnSpec::default()),
            page: Some(PageSpec::default()),
            foot: Some(FootSpec {
                note: "",
                buttons: &foot_buttons(&window_words(language)),
            }),
        };
        WindowFrame::WINDOW.least(setup, &spec, (0, 0))
    }

    /// Whether the head shows the target `index`: Global only once the host has its source.
    fn target_shown(&self, index: usize) -> bool {
        TARGETS.get(index) != Some(&WindowTarget::AllProjects) || self.all_projects
    }

    /// Shows the page `page`, as its line of the list chosen would.
    pub(crate) fn show_page(&mut self, page: PageId, (text, look): (&Text, &Look)) {
        if let Some(line) = self.pages.iter().position(|known| known.id == page) {
            self.choose(line, text, look);
        }
    }

    /// The page shown, if one is (not the results of a search).
    pub(crate) fn page_id(&self) -> Option<PageId> {
        self.pages.get(self.page).map(|page| page.id)
    }

    /// The target of where the values are kept, as the head of the window shows it.
    #[cfg(test)]
    pub(crate) fn target(&self) -> WindowTarget {
        self.target
    }

    /// The same window in `language`, at the same place: the values waiting for Apply and the
    /// shortcuts captured kept and shown, the same page, search, sections, scroll and question;
    /// the rest read again from `session`. What the language changed by Apply on its line, or by
    /// a command, leads to. Off the images.
    pub(crate) fn in_language(
        mut self,
        session: &Session,
        (language, look, text): (Language, &Look, &Text),
        bounds: Rect,
    ) -> Self {
        // A gesture under way puts down its value, and an edit ends as a press away ends it:
        // what was dragged or typed waits, carried below.
        self.end_gesture((text, look));
        self.lose_focus(text, look);
        let mut config = Self::open(session, (language, look, text), bounds, None);
        config.keep_from(self, (text, look));
        config
    }

    /// Takes from `before`, the same window in another language, what the person did in it and
    /// did not apply. Its lines are made from the same session, in the same order.
    fn keep_from(&mut self, before: Self, (text, look): (&Text, &Look)) {
        // The lines found again by their names: a new schema of the host may have moved the lines
        // of the engine and their keys; only those that hold something to carry are looked for.
        // A line is the one at its place when it is the same, else the first that is.
        let same = |row: &Row, was: &Row| {
            row.name == was.name
                && match (row.source, was.source) {
                    (Source::Engine(_), Source::Engine(_)) => true,
                    (now, then) => now == then,
                }
        };
        let carried =
            before.rows.into_iter().enumerate().filter(|(_, was)| {
                was.staged.is_some() || matches!(was.control, Control::Capture(_))
            });
        // The names whose value waiting was carried: their dry runs go on.
        let mut values_carried: Vec<String> = Vec::new();
        for (index, was) in carried {
            // Looked for past its place only after a new schema, for the few lines that carry.
            let found = self
                .rows
                .get(index)
                .filter(|row| same(row, &was))
                .map(|_| index)
                .or_else(|| self.rows.iter().position(|row| same(row, &was)));
            let Some(row) = found.and_then(|index| self.rows.get_mut(index)) else {
                continue;
            };
            if let Some(value) = was.staged {
                show_value(&mut row.control, &value);
                row.staged = Some(value);
                row.kept.foreseen = was.kept.foreseen;
                values_carried.push(row.name.to_string());
            }
            if let (Control::Capture(now), Control::Capture(then)) = (&mut row.control, was.control)
            {
                now.slots = then.slots;
            }
        }
        self.find_clashes();
        for (section, was) in self.sections.iter_mut().zip(&before.sections) {
            section.head = was.head;
        }
        self.groups_open = before.groups_open;
        self.list_pages();
        self.page = before.page;
        self.search.set(before.search.text());
        self.asking = before.asking;
        // The dry runs asked of the values carried, and the provenance a bubble asked, not sent
        // yet, go on, for the lines the window has still.
        let still = |name: &str, rows: &[Row]| rows.iter().any(|row| row.name == name);
        let carried: Vec<(String, String)> = before
            .dry_runs
            .into_iter()
            .filter(|(name, _)| values_carried.contains(name))
            .collect();
        self.dry_runs.extend(carried);
        self.origin_asked = before.origin_asked.filter(|name| still(name, &self.rows));
        (self.nav, self.scroll) = (before.nav, before.scroll);
        self.show(text, look);
        if let Some(held) = before.conflict {
            self.warn_held(
                (held.row, held.slot),
                held.holder,
                held.combination,
                (text, look),
            );
        }
    }

    /// Its window of the system is now `bounds` large: the page is laid out again. Nothing when
    /// the size did not change.
    pub(crate) fn resize(&mut self, bounds: Rect, text: &Text, look: &Look) {
        if bounds != self.room {
            // The lines laid again: the gesture of the pointer ends first, its rectangle gone.
            self.end_gesture((text, look));
            self.room = bounds;
            self.show(text, look);
        }
    }

    /// The text changed its size: the page is laid out again, where it is, its controls measured
    /// again.
    pub(crate) fn text_resized(&mut self, text: &Text, look: &Look) {
        self.forget_measures();
        self.show(text, look);
    }

    /// The value waiting for Apply on the line named `name`, in words, if one waits.
    #[cfg(test)]
    pub(crate) fn staged_words(&self, name: &str) -> Option<String> {
        let row = self.rows.iter().find(|row| row.name == name)?;
        value_words(row.staged.as_ref()?, row.whole)
    }

    /// The words of the note of the line named `name` and those of its button, if it has one.
    #[cfg(test)]
    pub(crate) fn note_of(&self, name: &str) -> Option<(&str, &str)> {
        let row = self.rows.iter().find(|row| row.name == name)?;
        row.said.note().map(|(words, action, _)| (words, action))
    }

    /// The tooltip of what the pointer is over: where it is, and what it says.
    pub(crate) fn tip(&self) -> Option<(Rect, widgets::Tip<'_>)> {
        let (id, rect) = self.tip?;
        let (name, explains) = if id >= TIP_BACK {
            (self.tip_words.0.as_str(), self.tip_words.1.as_str())
        } else if id >= TIP_CLASH {
            (Label::ShortcutConflict.text(self.language), "")
        } else if id < TIP_ROW {
            *self
                .target_words
                .get(usize::try_from(id - TIP_TARGET).ok()?)?
        } else {
            let row = self.rows.get(usize::try_from(id - TIP_ROW).ok()?)?;
            // Where its value goes, or why the build fixes it, composed for it; else why it is
            // greyed.
            let explains = match row.greyed {
                Some(why) if self.tip_words.1.is_empty() => why,
                _ => self.tip_words.1.as_str(),
            };
            (row.said.title(), explains)
        };
        Some((
            rect,
            widgets::Tip {
                name,
                shortcut: "",
                explains,
            },
        ))
    }

    /// The pointer is at `point`: what it is over that has a tooltip (a target of where the values
    /// are kept; a line the window shows without setting it, or whose value goes elsewhere than
    /// the target means; the button that takes a value back, and what comes back, asked of the
    /// host once). Its words composed in place.
    fn follow_tip(
        &mut self,
        point: (f32, f32),
        layout: &WindowPlaces,
        look: &Look,
        session: &Session,
    ) {
        let target = (0u64..)
            .zip(layout.actions)
            .find(|(_, rect)| rect.contains(point))
            .map(|(rank, rect)| (TIP_TARGET + rank, rect));
        // The line under the pointer, laid once: its button that takes a value back, the mark of
        // its level, its lock, its title.
        let hovered = if target.is_none() && layout.content.contains(point) {
            self.visible.iter().find_map(|(item, rect)| match *item {
                Item::Row(index) if rect.contains(point) => {
                    Some((index, *rect, self.line_at(index, *rect)))
                }
                _ => None,
            })
        } else {
            None
        };
        if let Some((index, _, line)) = hovered
            && line.reset.contains(point)
            && self.back_tip(index, session, false)
        {
            self.tip = Some((TIP_BACK + index as u64, line.reset));
            return;
        }
        // The mark of the level of that line, or its lock.
        let mark = hovered.and_then(|(index, _, line)| {
            if line.level.w > 0 && line.level.contains(point) {
                Some((TIP_LEVEL + index as u64, line.level, index))
            } else if line.glyph.w > 0 && line.glyph.contains(point) {
                Some((TIP_LOCK + index as u64, line.glyph, index))
            } else {
                None
            }
        });
        if let Some((id, rect, index)) = mark {
            self.mark_tip(id, index, session, false);
            self.tip = Some((id, rect));
            return;
        }
        self.tip = target.or_else(|| {
            let (index, rect, line) = hovered?;
            // The mark of a combination two commands hold says so: placed only on a line that has
            // one.
            if self.clashing(index).contains(&true) {
                let mark = clash_mark(look, self.own_control(index, rect));
                if mark.contains(point) {
                    return Some((TIP_CLASH + index as u64, mark));
                }
            }
            self.rows
                .get(index)
                .is_some_and(|row| !row.settable() || row.kept.goes.is_some())
                .then_some((TIP_ROW + index as u64, line.label))
        });
        // A line whose value goes elsewhere than the target means says where; a line the build
        // fixes says why, as its declaration says it, and how it changes. Composed in place.
        if let Some((id, _)) = self.tip
            && (TIP_ROW..TIP_CLASH).contains(&id)
            && let Some(row) = self
                .rows
                .get(usize::try_from(id - TIP_ROW).unwrap_or(usize::MAX))
        {
            let language = self.language;
            let explains = &mut self.tip_words.1;
            explains.clear();
            let build = match row.source {
                Source::Engine(key) => {
                    session
                        .settings
                        .declared(key)
                        .and_then(|declared| match &declared.effect {
                            Effect::Build(reason) => Some(reason),
                            _ => None,
                        })
                }
                _ => None,
            };
            if let Some(goes) = row.kept.goes {
                crate::labels::fill(
                    explains,
                    Label::NoteGoesInstead.text(language),
                    &[where_words(goes, language)],
                );
            } else if let Some(reason) = build {
                // The two sentences joined as the language joins them.
                let mut why = String::new();
                crate::labels::fill(&mut why, Label::BuildReason.text(language), &[reason]);
                crate::labels::fill(
                    explains,
                    Label::Sentences.text(language),
                    &[Label::SetFixedByBuild.text(language), &why],
                );
            }
        }
    }

    /// The words of the bubble of the mark `id` of the line `index`: the whole provenance of its
    /// value, asked of the host once and composed when it came (and again when it moved); or why
    /// its lock is there.
    fn mark_tip(&mut self, id: u64, index: usize, session: &Session, again: bool) {
        let language = self.language;
        let Some(row) = self.rows.get(index) else {
            return;
        };
        let Source::Engine(key) = row.source else {
            return;
        };
        let fresh = again || self.tip.map(|(shown, _)| shown) != Some(id);
        let (name, explains) = &mut self.tip_words;
        if id >= TIP_LOCK {
            if fresh {
                name.clear();
                name.push_str(Label::TipAdminTitle.text(language));
                explains.clear();
                explains.push_str(Label::TipAdmin.text(language));
            }
            return;
        }
        let origin = session.settings.origin(key);
        if fresh || explains.is_empty() != origin.is_none() {
            name.clear();
            name.push_str(Label::TipOrigin.text(language));
            explains.clear();
            match origin {
                Some((origin, limit)) => {
                    settings_origin::write_origin(explains, origin, limit, language);
                }
                None => self.origin_asked = Some(row.name.to_string()),
            }
        }
    }

    /// The words of the bubble of the button of the line `index` that takes a value back: the
    /// level it takes it from, and what comes back, asked of the host once and composed when it
    /// came (`again`: composed anew, its value having moved). Whether the button has a bubble: a
    /// line of the engine whose value a level gives.
    fn back_tip(&mut self, index: usize, session: &Session, again: bool) -> bool {
        let Some(row) = self.rows.get(index) else {
            return false;
        };
        // A line of example puts back the default its line declares, which its bubble says; one
        // that writes a setting of the editor shows what that setting holds, not a default of its
        // own.
        if let Source::Sample(rank) = row.source {
            return row.reset_differs() == Some(true)
                && Samples::setting_of(rank).is_none()
                && self.sample_back_tip(rank, index);
        }
        let (Source::Engine(key), Some(level)) = (row.source, row.kept.back) else {
            return false;
        };
        if row.reset_differs() != Some(true) {
            return false;
        }
        let language = self.language;
        let (name, explains) = &mut self.tip_words;
        name.clear();
        crate::labels::fill(
            name,
            Label::TipPutBack.text(language),
            &[level_words(level, language)],
        );
        let fresh = again || self.tip.map(|(id, _)| id) != Some(TIP_BACK + index as u64);
        let would_return = session.settings.would_return(key);
        // What comes back is composed once it is read, not at each move over the button.
        if fresh || explains.is_empty() != would_return.is_none() {
            // What it said moved away (the value changed): read again for the bubble shown.
            let said = !explains.is_empty();
            explains.clear();
            match would_return {
                Some((position, value)) => crate::labels::fill(
                    explains,
                    Label::TipComesBack.text(language),
                    &[
                        &source_words(position, language),
                        &settings_origin::said_value(
                            value,
                            crate::labels::decimal_sign(),
                            language,
                        ),
                    ],
                ),
                // Asked only when the provenance is not read: one read that says nothing comes
                // back is not asked again at each reading of the values.
                None if (fresh || said) && session.settings.origin(key).is_none() => {
                    self.origin_asked = Some(row.name.to_string());
                }
                None => {}
            }
        }
        true
    }

    /// The words of the bubble of the button of the line of example `index`, of rank `rank` in
    /// [`sample_data::ROWS`], that puts its default back: what comes back, the default its line
    /// declares, in the words a person reads. Composed when the pointer comes onto the button, not
    /// at each move over it, in the room the bubble already has. Whether the button has a bubble:
    /// not a button that acts.
    fn sample_back_tip(&mut self, rank: usize, index: usize) -> bool {
        if self.tip.map(|(id, _)| id) == Some(TIP_BACK + index as u64) {
            return true;
        }
        let Some(row) = sample_data::ROWS.get(rank) else {
            return false;
        };
        let language = self.language;
        let (name, explains) = &mut self.tip_words;
        // The default is written first after the title, read from there into the explanation,
        // then the title takes its room back: no storage of its own. A line with no default to
        // say leaves the bubble shown as it was.
        let start = name.len();
        if !write_default_words(name, row, language) {
            return false;
        }
        explains.clear();
        crate::labels::fill(
            explains,
            Label::TipComesBack.text(language),
            &[Label::SourceDefault.text(language), &name[start..]],
        );
        name.clear();
        name.push_str(Label::TipBackToDefault.text(language));
        true
    }

    /// Composes anew the words of the bubble open of the mark of a line or of its button that
    /// takes a value back, the values having moved: a provenance come while the pointer rests, a
    /// limit come with a state, are said at once, never at the next move of the pointer.
    fn compose_open_tip(&mut self, session: &Session) {
        let Some((id, _)) = self.tip else {
            return;
        };
        if !(TIP_BACK..TIP_LOCK).contains(&id) {
            return;
        }
        let index = |from: u64| usize::try_from(id - from).unwrap_or(usize::MAX);
        let from = if (TIP_BACK..TIP_LEVEL).contains(&id) {
            TIP_BACK
        } else {
            TIP_LEVEL
        };
        // The button of a line of example says its default while its value is not that default:
        // put back (by the button, a command, Cancel), it has nothing to say any more, as the
        // button of a line of the engine.
        if from == TIP_BACK
            && let Some(row) = self.rows.get(index(TIP_BACK))
            && matches!(row.source, Source::Sample(_))
        {
            if row.reset_differs() != Some(true) {
                self.tip = None;
            }
            return;
        }
        // Composed again only when what it says moved: its provenance, the level it takes back.
        let said = self.rows.get(index(from)).and_then(|row| match row.source {
            Source::Engine(key) => Some((id, session.settings.origin_count(key), row.kept.back)),
            _ => None,
        });
        if said.is_none() || said == self.tip_said {
            return;
        }
        self.tip_said = said;
        if (TIP_BACK..TIP_LEVEL).contains(&id) && !self.back_tip(index(TIP_BACK), session, true) {
            // The button has no bubble any more (its value is the default now).
            self.tip = None;
        } else if (TIP_LEVEL..TIP_LOCK).contains(&id) {
            self.mark_tip(id, index(TIP_LEVEL), session, true);
        }
    }

    /// Places the items the view shows, whole or in part, in [`Self::visible`], from the top of
    /// the view scrolled; nothing when they are placed at this scroll already. No allocation once
    /// its storage is large enough.
    fn place(&mut self, look: &Look) {
        if self.placed == Some(self.scroll.offset) {
            return;
        }
        self.placed = Some(self.scroll.offset);
        self.visible.clear();
        let view = self.layout.content;
        let mut y = view.y - self.scroll.offset;
        let width = self.line_width(look);
        for (item, height) in self.items.iter().zip(&self.heights) {
            // What follows lies under the view.
            if y >= view.bottom() {
                break;
            }
            let rect = Rect::new(view.x, y, width, *height);
            // Lines cut by the edges of the view are drawn too, the canvas clipped to it.
            if rect.bottom() > view.y {
                self.visible.push((*item, rect));
            }
            y += height;
        }
    }

    /// The rectangle of the control of the line `index`, if the view shows the line whole (after
    /// [`Self::place`]): what the window of the picker of its colour opens beside.
    pub(crate) fn control_of(&self, index: usize) -> Option<Rect> {
        let view = self.layout.content;
        self.visible
            .iter()
            .find(|(item, rect)| {
                // A line higher than the view shows as much of it as the view holds.
                *item == Item::Row(index)
                    && (rect.h > view.h || rect.y >= view.y && rect.bottom() <= view.bottom())
            })
            .map(|(_, rect)| self.own_control(index, *rect))
    }

    /// The rectangle of the control of the line `index` drawn at `rect` ([`own_rect`]).
    fn own_control(&self, index: usize, rect: Rect) -> Rect {
        let line = self.line_at(index, rect);
        self.rows
            .get(index)
            .map_or(line.control, |row| match &row.control {
                Control::Shaped(shaped) if shaped.field.is_tall() => line.body,
                _ => own_rect(row.width, line.control),
            })
    }

    /// What the pointer looks like over `point`: over the search, the list of pages, a chip of
    /// where the values go, a button of the foot, the control of a line or its button of the
    /// default, what that piece says (not allowed over what cannot be played); the arrow
    /// elsewhere.
    pub(crate) fn cursor_at(&self, look: &Look, point: (f32, f32)) -> Cursor {
        // The pointer captured by a line: the look of its control, wherever the pointer goes.
        if let Some(HeldLine { index, rect }) = self.held {
            return self.control_cursor(index, rect, look, point);
        }
        let layout = self.layout;
        if let Some(cursor) = self.frame.cursor_at(look, &layout, point) {
            return cursor;
        }
        if layout.top.contains(point) {
            return self.search.cursor();
        }
        if layout.list.contains(point) {
            return self
                .nav
                .cursor_at(look, layout.list, self.nav_pages.len(), point);
        }
        if let Some(cursor) = self.target_chips.cursor(&layout.actions, point) {
            return cursor;
        }
        if !layout.content.contains(point) {
            return Cursor::Default;
        }
        let Some((index, rect)) = self.visible.iter().find_map(|(item, rect)| match item {
            Item::Row(index) if rect.contains(point) => Some((*index, *rect)),
            _ => None,
        }) else {
            return Cursor::Default;
        };
        let Some(row) = self.rows.get(index) else {
            return Cursor::Default;
        };
        if self.line_at(index, rect).reset.contains(point) {
            return row
                .reset_differs()
                .map_or(Cursor::Default, |differs| Cursor::hand(!differs));
        }
        let control = self.own_control(index, rect);
        if !control.contains(point) {
            return Cursor::Default;
        }
        self.control_cursor(index, control, look, point)
    }

    /// What the pointer looks like at `point` over the control of the line `index` at `control`.
    fn control_cursor(
        &self,
        index: usize,
        control: Rect,
        look: &Look,
        point: (f32, f32),
    ) -> Cursor {
        let Some(row) = self.rows.get(index) else {
            return Cursor::Default;
        };
        if !row.settable() {
            return Cursor::NotAllowed;
        }
        match &row.control {
            Control::Toggle(toggle, _) => toggle.cursor(),
            Control::Choice(select, ..) => select.cursor(),
            Control::Number(field, _) => field.cursor(),
            Control::Slider(slider, ..) => slider.cursor(),
            Control::SliderField(pair, _) => {
                pair.cursor(look, (control, measured_field(row, look)), point)
            }
            Control::Text(field) => field.cursor(),
            Control::Color(field) => field.cursor_at(look, control, point),
            Control::Shaped(shaped) => shaped.field.cursor_at(control, look, point),
            Control::Action(state, _) => state.cursor(),
            Control::Capture(_) => Cursor::hand(false),
            Control::Readout(_) | Control::None => Cursor::Default,
        }
    }

    /// The row whose list is open, or whose capture waits, if one is (the picker of a colour is a
    /// window of its own, which leaves this one free).
    fn open_popup(&self) -> Option<usize> {
        self.open_surface().or(self.waiting_row)
    }

    /// Whether a capture of a shortcut waits for a combination: it is to take every one, the bar
    /// of menus of the system holding none meanwhile.
    pub(crate) fn capture_waits(&self) -> bool {
        self.waiting_row.is_some()
    }

    /// Whether the capture that waits is a way of the flight's: it takes the place of the key
    /// pressed on the keyboard, not the sign it types.
    pub(crate) fn capture_takes_places(&self) -> bool {
        self.waiting_row
            .and_then(|index| self.rows.get(index))
            .is_some_and(|row| {
                matches!(&row.control, Control::Capture(shortcut)
                    if shortcut.context == KeyContext::Flight)
            })
    }

    /// Its window lost the keys to another window or application: a capture that waits ends, its
    /// place as it was (`docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md`, 18.4); a field edited keeps its edit, given back
    /// with the focus (18.15); a gesture of the pointer under way ends ([`Self::end_gesture`]). A
    /// line a reading of `session` skipped under the gesture ended shows its value at once.
    /// Whether a capture waited or a gesture ended: the window shows it ended.
    pub(crate) fn keys_gone(&mut self, (text, look): (&Text, &Look), session: &Session) -> bool {
        // A drag under way ends with the keys gone: its release may never come.
        let ended = self.end_gesture((text, look));
        self.read_skipped(session);
        let Some(index) = self.waiting_row else {
            return ended;
        };
        let rect = self.control_of(index).unwrap_or_default();
        self.capture_event(index, Event::FocusLost, rect, (text, look));
        true
    }

    /// The window lost the pointer and the keys: the gesture of the pointer under way (a rail or a
    /// box dragged, even the one holding the keys) ends, the line shown or not, putting down the
    /// last value dragged (the life of a drag); a release lost never holds a line. A
    /// field being typed in ends as its focus ends ([`Self::lose_focus`]). Whether one ended.
    fn end_gesture(&mut self, (text, look): (&Text, &Look)) -> bool {
        let Some(HeldLine { index, rect }) = self.held.take() else {
            return false;
        };
        self.row_event(index, Event::FocusLost, rect, (text, look));
        true
    }

    /// Whether `event` closes the warning of a combination held, keeping nothing: Escape, the
    /// focus lost, a press away from its button (after [`Self::place`]).
    fn conflict_ends(&self, event: Event<'_>, text: &Text, look: &Look) -> bool {
        if self.conflict.is_none() {
            return false;
        }
        match event {
            Event::Key(Key::Escape, _) | Event::FocusLost => true,
            Event::Down(point, _) => !self
                .conflict_button(text, look)
                .is_some_and(|button| button.contains(point)),
            _ => false,
        }
    }

    /// The line of the warning of a combination held, if the view shows it.
    fn conflict_row(&self) -> Option<Rect> {
        let (_, rect) = self
            .visible
            .iter()
            .find(|(item, _)| *item == Item::Conflict)?;
        self.warning_row(*rect)
    }

    /// The row of the warning of a combination held drawn at `rect`: under the line of its
    /// capture, as it is laid.
    fn warning_row(&self, rect: Rect) -> Option<Rect> {
        let conflict = self.conflict.as_ref()?;
        Some(self.line_at(conflict.row, rect).alert_row(rect.y))
    }

    /// Whether the warning of a combination held offers to replace it: the line of another command
    /// holds it, not a row of the menus of the system.
    fn replaceable(&self) -> bool {
        self.conflict
            .as_ref()
            .is_some_and(|conflict| matches!(conflict.holder, Holder::Line(_)))
    }

    /// The button of the warning of a combination held, if the view shows it and it offers to
    /// replace it: no word of the warning measured.
    fn conflict_button(&self, text: &Text, look: &Look) -> Option<Rect> {
        let (_, rect) = self
            .visible
            .iter()
            .find(|(item, _)| *item == Item::Conflict)?;
        self.conflict_button_at(*rect, (text, look))
    }

    /// That button, for the warning drawn at `rect`.
    fn conflict_button_at(&self, rect: Rect, (text, look): (&Text, &Look)) -> Option<Rect> {
        if !self.replaceable() {
            return None;
        }
        let row = self.warning_row(rect)?;
        let conflict = self.conflict.as_ref()?;
        let said = warning(&conflict.words, conflict.holder, self.language, look);
        Some(ActionLine::button_at(text, look, row, said.action).0)
    }

    /// The combination of the warning goes to the place of its line: the command that held it
    /// loses it in the places that hold it only, which stay empty; its other place stays. Nothing
    /// undoes it; the button of each line that puts the defaults back does. Nothing for one a row
    /// of the menus of the system keeps.
    fn replace_shortcut(&mut self, text: &Text, look: &Look) {
        let Some(conflict) = self
            .conflict
            .take_if(|conflict| matches!(conflict.holder, Holder::Line(_)))
        else {
            return;
        };
        if let Holder::Line(holder) = conflict.holder
            && let Some(Control::Capture(holder)) =
                self.rows.get_mut(holder).map(|row| &mut row.control)
        {
            command::drop_combination(
                &mut holder.slots,
                holder.defaults,
                conflict.combination,
                None,
            );
        }
        if let Some(Control::Capture(shortcut)) =
            self.rows.get_mut(conflict.row).map(|row| &mut row.control)
            && let Some(slot) = shortcut.slots.get_mut(conflict.slot)
        {
            *slot = Held::Given(Some(conflict.combination));
        }
        self.untold = true;
        self.find_clashes();
        self.show(text, look);
    }

    /// Shows the warning that `holder` holds `combination` (the command of a line, or a row of the
    /// menus of the system, named; or the flight, which takes a key alone), under the line
    /// `index`, for its place `slot`.
    fn warn_held(
        &mut self,
        (index, slot): (usize, usize),
        holder: Holder,
        combination: Combination,
        (text, look): (&Text, &Look),
    ) {
        let mut words = String::new();
        let taken = Label::ShortcutTaken.text(self.language);
        match holder {
            Holder::Line(line) => {
                let name = self.rows.get(line).map_or("", |row| row.said.title());
                crate::labels::fill(&mut words, taken, &[name]);
            }
            Holder::Menu(row) => {
                crate::labels::fill(&mut words, taken, &[row.text(self.language).as_str()])
            }
            Holder::KeyAlone => words.push_str(Label::ShortcutKeyAlone.text(self.language)),
        }
        self.conflict = Some(Conflict {
            row: index,
            slot,
            holder,
            combination,
            words,
            replace: ActionLine::default(),
        });
        self.show(text, look);
        // Under the last line of the view, the warning and its button would open out of sight.
        self.show_whole(Item::Conflict, look);
    }

    /// `event` to the two captures of the shortcut of the line `index`, whose control lies at
    /// `control`: while one waits, it alone takes it. A combination no other command holds goes to
    /// its place; one held, or kept by a row of the menus of the system, shows its warning under
    /// the line.
    fn capture_event(
        &mut self,
        index: usize,
        event: Event<'_>,
        control: Rect,
        (text, look): (&Text, &Look),
    ) {
        let Some(Control::Capture(shortcut)) = self.rows.get(index).map(|row| &row.control) else {
            return;
        };
        let (action, context) = (shortcut.action, shortcut.context);
        let waiting = shortcut.waiting();
        let mut captures = shortcut.captures;
        let rects = slot_rects(control, look);
        let rows = &self.rows;
        let mut outcome = None;
        for (slot, (capture, rect)) in captures.iter_mut().zip(rects).enumerate() {
            if waiting.is_some_and(|waits| waits != slot) {
                continue;
            }
            let intent = capture.event_against(event, rect, &|combination| {
                holder_of(rows, index, context, combination)
            });
            if matches!(
                intent,
                CaptureIntent::Captured(..) | CaptureIntent::Conflict(..)
            ) {
                outcome = Some((slot, intent));
            }
        }
        // Kept by a row of the menus of the system first, another command holding it too or not
        // (a file of an earlier version may give it one): the system would play that row, never
        // this command, and nothing takes it from there. Then keys held with a key, or a sign
        // Shift makes another, which a way of the flight never holds. Else held by another
        // command.
        let held = outcome.and_then(|(slot, intent)| {
            let (combination, line) = match intent {
                CaptureIntent::Captured(key, mods) => ((key, mods), None),
                CaptureIntent::Conflict(key, mods, holder) => ((key, mods), Some(holder)),
                CaptureIntent::None | CaptureIntent::Waiting | CaptureIntent::Cancelled => {
                    return None;
                }
            };
            let holder = crate::sysmenu::kept_by_bar(combination)
                .map(Holder::Menu)
                .or_else(|| {
                    (!command::may_hold(action, combination, self.boost))
                        .then_some(Holder::KeyAlone)
                })
                .or(line.map(Holder::Line))?;
            Some((slot, holder, combination))
        });
        if let Some(Control::Capture(shortcut)) =
            self.rows.get_mut(index).map(|row| &mut row.control)
        {
            shortcut.captures = captures;
            if shortcut.waiting().is_some() {
                self.waiting_row = Some(index);
            } else if self.waiting_row == Some(index) {
                self.waiting_row = None;
            }
            // A combination its other place holds already: the capture ends, nothing changes. Its
            // own place showing it by default takes it given: the key that types it.
            if let Some((slot, CaptureIntent::Captured(key, mods))) = outcome
                && held.is_none()
                && !(shortcut.shown().iter().enumerate())
                    .any(|(other, shown)| other != slot && *shown == Some((key, mods)))
                && let Some(place) = shortcut.slots.get_mut(slot)
            {
                *place = Held::Given(Some((key, mods)));
                self.untold = true;
                self.find_clashes();
            }
        }
        if let Some((slot, holder, combination)) = held {
            self.warn_held((index, slot), holder, combination, (text, look));
        }
    }

    /// The button of the line `index` that puts the defaults back gives both places of its
    /// shortcut their combinations by default; if another command holds one of them too, its
    /// warning shows under the line, its button offering to take it from that command.
    fn reset_shortcut(&mut self, index: usize, (text, look): (&Text, &Look)) {
        let Some(Control::Capture(shortcut)) = self.rows.get_mut(index).map(|row| &mut row.control)
        else {
            return;
        };
        shortcut.slots = [Held::Default; SLOTS];
        let (defaults, context) = (shortcut.defaults, shortcut.context);
        self.untold = true;
        self.find_clashes();
        self.conflict = None;
        let held = defaults.iter().enumerate().find_map(|(slot, default)| {
            let combination = (*default)?;
            let holder = holder_of(&self.rows, index, context, combination)?;
            Some((slot, holder, combination))
        });
        match held {
            Some((slot, holder, combination)) => {
                let holder = Holder::Line(holder);
                self.warn_held((index, slot), holder, combination, (text, look));
            }
            None => self.show(text, look),
        }
    }

    /// Gives every shortcut its keys by default again, those of the profile of the navigation:
    /// told to the session with the event.
    fn restore_shortcuts(&mut self) {
        for row in &mut self.rows {
            if let Control::Capture(shortcut) = &mut row.control {
                shortcut.slots = [Held::Default; SLOTS];
            }
        }
        self.conflict = None;
        self.untold = true;
        self.find_clashes();
    }

    /// Says under the line of the profile of the navigation what each button of the mouse does in
    /// it, as the lines stand (a choice not applied yet too), and greys the lines of the gestures
    /// a person chooses while the profile is not theirs: only when one of these lines changed.
    fn describe_navigation(&mut self) {
        let chosen = |name: &str| {
            let row = self.rows.iter().find(|row| row.name == name);
            match row.map(|row| &row.control) {
                Some(Control::Choice(_, _, chosen)) => *chosen,
                _ => 0,
            }
        };
        let ranks = navigation_profile::LINES.map(chosen);
        if self.navigation_said == Some(ranks) {
            return;
        }
        self.navigation_said = Some(ranks);
        let scheme = Scheme::of_ranks(ranks);
        let closed = scheme.profile != NavigationProfile::Custom;
        let language = self.language;
        let [profile, gestures @ ..] = navigation_profile::LINES;
        for row in &mut self.rows {
            if row.name == profile {
                let mut words = String::new();
                scheme.write_words(&mut words, language);
                row.said.set_note(Some((words, "", false)));
            } else if gestures.contains(&&*row.name) {
                row.greyed = closed.then(|| Label::SchemeNotCustom.text(language));
                set_disabled(&mut row.control, closed);
            }
        }
        self.laid_for = None;
    }

    /// Which places of the shortcut of the line `index` hold a combination another command of a
    /// context that may be active with it holds too, or a row of the menus of the system keeps:
    /// two commands for one key, one of them alone answers.
    fn clashing(&self, index: usize) -> [bool; SLOTS] {
        match self.rows.get(index).map(|row| &row.control) {
            Some(Control::Capture(shortcut)) => shortcut.clash,
            _ => [false; SLOTS],
        }
    }

    /// Works out again which places of every shortcut clash ([`Self::clashing`]): after a place
    /// changed, never for an image.
    fn find_clashes(&mut self) {
        for index in 0..self.rows.len() {
            let clash = match &self.rows[index].control {
                // Held by another command, or kept by a row of the menus of the system (a file
                // of an earlier version may give it).
                Control::Capture(shortcut) => shortcut.shown().map(|slot| {
                    slot.is_some_and(|combination| {
                        holder_of(&self.rows, index, shortcut.context, combination).is_some()
                            || crate::sysmenu::kept_by_bar(combination).is_some()
                    })
                }),
                _ => continue,
            };
            if let Control::Capture(shortcut) = &mut self.rows[index].control {
                shortcut.clash = clash;
            }
        }
    }

    /// What the capture of the shortcut of `action` shows, if a line has one.
    #[cfg(any(test, feature = "self-test"))]
    pub(crate) fn capture_seen(&self, action: Action) -> Option<CaptureSeen> {
        let (rank, shortcut) =
            self.rows
                .iter()
                .enumerate()
                .find_map(|(rank, row)| match &row.control {
                    Control::Capture(shortcut) if shortcut.action == action => {
                        Some((rank, shortcut))
                    }
                    _ => None,
                })?;
        Some(if shortcut.waiting().is_some() {
            CaptureSeen::Waiting
        } else if self.conflict.as_ref().is_some_and(|held| held.row == rank) {
            CaptureSeen::Conflict
        } else {
            CaptureSeen::Shows(shortcut.shown())
        })
    }

    /// The places of the shortcuts that differ from what the session was told, told now: the
    /// calls of `editor.shortcut.set` that give the session what the window shows. None when
    /// none changed.
    fn shortcuts_told(&mut self) -> ConfigIntent {
        if !std::mem::take(&mut self.untold) {
            return ConfigIntent::None;
        }
        let mut places = Vec::new();
        for row in &mut self.rows {
            let Control::Capture(shortcut) = &mut row.control else {
                continue;
            };
            for (slot, (now, told)) in shortcut.slots.iter().zip(&mut shortcut.told).enumerate() {
                if now != told {
                    places.push((shortcut.action, slot, *now));
                    *told = *now;
                }
            }
        }
        if places.is_empty() {
            ConfigIntent::None
        } else {
            ConfigIntent::Shortcuts(places)
        }
    }

    /// Whether a value waits for Apply.
    fn pending(&self) -> bool {
        self.rows.iter().any(|row| row.staged.is_some())
    }

    /// Whether applying what waits, or what is being typed, would write a setting marked `admin`.
    fn guarded_waits(&self) -> bool {
        let typed = match self.focus {
            Some(Focus::Row(index)) => Some(index),
            _ => None,
        };
        let waits = |(index, row): (usize, &Row)| row.staged.is_some() || typed == Some(index);
        let mut rows = self.rows.iter().enumerate();
        rows.any(|(index, row)| row.guarded && waits((index, row)))
    }

    /// The calls that write every value waiting, which stop waiting.
    fn take_staged(&mut self) -> Vec<(String, Option<String>)> {
        let calls = self
            .rows
            .iter()
            .filter_map(|row| {
                let staged = row.staged.as_ref()?;
                // A line that shows a setting writes the setting, by its own name.
                if let Source::Sample(rank) = row.source
                    && let Some((setting, words)) = Samples::setting_words(rank, staged)
                {
                    return Some((setting.to_owned(), Some(words)));
                }
                let words = value_words(staged, row.whole)?;
                Some((row.name.to_string(), Some(words)))
            })
            .collect();
        // What waited before an edit or a picker under way is written with the rest.
        self.unstage();
        calls
    }

    /// Forgets every value waiting, and what the lines waited for before an edit or a picker
    /// under way: once what waits is written or forgotten, giving either up never brings it back.
    fn unstage(&mut self) {
        // A text typed from nothing waiting, written or forgotten, gives back the room it waited
        // in: the rest of the edit allocates nothing.
        if let Some((line, false)) = self.typing.take()
            && let Some(row) = self.rows.get_mut(line)
        {
            end_typed(&mut self.typed_before, &mut row.staged, false);
        }
        self.colour_before = None;
        // A dry run asked for a value that waited goes with it.
        self.dry_runs.clear();
        for row in &mut self.rows {
            row.staged = None;
            row.kept.foreseen = None;
        }
    }

    /// Forgets every value waiting; the lines show their values in `session` again.
    fn cancel(&mut self, session: &Session) {
        self.unstage();
        self.sync(session);
    }

    /// Takes `event` of its window; what the editor is to do. An open list is in a surface of its
    /// own: this window gives it its keys, and a press here closes it. The picker of a colour is a
    /// window of its own, which stays open while this one is used. A line whose edit it ended
    /// shows what the session wrote meanwhile.
    pub(crate) fn event(
        &mut self,
        event: Event<'_>,
        setup: (&Text, &Look),
        session: &Session,
    ) -> ConfigIntent {
        let intent = self.take_event(event, setup, session);
        self.settled(intent, session)
    }

    /// What the window is to ask once an event or a command meant `intent`.
    fn settled(&mut self, intent: ConfigIntent, session: &Session) -> ConfigIntent {
        self.read_skipped(session);
        // What the pointer asked the host meanwhile goes with an event that asks nothing else.
        if intent == ConfigIntent::None
            && let Some(asked) = self.take_asked()
        {
            return ConfigIntent::Settings(asked);
        }
        // A place of a shortcut changed (captured, replaced, given its default back) goes to the
        // session by its command.
        match intent {
            ConfigIntent::None => self.shortcuts_told(),
            asked => asked,
        }
    }

    /// Takes `event` of its window ([`Config::event`]).
    fn take_event(
        &mut self,
        event: Event<'_>,
        (text, look): (&Text, &Look),
        session: &Session,
    ) -> ConfigIntent {
        // While the question before closing is asked, its window alone takes the input.
        if self.asking {
            return ConfigIntent::None;
        }
        // Time passing: its bars read the clock, a list open or not; then, with no list open,
        // nothing else reads it and nothing is laid out for it; an open list takes it below.
        if let Event::Tick(now) = event {
            self.scroll.tick(now);
            self.nav.tick(now);
            if self.open_popup().is_none() {
                return ConfigIntent::None;
            }
        }
        // An open list or a capture takes everything next.
        self.laid(text, look);
        self.place(look);
        if event == Event::FocusLost {
            self.end_gesture((text, look));
        }
        // The pointer captured by the line a gesture of the pointer holds:
        // its moves and its release go to it at the rectangle of its press, shown whole or
        // not; the wheel and the second button do nothing meanwhile. The pointer gone from every
        // window goes on to the rest too, which puts out what it lit.
        if let Some(HeldLine { index, rect }) = self.held {
            match event {
                Event::Move(..) if event.is_pointer_gone() => {
                    self.row_event(index, event, rect, (text, look));
                }
                Event::Move(..) | Event::Up(..) => {
                    self.row_event(index, event, rect, (text, look));
                    return ConfigIntent::None;
                }
                Event::Wheel(..) | Event::Secondary(..) => return ConfigIntent::None,
                // A press away from it, or out of the view, ends its gesture first; the press
                // then acts where it falls.
                Event::Down(point, _)
                    if !rect.contains(point) || !self.layout.content.contains(point) =>
                {
                    self.end_gesture((text, look));
                }
                _ => {}
            }
        }
        // The warning of a combination held closes, keeping nothing; a press away still acts
        // where it falls.
        if self.conflict_ends(event, text, look) {
            self.conflict = None;
            self.show(text, look);
            self.place(look);
            if !matches!(event, Event::Down(..)) {
                return ConfigIntent::None;
            }
        }
        let layout = self.layout;
        if let Some(open) = self.menu.as_mut() {
            match open.menu.event_opener(event, &open.lines) {
                Intent::Chosen(line) => return self.chosen(line),
                Intent::Closed => {
                    self.menu = None;
                    // A press away still acts where it falls.
                    if !matches!(event, Event::Down(..) | Event::Secondary(..)) {
                        return ConfigIntent::None;
                    }
                }
                _ => return ConfigIntent::None,
            }
        }
        if let Some(index) = self.open_popup() {
            let rect = self.control_of(index).unwrap_or_default();
            self.row_event(index, event, rect, (text, look));
            return ConfigIntent::None;
        }
        let keys = !event.is_pointer() && !matches!(event, Event::Tick(_));
        if keys {
            return self.key_event(event, (text, look), session);
        }
        if let Event::Move(point, _) = event {
            self.follow_tip(point, &layout, look, session);
        }
        // The targets of where the values are kept, in the room the line of the title keeps for
        // them: the one chosen is written in the session of the host, by its command.
        if let Some(index) = self.target_chips.event(event, &layout.actions)
            && let Some(target) = TARGETS.get(index).copied()
            && target != self.target
        {
            self.target = target;
            // The values waiting go elsewhere now: foreseen again, once the target is played, with
            // the next event.
            self.foresee_again();
            return ConfigIntent::Settings(SettingsAsk::Target(target));
        }
        if let Event::Down(point, _) = event {
            // A field of a line takes the keys only by a press in the view: what of a line cut by
            // its edge passes under the foot is not its.
            let focus = if layout.top.contains(point) {
                Some(Focus::Search)
            } else if !layout.content.contains(point) {
                None
            } else {
                self.visible.iter().find_map(|(item, rect)| match *item {
                    Item::Row(index) if self.typed_at(index, *rect, look, point) => {
                        Some(Focus::Row(index))
                    }
                    _ => None,
                })
            };
            if focus != self.focus {
                // A press on a button of the list typed in ends the typing itself: ended before, a
                // line left empty would go, and the press would fall on the button of another line.
                if !self.pressed_in_its_list(point, look) {
                    self.lose_focus(text, look);
                }
                self.focus = focus;
            }
            // Tab goes on from what the pointer pressed.
            self.list_stops((text, look));
            self.frame.pointed(&self.stops, &layout, point);
        }
        // The search: emptied by its button, the event is its own.
        if self.search.event(event, layout.top, look, text) == Intent::Edited {
            self.scroll.offset = 0;
            self.show(text, look);
            return ConfigIntent::None;
        }
        // The list of pages.
        let chosen = self.nav_chosen();
        let intent = self
            .nav
            .event_pages(event, look, layout.list, (&self.nav_pages, chosen));
        if self.nav_intent(intent, text, look) {
            return ConfigIntent::None;
        }
        // The bar of scrolling, and the wheel over the page: the page's at its ends too, never a
        // line's.
        let wheeled = matches!(event, Event::Wheel(point, _) if layout.content.contains(point));
        if self.scroll.event(event, look, layout.content, self.content) || wheeled {
            return ConfigIntent::None;
        }
        // The lines and the heads of the sections; a press out of the view is not theirs (a line
        // cut by its edge goes on under the foot).
        let outside = matches!(event, Event::Down(point, _) | Event::Secondary(point, _)
            if !layout.content.contains(point));
        for rank in 0..self.visible.len() {
            if outside {
                break;
            }
            let (item, rect) = self.visible[rank];
            match item {
                Item::Section(index) => {
                    let Some(section) = self.sections.get_mut(index) else {
                        continue;
                    };
                    let spec = SectionSpec {
                        title: &section.title,
                        aside: &section.count,
                        enable: None,
                    };
                    if matches!(
                        section.head.event(event, rect, look, &spec),
                        Intent::Opened | Intent::Closed
                    ) {
                        self.show(text, look);
                        return ConfigIntent::None;
                    }
                }
                Item::Row(index) => {
                    let line = self.line_at(index, rect);
                    if let Some(asked) = self.reset_event(index, event, line.reset, (text, look)) {
                        return asked;
                    }
                    if let Some(asked) = self.note_event(index, event, line.note, (text, look)) {
                        return asked;
                    }
                    if let Event::Secondary(point, _) = event
                        && rect.contains(point)
                        && self.open_menu(index, point, session)
                    {
                        return ConfigIntent::None;
                    }
                    let control = self.own_control(index, rect);
                    self.row_event(index, event, control, (text, look));
                }
                Item::Conflict => {
                    // Kept by a row of the menus of the system: no button to press.
                    let Some(row) = self.conflict_row().filter(|_| self.replaceable()) else {
                        continue;
                    };
                    let language = self.language;
                    let pressed = self.conflict.as_mut().is_some_and(|conflict| {
                        let said = warning(&conflict.words, conflict.holder, language, look);
                        conflict.replace.event(event, (text, look), row, &said) == Intent::Pressed
                    });
                    if pressed {
                        self.replace_shortcut(text, look);
                        return ConfigIntent::None;
                    }
                }
                Item::Empty => {}
            }
        }
        // The foot: Cancel, Apply, OK.
        self.frame.set_waiting(FootRole::Apply, !self.pending());
        match self.frame.event_foot(event, &layout) {
            // What a dry run foresaw of the values given up goes with them.
            Some(FootRole::Cancel) => {
                self.cancel(session);
                ConfigIntent::Settings(SettingsAsk::Forget(None))
            }
            Some(FootRole::Apply) => ConfigIntent::Calls(self.take_staged(), false),
            Some(FootRole::Act) => ConfigIntent::Calls(self.take_staged(), true),
            Some(FootRole::Aside) | None => ConfigIntent::None,
        }
    }

    /// The window is asked to close, by Escape or by the button of the system that closes it: an
    /// edit under way ends as a press away ends it; then at once when no value waits, else the
    /// question first, whether to drop what was not applied (Cancel first, as the editor of the
    /// style asks it), asked once.
    pub(crate) fn close(&mut self, (text, look): (&Text, &Look)) -> ConfigIntent {
        if self.asking {
            return ConfigIntent::None;
        }
        // A drag under way puts down its value first: it may be what waits.
        self.end_gesture((text, look));
        self.lose_focus(text, look);
        if !self.pending() {
            return ConfigIntent::Close;
        }
        self.asking = true;
        ConfigIntent::Ask(self.discard)
    }

    /// The question before closing was answered: `drop` the values not applied and close, or
    /// keep the window and its values.
    pub(crate) fn answer(&mut self, drop: bool, session: &Session) -> ConfigIntent {
        self.asking = false;
        if drop {
            self.cancel(session);
            ConfigIntent::Close
        } else {
            // The edit that closing ended may have left its line with nothing waiting.
            self.read_skipped(session);
            ConfigIntent::None
        }
    }

    /// Stages `words` as the value of the line named `name`, waiting for Apply, as typed in its
    /// control; whether there is such a line (the self-test plays it).
    #[cfg(any(test, feature = "self-test"))]
    pub(crate) fn stage(&mut self, name: &str, words: &str) -> bool {
        let Some(row) = self.rows.iter_mut().find(|row| row.name == name) else {
            return false;
        };
        stage_text(&mut row.staged, words);
        true
    }

    /// A key or a text: Tab walks over the parts of the window ([`parts`]), Space and Enter press
    /// the one the keys are on, Enter plays OK from elsewhere, Escape closes; what is typed goes to
    /// the field typed in; the arrows to the list or the rail the keys are on, along the pages
    /// otherwise.
    fn key_event(
        &mut self,
        event: Event<'_>,
        (text, look): (&Text, &Look),
        session: &Session,
    ) -> ConfigIntent {
        // The line the pointer holds takes no key until its gesture ends: nothing else talks to
        // it, its focus kept, the view left where it is.
        if self
            .held
            .is_some_and(|held| self.focus == Some(Focus::Row(held.index)))
        {
            return ConfigIntent::None;
        }
        self.list_stops((text, look));
        match self.frame.key(event, &self.stops, self.focus.is_some()) {
            WindowKey::Walk(backward) => {
                self.walk(backward, (text, look));
                return ConfigIntent::None;
            }
            WindowKey::Press(id) => return self.press_stop(id, (text, look), session),
            WindowKey::Close => return self.close((text, look)),
            WindowKey::Passed => {}
        }
        let layout = self.layout;
        match self.focus {
            // A field keeps the keys while it is edited: a search validated by Enter, or emptied
            // by Escape, is edited still.
            Some(Focus::Search) => {
                let intent = self.search.event(event, layout.top, look, text);
                if matches!(intent, Intent::Edited | Intent::Reverted) {
                    self.scroll.offset = 0;
                    self.show(text, look);
                }
                if !self.search.is_editing() {
                    self.focus = None;
                }
            }
            // The line scrolled out of view, or cut by its edge, comes back whole to take the key;
            // gone from the view (another page shown), its field loses the keys, its edit kept.
            Some(Focus::Row(index)) => match self.bring_into_view(index, look) {
                Some(rect) => {
                    self.row_event(index, event, rect, (text, look));
                    if !self.row_edited(index) {
                        self.focus = None;
                    }
                }
                None => self.lose_focus(text, look),
            },
            None => {
                if let Some(index) = self.arrows_line() {
                    if let Some(rect) = self.bring_into_view(index, look) {
                        self.row_event(index, event, rect, (text, look));
                    }
                    return ConfigIntent::None;
                }
                if self.arrows_idle() {
                    return ConfigIntent::None;
                }
                let chosen = self.nav_chosen();
                let intent =
                    self.nav
                        .event_pages(event, look, layout.list, (&self.nav_pages, chosen));
                self.nav_intent(intent, text, look);
            }
        }
        ConfigIntent::None
    }

    /// What time passing may change of what it shows: the bars of its list of pages and of its
    /// lines, which hide a moment after a scroll. Two equal draw the same.
    pub(crate) fn bars(&self) -> (Scroller, NavList) {
        (self.scroll, self.nav)
    }

    /// Whether one of its bars still shows a moment after a scroll: the host then arms their
    /// hiding.
    pub(crate) fn bars_linger(&self) -> bool {
        self.scroll.lingers() || self.nav.lingers()
    }

    /// The window got the focus back, after an alert or from another application: the field that
    /// held the keys keeps them, all its text selected (`docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md`, 18.15).
    pub(crate) fn focus_back(&mut self) {
        match self.focus {
            Some(Focus::Search) => self.search.focus_back(),
            Some(Focus::Row(index)) => match self.rows.get_mut(index).map(|row| &mut row.control) {
                Some(Control::Text(field)) => field.focus_back(),
                Some(Control::Number(field, _)) => field.focus_back(),
                Some(Control::SliderField(pair, _)) => pair.field.focus_back(),
                Some(Control::Shaped(shaped)) => shaped.field.focus_back(),
                _ => {}
            },
            None => {}
        }
    }

    /// Whether the field of the line `index` is edited.
    fn row_edited(&self, index: usize) -> bool {
        self.rows.get(index).is_some_and(|row| typing(&row.control))
    }

    /// Whether a press at `point` of the line `index` at `rect` gives its control the keys.
    fn typed_at(&self, index: usize, rect: Rect, look: &Look, point: (f32, f32)) -> bool {
        if let Some(Control::Shaped(shaped)) = self.rows.get(index).map(|row| &row.control) {
            let control = self.own_control(index, rect);
            return shaped.field.typed_at(control, look, point);
        }
        self.typed_part(index, rect, look).contains(point)
    }

    /// Whether `point` is on the list typed in, whole or in part in the view.
    fn pressed_in_its_list(&self, point: (f32, f32), look: &Look) -> bool {
        let Some(Focus::Row(index)) = self.focus else {
            return false;
        };
        let tall = matches!(self.rows.get(index).map(|row| &row.control),
            Some(Control::Shaped(shaped)) if shaped.field.is_tall());
        tall && self.laid_for.as_ref() == Some(look)
            && self.layout.content.contains(point)
            && self.visible.iter().any(|(item, rect)| {
                *item == Item::Row(index) && self.own_control(index, *rect).contains(point)
            })
    }

    /// The part of the control of the line `index` at `rect` a click gives the keys to: a field of
    /// text, of a number, the field of a slider and its field; empty for any other control.
    fn typed_part(&self, index: usize, rect: Rect, look: &Look) -> Rect {
        let control = self.own_control(index, rect);
        match self.rows.get(index) {
            Some(row) if matches!(row.control, Control::SliderField(..)) => {
                SliderField::parts(look, control, measured_field(row, look)).1
            }
            Some(row) if matches!(row.control, Control::Text(_) | Control::Number(..)) => control,
            _ => Rect::default(),
        }
    }

    /// Scrolls the view the least for the line `index` to show whole: the rectangle of its
    /// control; none when the view does not hold the line.
    fn bring_into_view(&mut self, index: usize, look: &Look) -> Option<Rect> {
        self.show_whole(Item::Row(index), look);
        self.control_of(index)
    }

    /// Scrolls the view the least for `shown` to show whole; nothing when it does already, or when
    /// the view does not hold it.
    fn show_whole(&mut self, shown: Item, look: &Look) {
        let mut top = 0;
        let mut line = None;
        for (item, height) in self.items.iter().zip(&self.heights) {
            if *item == shown {
                line = Some((top, *height));
                break;
            }
            top += height;
        }
        if let Some((top, height)) = line {
            let line = match shown {
                // Higher than the view: the part of it typed in, else its top.
                Item::Row(index) if height > self.layout.content.h => {
                    let at = Rect::new(0, 0, self.line_width(look), height);
                    let part = match self.rows.get(index).map(|row| &row.control) {
                        Some(Control::Shaped(shaped)) => {
                            shaped.field.edited_rect(self.own_control(index, at), look)
                        }
                        _ => None,
                    };
                    part.map_or((top, self.layout.content.h), |part| (top + part.y, part.h))
                }
                _ => (top, height),
            };
            self.scroll_to(widgets::revealed(
                line,
                self.scroll.offset,
                self.layout.content.h,
            ));
        }
        self.place(look);
    }

    /// The control that had the focus loses it (what was typed stays, waiting).
    fn lose_focus(&mut self, text: &Text, look: &Look) {
        match self.focus.take() {
            Some(Focus::Search) => {
                let search = self.layout.top;
                self.search.event(Event::FocusLost, search, look, text);
            }
            Some(Focus::Row(index)) => {
                let rect = self.control_of(index).unwrap_or_default();
                self.row_event(index, Event::FocusLost, rect, (text, look));
            }
            None => {}
        }
    }

    /// Opens the page of the line `line` of the list.
    fn choose(&mut self, line: usize, text: &Text, look: &Look) {
        // Another page shown: the gesture of the pointer ends first.
        self.end_gesture((text, look));
        if let Some(page) = self.pages.get(line) {
            // The page of the rendering shows the pages of its groups under it.
            if page.id == PageId::Rendering && !self.groups_open {
                self.groups_open = true;
                self.list_pages();
            }
            self.show_line(line, text, look);
        }
    }

    /// Shows the page of the line `line` of the list, from its top; the warning of a shortcut
    /// held goes with the page it was on.
    fn show_line(&mut self, line: usize, text: &Text, look: &Look) {
        // The parts of the page left are gone: Tab starts again, but from the list of its pages.
        if self.frame.at().is_some_and(parts::on_page) {
            self.frame.leave();
        }
        self.page = line;
        self.scroll.offset = 0;
        self.conflict = None;
        self.search.set("");
        self.show(text, look);
    }

    /// The line `line` of the menu of a line chosen: the menu closes, and what the line asks goes.
    fn chosen(&mut self, line: usize) -> ConfigIntent {
        self.menu
            .take()
            .and_then(|open| open.lines.0.into_iter().nth(line))
            .map_or(ConfigIntent::None, |(_, asked)| {
                ConfigIntent::Settings(asked)
            })
    }

    /// `event` to the button of the note of the line `index`, at `row`: what its press asks of the
    /// host, if it was pressed.
    fn note_event(
        &mut self,
        index: usize,
        event: Event<'_>,
        row: Rect,
        (text, look): (&Text, &Look),
    ) -> Option<ConfigIntent> {
        let line = self.rows.get_mut(index)?;
        let (words, action, warns) = line.said.note()?;
        let said = note_words(words, action, warns, look);
        if line.kept.note_line.event(event, (text, look), row, &said) != Intent::Pressed {
            return None;
        }
        let name = line.name.to_string();
        let ask = match line.kept.note_act? {
            NoteAct::Remove(level) => SettingsAsk::RemoveFrom(name, level),
            NoteAct::WriteAt(level) => {
                let Some(LineNote::Masked { words, .. }) = &line.kept.note else {
                    return None;
                };
                SettingsAsk::WriteAt(name, words.to_string(), level)
            }
            NoteAct::State(act) => SettingsAsk::Module(name, act),
        };
        Some(ConfigIntent::Settings(ask))
    }

    /// Opens the menu of the line `index` at `point`, a right click on it, with what its value
    /// may do (§3.4): « Put in the project » for a value of the trial or of Global, « Put in
    /// Global » for a value of the trial, « Remove from » the file of the platform that gives it;
    /// and, on every line of the engine, « Copy the name » (§3.5). Whether it opened: a line of the
    /// engine always has its menu, another none.
    fn open_menu(&mut self, index: usize, point: (f32, f32), session: &Session) -> bool {
        let Some(row) = self.rows.get(index) else {
            return false;
        };
        let Source::Engine(key) = row.source else {
            return false;
        };
        let settings = &session.settings;
        let name = row.name.to_string();
        let mut lines = Vec::new();
        let given = settings.given(key);
        let moves = [
            (
                WindowTarget::Project,
                Label::MenuMoveToProject,
                [Level::Trial, Level::AllProjects].as_slice(),
            ),
            (
                WindowTarget::AllProjects,
                Label::MenuMoveToAllProjects,
                [Level::Trial].as_slice(),
            ),
        ];
        for (target, said, from) in moves {
            let Some(Given::Level(now)) = given else {
                break;
            };
            if from.contains(now)
                && let Some(placed) = settings.placed_for(key, target)
                && placed.as_chosen
                && placed.level != *now
            {
                let words = said.text(self.language).to_owned();
                lines.push((words, SettingsAsk::MoveTo(name.clone(), placed.level)));
            }
        }
        if let Some(platform) = given.and_then(Given::platform) {
            let mut words = String::new();
            crate::labels::fill(
                &mut words,
                Label::MenuRemoveFromPlatform.text(self.language),
                &[platform],
            );
            lines.push((words, SettingsAsk::RemoveFromPlatform(name.clone())));
        }
        // Its technical name, copied for a terminal (§3.5): every line of the engine.
        let copy = Label::MenuCopyName.text(self.language).to_owned();
        lines.push((copy, SettingsAsk::CopyName(name)));
        let mut menu = Menu::default();
        menu.open_at((point.0.round() as i64, point.1.round() as i64));
        self.menu = Some(LineMenu {
            menu,
            lines: MenuLines(lines),
        });
        true
    }

    /// The line `index` holds a value waiting for Apply whose words a dry run was not asked for:
    /// whether a stronger level would mask it is asked of the host before it is written (§3.4),
    /// again each time the words change.
    fn foresee(&mut self, index: usize) {
        // One dry run waiting a line: the newer words replace the older.
        if let Some(row) = self.rows.get(index) {
            self.dry_runs
                .retain(|(waiting, _)| waiting.as_str() != &*row.name);
        }
        if let Some(asked) = self.foreseen_words(index) {
            self.dry_runs.push(asked);
        }
    }

    /// The line `index` holds a value waiting for Apply whose words a dry run was not asked for:
    /// its name and those words, now asked; none otherwise.
    fn foreseen_words(&mut self, index: usize) -> Option<(String, String)> {
        let row = self.rows.get_mut(index)?;
        if !matches!(row.source, Source::Engine(_)) {
            return None;
        }
        let words = row
            .staged
            .as_ref()
            .and_then(|staged| value_words(staged, row.whole))?;
        if row.kept.foreseen.as_deref() == Some(words.as_str()) {
            return None;
        }
        row.kept.foreseen = Some(words.clone());
        Some((row.name.to_string(), words))
    }

    /// The value waiting on the line `index` is given up: the dry run waiting for it goes, and
    /// what was foreseen of it.
    fn forget_dry_run(&mut self, index: usize) {
        let Some(row) = self.rows.get_mut(index) else {
            return;
        };
        row.kept.foreseen = None;
        self.dry_runs
            .retain(|(waiting, _)| waiting.as_str() != &*row.name);
    }

    /// The next question to the host the window keeps, for an event or once the editor followed
    /// it: the dry runs waiting, all in one, before the provenance a bubble asked.
    pub(crate) fn take_asked(&mut self) -> Option<SettingsAsk> {
        if self.dry_runs.is_empty() {
            return self.origin_asked.take().map(SettingsAsk::Origin);
        }
        Some(SettingsAsk::Foresee(std::mem::take(&mut self.dry_runs)))
    }

    /// The target changed: every value waiting is foreseen again where it goes now.
    fn foresee_again(&mut self) {
        // What waited to be foreseen for the target before goes first.
        self.dry_runs.clear();
        for row in &mut self.rows {
            row.kept.foreseen = None;
        }
        // The list is empty: each line asked once, no walk of it a line.
        for index in 0..self.rows.len() {
            if let Some(asked) = self.foreseen_words(index) {
                self.dry_runs.push(asked);
            }
        }
    }

    /// The button that puts the default back, at `rect` of the line `index`: what its press asks,
    /// if it was pressed. A value gets its default by the call that writes it; a shortcut, here.
    fn reset_event(
        &mut self,
        index: usize,
        event: Event<'_>,
        rect: Rect,
        (text, look): (&Text, &Look),
    ) -> Option<ConfigIntent> {
        let row = self.rows.get_mut(index)?;
        let differs = row.reset_differs()?;
        if row.reset.event(event, rect, differs) != Intent::Pressed {
            return None;
        }
        if matches!(row.control, Control::Capture(_)) {
            self.reset_shortcut(index, (text, look));
            return Some(ConfigIntent::None);
        }
        row.staged = None;
        // The dry run waiting for its value goes with it.
        self.forget_dry_run(index);
        let row = self.rows.get_mut(index)?;
        // A line of the engine with only a value waiting: forgotten, with what a dry run foresaw
        // of it, the line shows the host's value again; no level gives it anything to take back.
        if matches!(row.source, Source::Engine(_)) && row.kept.back.is_none() {
            let forget = SettingsAsk::Forget(Some(row.name.to_string()));
            self.skipped = Some(index);
            return Some(ConfigIntent::Settings(forget));
        }
        // A line that shows a setting puts the setting back, by its own name.
        let name: Option<&str> = match row.source {
            Source::Sample(rank) => Samples::setting_of(rank),
            _ => None,
        };
        let call = (name.unwrap_or(&row.name).to_owned(), None);
        if let Source::Sample(rank) = row.source
            && let Some(sample) = sample_data::ROWS.get(rank)
        {
            show_value(&mut row.control, &sample.default.value());
        }
        Some(ConfigIntent::Calls(vec![call], false))
    }

    /// `event` to the control of the line `index` at `rect`: a value changed waits for Apply. The
    /// line a press begins a gesture of the pointer on is held ([`HeldLine`]) until that gesture ends.
    fn row_event(
        &mut self,
        index: usize,
        event: Event<'_>,
        rect: Rect,
        (text, look): (&Text, &Look),
    ) {
        let lines = |config: &Self| {
            let row = config.rows.get(index);
            row.map_or(0, |row| control_lines(&row.control))
        };
        let before = lines(self);
        self.play_row(index, event, rect, (text, look));
        // A line added to a list or removed: the page is laid again, its lines placed anew at the
        // next event or drawing.
        if lines(self) != before {
            self.show(text, look);
        }
        let gesture = self
            .rows
            .get(index)
            .is_some_and(|row| pointer_gesture(&row.control));
        match self.held {
            Some(held) if held.index == index && !gesture => self.held = None,
            None if gesture && matches!(event, Event::Down(..)) => {
                self.held = Some(HeldLine { index, rect });
            }
            _ => {}
        }
    }

    /// `event` played by the control of the line `index` at `rect` ([`Self::row_event`]).
    fn play_row(
        &mut self,
        index: usize,
        event: Event<'_>,
        rect: Rect,
        (text, look): (&Text, &Look),
    ) {
        if matches!(
            self.rows.get(index).map(|row| &row.control),
            Some(Control::Capture(_))
        ) {
            self.capture_event(index, event, rect, (text, look));
            return;
        }
        let Some(row) = self.rows.get_mut(index) else {
            return;
        };
        // A text typed ends (validated or given up): what waits now is given, as a value clicked.
        let mut typed_end = false;
        let field_width = measured_field(row, look);
        let staged = match &mut row.control {
            Control::Toggle(toggle, on) => {
                let switch = Toggle::at_end(look, rect, 0);
                match toggle.event(event, switch, *on) {
                    Intent::Toggled(now) => {
                        *on = now;
                        Some(Value::Bool(now))
                    }
                    _ => None,
                }
            }
            Control::Choice(select, options, chosen) => {
                match select.event_field(event, rect, (options, *chosen)) {
                    Intent::Chosen(now) => choose_option(chosen, now),
                    _ => None,
                }
            }
            // Given back as it was (a click in it, then away): nothing waits.
            Control::Number(field, spec) => match field.event(event, rect, spec, look, text) {
                Intent::Committed(value) if field.changed() => Some(Value::Number(value)),
                _ => None,
            },
            // Dragged: the value moves and waits once let go; typed: as a field of a number.
            Control::SliderField(pair, spec) => {
                match pair.event(event, (rect, field_width), spec, (text, look)) {
                    Intent::Committed(value) => Some(Value::Number(value)),
                    _ => None,
                }
            }
            Control::Slider(slider, spec, value, words) => {
                let (track, _) = slider_parts(rect, look);
                match slider.event(event, track, look, spec, *value) {
                    Intent::Changed(now) => {
                        *value = now;
                        write_slider_words(words, now);
                        None
                    }
                    Intent::Committed(now) => {
                        *value = now;
                        write_slider_words(words, now);
                        Some(Value::Number(now))
                    }
                    _ => None,
                }
            }
            Control::Text(field) => {
                let intent = field.event(event, rect, look, text);
                let typing = self.typing.as_ref().is_some_and(|(line, _)| *line == index);
                match intent {
                    // Each key: the text waits, written in the room of the value waiting; what
                    // waited before the edit copied into its own room, for Escape. With nothing
                    // waiting, that room is the one the text waits in.
                    Intent::Edited => {
                        if !typing {
                            let waited = match &row.staged {
                                Some(Value::Text(words)) => {
                                    self.typed_before.clear();
                                    self.typed_before.push_str(words);
                                    true
                                }
                                _ => {
                                    let room = std::mem::take(&mut self.typed_before);
                                    row.staged = Some(Value::Text(room));
                                    false
                                }
                            };
                            self.typing = Some((index, waited));
                        }
                        stage_text(&mut row.staged, field.text());
                    }
                    // Given up, or validated as it began: what waited before waits again, its
                    // room trading places with the one of the text typed. A text typed from
                    // nothing waiting ends as `end_typed` says.
                    Intent::Reverted | Intent::Submitted if typing => {
                        if let Some((_, waited)) = self.typing.take() {
                            typed_end = true;
                            let given_up = intent == Intent::Reverted || !field.changed();
                            match (&mut row.staged, waited, given_up) {
                                (Some(Value::Text(typed)), true, true) => {
                                    std::mem::swap(typed, &mut self.typed_before);
                                }
                                (staged, true, true) => *staged = None,
                                (_, true, false) => {}
                                (staged, false, given_up) => {
                                    end_typed(&mut self.typed_before, staged, !given_up);
                                }
                            }
                        }
                    }
                    _ => {}
                }
                None
            }
            Control::Color(field) => match field.event_field(event, rect, look, text) {
                ColorIntent::Committed(color) => Some(Value::Color(color)),
                ColorIntent::Opened => {
                    self.colour_clicked = true;
                    None
                }
                _ => None,
            },
            Control::Shaped(shaped) => match shaped.field.event(event, rect, (text, look)) {
                ValueIntent::Changed => Some(Value::Text(shaped.json())),
                ValueIntent::Color(ColorIntent::Opened) => {
                    self.colour_clicked = true;
                    None
                }
                ValueIntent::Color(_) | ValueIntent::None => None,
            },
            // The one button of the page of the shortcuts gives back the keys of the profile.
            Control::Action(state, _) => {
                if state.event(event, rect) == Intent::Pressed && row.page == PageId::Shortcuts {
                    self.restore_shortcuts();
                    self.show(text, look);
                    return;
                }
                None
            }
            Control::Capture(_) | Control::Readout(_) | Control::None => None,
        };
        let given = staged.is_some() || typed_end;
        if staged.is_some() {
            row.staged = staged;
        }
        // A value given here, by the pointer, the keys or an open list: foreseen; nothing asked
        // of the host, nor written, at an event that gave none (a move, a key while typing).
        if given {
            if self.rows.get(index).is_some_and(|row| row.staged.is_none()) {
                // A typing given up, its value waiting gone: the dry run asked for it goes too.
                self.forget_dry_run(index);
            } else {
                self.foresee(index);
            }
        }
    }

    /// Draws the window, its open list left to its surface, the picker of a colour to its window.
    pub(crate) fn draw(&mut self, canvas: &mut Canvas, (text, look): (&Text, &Look)) {
        self.describe_navigation();
        self.laid(text, look);
        self.place(look);
        let layout = self.layout;
        // Its frame (§4.12): the system draws its bar of title and its buttons over it.
        self.frame.set_waiting(FootRole::Apply, !self.pending());
        self.framed(|spec| {
            self.frame
                .draw(canvas, (text, look), self.room, (&layout, spec));
        });
        let labels: [_; TARGET_COUNT] = std::array::from_fn(|index| self.target_words[index].0);
        let on = TARGETS.iter().position(|target| *target == self.target);
        self.target_chips
            .draw(canvas, (text, look), &layout.actions, (&labels, on));
        let placeholder = self.words[3];
        self.search
            .draw(canvas, text, look, layout.top, placeholder);
        self.nav.draw_pages(
            canvas,
            text,
            look,
            layout.list,
            (&self.nav_pages, self.nav_chosen()),
        );
        let whole = canvas.clip_to((
            layout.content.x,
            layout.content.y,
            layout.content.w,
            layout.content.h,
        ));
        for rank in 0..self.visible.len() {
            let (item, rect) = self.visible[rank];
            match item {
                Item::Section(index) => {
                    if let Some(section) = self.sections.get(index) {
                        let spec = SectionSpec {
                            title: &section.title,
                            aside: &section.count,
                            enable: None,
                        };
                        section.head.draw(canvas, text, look, rect, &spec);
                    }
                }
                Item::Row(index) => self.draw_row(canvas, (text, look), index, rect),
                Item::Conflict => {
                    if let Some(conflict) = &self.conflict
                        && let Some(row) = self.warning_row(rect)
                    {
                        let said = warning(&conflict.words, conflict.holder, self.language, look);
                        conflict.replace.draw(canvas, (text, look), row, &said);
                    }
                }
                Item::Empty => {
                    EmptyState::draw(
                        canvas,
                        text,
                        look,
                        rect,
                        (Icon::Settings, Label::NotYet.text(self.language), None),
                    );
                }
            }
        }
        canvas.restore(whole);
        self.scroll.draw(canvas, look, layout.content, self.content);
        if self.frame.shown_at().is_some() {
            self.list_stops((text, look));
            let typing = self.focus.is_some();
            self.frame
                .draw_keys(canvas, look, (&layout, &self.stops, typing));
        }
    }

    /// The line whose list is open over the content, if one is.
    fn open_surface(&self) -> Option<usize> {
        self.rows.iter().position(|row| match &row.control {
            Control::Choice(select, ..) => select.is_open(),
            _ => false,
        })
    }

    /// What the open list of a line opens over the content, in the pixels of the window, if one
    /// is open: the host opens it in a surface of its own.
    pub(crate) fn surface(&self, (text, look): (&Text, &Look)) -> Option<widgets::Surface> {
        if let Some(open) = &self.menu {
            return open.menu.surface((text, look), &open.lines);
        }
        let index = self.open_surface()?;
        match &self.rows.get(index)?.control {
            Control::Choice(select, options, chosen) => {
                select.surface((text, look), (options, *chosen))
            }
            _ => None,
        }
    }

    /// Takes `event` in the pixels of the surface of the open list (`size` large): a value chosen
    /// waits for Apply, and whether a stronger level masks it is asked; a line of the menu of a
    /// line chosen asks what it says. What the editor is to do.
    pub(crate) fn event_surface(
        &mut self,
        event: Event<'_>,
        look: &Look,
        size: (i64, i64),
    ) -> ConfigIntent {
        if let Some(open) = self.menu.as_mut() {
            let level = widgets::Level::List;
            match open
                .menu
                .event_surface((level, event), look, &open.lines, size)
            {
                Intent::Chosen(line) => return self.chosen(line),
                Intent::Closed => self.menu = None,
                _ => {}
            }
            return ConfigIntent::None;
        }
        let Some(index) = self.open_surface() else {
            return ConfigIntent::None;
        };
        let Some(row) = self.rows.get_mut(index) else {
            return ConfigIntent::None;
        };
        if let Control::Choice(select, options, chosen) = &mut row.control
            && let Intent::Chosen(now) = select.event_surface(event, look, (options, *chosen), size)
            && let Some(value) = choose_option(chosen, now)
        {
            row.staged = Some(value);
        }
        self.foresee(index);
        self.take_asked()
            .map_or(ConfigIntent::None, ConfigIntent::Settings)
    }

    /// What the pointer looks like at `point` of the surface of the open list, `size` large.
    pub(crate) fn surface_cursor(&self, look: &Look, at: ((i64, i64), (f32, f32))) -> Cursor {
        if let Some(open) = &self.menu {
            return open
                .menu
                .cursor_at((widgets::Level::List, look), &open.lines, at);
        }
        let open = self.open_surface().and_then(|index| self.rows.get(index));
        match open.map(|row| &row.control) {
            Some(Control::Choice(select, options, chosen)) => {
                select.surface_cursor(look, (options, *chosen), at)
            }
            _ => Cursor::Default,
        }
    }

    /// Draws the open list at (0, 0) of the canvas of its surface, `size` large.
    pub(crate) fn draw_surface(
        &mut self,
        canvas: &mut Canvas,
        (text, look): (&Text, &Look),
        size: (i64, i64),
    ) {
        if let Some(open) = &self.menu {
            let level = widgets::Level::List;
            open.menu
                .draw_surface((level, canvas), (text, look), &open.lines, size);
            return;
        }
        let Some(index) = self.open_surface() else {
            return;
        };
        if let Some(Control::Choice(select, options, chosen)) =
            self.rows.get(index).map(|row| &row.control)
        {
            select.draw_surface(canvas, (text, look), (options, *chosen), size);
        }
    }

    /// The lines whose picker of a colour is open.
    pub(crate) fn colours_open(&self) -> impl Iterator<Item = usize> + '_ {
        self.rows
            .iter()
            .enumerate()
            .filter(|(_, row)| match &row.control {
                Control::Color(field) => field.is_open(),
                Control::Shaped(shaped) => shaped.field.picker_open(),
                _ => false,
            })
            .map(|(index, _)| index)
    }

    /// Whether the swatch of a colour was clicked since the last call: its picker opened, or is
    /// asked to the front.
    pub(crate) fn take_colour_clicked(&mut self) -> bool {
        std::mem::take(&mut self.colour_clicked)
    }

    /// The field of the colour of the line `index`, and the title of the line: what its picker
    /// sets and the title of its window.
    pub(crate) fn colour_field(&mut self, index: usize) -> Option<(&mut ColorField, &str)> {
        let row = self.rows.get_mut(index)?;
        match &mut row.control {
            Control::Color(field) => Some((&mut **field, row.said.title())),
            Control::Shaped(shaped) => Some((shaped.field.color_field()?, row.said.title())),
            _ => None,
        }
    }

    /// What the picker of the colour of the line `index` meant: the colour waits for Apply as it
    /// changes, and when it is kept (on the colour it opened with too); given up, the line waits
    /// again for what it waited for before. Once it shut, a colour `session` holds waits for
    /// nothing; then with nothing waiting (what waited applied or cancelled meanwhile), the line
    /// shows its value in `session`.
    pub(crate) fn picked(&mut self, index: usize, intent: ColorIntent, session: &Session) {
        let Some(row) = self.rows.get_mut(index) else {
            return;
        };
        match intent {
            ColorIntent::Changed(color) => {
                if self
                    .colour_before
                    .as_ref()
                    .is_none_or(|(line, _)| *line != index)
                {
                    self.colour_before = Some((index, row.staged.clone()));
                }
                row.staged = Some(picked_value(&mut row.control, color));
                return;
            }
            ColorIntent::Committed(color) => {
                self.colour_before = None;
                row.staged = Some(picked_value(&mut row.control, color));
            }
            ColorIntent::Cancelled(_) | ColorIntent::Dismissed | ColorIntent::Closed => {
                let before = self.colour_before.take_if(|(line, _)| *line == index);
                // Given up, on the colour it opened with too: what the line waited for before
                // waits again.
                if let (ColorIntent::Cancelled(_) | ColorIntent::Dismissed, Some((_, before))) =
                    (intent, before)
                {
                    row.staged = before;
                    if let (Control::Shaped(shaped), Some(Value::Text(json))) =
                        (&mut row.control, &row.staged)
                    {
                        shaped.show(json);
                    }
                }
            }
            ColorIntent::None | ColorIntent::Opened => return,
        }
        // The picker shut: a colour the session holds already (it never left, or was applied
        // meanwhile) waits for nothing, and the swatch shows again what the session holds.
        if row
            .staged
            .as_ref()
            .is_some_and(|value| holds(row.source, session, value))
        {
            row.staged = None;
        }
        if row.staged.is_none() {
            if read_row(row, session, self.language) {
                self.laid_for = None;
            }
            // Nothing waits on the line any more: no dry run for it.
            self.forget_dry_run(index);
        }
    }

    /// Presses the control of the line named `name` ([`Config::press`]), or gives the name back to
    /// be pressed again once the schema of the host came, when it has not come yet (`--settings
    /// <page> --open <line>` given before the lines of the engine). A line not shown whole once the
    /// schema came is said.
    pub(crate) fn press_when_ready(
        &mut self,
        name: String,
        setup: (&Text, &Look),
        session: &Session,
    ) -> Option<String> {
        if self.press(&name, setup, session) {
            return None;
        }
        if session.settings.schema_pending() {
            return Some(name);
        }
        t3dd_base::say_error!("t3dd-editor: --open: no line {name} shown whole on the page");
        None
    }

    /// Opens the page of the line named `name`, scrolls it until the line is shown whole, and
    /// gives its control the focus: what `editor.settings.open` asks with `name` (EX-25), which
    /// opens nothing over it. Whether there is such a line, shown whole.
    pub(crate) fn go_to(&mut self, name: &str, (text, look): (&Text, &Look)) -> bool {
        let Some(index) = self.rows.iter().position(|row| row.name == name) else {
            return false;
        };
        if self.reveal(index, (text, look)).is_none() {
            return false;
        }
        // A line typed in already stays as it is.
        if self.focus != Some(Focus::Row(index)) {
            self.lose_focus(text, look);
            if let Some(first) = self.first_stop(index, (text, look)) {
                self.come_to(first, (text, look));
            }
        }
        true
    }

    /// Writes `words` in the search, as `editor.settings.open` asks with `search`: the lines
    /// found shown from their top.
    pub(crate) fn search_for(&mut self, words: &str, (text, look): (&Text, &Look)) {
        if self.search.text() == words {
            return;
        }
        // The lines shown change: the gesture of the pointer ends first.
        self.end_gesture((text, look));
        self.search.set(words);
        self.scroll.offset = 0;
        self.show(text, look);
    }

    /// The words of the search.
    pub(crate) fn searched(&self) -> &str {
        self.search.text()
    }

    /// The name of the line whose control has the focus, if one has it.
    #[cfg(test)]
    pub(crate) fn focused_line(&self) -> Option<&str> {
        let index = self.frame.at().and_then(parts::row_of)?;
        self.rows.get(index).map(|row| &*row.name)
    }

    /// The page of the line named `name`, if one has it.
    #[cfg(test)]
    pub(crate) fn page_of(&self, name: &str) -> Option<PageId> {
        self.rows
            .iter()
            .find(|row| row.name == name)
            .map(|row| row.page)
    }

    /// Whether a text is being typed in a line: the window is not made again under it.
    pub(crate) fn typing(&self) -> bool {
        self.typing.is_some()
    }

    /// Whether a gesture of the pointer holds a line ([`HeldLine`]): the window is not made again
    /// under it.
    fn holding(&self) -> bool {
        self.held.is_some()
    }

    /// Whether the window is to be made again for the schema `session` holds: a schema came
    /// since its lines were made, and no text is typed nor line held (made again once they end).
    pub(crate) fn remade_for_schema(&self, session: &Session) -> bool {
        self.schema_moved(session) && !self.typing() && !self.holding()
    }

    /// Presses the control of the line named `name` as the mouse would (its list or its picker
    /// opens); whether the line is shown whole.
    pub(crate) fn press(
        &mut self,
        name: &str,
        (text, look): (&Text, &Look),
        session: &Session,
    ) -> bool {
        // A press commanded ends the gesture of the pointer first: nothing else talks to its line.
        self.end_gesture((text, look));
        // The capture of the undo given the shortcut of the pause: the warning of a combination
        // another command holds.
        if name == HELD_SHORTCUT {
            let [Some((key, mods)), _] = command::defaults(Action::TogglePause) else {
                return false;
            };
            let pressed = self.press_shortcut((Action::Undo, 0), (text, look), session);
            if pressed {
                let _ = self.event(Event::Key(key, mods), (text, look), session);
            }
            return pressed;
        }
        // The second place of the undo given the second key of removing, replaced: removing keeps
        // its first key, its second place empty; both lines offer their defaults back.
        if name == REPLACED_SHORTCUT {
            let [_, Some((key, mods))] = command::defaults(Action::Remove) else {
                return false;
            };
            if !self.press_shortcut((Action::Undo, 1), (text, look), session) {
                return false;
            }
            let _ = self.event(Event::Key(key, mods), (text, look), session);
            return self.press_replace((text, look), session);
        }
        match self.rows.iter().position(|row| row.name == name) {
            Some(index) => self.press_row(index, (text, look), session),
            None => false,
        }
    }

    /// The line of the shortcut of `action`, if one has it.
    fn shortcut_row(&self, action: Action) -> Option<usize> {
        self.rows.iter().position(
            |row| matches!(&row.control, Control::Capture(shortcut) if shortcut.action == action),
        )
    }

    /// Presses the capture of the place `slot` of the shortcut of `action` as the mouse would (it
    /// waits for a combination); whether its line is shown whole.
    pub(crate) fn press_shortcut(
        &mut self,
        (action, slot): (Action, usize),
        (text, look): (&Text, &Look),
        session: &Session,
    ) -> bool {
        let Some(index) = self.shortcut_row(action) else {
            return false;
        };
        let Some(control) = self.reveal(index, (text, look)) else {
            return false;
        };
        let Some(rect) = slot_rects(control, look).get(slot).copied() else {
            return false;
        };
        self.press_at(Rect::middle(rect), (text, look), session);
        true
    }

    /// Presses the button that puts the defaults back of the shortcut of `action`, as the mouse
    /// would; whether its line is shown whole.
    #[cfg(any(test, feature = "self-test"))]
    pub(crate) fn press_shortcut_reset(
        &mut self,
        action: Action,
        (text, look): (&Text, &Look),
        session: &Session,
    ) -> bool {
        let Some(index) = self.shortcut_row(action) else {
            return false;
        };
        if self.reveal(index, (text, look)).is_none() {
            return false;
        }
        let Some(reset) = self.visible.iter().find_map(|(item, rect)| {
            (*item == Item::Row(index)).then(|| self.line_at(index, *rect).reset)
        }) else {
            return false;
        };
        self.press_at(Rect::middle(reset), (text, look), session);
        true
    }

    /// Moves to `point`, presses and releases there, as the mouse would.
    /// What the press asks first, if it asks something.
    fn press_at(
        &mut self,
        point: (f32, f32),
        (text, look): (&Text, &Look),
        session: &Session,
    ) -> ConfigIntent {
        let mods = Mods::NONE;
        let mut asked = ConfigIntent::None;
        for event in [
            Event::Move(point, mods),
            Event::Down(point, mods),
            Event::Up(point, mods),
        ] {
            let intent = self.take_event(event, (text, look), session);
            if asked == ConfigIntent::None {
                asked = intent;
            }
            self.read_skipped(session);
        }
        asked
    }

    /// Presses the button that replaces of the warning of a combination held, as the mouse would;
    /// whether the view shows it.
    pub(crate) fn press_replace(
        &mut self,
        (text, look): (&Text, &Look),
        session: &Session,
    ) -> bool {
        self.place(look);
        let Some(button) = self.conflict_button(text, look) else {
            return false;
        };
        self.press_at(Rect::middle(button), (text, look), session);
        true
    }

    /// Presses the control of the line `index` as the mouse would, at its start; whether the line
    /// is shown whole.
    fn press_row(&mut self, index: usize, (text, look): (&Text, &Look), session: &Session) -> bool {
        let Some(rect) = self.reveal(index, (text, look)) else {
            return false;
        };
        // At its start: the swatch of a colour, the field of a list.
        let point = rect.square_at_start(rect.h).middle();
        self.press_at(point, (text, look), session);
        true
    }

    /// Opens the page of the line `index` and scrolls it into view, as a person would: the
    /// rectangle of its control, if the line is then shown whole.
    fn reveal(&mut self, index: usize, (text, look): (&Text, &Look)) -> Option<Rect> {
        // The view moved by a command: the gesture of the pointer ends first.
        self.end_gesture((text, look));
        self.place(look);
        // On another page: its page is opened first.
        if self.control_of(index).is_none()
            && let Some(line) = self
                .pages
                .iter()
                .position(|page| page.id == self.rows[index].page)
        {
            self.choose(line, text, look);
            self.place(look);
        }
        self.bring_into_view(index, look)
    }

    /// Draws the line `index` at `rect`.
    fn draw_row(
        &mut self,
        canvas: &mut Canvas,
        (text, look): (&Text, &Look),
        index: usize,
        rect: Rect,
    ) {
        let control = self.own_control(index, rect);
        let clashing = self.clashing(index);
        let Some(row) = self.rows.get_mut(index) else {
            return;
        };
        let line = row.said.line().at((rect.x, rect.y));
        line.draw(
            canvas,
            (text, look),
            &row.said.setting_words(look),
            row.staged.is_some(),
        );
        if let Some((words, action, warns)) = row.said.note() {
            let said = note_words(words, action, warns, look);
            row.kept
                .note_line
                .draw(canvas, (text, look), line.note, &said);
        }
        let field_width = measured_field(row, look);
        match &mut row.control {
            Control::Toggle(toggle, on) => {
                toggle.draw(canvas, look, Toggle::at_end(look, control, 0), *on);
            }
            Control::Choice(select, options, chosen) => {
                let label = options.get(*chosen).copied().unwrap_or_default();
                select.draw(canvas, text, look, control, label);
            }
            Control::Number(field, spec) => field.draw(canvas, text, look, spec, control),
            Control::SliderField(pair, spec) => {
                pair.draw(canvas, (text, look), (control, field_width), spec);
            }
            Control::Slider(slider, spec, value, words) => {
                let (track, readout) = slider_parts(control, look);
                slider.draw(canvas, look, track, spec, *value);
                Slider::draw_readout(canvas, (text, look), readout, words);
            }
            Control::Text(field) => field.draw(canvas, text, look, control, ""),
            Control::Color(field) => field.draw(canvas, text, look, control),
            Control::Shaped(shaped) => shaped.field.draw(canvas, (text, look), control),
            Control::Action(state, words) => {
                let width = Button::width(text, look, words).min(control.w);
                let at = Rect::new(control.right() - width, control.y, width, control.h);
                Button::draw(canvas, text, look, at, (words, ButtonKind::Neutral), state);
            }
            Control::Readout(words) => {
                widgets::draw_value(canvas, (text, look), control, (Style::Value, words));
            }
            Control::Capture(shortcut) => {
                let prompt = Label::CapturePrompt.text(self.language);
                let unbound = Label::CaptureUnbound.text(self.language);
                let rects = slot_rects(control, look);
                let (action, signs) = (shortcut.action, &self.signs);
                let typed = |keys: Option<Combination>| {
                    keys.map(|keys| command::as_typed(action, keys, signs))
                };
                for (((capture, slot), rect), clashing) in shortcut
                    .captures
                    .iter()
                    .zip(shortcut.shown().map(typed))
                    .zip(rects)
                    .zip(clashing)
                {
                    // An empty place says so at rest.
                    capture.draw_with_help(
                        canvas,
                        (text, look),
                        (rect, clashing),
                        (slot, &command::KEY_WORDS),
                        (prompt, unbound),
                    );
                }
                // A combination another command holds too: the mark of the alert before the
                // buttons, in the danger's color.
                if clashing.contains(&true) {
                    let mark = clash_mark(look, control);
                    widgets::Glyph::put(
                        canvas,
                        text,
                        Icon::Alert,
                        ((mark.x, mark.y), mark.w),
                        look.danger,
                    );
                }
            }
            Control::None => {}
        }
        // Its button that puts the default back, playing once the line is not at its default.
        if let Some(differs) = row.reset_differs() {
            row.reset
                .draw_in_window(canvas, (text, look), line.reset, differs);
        }
    }
}

/// The line among `rows` whose shortcut holds `combination`, other than the line `editing`, whose
/// shortcut plays in `context`: searched in that context, then in those it lies in, then in those
/// that lie in it; the first found.
fn holder_of(
    rows: &[Row],
    editing: usize,
    context: KeyContext,
    combination: Combination,
) -> Option<usize> {
    let held_in = |wanted: KeyContext| {
        rows.iter()
            .enumerate()
            .find_map(|(rank, row)| match &row.control {
                Control::Capture(shortcut)
                    if rank != editing
                        && shortcut.context == wanted
                        && shortcut.shown().contains(&Some(combination)) =>
                {
                    Some(rank)
                }
                _ => None,
            })
    };
    let parents = std::iter::successors(context.parent(), |up| up.parent());
    let children = KeyContext::ALL
        .into_iter()
        .filter(move |inner| inner.lies_in(context));
    std::iter::once(context)
        .chain(parents)
        .chain(children)
        .find_map(held_in)
}

/// The width of `control` at the end of its line, as the web editor draws it (a list as its widest
/// choice, a field, a slider and its value, the buttons of a shortcut, a button as its word, the
/// swatch of a colour alone); none for a switch, a readout and keys, which take the room the line
/// keeps and lay themselves in it.
fn own_width(control: &mut Control, (text, look): (&Text, &Look)) -> Option<i64> {
    let widths = look.setting_controls;
    Some(match control {
        Control::Choice(_, options, _) => Select::width(text, look, options).min(widths.most),
        Control::Number(..) | Control::Text(_) => widths.field,
        // A setting of the engine: its field as wide as its widest value and its unit, measured
        // here, with the line, never at an image ([`measured_field`] reads it back).
        Control::SliderField(_, spec) => {
            widths.slider.0 + look.gap + spec.width_holding((text, look), widths.field)
        }
        Control::Slider(..) => widths.slider.0 + look.gap + widths.slider.1.min(look.readout_width),
        Control::Capture(_) => {
            let count = i64::try_from(SLOTS).unwrap_or(1);
            count * widths.shortcut + (count - 1) * look.gap
        }
        Control::Action(_, words) => Button::width(text, look, words),
        Control::Color(_) => widths.swatch,
        Control::Shaped(shaped) => return shaped.field.width((text, look), widths.field),
        Control::Toggle(..) | Control::Readout(_) | Control::None => {
            return None;
        }
    })
}

/// The rectangle of a control `width` wide ([`own_width`]) in `room`, the room its line keeps for
/// it: at the end of it.
fn own_rect(width: Option<i64>, room: Rect) -> Rect {
    let width = width.unwrap_or(room.w).min(room.w);
    Rect::new(room.right() - width, room.y, width, room.h)
}

/// The width of the field of the slider and field of `row`, read back from the width of its
/// control measured with the line ([`own_width`]); the field of the look before it is measured.
fn measured_field(row: &Row, look: &Look) -> i64 {
    let widths = look.setting_controls;
    row.width
        .map_or(widths.field, |width| width - widths.slider.0 - look.gap)
}

/// Whether `control` is being typed in: its text edited, the keys its own.
fn typing(control: &Control) -> bool {
    match control {
        Control::SliderField(pair, _) => pair.field.is_editing(),
        Control::Number(field, _) => field.is_editing(),
        Control::Text(field) => field.is_editing(),
        Control::Shaped(shaped) => shaped.field.is_editing(),
        _ => false,
    }
}

/// Whether a gesture of the pointer holds `control`: a rail dragged, the box of a number pressed
/// or dragged, not typed in. Its line captures the pointer ([`HeldLine`]); a value read meanwhile from
/// the host waits for its end ([`Config::read_skipped`]).
fn pointer_gesture(control: &Control) -> bool {
    match control {
        Control::Slider(slider, ..) => slider.is_dragging(),
        Control::SliderField(pair, _) => pair.is_held(),
        Control::Number(field, _) => field.is_pressed(),
        Control::Shaped(shaped) => shaped.field.is_held(),
        _ => false,
    }
}

/// How many lines `control` shows: those of a list, one for any other.
fn control_lines(control: &Control) -> usize {
    match control {
        Control::Shaped(shaped) => shaped.field.lines(),
        _ => 1,
    }
}

/// The value the color `color` picked for `control` gives: the color itself on a line of example,
/// its parts on a setting of the engine.
fn picked_value(control: &mut Control, color: Pixel) -> Value {
    match control {
        Control::Shaped(shaped) => {
            shaped.field.take_color();
            Value::Text(shaped.json())
        }
        _ => Value::Color(color),
    }
}

/// The rail of a slider and the readout of its value at its end, in `control`: the room the line
/// keeps for the value after a slider (`controls.look.setting_slider_value`) and the width of a
/// readout (`controls.look.readout_width`), the narrower, so that neither setting gives a room the
/// other cuts; never more than half of the control.
fn slider_parts(control: Rect, look: &Look) -> (Rect, Rect) {
    let readout = look
        .setting_controls
        .slider
        .1
        .min(look.readout_width)
        .min(control.w / crate::numbers::HALVES);
    let track = Rect::new(
        control.x,
        control.y,
        (control.w - readout - look.gap).max(0),
        control.h,
    );
    (
        track,
        Rect::new(control.right() - readout, control.y, readout, control.h),
    )
}

/// The choice `now` of a list showing `chosen`: the value that then waits, none when it is the one
/// shown (nothing changed).
fn choose_option(chosen: &mut usize, now: usize) -> Option<Value> {
    if now == *chosen {
        return None;
    }
    *chosen = now;
    u16::try_from(now).ok().map(Value::Choice)
}

/// `words` wait as the text of a line: written in the room of the text already waiting, if one
/// is; else in a new room ([`text_room`]).
fn stage_text(staged: &mut Option<Value>, words: &str) {
    if let Some(Value::Text(waiting)) = staged {
        waiting.clear();
        waiting.push_str(words);
        return;
    }
    let mut waiting = text_room();
    waiting.push_str(words);
    *staged = Some(Value::Text(waiting));
}

/// A room for a text waiting, or for what waited before an edit: as large as a field's, which a
/// key never grows. Every such room is made here.
fn text_room() -> String {
    String::with_capacity(TEXT_BYTES)
}

/// The edit of a text typed from nothing waiting ends, the text in `staged` written in the room
/// `typed_before` lent it: not `kept` (given up, written, or forgotten), nothing waits and that
/// room comes back for the next edit; kept waiting, the room stays with the text, and another is
/// reserved, once.
fn end_typed(typed_before: &mut String, staged: &mut Option<Value>, kept: bool) {
    let given_back = if kept { None } else { staged.take() };
    *typed_before = match given_back {
        Some(Value::Text(room)) => room,
        _ => text_room(),
    };
}

/// Makes `control` inactive, at the opacity of the chart: its setting is not set here.
fn disable(control: &mut Control) {
    set_disabled(control, true);
}

/// Makes `control` inactive (`disabled`) or active again.
fn set_disabled(control: &mut Control, disabled: bool) {
    match control {
        Control::Toggle(toggle, _) => toggle.set_disabled(disabled),
        Control::Choice(select, ..) => select.disabled = disabled,
        Control::Number(field, _) => field.disabled = disabled,
        Control::Slider(slider, ..) => slider.disabled = disabled,
        Control::SliderField(pair, _) => pair.set_disabled(disabled),
        Control::Text(field) => field.disabled = disabled,
        Control::Color(field) => field.disabled = disabled,
        Control::Shaped(shaped) => shaped.field.set_disabled(disabled),
        Control::Action(state, _) => state.set_disabled(disabled),
        Control::Capture(_) | Control::Readout(_) | Control::None => {}
    }
}

/// The slider and field of a setting of the engine between `min` and `max`, a whole number or
/// not, in `unit`: its step and its decimals drawn from its range ([`rail_step`]); what is typed
/// kept as typed, the engine checking its bounds; its steps, of the rail as of the field, counted
/// from zero, the values a person reads.
fn engine_pair(
    (min, max): (f64, f64),
    whole: bool,
    (unit, ways): (&'static str, NumberWays),
) -> Control {
    let (step, decimals) = rail_step((min, max), whole, ways);
    let spec = NumberSpec {
        min,
        max,
        exact_typing: true,
        ..NumberSpec::new(step, decimals).unit(unit).steps_from(0.0)
    };
    Control::SliderField(SliderField::new(min), spec)
}

/// The field of a decimal of a setting of the engine between `min` and `max`, in `unit`: the step
/// and the decimals of a rail over its range, or those the person chose for a number whose setting
/// says neither (`ways`); what is typed kept as typed, the engine checking its bounds.
pub(crate) fn decimal_spec(
    (min, max): (f64, f64),
    (unit, ways): (&'static str, NumberWays),
) -> NumberSpec {
    let (step, decimals) = if min.is_finite() && max.is_finite() {
        rail_step((min, max), false, ways)
    } else {
        (ways.step, ways.decimals_shown())
    };
    NumberSpec {
        min,
        max,
        exact_typing: true,
        ..NumberSpec::new(step, decimals).unit(unit)
    }
}

/// The base of a « nice » step, a power of ten: the base of the decimals of a number, the
/// foundation's.
const NICE_BASE: f64 = t3dd_controls::numbers::DECIMAL_BASE_F64;

/// Fixed (math): the factors of a « nice » step, each from the geometric middle between it and the
/// one below (the square roots of 2, 10 and 50), the largest first; the largest is the next rung
/// of the 1-2-5 sequence, the base itself.
const NICE_FACTORS: [(f64, f64); 3] = [
    (7.071_067_811_865_476, NICE_BASE),
    (3.162_277_660_168_379_5, 5.0),
    (std::f64::consts::SQRT_2, 2.0),
];

/// The step of the rail of a setting of the engine running from `min` to `max`, and the decimals
/// its field writes: a power of ten times 1, 2 or 5 nearest to the share of the range
/// `ways` give a step,
/// the « nice » step of the scales of charts (d3, `tickIncrement`); decimals enough to write it,
/// never fewer than those of `ways`; for a whole number, a whole step and no decimal.
fn rail_step((min, max): (f64, f64), whole: bool, ways: NumberWays) -> (f64, usize) {
    let span = (max - min).abs();
    let step = if span.is_finite() && span > 0.0 {
        let raw = span / ways.slider_steps;
        let power = NICE_BASE.powf(raw.log10().floor());
        let factor = NICE_FACTORS
            .into_iter()
            .find_map(|(from, factor)| (raw / power >= from).then_some(factor))
            .unwrap_or(1.0);
        factor * power
    } else {
        ways.step
    };
    if whole {
        return (step.round().max(1.0), 0);
    }
    let decimals = (-step.log10()).ceil().clamp(0.0, f64::from(f64::DIGITS)) as usize;
    (step, decimals.max(ways.decimals))
}

/// Whether `session` holds `value`, a colour, as the value of the line read from `source`: a line of
/// example holds it as itself, a setting of the engine as the JSON of its parts.
fn holds(source: Source, session: &Session, value: &Value) -> bool {
    match source {
        Source::Sample(rank) => session.samples.value(rank) == Some(value),
        Source::Engine(key) => match (session.settings.value(key), value) {
            (Some(SettingValue::Text(held)), Value::Text(json)) => session
                .settings
                .shape(key)
                .is_some_and(|shape| shape.same(held, json)),
            _ => false,
        },
        Source::Shown => false,
    }
}

/// The words and the tooltip of the target `target` in `language`.
fn target_label(target: WindowTarget, language: Language) -> (&'static str, &'static str) {
    let (words, hint) = match target {
        WindowTarget::Auto => (Label::TargetAuto, Label::TargetAutoHint),
        WindowTarget::AllProjects => (Label::TargetAllProjects, Label::TargetAllProjectsHint),
        WindowTarget::Project => (Label::TargetProject, Label::TargetProjectHint),
        WindowTarget::Trial => (Label::TargetTrial, Label::TargetTrialHint),
    };
    (words.text(language), hint.text(language))
}

/// Where a value written at `level` goes, in `language`: what a line says when the target chosen
/// means another level.
fn where_words(level: Level, language: Language) -> &'static str {
    match level {
        Level::AllProjects => Label::LevelWhereAllProjects,
        Level::Project => Label::LevelWhereProject,
        Level::Player => Label::LevelWherePlayer,
        Level::Trial => Label::LevelWhereTrial,
    }
    .text(language)
}

/// What the note `note` says in `language`: its words, those of its button, whether it warns, and
/// what its button does; none for a value masked whose value is not read yet.
fn note_said(note: &LineNote, language: Language) -> Option<(NoteWords, Option<NoteAct>)> {
    let mut words = String::new();
    match note {
        LineNote::Masked {
            written, by, value, ..
        } => {
            if value.is_empty() {
                return None;
            }
            let source = source_words(by, language);
            crate::labels::fill(
                &mut words,
                Label::NoteMasked.text(language),
                &[&source, value],
            );
            // Global under a value of the project: written for this project; under another level
            // the window writes: that value taken back.
            let act = match Level::of_position(by) {
                Some(Level::Project) if *written == Level::AllProjects => Some((
                    Label::ActionWriteForProject,
                    NoteAct::WriteAt(Level::Project),
                )),
                Some(level) => Some((Label::ActionRemoveIt, NoteAct::Remove(level))),
                None => None,
            };
            let action = act.map_or("", |(said, _)| said.text(language));
            Some(((words, action, false), act.map(|(_, act)| act)))
        }
        LineNote::Refused(why) => {
            crate::labels::fill(&mut words, Label::NoteRefused.text(language), &[why]);
            Some(((words, "", true), None))
        }
        LineNote::ChangedOnDisk => {
            words.push_str(Label::NoteChangedOnDisk.text(language));
            Some(((words, "", false), None))
        }
        LineNote::SessionChanged(level) => {
            crate::labels::fill(
                &mut words,
                Label::NoteSessionChanged.text(language),
                &[where_words(*level, language)],
            );
            Some(((words, "", false), None))
        }
    }
}

/// What a line says under its sentence in `language`: the note of the window (`note`, born of a
/// gesture) first, else the note of the state of its value (`state`); a note of the window that
/// says nothing yet (a value masked whose masking value is not read) leaves the note of the state
/// said. Its words, those of its button, whether it warns, and what its button does.
fn line_note(
    note: Option<&LineNote>,
    state: Option<&StateNote>,
    language: Language,
) -> Option<(NoteWords, Option<NoteAct>)> {
    note.and_then(|note| note_said(note, language)).or_else(|| {
        let (words, action, act) = state?.said(language);
        Some(((words, action, false), act.map(NoteAct::State)))
    })
}

/// Shows in `row` its value in `session`, and whether that value is not its default; a value only
/// read said in `language`. Whether it shows another count of lines now (a list of another length):
/// the page is then to be laid again.
#[must_use]
fn read_row(row: &mut Row, session: &Session, language: Language) -> bool {
    let lines = control_lines(&row.control);
    // A shortcut shows what the session holds, unless a capture waits on it, or a place the window
    // changed is not told yet: read before, the change would be lost.
    if let Control::Capture(shortcut) = &mut row.control {
        // The profile of the navigation gives some of them.
        shortcut.defaults = session.shortcuts.defaults(shortcut.action);
        if shortcut.waiting().is_none() && shortcut.slots == shortcut.told {
            let held = session.shortcuts.places(shortcut.action);
            shortcut.slots = held;
            shortcut.told = held;
        }
        return false;
    }
    match row.source {
        Source::Sample(rank) => {
            // The slider of the size of the text moves by the step the registry holds.
            if Samples::text_size() == Some(rank)
                && let Control::Slider(_, spec, ..) = &mut row.control
            {
                spec.step = f64::from(session.settings.text().scale_step);
            }
            row.differs = session.samples.changed_in(rank, &session.settings);
            if let Some(value) = session.samples.value(rank) {
                show_value(&mut row.control, value);
            }
        }
        Source::Engine(key) => {
            row.differs = session.settings.changed(key);
            if let Some(value) = session.settings.value(key) {
                show_engine(&mut row.control, value, language);
            }
        }
        Source::Shown => {}
    }
    control_lines(&row.control) != lines
}

/// Shows the value of example `value` in `control`.
fn show_value(control: &mut Control, value: &Value) {
    match (control, value) {
        (Control::Toggle(_, on), Value::Bool(now)) => *on = *now,
        (Control::Choice(_, _, chosen), Value::Choice(rank)) => *chosen = usize::from(*rank),
        (Control::Number(field, _), Value::Number(number)) => field.set(*number),
        (Control::SliderField(pair, _), Value::Number(number)) => pair.field.set(*number),
        (Control::Slider(_, _, shown, words), Value::Number(number)) => {
            *shown = *number;
            write_slider_words(words, *number);
        }
        (Control::Text(field), Value::Text(words)) => field.set(words),
        (Control::Color(field), Value::Color(color)) => field.set(*color),
        _ => {}
    }
}

/// Shows the value of the engine `value` in `control`, a value only read said in `language`.
fn show_engine(control: &mut Control, value: &SettingValue, language: Language) {
    match (control, value) {
        (Control::Toggle(_, on), SettingValue::Bool(now)) => *on = *now,
        (Control::Choice(_, _, chosen), SettingValue::Choice(rank)) => {
            *chosen = usize::from(*rank);
        }
        (Control::Number(field, _), SettingValue::Unsigned(number)) => field.set(*number as f64),
        (Control::Number(field, _), SettingValue::Signed(number)) => field.set(*number as f64),
        (Control::Number(field, _), SettingValue::Float(number)) => field.set(*number),
        // A slider and its field: the value, which the field holds and writes.
        (Control::SliderField(pair, _), value) => {
            if let Some(number) = value.as_float() {
                pair.field.set(number);
            }
        }
        (Control::Text(field), SettingValue::Text(words)) => field.set(words),
        (Control::Shaped(shaped), SettingValue::Text(json)) => shaped.show(json),
        // What the window only reads, a line of no kind it sets, the host gives as it writes it
        // (JSON): said in words, as the other values are.
        (Control::Readout(words), SettingValue::Text(text)) => {
            words.clear();
            settings_origin::write_said_value(words, text, crate::labels::decimal_sign(), language);
        }
        _ => {}
    }
}

/// The page named `name` on the command line, if one is.
pub(crate) fn page_named(name: &str) -> Option<PageId> {
    PAGES
        .iter()
        .find(|decl| decl.name == name)
        .map(|decl| decl.id)
}

/// The name of the page `page`, as `page_named` reads it back.
pub(crate) fn page_name(page: PageId) -> &'static str {
    PAGES
        .iter()
        .find(|decl| decl.id == page)
        .map_or("", |decl| decl.name)
}

#[cfg(test)]
mod tests {

    use super::*;
    use crate::command::{SettingArgs, SettingNameArgs};
    use crate::session::Host;
    use crate::settings::{
        Density, HistorySettings, LookSettings, NavigationSettings, PresentSettings,
        ReadoutSettings, ReduceMotion, Theme,
    };
    use t3dd_controls::widgets::Mods;
    use t3dd_controls::widgets::test_kit::canvas as test_canvas;

    #[test]
    fn the_column_of_the_pages_keeps_the_wider_space_before_its_words() {
        // web editor's note 10 (settings and right click): a line of page « remplissage 0 12 », wider than a
        // list's elsewhere.
        let (_, session, _on) = opened();
        let text = crate::test_kit::loaded();
        let look = crate::test_kit::look(1.0);
        let config = Config::open(
            &session,
            (Language::French, &look, &text),
            Rect::new(0, 0, 1520, 1080),
            None,
        );
        assert_eq!(config.nav, NavList::default().with_wide_lines());
        assert_ne!(config.nav, NavList::default());
    }

    // It reads an aid of the tests of the controls, held only with the debug assertions.
    #[cfg(debug_assertions)]
    #[test]
    fn time_passing_lays_nothing_out_in_the_window_of_the_settings() {
        let (_, session, _on) = opened();
        let text = crate::test_kit::text(1.0);
        // The font of dots counts no layout: without the font of the system, nothing to see.
        if !text.smooth() {
            return;
        }
        let look = crate::test_kit::look(1.0);
        let mut config = Config::open(
            &session,
            (Language::French, &look, &text),
            Rect::new(0, 0, 1520, 1080),
            None,
        );
        // Its bars read the clock all the same.
        let bars = config.bars();
        let before = text.laid();
        let counted = allocation_counter::measure(|| {
            config.event(Event::Tick(5), (&text, &look), &session);
        });
        assert_eq!(text.laid() - before, 0, "no text laid out for time passing");
        assert_eq!(counted.count_total, 0, "nothing made for time passing");
        assert_eq!(config.bars(), bars);
    }

    #[test]
    fn the_bar_of_the_page_hides_on_time_even_while_a_list_is_open() {
        let (_, session, _on) = opened();
        let text = crate::test_kit::text(1.0);
        let look = crate::test_kit::look(1.0);
        let setup = (&text, &look);
        let mut config = window(&session, setup, PageId::General);
        // The page scrolled a moment ago: its bar shows.
        config.scroll.tick(0);
        let scrolled = Event::Wheel((5.0, 5.0), 10.0);
        let view = Rect::new(0, 0, 100, 100);
        config.scroll.event(scrolled, &look, view, 1000);
        assert!(config.scroll.lingers());
        // The page at its top, its lines whole. A list of the page opened by a click.
        config.scroll.offset = 0;
        config.place(&look);
        let Some(index) = config.visible.iter().find_map(|(item, _)| match item {
            Item::Row(index) if matches!(config.rows[*index].control, Control::Choice(..)) => {
                Some(*index)
            }
            _ => None,
        }) else {
            panic!("a list on the page");
        };
        let Some(list) = config.control_of(index) else {
            panic!("seen whole");
        };
        click(&mut config, Rect::middle(list), setup, &session);
        assert!(config.open_popup().is_some(), "the list open");
        config.event(Event::Tick(look.scroll_linger + 1), setup, &session);
        assert!(!config.scroll.lingers(), "the bar hidden all the same");
    }

    /// The window opened by the name of a line (`editor.settings.open {name}`), as a command
    /// opens it, never shown: on the page of the line, scrolled so that the line is shown whole,
    /// the focus on its control, nothing opened over it; a name no line has goes nowhere.
    #[test]
    fn open_by_name_scrolls_to_the_line_and_focuses_it() {
        let (_, session, _on) = opened();
        let text = crate::test_kit::text(1.0);
        let look = crate::test_kit::look(1.0);
        let setup = (&text, &look);
        let mut config = Config::open(
            &session,
            (Language::French, &look, &text),
            Rect::new(0, 0, 1520, 600),
            None,
        );
        // A line of example out of view while its page shows from its top.
        let Some(index) = (0..config.rows.len()).rev().find(|index| {
            let (page, name) = (config.rows[*index].page, config.rows[*index].name.clone());
            config.show_page(page, setup);
            config.place(&look);
            crate::sample_data::Samples::rank(&name).is_some()
                && config.control_of(*index).is_none()
                && config.reveal(*index, setup).is_some()
        }) else {
            panic!("a line out of view from the top of its page");
        };
        let name = config.rows[index].name.clone();
        let page = config.rows[index].page;
        config.show_page(PageId::General, setup);
        assert!(config.go_to(&name, setup), "{name} found");
        assert_eq!(config.page_id(), Some(page), "on its page");
        assert!(config.scroll.offset > 0, "scrolled down to it");
        assert!(config.control_of(index).is_some(), "shown whole");
        assert_eq!(config.focused_line(), Some(&*name), "the focus on it");
        assert!(config.open_popup().is_none(), "nothing opened over it");
        assert!(!config.go_to("no.line", setup));
    }

    /// The registry of commands and the session of a world of 120 entities.
    fn opened() -> (Host, Session, crate::test_kit::OnHost) {
        let (turn, host, session, link) = crate::test_kit::opened_on_host(0);
        (host, session, crate::test_kit::OnHost::new(link, turn))
    }

    /// The pointer moved to `at`, over a part of the line of the setting `name` that says where its
    /// value comes from: the host is asked it, once, the bubble `tip` shown at once with nothing
    /// said; then the host answers and the window follows it.
    #[track_caller]
    fn hovered_asks_origin(
        config: &mut Config,
        (session, on): (&mut Session, &mut crate::test_kit::OnHost),
        setup: (&Text, &Look),
        (name, at, tip): (&str, (f32, f32), &str),
    ) {
        let asked = config.event(Event::Move(at, Mods::default()), setup, session);
        assert_eq!(
            asked,
            ConfigIntent::Settings(SettingsAsk::Origin(name.to_owned()))
        );
        let Some((_, shown)) = config.tip() else {
            panic!("{tip}: a bubble is shown");
        };
        assert_eq!(shown.name, tip);
        assert_eq!(shown.explains, "", "nothing said before the host answers");
        assert_eq!(session.settings.ask_origin(name), Ok(()));
        crate::test_kit::settle(session, &mut on.link);
        let _ = config.follow(session);
    }

    /// A click at `point`.
    fn click(
        config: &mut Config,
        point: (f32, f32),
        setup: (&Text, &Look),
        session: &Session,
    ) -> ConfigIntent {
        let mods = Mods::default();
        let _ = config.event(Event::Move(point, mods), setup, session);
        let _ = config.event(Event::Down(point, mods), setup, session);
        config.event(Event::Up(point, mods), setup, session)
    }

    /// Plays `calls` as the editor plays them: a line of example through the registry of
    /// commands of the editor, then its boundary; a setting of the engine through its host, its
    /// answers waited for.
    fn play(
        (host, session, on): (&mut Host, &mut Session, &mut crate::test_kit::OnHost),
        calls: Vec<(String, Option<String>)>,
    ) {
        let mut samples = 0;
        for (name, value) in calls {
            if Samples::rank(&name).is_some() {
                samples += 1;
                let answer = match value {
                    Some(value) => host.lend("editor.sample.set", &SettingArgs { name, value }),
                    None => host.lend("editor.sample.clear", &SettingNameArgs { name }),
                };
                assert!(answer.is_none(), "refused at once: {answer:?}");
                continue;
            }
            let sent = match &value {
                Some(words) => session.settings.set(&name, words),
                None => session.settings.reset(&name),
            };
            assert_eq!(sent, Ok(()), "{name}");
        }
        if samples > 0 {
            crate::test_kit::without_time_limit(host);
            assert!(host.boundary(session) > 0);
        }
        crate::test_kit::settle(session, &mut on.link);
    }

    /// What waits in `config` applied as Apply does ([`play`]), then read again by the window.
    fn apply_staged(
        config: &mut Config,
        (host, session, on): (&mut Host, &mut Session, &mut crate::test_kit::OnHost),
    ) {
        let calls = config.take_staged();
        play((host, &mut *session, on), calls);
        assert!(config.follow(session));
    }

    /// The rank of the line named `name`.
    fn row_named(config: &Config, name: &str) -> usize {
        match config.rows.iter().position(|row| row.name == name) {
            Some(rank) => rank,
            None => panic!("a line {name}"),
        }
    }

    /// Every setting of the tools of a project has its line on the page of the project, with the
    /// words of its declaration. Fault to see failing: their sets left out of the host.
    #[test]
    fn the_settings_of_the_tools_of_a_project_are_on_their_page() {
        let (_host, session, _on) = opened();
        let (text, look) = (crate::test_kit::loaded(), crate::test_kit::look(1.0));
        let config = window(&session, (&text, &look), PageId::Project);
        let settings = || {
            t3dd_project_settings::SETTING_SETS
                .iter()
                .flat_map(|set| set.settings)
        };
        assert!(settings().count() > 0);
        for setting in settings() {
            let row = &config.rows[row_named(&config, setting.name)];
            assert!(row.page == PageId::Project, "{}", setting.name);
            assert!(matches!(row.source, Source::Engine(_)), "{}", setting.name);
        }
    }

    /// The line of the profile of the navigation says what each press does in the profile chosen,
    /// before it is applied too; the gestures a person chooses open with the profile `custom`.
    #[test]
    fn the_line_of_the_navigation_says_what_each_press_does() {
        let (_host, session, _on) = opened();
        let text = crate::test_kit::loaded();
        let look = crate::test_kit::look(1.0);
        let mut config = window(&session, (&text, &look), PageId::Three);
        let [profile, gestures @ ..] = navigation_profile::LINES;
        let mut notes = Vec::new();
        for chosen in NavigationProfile::ALL {
            let rank = row_named(&config, profile);
            let Control::Choice(_, _, line) = &mut config.rows[rank].control else {
                panic!("{profile} is a list");
            };
            *line = chosen.rank();
            config.describe_navigation();
            let note = format!("{:?}", config.rows[rank].said);
            // Where nothing was chosen yet, `custom` does what `walk_and_fly` does.
            let as_before = notes.iter().position(|before| *before == note);
            let expected = (chosen == NavigationProfile::Custom)
                .then_some(NavigationProfile::WalkAndFly.rank());
            assert_eq!(as_before, expected, "{chosen:?}");
            notes.push(note);
            for name in gestures {
                let row = &config.rows[row_named(&config, name)];
                let open = chosen == NavigationProfile::Custom;
                assert_eq!(row.greyed.is_none(), open, "{chosen:?} {name}");
            }
        }
    }

    /// The button of the page of the shortcuts gives every action its keys by default again, and
    /// the session hears of it.
    #[test]
    fn the_button_of_the_shortcuts_puts_back_the_keys_of_the_profile() {
        let (_host, session, _on) = opened();
        let text = crate::test_kit::loaded();
        let look = crate::test_kit::look(1.0);
        let mut config = window(&session, (&text, &look), PageId::Shortcuts);
        let Some(index) = config.shortcut_row(Action::Undo) else {
            panic!("the undo has a line");
        };
        let slots = |config: &Config| match &config.rows[index].control {
            Control::Capture(shortcut) => shortcut.slots,
            _ => panic!("a capture"),
        };
        if let Control::Capture(shortcut) = &mut config.rows[index].control {
            shortcut.slots[0] = Held::Given(None);
        }
        config.restore_shortcuts();
        assert_eq!(slots(&config), [Held::Default; SLOTS]);
        assert!(config.untold, "the session is told");
    }

    #[test]
    fn a_line_changed_waits_then_apply_writes_it_and_the_default_comes_back() {
        let (mut host, mut session, mut on) = opened();
        let text = crate::test_kit::loaded();
        let look = crate::test_kit::look(1.0);
        let setup = (&text, &look);
        let mut config = window(&session, setup, PageId::World);
        // A switch of the editor the window sets, on the page General: every section folded but
        // its own.
        let name = ReadoutSettings::PER_IMAGE_NAME;
        config.choose(
            config
                .pages
                .iter()
                .position(|page| page.id == PageId::General)
                .unwrap_or_default(),
            &text,
            &look,
        );
        let layout = config.layout;
        let rank = row_named(&config, name);
        let Some(section) = config.rows[rank].section else {
            panic!("{name} is in a section")
        };
        for index in 0..config.sections.len() {
            let wanted = index == section;
            if config.sections[index].page != PageId::General
                || config.sections[index].head.open == wanted
            {
                continue;
            }
            config.place(&look);
            let head = config
                .visible
                .iter()
                .find(|(item, _)| *item == Item::Section(index))
                .map(|(_, rect)| *rect);
            let Some(head) = head else {
                panic!("the head of {} is seen", config.sections[index].title)
            };
            let _ = click(&mut config, Rect::middle(head), setup, &session);
        }
        let Source::Engine(key) = config.rows[rank].source else {
            panic!("of the engine")
        };
        let before = session.settings.value(key).cloned();
        // Scrolled down by the wheel until its line is seen.
        for _ in 0..100 {
            config.place(&look);
            if config.control_of(rank).is_some() {
                break;
            }
            let wheel = Event::Wheel(Rect::middle(layout.content), look.control as f32);
            let _ = config.event(wheel, setup, &session);
        }
        config.place(&look);
        let Some(control) = config.control_of(rank) else {
            panic!("{name} is seen")
        };
        let _ = click(
            &mut config,
            Rect::middle(Toggle::at_end(&look, control, 0)),
            setup,
            &session,
        );
        assert!(config.rows[rank].staged.is_some(), "the value waits");
        assert_eq!(
            session.settings.value(key).cloned(),
            before,
            "nothing written before Apply"
        );
        let intent = click(
            &mut config,
            Rect::middle(layout.button(FootRole::Apply)),
            setup,
            &session,
        );
        let ConfigIntent::Calls(calls, false) = intent else {
            panic!("Apply calls: {intent:?}")
        };
        assert_eq!(calls.len(), 1);
        play((&mut host, &mut session, &mut on), calls);
        config.sync(&session);
        assert_ne!(session.settings.value(key).cloned(), before);
        assert!(config.rows[rank].differs);
        // Its default, back by the button at the end of the line.
        config.place(&look);
        let Some((_, rect)) = config
            .visible
            .iter()
            .find(|(item, _)| *item == Item::Row(rank))
            .copied()
        else {
            panic!("{name} is seen");
        };
        let reset = config.line_at(rank, rect).reset;
        let intent = click(&mut config, Rect::middle(reset), setup, &session);
        let ConfigIntent::Calls(calls, false) = intent else {
            panic!("the reset calls: {intent:?}")
        };
        play((&mut host, &mut session, &mut on), calls);
        config.sync(&session);
        assert_eq!(session.settings.value(key).cloned(), before);
        assert!(!config.rows[rank].differs);
        // A line of example, changed then forgotten by Cancel (the page scrolled back up).
        let up = Event::Wheel(Rect::middle(layout.content), -1.0e6);
        let _ = config.event(up, setup, &session);
        let sample = row_named(&config, "general.autosave");
        config.place(&look);
        let Some(control) = config.control_of(sample) else {
            panic!("seen")
        };
        let _ = click(
            &mut config,
            Rect::middle(Toggle::at_end(&look, control, 0)),
            setup,
            &session,
        );
        assert!(config.rows[sample].staged.is_some());
        let _ = click(
            &mut config,
            Rect::middle(layout.button(FootRole::Cancel)),
            setup,
            &session,
        );
        assert!(config.rows[sample].staged.is_none());
        // Closing on a value not applied asks first: Escape keeps the window, Enter drops it.
        let mods = Mods::default();
        let _ = click(
            &mut config,
            Rect::middle(Toggle::at_end(&look, control, 0)),
            setup,
            &session,
        );
        assert!(config.pending());
        let escape = Event::Key(Key::Escape, mods);
        assert!(matches!(
            config.event(escape, setup, &session),
            ConfigIntent::Ask(_)
        ));
        assert!(config.asking, "the question is asked");
        assert_eq!(
            config.event(escape, setup, &session),
            ConfigIntent::None,
            "the window takes no input while it is asked"
        );
        assert_eq!(config.answer(false, &session), ConfigIntent::None);
        assert!(!config.asking && config.pending(), "kept");
        assert!(matches!(
            config.event(escape, setup, &session),
            ConfigIntent::Ask(_)
        ));
        assert_eq!(config.answer(true, &session), ConfigIntent::Close);
        assert!(!config.pending(), "dropped");
        // The search finds a line of another page.
        let mods = Mods::default();
        let _ = click(&mut config, Rect::middle(layout.top), setup, &session);
        let _ = config.event(Event::Text("max_steps"), setup, &session);
        let found = row_named(
            &config,
            t3dd_engine::settings::command::HistorySettings::MAX_STEPS_NAME,
        );
        assert!(
            config.items.contains(&Item::Row(found)),
            "{:?}",
            config.items
        );
        // The window given the focus back (an alert closed): the search keeps the keys, all its
        // text selected, and what is typed then replaces it.
        config.focus_back();
        let _ = config.event(Event::Text("max_"), setup, &session);
        assert_eq!(config.search.text(), "max_", "typed over the whole search");
        // Escape empties the search, then leaves it, then closes the window.
        let escape = Event::Key(Key::Escape, mods);
        assert_eq!(config.event(escape, setup, &session), ConfigIntent::None);
        assert_eq!(config.search.text(), "");
        assert_eq!(config.event(escape, setup, &session), ConfigIntent::None);
        assert_eq!(config.event(escape, setup, &session), ConfigIntent::Close);
    }

    #[test]
    fn each_control_of_a_setting_has_a_width_of_its_own_at_the_end_of_its_line() {
        let (_host, session, _on) = opened();
        let text = crate::test_kit::loaded();
        let look = crate::test_kit::look(1.0);
        let mut config = Config::open(
            &session,
            (Language::French, &look, &text),
            Rect::new(0, 0, 1520, 2000),
            Some(PageId::Appearance),
        );
        // The control of the first line shown whole that `pick` takes on `page`, and the room its
        // line keeps for it.
        let mut seen = |page: PageId, pick: &dyn Fn(&Control) -> bool| {
            let line = config
                .pages
                .iter()
                .position(|one| one.id == page && one.group.is_none())
                .unwrap_or_default();
            config.choose(line, &text, &look);
            config.place(&look);
            let found = config.visible.iter().find_map(|(item, rect)| match item {
                Item::Row(index) if pick(&config.rows[*index].control) => Some((*index, *rect)),
                _ => None,
            });
            let Some((index, rect)) = found else {
                panic!("a line of {page:?}")
            };
            let Some(control) = config.control_of(index) else {
                panic!("seen whole")
            };
            (control, config.line_at(index, rect).control)
        };
        let controls = look.setting_controls;
        // A slider of 160 and its value of 40 after it, at the end of the room.
        let (slider, room) = seen(PageId::Appearance, &|control| {
            matches!(control, Control::Slider(..))
        });
        assert_eq!(slider.w, controls.slider.0 + look.gap + controls.slider.1);
        assert_eq!(slider.right(), room.right());
        // A list as wide as its widest choice.
        let (list, room) = seen(PageId::Appearance, &|control| {
            matches!(control, Control::Choice(..))
        });
        assert!(list.w < controls.most, "{} wide", list.w);
        assert_eq!(list.right(), room.right());
        // A colour: its swatch alone, of 64, at the end of the room.
        let (swatch, room) = seen(
            PageId::Appearance,
            &|control| matches!(control, Control::Color(field) if field.swatch_only),
        );
        assert_eq!(swatch.w, controls.swatch);
        assert_eq!(swatch.right(), room.right());
        // A field of text of 150.
        let (field, _) = seen(PageId::Project, &|control| {
            matches!(control, Control::Text(_))
        });
        assert_eq!(field.w, controls.field);
        // The two places of a shortcut, a button of 160 each.
        let (shortcut, _) = seen(PageId::Shortcuts, &|control| {
            matches!(control, Control::Capture(_))
        });
        assert_eq!(shortcut.w, 2 * controls.shortcut + look.gap);
    }

    #[test]
    fn the_pointer_of_the_window_of_settings_is_what_the_piece_under_it_says() {
        let (_host, session, _on) = opened();
        let text = crate::test_kit::text(1.0);
        let look = crate::test_kit::look(1.0);
        let setup = (&text, &look);
        let mut config = window(&session, setup, PageId::General);
        // Laid in its window as it opens; the pointer comes over it.
        config.resize(Rect::new(0, 0, 2000, 1500), &text, &look);
        let _ = config.event(Event::Move((1.0, 1.0), Mods::NONE), setup, &session);
        let layout = config.layout;
        // The title of the page in 16 points semibold, as the web editor's.
        assert_eq!(layout.title.h, text.line_height(Style::PageTitle));
        assert!(text.line_height(Style::PageTitle) > text.line_height(Style::Title));
        assert_eq!(
            config.cursor_at(setup.1, Rect::middle(layout.top)),
            Cursor::Text
        );
        // OK and Cancel play; Apply waits for a value changed.
        assert_eq!(
            config.cursor_at(setup.1, Rect::middle(layout.button(FootRole::Cancel))),
            Cursor::Pointer
        );
        assert_eq!(
            config.cursor_at(setup.1, Rect::middle(layout.button(FootRole::Apply))),
            Cursor::NotAllowed
        );
        // The button of the default of a line at its default: its place, not allowed.
        let reset = config.visible.iter().find_map(|(item, rect)| match item {
            Item::Row(index) if config.rows[*index].settable() && !config.rows[*index].differs => {
                Some(config.line_at(*index, *rect).reset)
            }
            _ => None,
        });
        let Some(reset) = reset else {
            panic!("a line at its default");
        };
        assert_eq!(
            config.cursor_at(setup.1, Rect::middle(reset)),
            Cursor::NotAllowed
        );
        assert_eq!(config.cursor_at(setup.1, (1.0, 1999.0)), Cursor::Default);
        // Drawn, its place stays empty: one color all over it.
        let mut canvas = test_canvas(2000, 1500);
        config.draw(&mut canvas, setup);
        let ground = canvas.pixel(reset.x, reset.y);
        let empty = (reset.x..reset.right())
            .all(|x| (reset.y..reset.bottom()).all(|y| canvas.pixel(x, y) == ground));
        assert!(empty, "no glyph of the default at the default");
    }

    #[test]
    fn where_the_values_go_is_chosen_in_the_bar_and_a_greyed_line_says_why() {
        let (_host, mut session, mut on) = opened();
        let text = crate::test_kit::loaded();
        let look = crate::test_kit::look(1.0);
        let bounds = Rect::new(0, 0, 3000, 2000);
        let open = |page, session: &Session| window(session, (&text, &look), page);
        // Every page served by a host has the targets, under the bar of the window, at the end of
        // the line of the title of the page, which gives way to them; Global only once the host has
        // its source (`001-socle-du-moteur-et-reglages/205-reglages-decision-026-global.md`).
        let mut world = open(PageId::World, &session);
        let layout = world.layout;
        let rects = layout.actions;
        assert!(rects.iter().any(|rect| rect.w > 0), "a host: its targets");
        let line = layout.title.y + layout.title.h / 2;
        for (rank, rect) in rects.into_iter().enumerate() {
            if !world.target_shown(rank) {
                assert_eq!(rect.w, 0, "a target the host has not takes no room");
                continue;
            }
            assert!(
                rect.y >= layout.head.bottom(),
                "under the bar of the window"
            );
            assert!(
                rect.x >= layout.title.right(),
                "after the title of the page"
            );
            assert!((rect.y + rect.h / 2 - line).abs() <= 1, "on its line");
        }
        assert!(session.settings.has_all_projects(), "the host has Global");
        assert!(world.target_shown(1), "Global shows with its source");
        assert_eq!(world.target(), WindowTarget::Auto, "auto at the opening");
        let trial = TARGETS
            .iter()
            .position(|target| *target == WindowTarget::Trial)
            .unwrap_or_default();
        let intent = click(
            &mut world,
            Rect::middle(rects[trial]),
            (&text, &look),
            &session,
        );
        assert_eq!(world.target(), WindowTarget::Trial, "the trial chosen");
        assert_eq!(
            intent,
            ConfigIntent::Settings(SettingsAsk::Target(WindowTarget::Trial)),
            "the choice is written by the host's command"
        );
        // Its tooltip says what it does.
        let mods = Mods::default();
        let _ = world.event(
            Event::Move(Rect::middle(rects[0]), mods),
            (&text, &look),
            &session,
        );
        let Some((_, tip)) = world.tip() else {
            panic!("the target has a tooltip");
        };
        assert_eq!(tip.name, Label::TargetAuto.text(Language::French));
        assert_eq!(tip.explains, Label::TargetAutoHint.text(Language::French));
        // A line the window shows without setting it says why it is greyed.
        world.place(&look);
        let greyed = world.visible.iter().find_map(|(item, rect)| match *item {
            Item::Row(index) if !world.rows[index].settable() => Some((index, *rect)),
            _ => None,
        });
        let Some((index, greyed)) = greyed else {
            panic!("the world shows a line it does not set");
        };
        let _ = world.event(
            Event::Move(Rect::middle(greyed), mods),
            (&text, &look),
            &session,
        );
        let Some((_, tip)) = world.tip() else {
            panic!("a greyed line has a tooltip");
        };
        assert_eq!(Some(tip.explains), world.rows[index].greyed);
        // The choice played: the host holds it, and the same window in another language shows it,
        // at the same place, on the same page, in its words.
        let ConfigIntent::Settings(SettingsAsk::Target(chosen)) = intent else {
            panic!("a target asked");
        };
        assert_eq!(session.settings.choose_target(chosen), Ok(()));
        crate::test_kit::settle(&mut session, &mut on.link);
        assert_eq!(session.settings.target(), WindowTarget::Trial);
        let room = world.room;
        let english = world.in_language(&session, (Language::English, &look, &text), bounds);
        assert_eq!(english.room, room);
        assert_eq!(english.page_id(), Some(PageId::World));
        assert_eq!(english.target(), WindowTarget::Trial);
        assert_eq!(english.words[2], Label::SetOk.text(Language::English));
        // The window closed, the choice goes with it.
        session.settings.forget_target();
        crate::test_kit::settle(&mut session, &mut on.link);
        assert_eq!(session.settings.target(), WindowTarget::Auto);
    }

    /// A value typed at the keys asks the dry run of its words once, and again when they change:
    /// the note of a value masked comes to a value typed as to one clicked. Fault caught: a dry run
    /// asked only by the pointer, a value typed never foreseen.
    #[test]
    fn a_value_typed_at_the_keys_is_foreseen_once_a_word() {
        let (_host, session, _on) = opened();
        let text = crate::test_kit::loaded();
        let look = crate::test_kit::look(1.0);
        let setup = (&text, &look);
        let name = t3dd_settings::commands::FileSettings::LIST_PAGE_SIZE_NAME;
        let (mut config, _, field) =
            first_line(&session, setup, PageId::Project, &|row| row.name == name);
        let mods = Mods::default();
        let mut asked = Vec::new();
        let mut type_in = |config: &mut Config, words: &str| {
            let _ = click(config, Rect::middle(field), setup, &session);
            let _ = config.event(Event::Key(Key::End, mods), setup, &session);
            for _ in 0..8 {
                let _ = config.event(Event::Key(Key::Backspace, mods), setup, &session);
            }
            let _ = config.event(Event::Text(words), setup, &session);
            let intent = config.event(Event::Key(Key::Enter, mods), setup, &session);
            if let ConfigIntent::Settings(SettingsAsk::Foresee(values)) = intent {
                asked.extend(values);
            }
        };
        type_in(&mut config, "55");
        type_in(&mut config, "55");
        type_in(&mut config, "56");
        assert_eq!(
            asked,
            [
                (name.to_owned(), "55".to_owned()),
                (name.to_owned(), "56".to_owned()),
            ],
            "once a word"
        );
    }

    /// A line whose value the trial gives offers, at a right click, to put it in the project, and
    /// its button says, once the host is asked, which level it takes the value back from and what
    /// comes back (docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/002-editeur-reglages-architecture.md §3.4, lot L2). Fault caught: a value of the
    /// trial that cannot be kept from the window, or a button that takes a value back without saying
    /// which.
    #[test]
    fn a_line_of_the_trial_offers_the_project_and_its_button_says_what_comes_back() {
        let (_host, mut session, mut on) = opened();
        let text = crate::test_kit::loaded();
        let look = crate::test_kit::look(1.0);
        let setup = (&text, &look);
        let name = t3dd_settings::commands::FileSettings::LIST_PAGE_SIZE_NAME;
        assert_eq!(session.settings.set(name, "77"), Ok(()));
        crate::test_kit::settle(&mut session, &mut on.link);
        let (mut config, index, _) =
            first_line(&session, setup, PageId::Project, &|row| row.name == name);
        assert_eq!(config.rows[index].kept.back, Some(Level::Trial));
        let Some(rect) = config
            .visible
            .iter()
            .find_map(|(item, rect)| (*item == Item::Row(index)).then_some(*rect))
        else {
            panic!("{name} is seen");
        };
        let line = config.line_at(index, rect);
        let mods = Mods::default();
        // Its menu, at a right click on it: « Put in the project », chosen by the keys.
        let at = Rect::middle(line.label);
        let _ = config.event(Event::Secondary(at, mods), setup, &session);
        assert!(config.surface(setup).is_some(), "its menu opens");
        let _ = config.event(Event::Key(Key::Down, mods), setup, &session);
        let chosen = config.event(Event::Key(Key::Enter, mods), setup, &session);
        assert_eq!(
            chosen,
            ConfigIntent::Settings(SettingsAsk::MoveTo(name.to_owned(), Level::Project))
        );
        assert!(config.surface(setup).is_none(), "closed once chosen");
        // Its button: what it takes the value back from, then, the host asked once, what comes back.
        let reset = Rect::middle(line.reset);
        let hover = (name, reset, "Retirer la valeur : Essai");
        hovered_asks_origin(&mut config, (&mut session, &mut on), setup, hover);
        let again = config.event(Event::Move(reset, mods), setup, &session);
        assert_eq!(again, ConfigIntent::None, "asked once");
        let Some((_, tip)) = config.tip() else {
            panic!("its button has a tooltip");
        };
        assert_eq!(tip.explains, "Revient : Défaut (100)");
    }

    /// A line of example writes its unit in its field, and its button that puts the default back
    /// says the default its line declares (`009-editeur`): its explanation writes
    /// neither. Fault caught: a default or a unit written by hand in the words of a line (« 0,02 m
    /// by default » where the line's default is 0,005), false as soon as its declaration moves.
    #[test]
    fn a_line_of_example_takes_its_unit_and_its_default_from_its_declaration() {
        let (mut host, mut session, mut on) = opened();
        let text = crate::test_kit::loaded();
        let look = crate::test_kit::look(1.0);
        let setup = (&text, &look);
        let name = "physics.penetration_slop";
        let Some(rank) = Samples::rank(name) else {
            panic!("{name} is a line of example");
        };
        assert_eq!(session.samples.set(rank, "0.02"), Ok(()));
        let (mut config, index, _) =
            first_line(&session, setup, PageId::Physics, &|row| row.name == name);
        let Control::Number(_, spec) = &config.rows[index].control else {
            panic!("{name} is a number");
        };
        assert_eq!(spec.unit, "m", "its field writes its unit");
        let words = config.rows[index].said.help().to_owned();
        assert!(
            !words.chars().any(char::is_numeric),
            "its explanation writes no number: {words}"
        );
        let Some(rect) = config
            .visible
            .iter()
            .find_map(|(item, rect)| (*item == Item::Row(index)).then_some(*rect))
        else {
            panic!("{name} is seen");
        };
        let line = config.line_at(index, rect);
        let reset = Rect::middle(line.reset);
        let _ = config.event(Event::Move(reset, Mods::default()), setup, &session);
        let Some((_, tip)) = config.tip() else {
            panic!("its button says what comes back");
        };
        assert_eq!(tip.name, "Remettre la valeur par défaut");
        let sign = crate::labels::decimal_sign();
        assert_eq!(tip.explains, format!("Revient : Défaut (0{sign}005)"));
        // Put back by its button, the pointer still on it: its bubble goes at once, as the one of
        // a line of the engine, not at the next move of the pointer.
        let intent = click(&mut config, reset, setup, &session);
        let ConfigIntent::Calls(calls, false) = intent else {
            panic!("the reset calls: {intent:?}")
        };
        play((&mut host, &mut session, &mut on), calls);
        assert!(config.follow(&session), "the value put back is read");
        assert_eq!(config.rows[index].reset_differs(), Some(false));
        assert!(config.tip().is_none(), "its button says nothing more");
        assert!(!config.back_tip(index, &session, false));
        // A switch and an empty text say their default in words, never as a command writes them
        // (« false », « »).
        for (line, page, value, said) in [
            ("debug.stats", PageId::Debug, "true", "Désactivé"),
            ("project.summary", PageId::Project, "a summary", "Vide"),
        ] {
            let Some(rank) = Samples::rank(line) else {
                panic!("{line} is a line of example");
            };
            assert_eq!(session.samples.set(rank, value), Ok(()));
            let (mut config, index, _) = first_line(&session, setup, page, &|row| row.name == line);
            let Some(rect) = config
                .visible
                .iter()
                .find_map(|(item, rect)| (*item == Item::Row(index)).then_some(*rect))
            else {
                panic!("{line} is seen");
            };
            let reset = Rect::middle(config.line_at(index, rect).reset);
            let _ = config.event(Event::Move(reset, Mods::default()), setup, &session);
            let Some((_, tip)) = config.tip() else {
                panic!("{line}: its button says what comes back");
            };
            assert_eq!(tip.explains, format!("Revient : Défaut ({said})"), "{line}");
        }
    }

    /// A value of the engine the window shows read only, which the host gives as it writes it
    /// (JSON, the one way a line read only is given its value), is said as a person reads it, as
    /// the other values are: a switch by its word, never « true »; a decimal with the sign of the
    /// region; a list by its items, parted by « ; » where a comma parts the decimals, so that
    /// « 0,01, 0,1 » never reads as four numbers; a choice by its name, without its quotes; an
    /// empty value and an empty list by the word that says it.
    #[test]
    fn a_value_of_the_engine_read_only_is_said_in_words() {
        let french = Language::French;
        let sign = crate::labels::decimal_sign();
        let list = crate::labels::list_sign(sign);
        let decimals = |items: &[&str]| {
            items
                .iter()
                .map(|item| item.replace('.', &sign.to_string()))
                .collect::<Vec<_>>()
                .join(list)
        };
        let shown = [
            ("true", String::from("Activé")),
            ("false", String::from("Désactivé")),
            ("0.25", decimals(&["0.25"])),
            ("[0.01,0.1,1,10.0]", decimals(&["0.01", "0.1", "1", "10"])),
            ("\"fast\"", String::from("fast")),
            ("\"\"", String::from("Vide")),
            ("null", String::from("Vide")),
            ("[]", String::from("Vide")),
        ];
        for (value, said) in shown {
            let mut control = Control::Readout(String::from("before"));
            show_engine(&mut control, &SettingValue::Text(Box::from(value)), french);
            let Control::Readout(words) = &control else {
                panic!("a line read only stays read only");
            };
            assert_eq!(*words, said, "{value}");
        }
        // Its list is parted by a semicolon exactly where a comma parts the decimals.
        assert_eq!(crate::labels::list_sign(','), "; ");
        assert_eq!(crate::labels::list_sign('.'), ", ");
    }

    /// The theme, the density, the accent and the reduced motion are set by the window: each line
    /// writes its setting (`editor.look.*`, `controls.look.accent`), which is the one source, and
    /// shows what it holds; put back, the setting's default shows again.
    #[test]
    fn the_appearance_lines_write_their_settings_and_show_what_they_hold() {
        let (_host, mut session, mut on) = opened();
        let text = crate::test_kit::loaded();
        let look = crate::test_kit::look(1.0);
        let config = window(&session, (&text, &look), PageId::Appearance);
        for name in [
            "appearance.theme",
            "appearance.density",
            "appearance.accent",
            "appearance.font_scale",
        ] {
            let index = row_named(&config, name);
            assert!(config.rows[index].settable(), "{name} set by the window");
        }
        // No animation to cut yet: the line of the reduced motion is greyed, and says why (M4).
        let motion = &config.rows[row_named(&config, "appearance.reduce_motion")];
        assert!(!motion.settable(), "greyed");
        assert_eq!(
            motion.greyed,
            Some(Label::NoMotionToReduce.text(Language::French))
        );
        let appearance = |session: &Session| session.settings.followed().appearance.now().clone();
        // A line writes its setting by the setting's own name, the words of the setting
        // (`Samples::setting_words`, what the window sends); the line's name is refused, naming
        // the setting (one name, never two: M7).
        let mut write = |line: &str, value: Value| {
            let Some((setting, words)) =
                Samples::rank(line).and_then(|rank| Samples::setting_words(rank, &value))
            else {
                panic!("{line} shows a setting");
            };
            assert_eq!(
                session.set_setting(line, &words),
                Err(crate::engine_settings::Refusal::Shown(setting)),
                "{line}"
            );
            let written =
                crate::test_kit::write_setting(&mut session, &mut on.link, setting, Some(&words));
            assert_eq!(written, Ok(()), "{setting}");
        };
        write("appearance.theme", Value::Choice(1));
        write("appearance.density", Value::Choice(1));
        write("appearance.reduce_motion", Value::Bool(true));
        write("appearance.accent", Value::Color([0, 0, 0xff, 0xff]));
        write("appearance.font_scale", Value::Number(1.25));
        assert_eq!(appearance(&session).theme, Theme::Light);
        assert_eq!(appearance(&session).density, Density::Compact);
        assert_eq!(appearance(&session).reduce_motion, ReduceMotion::On);
        assert_eq!(session.settings.followed().look.now().accent, 0xff_00_00);
        assert_eq!(session.settings.text().scale, 1.25);
        // Written by its name, as a command of the terminal writes it, the line shows it
        // (finding 28).
        let written = crate::test_kit::write_setting(
            &mut session,
            &mut on.link,
            LookSettings::THEME_NAME,
            Some("0"),
        );
        assert_eq!(written, Ok(()));
        let rank = Samples::rank("appearance.theme");
        assert_eq!(
            rank.and_then(|rank| session.samples.value(rank)),
            Some(&Value::Choice(0))
        );
        // Put back by the setting's name: the reduced motion follows the system again, never
        // « off » (finding 29); by the line's, refused.
        assert_eq!(
            session.reset_setting("appearance.reduce_motion"),
            Err(crate::engine_settings::Refusal::Shown(
                LookSettings::REDUCE_MOTION_NAME
            ))
        );
        let written = crate::test_kit::write_setting(
            &mut session,
            &mut on.link,
            LookSettings::REDUCE_MOTION_NAME,
            None,
        );
        assert_eq!(written, Ok(()));
        assert_eq!(
            session.settings.followed().appearance.now().reduce_motion,
            ReduceMotion::System
        );
        // Put back: the setting's default.
        let written = crate::test_kit::write_setting(
            &mut session,
            &mut on.link,
            t3dd_controls::settings::LookValues::ACCENT_NAME,
            None,
        );
        assert_eq!(written, Ok(()));
        assert_eq!(
            session.settings.followed().look.now().accent,
            t3dd_controls::settings::LookValues::ACCENT_DEFAULT
        );
    }

    /// Tab pressed, `held` with it, until the keys reach a field typed in: the parts between two
    /// fields (a button, a switch, a list) are passed.
    #[track_caller]
    fn walk_to_a_field(config: &mut Config, held: Mods, setup: (&Text, &Look), session: &Session) {
        config.list_stops(setup);
        for _ in 0..=config.stops.len() {
            let _ = config.event(Event::Key(Key::Tab, held), setup, session);
            if config.focus.is_some() {
                return;
            }
        }
        panic!("Tab reaches no field");
    }

    /// Tab reaches every part that is played, on every page, in the order they are listed, each
    /// shown whole, and changes nothing on its way; Shift and Tab goes back the same way: the
    /// search, the pages, the choices of where the values go, the sections, the switches, the
    /// boxes, the swatches, the choices, the fields, the buttons, the foot. Fault caught: a part
    /// the pointer alone reaches.
    #[test]
    fn tab_reaches_every_part_of_every_page_and_changes_nothing() {
        use widgets::StopRole;
        let (_host, session, _on) = opened();
        let text = crate::test_kit::loaded();
        let look = crate::test_kit::look(1.0);
        let setup = (&text, &look);
        let mut seen = std::collections::BTreeSet::new();
        for page in &PAGES {
            let mut config = window(&session, setup, page.id);
            config.list_stops(setup);
            let listed: Vec<_> = config
                .stops
                .iter()
                .filter(|stop| stop.enabled)
                .copied()
                .collect();
            seen.extend(listed.iter().map(|stop| stop.role.name()));
            for (held, order) in [
                (Mods::NONE, listed.clone()),
                (
                    Mods::NONE.with_shift(true),
                    listed.iter().rev().copied().collect(),
                ),
            ] {
                config.lose_focus(&text, &look);
                config.frame.leave();
                for stop in order {
                    let _ = config.event(Event::Key(Key::Tab, held), setup, &session);
                    assert_eq!(config.frame.at(), Some(stop.id), "{}: {stop:?}", page.name);
                    let typed = config.focus.is_some();
                    assert_eq!(
                        typed,
                        stop.role == StopRole::Field,
                        "{}: {stop:?}",
                        page.name
                    );
                }
            }
            assert!(
                !config.pending(),
                "{}: a value changed on the way",
                page.name
            );
        }
        for role in [
            StopRole::Button,
            StopRole::Switch,
            StopRole::Check,
            StopRole::Section,
            StopRole::Swatch,
            StopRole::Choice,
            StopRole::Field,
            StopRole::List,
        ] {
            assert!(
                seen.contains(role.name()),
                "no {} in the pages",
                role.name()
            );
        }
    }

    /// A command reads every part of the window with its name and plays it: a switch pressed, a
    /// choice, a field and a page given by their words; a part it has not, and words that are none
    /// of its choices, are refused. Fault caught: a part shown that no command can play.
    #[test]
    fn a_command_reads_and_plays_the_parts_of_the_settings() {
        let (_host, session, _on) = opened();
        let text = crate::test_kit::loaded();
        let look = crate::test_kit::look(1.0);
        let setup = (&text, &look);
        let mut said = crate::window_said::WindowSaid::default();
        for page in &PAGES {
            let mut config = window(&session, setup, page.id);
            config.say(&mut said, setup);
            assert_eq!(said.parts().len(), config.stops.len());
            for part in said.parts() {
                assert!(
                    !part.name.is_empty(),
                    "{}: {} has no name",
                    page.name,
                    part.id
                );
            }
        }
        let mut config = window(&session, setup, PageId::General);
        let is_switch = |row: &Row| row.settable() && matches!(row.control, Control::Toggle(..));
        let (index, _) = shown_line(&mut config, PageId::General, &is_switch, setup);
        let id = config.first_stop(index, setup);
        let id = id.unwrap_or_else(|| panic!("the switch is played"));
        let held = |config: &mut Config, said: &mut crate::window_said::WindowSaid| {
            config.say(said, setup);
            let part = said.parts().iter().find(|part| part.id == id);
            part.map(|part| part.value.clone())
        };
        let before = held(&mut config, &mut said);
        assert!(config.play_part((id, None), setup, &session).is_some());
        assert_ne!(held(&mut config, &mut said), before, "turned");
        assert!(config.pending(), "waiting for Apply");
        let title = {
            let is_title = |row: &Row| row.name == "project.title";
            let (index, _) = shown_line(&mut config, PageId::Project, &is_title, setup);
            config.first_stop(index, setup).map(|id| (index, id))
        };
        let Some((index, id)) = title else {
            panic!("the title is played");
        };
        assert!(
            config
                .play_part((id, Some("Orbit")), setup, &session)
                .is_some()
        );
        assert!(
            matches!(&config.rows[index].staged, Some(Value::Text(words)) if words == "Orbit"),
            "typed whole"
        );
        let wanted = Label::PagePhysics.text(Language::French);
        assert!(
            config
                .play_part((parts::PAGES, Some(wanted)), setup, &session)
                .is_some()
        );
        assert_eq!(config.pages[config.page].title, wanted);
        assert!(
            config
                .play_part((parts::PAGES, Some("?")), setup, &session)
                .is_none()
        );
        let none = widgets::StopId::new(usize::MAX - 1, 0);
        assert!(config.play_part((none, None), setup, &session).is_none());
    }

    /// The part `name` of the window as it is said in `session`, asked by a `person` or by a program.
    #[track_caller]
    fn part_named(
        session: &Session,
        name: &str,
        words: Option<&str>,
        person: bool,
    ) -> crate::window_said::PartAsk {
        let mut windows = session.editor.windows_said.iter();
        let part = windows.find_map(|(_, window)| {
            let mut parts = window.parts().iter();
            parts.find(|part| part.name == name).map(|part| part.id)
        });
        crate::window_said::PartAsk {
            window: "settings".to_owned(),
            part: part.unwrap_or_else(|| panic!("a part {name}")),
            name: Some(name.to_owned()),
            words: words.map(str::to_owned),
            person,
        }
    }

    /// A part asked by a program goes the whole way: refused until the person agrees, then waiting
    /// for the editor, played in the window, and written once the program plays Apply, agreed too.
    #[test]
    fn a_part_a_program_asks_is_played_once_the_person_agrees() {
        use t3dd_command::{CallRequest, CallTicket, Grants, codes as gate};
        let (mut host, mut session, mut on) = opened();
        crate::test_kit::without_time_limit(&mut host);
        let text = crate::test_kit::loaded();
        let look = crate::test_kit::look(1.0);
        let setup = (&text, &look);
        let mut config = window(&session, setup, PageId::Project);
        let registry = std::sync::Arc::clone(host.shared_registry());
        let wake = crate::engine_host::HostWake::new();
        let person = crate::engine_host::local_source(&registry, Grants::interface(), &wake);
        let mut person = person.unwrap_or_else(|why| panic!("{why}"));
        let title = config.rows[row_named(&config, "project.title")]
            .said
            .title()
            .to_owned();
        let apply = Label::SetApply.text(Language::French);
        let mut calls = Vec::new();
        for (name, words) in [(title.as_str(), Some("Orbit")), (apply, None)] {
            config.say(session.editor.windows_said.of("settings"), setup);
            let ask = part_named(&session, name, words, false);
            let words = words.map_or(String::new(), |words| format!(r#", "text": "{words}""#));
            let json = format!(
                r#"{{"window": "settings", "part": "{}", "name": "{name}"{words}}}"#,
                ask.part
            );
            let Some(held) = host.call_json("editor.window.part.run", &json) else {
                panic!("{name}: the person is asked first");
            };
            assert_eq!(held.error_code(), Some(gate::NEEDS_CONFIRMATION), "{name}");
            assert!(session.editor.windows_said.asked.is_empty(), "{name}");
            let mut person_call = |name: &str, json: &str| match person
                .call(&registry, CallRequest::json(name, json))
            {
                CallTicket::Ready(answer) => {
                    assert_eq!(answer.error_code(), None, "{:?}", answer.error_text());
                    answer.json_value(&registry)
                }
                _ => panic!("{name} is answered at once"),
            };
            let waiting = person_call(t3dd_command::CONFIRMATION_LIST, "{}");
            let Some(token) = waiting["result"]["confirmations"][0]["token"].as_str() else {
                panic!("the call waits: {waiting}");
            };
            let agreed = format!(r#"{{"token": "{token}"}}"#);
            let _ = person_call(t3dd_command::CONFIRMATION_APPROVE, &agreed);
            // The call goes again at the next read of the program.
            assert!(host.answer().is_none(), "{name}: under way");
            host.boundary(&mut session);
            let answer = host.answer().map(|answer| answer.error_code());
            assert_eq!(answer, Some(None), "{name}: agreed");
            let asked = std::mem::take(&mut session.editor.windows_said.asked);
            assert_eq!(asked, [ask], "{name}");
            for ask in &asked {
                assert!(session.editor.windows_said.find(ask).is_ok(), "{name}");
                let part = (ask.part, ask.words.as_deref());
                match config.play_part(part, setup, &session) {
                    Some(ConfigIntent::Calls(asked, false)) => calls.extend(asked),
                    Some(_) => {}
                    None => panic!("{name} is played"),
                }
            }
        }
        assert_eq!(
            calls,
            [("project.title".to_owned(), Some("Orbit".to_owned()))]
        );
        play((&mut host, &mut session, &mut on), calls);
        assert!(!config.pending(), "written");
    }

    /// No program plays the line of a setting marked `admin`, nor Apply and OK while one waits; the
    /// person does, and the rest of the window is played as before.
    #[test]
    fn no_program_writes_an_admin_setting_by_the_window() {
        use crate::window_said::PartRefusal;
        let (_host, mut session, _on) = opened();
        let text = crate::test_kit::loaded();
        let look = crate::test_kit::look(1.0);
        let setup = (&text, &look);
        let mut config = window(&session, setup, PageId::Project);
        let admin = row_named(
            &config,
            t3dd_settings::RegistrySettings::MAX_TEXT_BYTES_NAME,
        );
        let guarded = config.rows[admin].said.title().to_owned();
        let title = config.rows[row_named(&config, "project.title")]
            .said
            .title()
            .to_owned();
        let foot = [Label::SetApply, Label::SetOk].map(|label| label.text(Language::French));
        assert!(config.stage("project.title", "Orbit"));
        config.say(session.editor.windows_said.of("settings"), setup);
        let found = |session: &Session, name: &str, person: bool| {
            let ask = part_named(session, name, None, person);
            session.editor.windows_said.find(&ask).err()
        };
        for name in [title.as_str(), foot[0], foot[1]] {
            assert_eq!(found(&session, name, false), None, "{name}");
        }
        assert_eq!(found(&session, &guarded, false), Some(PartRefusal::Person));
        assert_eq!(found(&session, &guarded, true), None);
        config.rows[admin].staged = Some(Value::Number(4096.0));
        config.say(session.editor.windows_said.of("settings"), setup);
        for name in foot {
            assert_eq!(
                found(&session, name, false),
                Some(PartRefusal::Person),
                "{name}"
            );
            assert_eq!(found(&session, name, true), None, "{name}");
        }
        assert_eq!(found(&session, &title, false), None);
    }

    /// A part asked while the list of another line is open is played: the list closes first. Fault
    /// caught: the press taken by the list, the part said to be played.
    #[test]
    fn a_part_is_played_with_the_list_of_another_line_open() {
        let (_host, session, _on) = opened();
        let text = crate::test_kit::loaded();
        let look = crate::test_kit::look(1.0);
        let setup = (&text, &look);
        let mut config = window(&session, setup, PageId::General);
        let first = |config: &mut Config, pick: &dyn Fn(&Row) -> bool| {
            let (index, _) = shown_line(config, PageId::General, pick, setup);
            let id = config.first_stop(index, setup);
            (index, id.unwrap_or_else(|| panic!("the line is played")))
        };
        let choice = |row: &Row| row.settable() && matches!(row.control, Control::Choice(..));
        let switch = |row: &Row| row.settable() && matches!(row.control, Control::Toggle(..));
        let ((list, choice), (line, switch)) =
            (first(&mut config, &choice), first(&mut config, &switch));
        assert!(config.play_part((choice, None), setup, &session).is_some());
        assert_eq!(config.open_popup(), Some(list), "its list open");
        assert!(config.play_part((switch, None), setup, &session).is_some());
        assert_eq!(config.open_popup(), None, "closed");
        assert!(config.rows[line].staged.is_some(), "turned");
    }

    /// While the question before closing is asked, a command plays no part: what waits is kept or
    /// dropped by its answer alone.
    #[test]
    fn no_part_is_played_under_the_question_before_closing() {
        let (_host, session, _on) = opened();
        let text = crate::test_kit::loaded();
        let look = crate::test_kit::look(1.0);
        let setup = (&text, &look);
        let mut config = window(&session, setup, PageId::Project);
        assert!(config.stage("project.title", "Orbit"));
        assert!(matches!(config.close(setup), ConfigIntent::Ask(_)));
        let physics = Label::PagePhysics.text(Language::French);
        let page = (parts::PAGES, Some(physics));
        assert!(config.play_part(page, setup, &session).is_none());
        let _ = config.answer(false, &session);
        assert!(config.play_part(page, setup, &session).is_some());
        assert!(config.pending());
    }

    /// Tab passes from a field typed in to the next one of the page, the field left validated
    /// (what it holds waits for Apply), all the text of the next one selected; Shift and Tab goes
    /// back; past the last field, the search; a number reached by Tab is typed in too.
    #[test]
    fn tab_passes_to_the_next_field_of_the_settings_and_validates_the_one_left() {
        let (_host, session, _on) = opened();
        let text = crate::test_kit::loaded();
        let look = crate::test_kit::look(1.0);
        let setup = (&text, &look);
        let mut config = window(&session, setup, PageId::Project);
        let held = Mods::NONE.with_shift(true);
        let (title, summary) = (
            row_named(&config, "project.title"),
            row_named(&config, "project.summary"),
        );
        let is_title = |row: &Row| row.name == "project.title";
        let (_, field) = shown_line(&mut config, PageId::Project, &is_title, setup);
        let _ = click(&mut config, Rect::middle(field), setup, &session);
        let _ = config.event(Event::Text("z"), setup, &session);
        walk_to_a_field(&mut config, Mods::NONE, setup, &session);
        assert!(
            matches!(&config.rows[title].staged, Some(Value::Text(words)) if words.ends_with('z')),
            "the field left is validated, its text waiting"
        );
        assert_eq!(config.focus, Some(Focus::Row(summary)));
        assert!(config.row_edited(summary), "the next field is typed in");
        // What is typed replaces all of its text.
        let _ = config.event(Event::Text("w"), setup, &session);
        assert!(matches!(&config.rows[summary].staged, Some(Value::Text(words)) if words == "w"));
        walk_to_a_field(&mut config, held, setup, &session);
        assert_eq!(config.focus, Some(Focus::Row(title)));
        assert!(config.row_edited(title) && !config.row_edited(summary));
        // On, each field reached typed in, up to the search past the last one.
        for _ in 0..config.rows.len() {
            walk_to_a_field(&mut config, Mods::NONE, setup, &session);
            match config.focus {
                Some(Focus::Row(index)) => assert!(config.row_edited(index), "{index} typed in"),
                Some(Focus::Search) => break,
                None => panic!("Tab left no field with the keys"),
            }
        }
        assert_eq!(
            config.focus,
            Some(Focus::Search),
            "past the last field, the search"
        );
        assert!(config.search.is_editing());
        // A page of numbers: Tab types in the next one.
        let (mut config, first, field) = first_line(&session, setup, PageId::Physics, &is_number);
        let _ = click(&mut config, Rect::middle(field), setup, &session);
        assert_eq!(config.focus, Some(Focus::Row(first)));
        walk_to_a_field(&mut config, Mods::NONE, setup, &session);
        let Some(Focus::Row(next)) = config.focus else {
            panic!("a field of a number after the first");
        };
        assert!(next != first && config.row_edited(next));
    }

    /// With no field holding the keys, Tab gives them to the search and Shift and Tab to the last
    /// field; Tab with Command or Option walks nowhere and leaves the field typed in; a search
    /// alone, Tab keeps it, typed in.
    #[test]
    fn tab_starts_at_the_ends_walks_only_alone_or_with_shift_and_keeps_a_field_alone() {
        let (_host, session, _on) = opened();
        let text = crate::test_kit::loaded();
        let look = crate::test_kit::look(1.0);
        let setup = (&text, &look);
        let mut config = window(&session, setup, PageId::Project);
        let tab = Event::Key(Key::Tab, Mods::NONE);
        assert_eq!(config.focus, None);
        let _ = config.event(tab, setup, &session);
        assert_eq!(config.focus, Some(Focus::Search), "Tab: the search");
        assert!(config.search.is_editing());
        let away = Rect::middle(config.layout.title);
        let _ = click(&mut config, away, setup, &session);
        assert_eq!(config.focus, None);
        let last = config.items.iter().rev().find_map(|item| match *item {
            Item::Row(index)
                if config.rows[index].settable()
                    && matches!(config.rows[index].control, Control::Text(_)) =>
            {
                Some(index)
            }
            _ => None,
        });
        walk_to_a_field(&mut config, Mods::NONE.with_shift(true), setup, &session);
        assert_eq!(
            config.focus,
            last.map(Focus::Row),
            "Shift and Tab: the last"
        );
        let title = row_named(&config, "project.title");
        let is_title = |row: &Row| row.name == "project.title";
        let (_, field) = shown_line(&mut config, PageId::Project, &is_title, setup);
        let _ = click(&mut config, Rect::middle(field), setup, &session);
        for held in [Mods::NONE.with_command(true), Mods::NONE.with_alt(true)] {
            let _ = config.event(Event::Key(Key::Tab, held), setup, &session);
            assert_eq!(config.focus, Some(Focus::Row(title)), "{held:?}");
            assert!(config.row_edited(title), "{held:?}: still typed in");
        }
        let search = Rect::middle(config.layout.top);
        let _ = click(&mut config, search, setup, &session);
        let _ = config.event(Event::Text("qqqqzzzz"), setup, &session);
        let _ = config.event(tab, setup, &session);
        assert!(
            !config.search.is_editing(),
            "no line found: past the search"
        );
        assert_eq!(config.frame.at(), Some(parts::PAGES), "the list of pages");
    }

    /// A line greyed because the editor does not apply it, not at its default, keeps its button
    /// that puts the default back.
    #[test]
    fn a_line_greyed_until_the_editor_applies_it_can_be_put_back_to_its_default() {
        let (_host, session, _on) = opened();
        let text = crate::test_kit::loaded();
        let look = crate::test_kit::look(1.0);
        let config = &mut window(&session, (&text, &look), PageId::Rendering);
        let Some(greyed) = config.rows.iter().position(|row| {
            !row.settable() && !row.fixed && matches!(row.source, Source::Engine(_))
        }) else {
            panic!("a line of the engine the editor does not apply");
        };
        assert_eq!(config.rows[greyed].reset_differs(), Some(false));
        // Given by a level the window writes (the session): its button takes it back.
        config.rows[greyed].differs = true;
        config.rows[greyed].kept.back = Some(Level::Trial);
        assert_eq!(config.rows[greyed].reset_differs(), Some(true));
    }

    /// A window of settings opened before the schema of the host came shows no line of the engine,
    /// then makes them once it came. Fault caught: a window opened early that never shows the
    /// settings of the engine, nor says why.
    #[test]
    fn a_window_opened_before_the_schema_shows_its_lines_once_it_came() {
        let mut turn = crate::test_kit::host_turn();
        let mut link = turn.link();
        let settings = crate::engine_settings::EngineSettings::of_host(turn.follows());
        let (_host, mut session) = crate::test_kit::opened_on(settings, 0);
        let text = crate::test_kit::loaded();
        let look = crate::test_kit::look(1.0);
        let config = window(&session, (&text, &look), PageId::General);
        let engine = |config: &Config| {
            config
                .rows
                .iter()
                .filter(|row| matches!(row.source, Source::Engine(_)))
                .count()
        };
        assert_eq!(engine(&config), 0, "no schema yet");
        assert!(!config.schema_moved(&session));
        session.settings.read_schema_now(&mut link);
        assert!(config.schema_moved(&session), "the schema came");
        let config = config.in_language(
            &session,
            (Language::French, &look, &text),
            Rect::new(0, 0, 3000, 2000),
        );
        assert!(engine(&config) > 900, "{}", engine(&config));
        assert!(!config.schema_moved(&session));
    }

    /// A line `--open` names before the schema of the host came is kept, then pressed once the
    /// window is made again with the lines of the engine. Fault caught: a line of the engine named
    /// at the opening that is never pressed because its line came late.
    #[test]
    fn a_line_named_before_the_schema_is_pressed_once_it_came() {
        let mut turn = crate::test_kit::host_turn();
        let text = crate::test_kit::loaded();
        let look = crate::test_kit::look(1.0);
        let name = TooltipSettings::HOST_NAME;
        // The page `--settings` names for the line, as a person would give it.
        let page = {
            let (settings, _link) = turn.settings();
            let (_host, session) = crate::test_kit::opened_on(settings, 0);
            let config = window(&session, (&text, &look), PageId::General);
            config.rows[row_named(&config, name)].page
        };
        let mut link = turn.link();
        let settings = crate::engine_settings::EngineSettings::of_host(turn.follows());
        let (_host, mut session) = crate::test_kit::opened_on(settings, 0);
        let mut config = window(&session, (&text, &look), page);
        let kept = config.press_when_ready(name.to_owned(), (&text, &look), &session);
        assert_eq!(kept.as_deref(), Some(name), "kept until the schema comes");
        session.settings.read_schema_now(&mut link);
        let bounds = Rect::new(0, 0, 3000, 2000);
        let mut config = config.in_language(&session, (Language::French, &look, &text), bounds);
        let Some(name) = kept else {
            panic!("kept");
        };
        // Pressed on the page it opened on: its line shown whole, nothing kept any more.
        assert_eq!(
            config.press_when_ready(name, (&text, &look), &session),
            None
        );
    }

    /// A host of the engine that cannot start leaves the editor open on the declared defaults of
    /// its settings, and the window of settings says it, and why, at the head of its first page.
    /// Fault caught: an editor that falls with its host, or a window empty in silence.
    #[test]
    fn a_host_that_cannot_start_leaves_the_window_saying_why() {
        let mut turn = crate::test_kit::host_turn();
        let folder = turn.alone();
        let missing = folder.project().join("no-such-folder");
        let arguments = [
            std::ffi::OsString::from("--project"),
            missing.into_os_string(),
        ];
        let Ok(crate::args::Parsed::Run(options)) = crate::args::parse(arguments) else {
            panic!("the arguments are read");
        };
        let (settings, link) = crate::app::open_settings(&options, &folder.facts());
        assert!(link.is_none(), "no host");
        let Some(why) = settings.absent().map(str::to_owned) else {
            panic!("the settings say why there is no host");
        };
        assert!(why.contains("no-such-folder"), "{why}");
        assert_eq!(
            *settings.editor(),
            EditorSettings::default(),
            "the declared defaults"
        );
        let (_host, session) = crate::test_kit::opened_on(settings, 0);
        let text = crate::test_kit::loaded();
        let look = crate::test_kit::look(1.0);
        let config = window(&session, (&text, &look), PageId::General);
        let said = config
            .rows
            .iter()
            .find(|row| row.page == PageId::General && row.said.setting_words(&look).help == why);
        assert!(
            said.is_some_and(
                |row| row.said.title() == Label::EngineHostAbsent.text(Language::French)
            ),
            "the window says why"
        );
    }

    /// What it holds: (1) each setting of the registry the editor opens has one line in the
    /// window, and one only, by its name: its own, or the line of example that writes or shows it
    /// (a line in double that hides one missing fails, named); (2) each line of example that
    /// names a setting (the size of the text, `sample_data::MIRRORED`) names one of the registry,
    /// and each entry of `MIRRORED` a line of example: a setting renamed in the engine fails it;
    /// (3) a line of its own is on a page `named_page` names for its domain (a setting of the
    /// editor's own: the page its category names): the window places it by the same function,
    /// so this holds only that no domain falls to the page of the debug unchosen, never which
    /// page is the right one; (4) that is held by some domains on the page written here, so that
    /// a domain put on a wrong page of `PAGES` fails. The sets inscribed are held by the guard of the sources, the settings
    /// with keys by the test of `engine_settings`.
    #[test]
    fn every_setting_of_the_registry_has_one_line_on_the_page_that_names_its_domain() {
        let mut turn = crate::test_kit::host_turn();
        let (settings, _link) = turn.settings();
        let (_host, session) = crate::test_kit::opened_on(settings, 0);
        let text = crate::test_kit::loaded();
        let look = crate::test_kit::look(1.0);
        let config = window(&session, (&text, &look), PageId::General);
        let settings = &session.settings;
        let mut wrong = Vec::new();
        let mut unplaced = Vec::new();
        let mut count = 0;
        for name in settings.names() {
            count += 1;
            let own: Vec<&Row> = config
                .rows
                .iter()
                .filter(|row| matches!(row.source, Source::Engine(_)) && row.name == name)
                .collect();
            let by_example = config
                .rows
                .iter()
                .filter(|row| match row.source {
                    Source::Sample(rank) => Samples::setting_of(rank) == Some(name),
                    Source::Engine(_) | Source::Shown => false,
                })
                .count();
            if own.len() + by_example != 1 {
                wrong.push((name, own.len(), by_example));
            }
            let Some(row) = own.first() else {
                continue;
            };
            let domain = name.split('.').next().unwrap_or_default();
            let category = settings.key(name).and_then(|key| settings.category(key));
            if named_page(domain, category) != Some(row.page) {
                unplaced.push(name);
            }
        }
        // At least one name per setting without keys of the sets inscribed: none is lost before
        // the window reads them.
        let carried = match crate::engine_settings::linked_sets() {
            Ok(carried) => carried,
            Err(message) => panic!("{message}"),
        };
        let plain = carried
            .iter()
            .flat_map(|set| set.settings)
            .filter(|setting| setting.keys.is_none())
            .count();
        assert!(
            plain > 0 && count >= plain,
            "{count} settings read, {plain} at least"
        );
        assert!(
            wrong.is_empty(),
            "settings with no line or more than one (own, by a line of example): {wrong:?}"
        );
        assert!(
            unplaced.is_empty(),
            "settings on a page that does not name their domain (PAGES, or the category of a \
             setting of the editor): {unplaced:?}"
        );
        // A line of example names a setting of the registry; an entry of MIRRORED, a line.
        let unknown: Vec<&str> = (0..sample_data::ROWS.len())
            .filter_map(Samples::setting_of)
            .filter(|setting| settings.key(setting).is_none())
            .collect();
        assert!(
            unknown.is_empty(),
            "lines of example that name a setting the registry does not hold: {unknown:?}"
        );
        for (line, setting, _) in sample_data::MIRRORED {
            assert!(
                Samples::rank(line).is_some() && settings.key(setting).is_some(),
                "{line} shows {setting}: a line of example and a setting of the registry"
            );
        }
        // Some domains on the page written here: a domain put on a wrong page fails.
        let pages = [
            ("journal.level.", PageId::Debug),
            ("profiling.", PageId::Debug),
            ("gpu.", PageId::Rendering),
            ("render.", PageId::Rendering),
            ("shader.", PageId::Rendering),
            ("shader_build.", PageId::Rendering),
            (
                t3dd_tasks::TaskSettings::TIMEKEEPER_CLASS_NAME,
                PageId::Quality,
            ),
            ("memory.", PageId::Quality),
            (
                t3dd_frame::settings::FrameWaitSettings::PLAY_SLICE_US_NAME,
                PageId::World,
            ),
            ("ecs.", PageId::World),
            (
                t3dd_engine::settings::foundation::EngineSettings::POST_RETRY_US_NAME,
                PageId::Project,
            ),
            ("scene.", PageId::Project),
            ("setting.", PageId::Project),
            ("history.", PageId::General),
            ("command.", PageId::Mcp),
            ("input.", PageId::Input),
            ("controls.", PageId::Appearance),
        ];
        for (prefix, page) in pages {
            let mut rows = engine_rows(&config, prefix).peekable();
            assert!(rows.peek().is_some(), "a line of {prefix}");
            for row in rows {
                assert_eq!(row.page, page, "{}", row.name);
            }
        }
    }

    /// The lines of the settings of the engine of `config` whose names begin with `prefix`.
    fn engine_rows<'a>(config: &'a Config, prefix: &'a str) -> impl Iterator<Item = &'a Row> {
        config.rows.iter().filter(move |row| {
            matches!(row.source, Source::Engine(_)) && row.name.starts_with(prefix)
        })
    }

    /// Each domain of the engine the editor inscribes with the modules is on the page the web
    /// gives it: the text of the controls on Appearance, the GPU on Rendering, the input on
    /// Devices, MCP and the link on the page of MCP; the bounds of the caches of the text in a
    /// section of their own, folded; the sections of the rendering on its page, not on its groups.
    #[test]
    fn every_domain_of_the_engine_is_on_the_page_the_web_gives_it() {
        let (_host, session, _on) = opened();
        let text = crate::test_kit::loaded();
        let look = crate::test_kit::look(1.0);
        let mut config = window(&session, (&text, &look), PageId::General);
        let pages = [
            ("controls.", PageId::Appearance),
            ("gpu.", PageId::Rendering),
            ("input.", PageId::Input),
            ("mcp.", PageId::Mcp),
            ("link.", PageId::Mcp),
        ];
        for (prefix, page) in pages {
            assert!(engine_rows(&config, prefix).next().is_some(), "{prefix}");
            for row in engine_rows(&config, prefix) {
                assert_eq!(row.page, page, "{}", row.name);
            }
        }
        let memory = Label::SectionTextMemory.text(Language::French);
        let Some(section) = config
            .sections
            .iter()
            .position(|section| section.title == memory)
        else {
            panic!("a section of the memory of the text");
        };
        assert_eq!(config.sections[section].page, PageId::Appearance);
        assert!(!config.sections[section].head.open, "folded at first");
        for row in engine_rows(&config, "controls.text.") {
            let cache = row.name.starts_with("controls.text.cache_");
            assert_eq!(row.section == Some(section), cache, "{}", row.name);
        }
        assert_eq!(config.sections[section].count, "9");
        // A page of a group of the rendering shows none of the sections of its page.
        let Some(group) = config
            .pages
            .iter()
            .position(|page| page.id == PageId::Rendering && page.group.is_some())
        else {
            panic!("a page of a group of the rendering");
        };
        config.show_line(group, &text, &look);
        assert!(
            !config
                .items
                .iter()
                .any(|item| matches!(item, Item::Section(_))),
            "no section of the engine on a group"
        );
    }

    /// The scale of the text has one line, « Text size » of the page Appearance, which writes it
    /// and which its name finds; no line of the engine shows it a second time.
    #[test]
    fn the_scale_of_the_text_has_one_line() {
        let (_host, session, _on) = opened();
        let text = crate::test_kit::loaded();
        let look = crate::test_kit::look(1.0);
        let mut config = window(&session, (&text, &look), PageId::Appearance);
        let scale = t3dd_controls::settings::TextValues::SCALE_NAME;
        assert!(
            config.rows.iter().all(|row| row.name != scale),
            "no line of the engine"
        );
        let size = row_named(&config, "appearance.font_scale");
        let Source::Sample(rank) = config.rows[size].source else {
            panic!("a line of example");
        };
        assert_eq!(Samples::engine_setting(rank), Some(scale));
        assert_eq!(config.rows[size].page, PageId::Appearance);
        config.search.set(scale);
        config.show(&text, &look);
        assert!(config.items.contains(&Item::Row(size)), "found by its name");
    }

    /// A setting the editor does not read (the shaders, the input, MCP: inscribed for their declarations
    /// alone) is greyed and says why, its button that puts the default back kept; the settings the
    /// editor reads (the text of the controls, the editor's) are not, nor do those of the link,
    /// whose entry point the editor opens on them (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`), say they change nothing.
    #[test]
    fn a_setting_the_editor_does_not_read_is_greyed_and_says_why() {
        let (_host, session, _on) = opened();
        let text = crate::test_kit::loaded();
        let look = crate::test_kit::look(1.0);
        let mut config = window(&session, (&text, &look), PageId::General);
        let fixed = Label::SetByPlatformOrScene.text(Language::French);
        let not_applied = Label::SetNotAppliedYet.text(Language::French);
        let mut said = 0;
        for prefix in ["input.", "mcp.", "ecs.", "frame.", "scene."] {
            for row in engine_rows(&config, prefix) {
                assert!(!row.settable(), "{} greyed", row.name);
                let whys: &[&str] = if row.fixed {
                    &[fixed, Label::SetFixedByBuild.text(Language::French)]
                } else {
                    &[not_applied]
                };
                assert!(
                    row.greyed.is_some_and(|said| whys.contains(&said)),
                    "{}: {:?}",
                    row.name,
                    row.greyed
                );
                said += usize::from(!row.fixed);
            }
        }
        assert!(
            said > 0,
            "a setting the window writes and the editor does not read"
        );
        assert!(engine_rows(&config, "link.").next().is_some(), "link.");
        for row in engine_rows(&config, "link.") {
            assert_ne!(
                row.greyed,
                Some(not_applied),
                "{} is put in force",
                row.name
            );
        }
        for prefix in ["controls.", "editor."] {
            assert!(engine_rows(&config, prefix).next().is_some(), "{prefix}");
            for row in engine_rows(&config, prefix) {
                assert!(row.settable(), "{} set by the window", row.name);
            }
        }
        // Not at its default, its button that puts the default back plays.
        let Some(index) = config.rows.iter().position(|row| {
            matches!(row.source, Source::Engine(_))
                && row.name.starts_with("input.")
                && row.greyed == Some(not_applied)
        }) else {
            panic!("a setting of the input the editor does not read");
        };
        assert_eq!(config.rows[index].reset_differs(), Some(false));
        config.rows[index].differs = true;
        config.rows[index].kept.back = Some(Level::Trial);
        assert_eq!(config.rows[index].reset_differs(), Some(true));
    }

    #[test]
    fn the_groups_of_the_rendering_are_pages_under_its_page() {
        let (_host, session, _on) = opened();
        let text = crate::test_kit::loaded();
        let look = crate::test_kit::look(1.0);
        let mut config = window(&session, (&text, &look), PageId::General);
        // Folded at first: the fifteen pages.
        assert_eq!(config.nav_pages.len(), PAGES.len());
        // The page of the rendering chosen: its groups shown under it, one level down.
        let rendering = config.nav_map[config
            .nav_pages
            .iter()
            .position(|page| page.fold.is_some())
            .unwrap_or_default()];
        config.choose(rendering, &text, &look);
        assert_eq!(config.nav_pages.len(), PAGES.len() + RENDER_GROUPS.len());
        assert_eq!(
            config
                .nav_pages
                .iter()
                .filter(|page| page.depth == 1)
                .count(),
            RENDER_GROUPS.len()
        );
        // A group chosen: its page, which has the choice of where the values go, empty for now.
        config.choose(rendering + 1, &text, &look);
        assert_eq!(config.items, vec![Item::Empty]);
        let layout = config.layout;
        assert!(
            layout.actions.iter().any(|rect| rect.w > 0)
                && layout.actions.iter().filter(|rect| rect.w > 0).all(|rect| {
                    rect.y >= layout.head.bottom()
                        && rect.x >= layout.title.right()
                        && rect.right() <= layout.head.right()
                }),
            "the line of the title keeps room for the choices"
        );
        // Folded by its chevron: the fifteen pages again.
        assert!(config.nav_intent(NavIntent::Fold(5, false), &text, &look));
        assert_eq!(config.nav_pages.len(), PAGES.len());
        // Its content is the whole of its window of the system.
        assert_eq!(config.room, Rect::new(0, 0, 3000, 2000));
    }

    /// A combination captured goes to the session by its command, which then plays it; a
    /// shortcut changed by a command (a terminal, MCP) shows on the page.
    #[test]
    fn a_shortcut_captured_goes_to_the_session_and_one_set_elsewhere_shows() {
        let (mut host, mut session, _on) = opened();
        let text = crate::test_kit::loaded();
        let look = crate::test_kit::look(1.0);
        let setup = (&text, &look);
        let mut config = Config::open(
            &session,
            (Language::English, &look, &text),
            Rect::new(0, 0, 3000, 2000),
            Some(PageId::Shortcuts),
        );
        let command = Mods::NONE.with_command(true);
        let undo_u = (Key::Letter('u'), command);
        assert!(config.press_shortcut((Action::Undo, 0), setup, &session));
        let intent = config.event(Event::Key(undo_u.0, command), setup, &session);
        let ConfigIntent::Shortcuts(places) = intent else {
            panic!("the capture is told to the session: {intent:?}");
        };
        assert_eq!(places, [(Action::Undo, 0, Held::Given(Some(undo_u)))]);
        // A place of a shortcut given by its command, as the window plays what it tells.
        let mut play = |session: &mut Session, action: Action, slot: usize, combination| {
            let Some(call) = Action::shortcut_of(action, slot, combination) else {
                panic!("a place of a shortcut");
            };
            crate::test_kit::played(&mut host, session, call);
        };
        for (action, slot, combination) in places {
            play(&mut session, action, slot, combination);
        }
        let u = t3dd_platform::LogicalKey::Sign("u");
        let u_place = Some(t3dd_platform::KeyPlace::KeyU);
        let held = t3dd_platform::KeyModifiers::SUPER;
        assert_eq!(session.key_action(&u, u_place, held), Some(Action::Undo));
        // Told once: the next event tells nothing.
        let quiet = config.event(Event::FocusLost, setup, &session);
        assert!(!matches!(quiet, ConfigIntent::Shortcuts(_)), "{quiet:?}");
        // Set by its command elsewhere: the page follows.
        let redo_y = (Key::Letter('y'), command);
        play(&mut session, Action::Redo, 1, Held::Given(Some(redo_y)));
        assert!(config.follow(&session));
        assert_eq!(
            config.capture_seen(Action::Redo),
            Some(CaptureSeen::Shows([
                command::defaults(Action::Redo)[0],
                Some(redo_y)
            ]))
        );
        // A capture in its place of the sign its default writes is a combination given (the key
        // that types it, on any layout): the line can be put back to its keys by default, and
        // that button tells the session so.
        let Some(line) = config.shortcut_row(Action::TogglePause) else {
            panic!("a line of the pause");
        };
        assert_eq!(config.rows[line].reset_differs(), Some(false));
        assert!(config.press_shortcut((Action::TogglePause, 0), setup, &session));
        let captured = config.event(Event::Text("p"), setup, &session);
        let typed = t3dd_controls::widgets::single_key("p");
        assert_eq!(typed, command::defaults(Action::TogglePause)[0]);
        assert_eq!(
            captured,
            ConfigIntent::Shortcuts(vec![(Action::TogglePause, 0, Held::Given(typed))])
        );
        assert_eq!(config.rows[line].reset_differs(), Some(true));
        assert!(config.press_shortcut_reset(Action::TogglePause, setup, &session));
        let reset = config.event(Event::FocusLost, setup, &session);
        assert_eq!(
            reset,
            ConfigIntent::Shortcuts(vec![(Action::TogglePause, 0, Held::Default)])
        );
    }

    /// A capture that waits says so, from its press to the combination that ends it or a press
    /// away: the bar of menus of the system holds no key meanwhile.
    #[test]
    fn a_capture_says_it_waits_from_its_press_to_its_end() {
        let (_host, session, _on) = opened();
        let text = crate::test_kit::loaded();
        let look = crate::test_kit::look(1.0);
        let setup = (&text, &look);
        let mut config = window(&session, setup, PageId::Shortcuts);
        assert!(!config.capture_waits());
        assert!(config.press_shortcut((Action::Undo, 0), setup, &session));
        assert!(config.capture_waits());
        let command_u = Event::Key(Key::Letter('u'), Mods::NONE.with_command(true));
        let _ = config.event(command_u, setup, &session);
        assert!(!config.capture_waits(), "a combination ends it");
        assert!(config.press_shortcut((Action::Undo, 1), setup, &session));
        assert!(config.capture_waits());
        let _ = config.event(Event::FocusLost, setup, &session);
        assert!(!config.capture_waits(), "the focus lost ends it");
    }

    /// Its window losing the keys (a click in the editor, another application in front) ends a
    /// capture that waits, its place as it was: the bar of menus of the system holds its keys
    /// again. A field edited keeps its edit, for the focus back (18.15).
    #[test]
    fn a_capture_waiting_ends_when_its_window_loses_the_keys_and_a_field_keeps_its_edit() {
        let (_host, session, _on) = opened();
        let text = crate::test_kit::loaded();
        let look = crate::test_kit::look(1.0);
        let setup = (&text, &look);
        let mut config = window(&session, setup, PageId::Shortcuts);
        let before = config.capture_seen(Action::Undo);
        assert!(config.press_shortcut((Action::Undo, 0), setup, &session));
        assert!(config.capture_waits());
        assert!(config.keys_gone(setup, &session), "it waited");
        assert!(!config.capture_waits(), "ended: the bar holds its keys");
        assert_eq!(config.capture_seen(Action::Undo), before, "as it was");
        assert!(!config.keys_gone(setup, &session), "none waits");
        let search = Rect::middle(config.layout.top);
        let _ = click(&mut config, search, setup, &session);
        let _ = config.event(Event::Text("max"), setup, &session);
        assert!(!config.keys_gone(setup, &session));
        assert!(config.search.is_editing(), "the search edited still");
        assert_eq!(config.focus, Some(Focus::Search));
    }

    /// A combination a row of the menus of the system keeps is not taken: its warning names that
    /// row, with no button to replace it, and nothing is told to the session.
    #[test]
    fn a_combination_a_row_of_the_menus_keeps_is_shown_held_and_never_taken() {
        let (_host, session, _on) = opened();
        let text = crate::test_kit::loaded();
        let look = crate::test_kit::look(1.0);
        let setup = (&text, &look);
        let mut config = window(&session, setup, PageId::Shortcuts);
        let before = config.capture_seen(Action::Undo);
        assert!(config.press_shortcut((Action::Undo, 0), setup, &session));
        let command_i = Event::Key(Key::Letter('i'), Mods::NONE.with_command(true));
        let told = config.event(command_i, setup, &session);
        assert_eq!(told, ConfigIntent::None, "nothing told to the session");
        assert_eq!(
            config.capture_seen(Action::Undo),
            Some(CaptureSeen::Conflict)
        );
        let words = config
            .conflict
            .as_ref()
            .map(|conflict| conflict.words.as_str());
        assert_eq!(words, Some("Déjà employé par « Importer des fichiers… »"));
        assert!(
            !config.press_replace(setup, &session),
            "no button to replace"
        );
        // Escape closes the warning: the place is as it was.
        let _ = config.event(Event::Key(Key::Escape, Mods::default()), setup, &session);
        assert_eq!(config.capture_seen(Action::Undo), before);
    }

    /// A way of the flight never takes the key of the boost (Shift by default): Shift and ↑
    /// captured for it is not taken, its warning says so with no button to replace it, and nothing
    /// is told to the session; Option and I is taken.
    #[test]
    fn a_way_of_the_flight_captures_no_key_held_with_the_boost_and_warns_of_it() {
        let (_host, session, _on) = opened();
        let text = crate::test_kit::loaded();
        let look = crate::test_kit::look(1.0);
        let setup = (&text, &look);
        let mut config = window(&session, setup, PageId::Shortcuts);
        let Some(&way) = command::BOUND
            .iter()
            .find(|action| action.context() == KeyContext::Flight)
        else {
            panic!("a way of the flight on the page");
        };
        let before = config.capture_seen(way);
        assert!(config.press_shortcut((way, 0), setup, &session));
        assert!(
            config.capture_takes_places(),
            "it takes the place of the key"
        );
        let shift_up = Event::Key(Key::Up, Mods::NONE.with_shift(true));
        let told = config.event(shift_up, setup, &session);
        assert_eq!(told, ConfigIntent::None, "nothing told to the session");
        let words = config
            .conflict
            .as_ref()
            .map(|conflict| conflict.words.as_str());
        assert_eq!(words, Some(Label::ShortcutKeyAlone.text(Language::French)));
        assert!(
            !config.press_replace(setup, &session),
            "no button to replace"
        );
        let _ = config.event(Event::Key(Key::Escape, Mods::default()), setup, &session);
        assert_eq!(config.capture_seen(way), before);
        assert!(config.press_shortcut((way, 0), setup, &session));
        let option_i = Event::Key(Key::Letter('i'), Mods::NONE.with_alt(true));
        let _ = config.event(option_i, setup, &session);
        assert!(config.conflict.is_none(), "Option and I is taken");
        assert_ne!(config.capture_seen(way), before);
    }

    /// A file of an earlier version gives a command a combination a row of the menus of the
    /// system keeps (Command C to removing): a capture of it for another command warns of that
    /// row, never of the command, with no button to replace it; both lines stay as they were.
    #[test]
    fn a_combination_a_row_of_the_menus_keeps_is_warned_of_that_row_though_a_command_holds_it() {
        let (_host, mut session, _on) = opened();
        let copy = (Key::Letter('c'), Mods::NONE.with_command(true));
        let Some(row) = crate::sysmenu::kept_by_bar(copy) else {
            panic!("Command C is kept by a row of the menus");
        };
        let mut earlier = command::Shortcuts::new();
        assert!(earlier.set(Action::Remove, 0, Held::Given(Some(copy))));
        session.shortcuts = earlier;
        let text = crate::test_kit::loaded();
        let look = crate::test_kit::look(1.0);
        let setup = (&text, &look);
        let mut config = window(&session, setup, PageId::Shortcuts);
        let (undo, remove) = (
            config.capture_seen(Action::Undo),
            config.capture_seen(Action::Remove),
        );
        assert!(config.press_shortcut((Action::Undo, 0), setup, &session));
        let told = config.event(Event::Key(copy.0, copy.1), setup, &session);
        assert_eq!(told, ConfigIntent::None, "nothing told to the session");
        let words = config
            .conflict
            .as_ref()
            .map(|conflict| conflict.words.as_str());
        let named = format!("Déjà employé par « {} »", row.text(Language::French));
        assert_eq!(words, Some(named.as_str()));
        assert!(
            !config.press_replace(setup, &session),
            "no button to replace"
        );
        assert_eq!(config.capture_seen(Action::Remove), remove);
        let _ = config.event(Event::Key(Key::Escape, Mods::default()), setup, &session);
        assert_eq!(config.capture_seen(Action::Undo), undo);
    }

    /// The warning of a combination held, born under the last line the view shows, is scrolled whole
    /// into it: its button can be pressed. Fault posed: the view left where it was, and the warning
    /// opens under its end.
    #[test]
    fn the_warning_of_a_shortcut_held_under_the_last_line_is_shown_whole() {
        let (_host, session, _on) = opened();
        let text = crate::test_kit::loaded();
        let look = crate::test_kit::look(1.0);
        let setup = (&text, &look);
        let config = window(&session, setup, PageId::Shortcuts);
        let Some(index) = config.shortcut_row(Action::Undo) else {
            panic!("the undo has a line");
        };
        // The window as low as its view ends where the line of the undo does.
        let mut end = 0;
        for (item, height) in config.items.iter().zip(&config.heights) {
            end += height;
            if *item == Item::Row(index) {
                break;
            }
        }
        let whole = Rect::new(0, 0, 3000, 2000);
        let around = whole.h - config.layout.content.h;
        let mut config = Config::open(
            &session,
            (Language::French, &look, &text),
            Rect::new(0, 0, whole.w, around + end),
            Some(PageId::Shortcuts),
        );
        assert_eq!((config.layout.content.h, config.scroll.offset), (end, 0));
        assert!(config.press_shortcut((Action::Undo, 0), setup, &session));
        let pause = Key::Letter('p');
        let _ = config.event(Event::Key(pause, Mods::default()), setup, &session);
        let view = config.layout.content;
        let Some(button) = config.conflict_button(&text, &look) else {
            panic!("the warning has its button");
        };
        assert!(
            button.y >= view.y && button.bottom() <= view.bottom(),
            "{button:?} in {view:?}"
        );
        assert!(config.press_replace(setup, &session));
        assert_eq!(
            config.capture_seen(Action::Undo),
            Some(CaptureSeen::Shows([Some((pause, Mods::default())), None]))
        );
    }

    #[test]
    fn a_shortcut_held_is_kept_only_by_replacing_and_escape_is_a_key() {
        let (_host, session, _on) = opened();
        let text = crate::test_kit::loaded();
        let look = crate::test_kit::look(1.0);
        let setup = (&text, &look);
        let mut config = window(&session, setup, PageId::Shortcuts);
        let mods = Mods::default();
        let pause = (Key::Letter('p'), mods);
        let undo = (Key::Letter('z'), Mods::NONE.with_command(true));
        // The undo plays everywhere: the pause, of the view that lies in it, is found among its
        // children.
        assert!(config.press_shortcut((Action::Undo, 0), setup, &session));
        assert_eq!(
            config.capture_seen(Action::Undo),
            Some(CaptureSeen::Waiting)
        );
        let _ = config.event(Event::Key(pause.0, mods), setup, &session);
        assert_eq!(
            config.capture_seen(Action::Undo),
            Some(CaptureSeen::Conflict)
        );
        assert!(config.items.contains(&Item::Conflict));
        // Escape closes the warning: nothing kept.
        let _ = config.event(Event::Key(Key::Escape, mods), setup, &session);
        assert!(!config.items.contains(&Item::Conflict));
        assert_eq!(
            config.capture_seen(Action::TogglePause),
            Some(CaptureSeen::Shows([Some(pause), None]))
        );
        // Escape, in a capture, is a key: the command that chooses nothing holds it.
        assert!(config.press_shortcut((Action::Undo, 0), setup, &session));
        let _ = config.event(Event::Key(Key::Escape, mods), setup, &session);
        assert_eq!(
            config.capture_seen(Action::Undo),
            Some(CaptureSeen::Conflict)
        );
        // A press away closes the warning; then the pause, of the view, finds the undo among its
        // parents once it holds P.
        assert!(config.press_shortcut((Action::Undo, 0), setup, &session));
        let _ = config.event(Event::Key(pause.0, mods), setup, &session);
        assert!(config.press_replace(setup, &session));
        // A value of the session read again before the change is told leaves it as it shows. Fault
        // posed: the place read whatever it holds, and the change is lost.
        config.sync(&session);
        assert_eq!(
            config.capture_seen(Action::Undo),
            Some(CaptureSeen::Shows([Some(pause), None]))
        );
        assert_eq!(
            config.capture_seen(Action::TogglePause),
            Some(CaptureSeen::Shows([None, None]))
        );
        assert!(config.press_shortcut((Action::TogglePause, 0), setup, &session));
        let _ = config.event(Event::Key(pause.0, mods), setup, &session);
        assert_eq!(
            config.capture_seen(Action::TogglePause),
            Some(CaptureSeen::Conflict)
        );
        let _ = config.event(Event::Key(Key::Escape, mods), setup, &session);
        // Its button puts both places of the pause back: P, which the undo holds too: the
        // conflict is said under its line.
        assert!(config.press_shortcut_reset(Action::TogglePause, setup, &session));
        assert_eq!(
            config.capture_seen(Action::TogglePause),
            Some(CaptureSeen::Conflict)
        );
        let _ = config.event(Event::Key(Key::Escape, mods), setup, &session);
        assert_eq!(
            config.capture_seen(Action::TogglePause),
            Some(CaptureSeen::Shows([Some(pause), None]))
        );
        assert!(config.press_shortcut_reset(Action::Undo, setup, &session));
        assert_eq!(
            config.capture_seen(Action::Undo),
            Some(CaptureSeen::Shows([Some(undo), None]))
        );
    }

    #[test]
    fn a_replacement_empties_only_the_place_that_held_the_combination() {
        let (_host, session, _on) = opened();
        let text = crate::test_kit::loaded();
        let look = crate::test_kit::look(1.0);
        let setup = (&text, &look);
        let mut config = window(&session, setup, PageId::Shortcuts);
        let undo = (Key::Letter('z'), Mods::NONE.with_command(true));
        let delete = (Key::Delete, Mods::NONE);
        let backspace = (Key::Backspace, Mods::NONE);
        // The second place of the undo, empty, given Backspace, which removing holds in its
        // first place: replaced, removing keeps Delete, its first place empty.
        assert!(config.press_shortcut((Action::Undo, 1), setup, &session));
        let _ = config.event(Event::Key(backspace.0, backspace.1), setup, &session);
        assert_eq!(
            config.capture_seen(Action::Undo),
            Some(CaptureSeen::Conflict)
        );
        assert!(config.press_replace(setup, &session));
        assert_eq!(
            config.capture_seen(Action::Undo),
            Some(CaptureSeen::Shows([Some(undo), Some(backspace)]))
        );
        assert_eq!(
            config.capture_seen(Action::Remove),
            Some(CaptureSeen::Shows([None, Some(delete)]))
        );
        // A combination no other command holds is taken at once, in its place alone.
        assert!(config.press_shortcut((Action::Remove, 0), setup, &session));
        let _ = config.event(Event::Text("j"), setup, &session);
        assert_eq!(
            config.capture_seen(Action::Remove),
            Some(CaptureSeen::Shows([
                Some((Key::Letter('j'), Mods::NONE)),
                Some(delete)
            ]))
        );
        // Put back to its defaults: both places; the undo still holds Backspace: the conflict is
        // said, and its button takes it back from the undo.
        let (Some(remove), Some(undo_line)) = (
            config.shortcut_row(Action::Remove),
            config.shortcut_row(Action::Undo),
        ) else {
            panic!("the lines of removing and of the undo");
        };
        assert_eq!(config.clashing(remove), [false; SLOTS]);
        assert!(config.press_shortcut_reset(Action::Remove, setup, &session));
        assert_eq!(
            config.capture_seen(Action::Remove),
            Some(CaptureSeen::Conflict)
        );
        // Until replaced, both hold Backspace: each says so on the button of its place.
        assert_eq!(config.clashing(remove), [true, false]);
        assert_eq!(config.clashing(undo_line), [false, true]);
        // The mark of the alert before its buttons says why in its bubble.
        config.place(&look);
        let row = config.visible.iter().find_map(|(item, rect)| match *item {
            Item::Row(index) if index == remove => Some(*rect),
            _ => None,
        });
        let Some(row) = row else {
            panic!("the line of the command in view");
        };
        let mark = clash_mark(&look, config.own_control(remove, row));
        let _ = config.event(Event::Move(Rect::middle(mark), Mods::NONE), setup, &session);
        let Some((at, tip)) = config.tip() else {
            panic!("the mark of the alert has a bubble");
        };
        assert_eq!(at, mark);
        assert_eq!(tip.name, Label::ShortcutConflict.text(Language::French));
        assert!(config.press_replace(setup, &session));
        assert_eq!(config.clashing(remove), [false; SLOTS]);
        assert_eq!(config.clashing(undo_line), [false; SLOTS]);
        assert_eq!(
            config.capture_seen(Action::Remove),
            Some(CaptureSeen::Shows([Some(backspace), Some(delete)]))
        );
        assert_eq!(
            config.capture_seen(Action::Undo),
            Some(CaptureSeen::Shows([Some(undo), None]))
        );
    }

    /// The first line of `page` that `pick` takes, the page scrolled until the view shows it whole: its rank and the
    /// rectangle of its control.
    fn shown_line(
        config: &mut Config,
        page: PageId,
        pick: &dyn Fn(&Row) -> bool,
        (text, look): (&Text, &Look),
    ) -> (usize, Rect) {
        config.show_page(page, (text, look));
        config.place(look);
        // Under the end of the view: the page is scrolled down to it, as a person does.
        for _ in 0..=config.rows.len() {
            let found = config.visible.iter().find_map(|(item, _)| match *item {
                Item::Row(index) if pick(&config.rows[index]) => {
                    config.control_of(index).map(|rect| (index, rect))
                }
                _ => None,
            });
            if let Some(found) = found {
                return found;
            }
            config.scroll_to(config.scroll.offset + look.control);
            config.place(look);
        }
        panic!("a line of {page:?} seen whole");
    }

    /// The line of a colour of the page of the appearance, the accent, set by the window, and its
    /// swatch.
    fn colour_line(config: &mut Config, setup: (&Text, &Look)) -> (usize, Rect) {
        let is_colour = |row: &Row| matches!(row.control, Control::Color(_));
        let (index, swatch) = shown_line(config, PageId::Appearance, &is_colour, setup);
        assert!(
            config.rows[index].settable(),
            "the accent is set by the window"
        );
        (index, swatch)
    }

    /// The window of the settings, over an editor of 3000 by 2000, open on `page`.
    fn window(session: &Session, (text, look): (&Text, &Look), page: PageId) -> Config {
        Config::open(
            session,
            (Language::French, look, text),
            Rect::new(0, 0, 3000, 2000),
            Some(page),
        )
    }

    /// The window of the settings open on `page` ([`window`]) and its first line the view shows
    /// whole that `pick` takes ([`shown_line`]): its rank and the rectangle of its control.
    fn first_line(
        session: &Session,
        setup: (&Text, &Look),
        page: PageId,
        pick: &dyn Fn(&Row) -> bool,
    ) -> (Config, usize, Rect) {
        let mut config = window(session, setup, page);
        let (index, rect) = shown_line(&mut config, page, pick, setup);
        (config, index, rect)
    }

    /// Whether `row` is a line of a number the window sets.
    fn is_number(row: &Row) -> bool {
        row.settable() && matches!(row.control, Control::Number(..))
    }

    /// Whether `row` is a line of a text the window sets.
    fn is_text(row: &Row) -> bool {
        row.settable() && matches!(row.control, Control::Text(_))
    }

    /// The slider of the size of the text has the bounds of the setting of the scale and moves by
    /// the step the registry holds, followed once it changes.
    #[test]
    fn the_slider_of_the_text_size_moves_by_the_step_the_registry_holds() {
        let (_host, mut session, mut on) = opened();
        let text = crate::test_kit::text(1.0);
        let look = crate::test_kit::look(1.0);
        let mut config = window(&session, (&text, &look), PageId::Appearance);
        let line = Samples::text_size();
        let spec = |config: &Config| {
            config
                .rows
                .iter()
                .find_map(|row| match (&row.source, &row.control) {
                    (Source::Sample(rank), Control::Slider(_, spec, ..)) if Some(*rank) == line => {
                        Some((spec.min, spec.max, spec.step))
                    }
                    _ => None,
                })
        };
        let range = t3dd_controls::settings::TextValues::SCALE_RANGE;
        let bounds = (f64::from(*range.start()), f64::from(*range.end()));
        let step = f64::from(session.settings.text().scale_step);
        assert_eq!(spec(&config), Some((bounds.0, bounds.1, step)));
        let written = crate::test_kit::write_setting(
            &mut session,
            &mut on.link,
            t3dd_controls::settings::TextValues::SCALE_STEP_NAME,
            Some("0.1"),
        );
        assert_eq!(written, Ok(()));
        config.sync(&session);
        let step = f64::from(session.settings.text().scale_step);
        assert_eq!(step, f64::from(0.1_f32));
        assert_eq!(
            spec(&config),
            Some((bounds.0, bounds.1, step)),
            "the step followed"
        );
    }

    #[test]
    fn a_text_given_up_or_left_as_it_was_waits_for_nothing_and_a_key_allocates_nothing() {
        let (_host, session, _on) = opened();
        let text = crate::test_kit::loaded();
        let look = crate::test_kit::look(1.0);
        let setup = (&text, &look);
        let (mut config, index, field) = first_line(&session, setup, PageId::Project, &is_text);
        let away = Rect::middle(config.layout.title);
        // Clicked in, then away: nothing changed, nothing waits.
        let _ = click(&mut config, Rect::middle(field), setup, &session);
        let _ = click(&mut config, away, setup, &session);
        assert_eq!(config.rows[index].staged, None);
        // Typed, then given up by Escape: nothing waits, and Escape closed nothing.
        let _ = click(&mut config, Rect::middle(field), setup, &session);
        let _ = config.event(Event::Text("abc"), setup, &session);
        assert!(config.pending(), "a text typed waits");
        let escape = Event::Key(Key::Escape, Mods::NONE);
        assert_eq!(config.event(escape, setup, &session), ConfigIntent::None);
        assert_eq!(config.rows[index].staged, None);
        assert!(!config.pending());
        // A text waiting, typed again then given up: the text of before waits again.
        let _ = click(&mut config, Rect::middle(field), setup, &session);
        let _ = config.event(Event::Text("x"), setup, &session);
        let enter = Event::Key(Key::Enter, Mods::NONE);
        let _ = config.event(enter, setup, &session);
        let waiting = config.rows[index].staged.clone();
        assert!(matches!(&waiting, Some(Value::Text(words)) if words.ends_with('x')));
        let _ = click(&mut config, Rect::middle(field), setup, &session);
        let _ = config.event(Event::Text("y"), setup, &session);
        let _ = config.event(escape, setup, &session);
        assert_eq!(config.rows[index].staged, waiting);
        // Clicked in and away again: what waits stays.
        let _ = click(&mut config, Rect::middle(field), setup, &session);
        let _ = click(&mut config, away, setup, &session);
        assert_eq!(config.rows[index].staged, waiting);
        // Each key writes in the room of the text waiting: no allocation.
        let _ = click(&mut config, Rect::middle(field), setup, &session);
        let _ = config.event(Event::Text("a"), setup, &session);
        let counted = allocation_counter::measure(|| {
            for _ in 0..8 {
                let _ = config.event(Event::Text("b"), setup, &session);
            }
        });
        assert_eq!(counted.count_total, 0, "a key allocates nothing");
    }

    #[test]
    fn an_edit_of_a_text_allocates_nothing_from_its_first_key_to_its_give_up() {
        let (mut host, mut session, mut on) = opened();
        let text = crate::test_kit::loaded();
        let look = crate::test_kit::look(1.0);
        let setup = (&text, &look);
        let (mut config, index, field) = first_line(&session, setup, PageId::Project, &is_text);
        let escape = Event::Key(Key::Escape, Mods::NONE);
        let name = config.rows[index].name.to_string();
        // From nothing waiting, typed then given up: nothing allocated, nothing waits after.
        let _ = click(&mut config, Rect::middle(field), setup, &session);
        let counted = allocation_counter::measure(|| {
            let _ = config.event(Event::Text("z"), setup, &session);
            let _ = config.event(escape, setup, &session);
        });
        assert_eq!(counted.count_total, 0, "from nothing waiting");
        assert_eq!(config.rows[index].staged, None, "nothing waits");
        // From nothing waiting, applied while typed, as the window does: the calls played, the
        // values read again but the line edited. The rest of the edit allocates nothing, the
        // line read once Escape ended it.
        let _ = click(&mut config, Rect::middle(field), setup, &session);
        let _ = config.event(Event::Text("p"), setup, &session);
        apply_staged(&mut config, (&mut host, &mut session, &mut on));
        assert_eq!(config.skipped, Some(index), "the line edited skipped");
        let counted = allocation_counter::measure(|| {
            let _ = config.event(Event::Text("q"), setup, &session);
            let _ = config.event(escape, setup, &session);
        });
        assert_eq!(counted.count_total, 0, "applied while typed");
        assert_eq!(config.skipped, None, "the line edited read");
        for by_the_self_test in [false, true] {
            // A text waits: typed, or staged as the self-test does, from nothing waiting (the
            // room it is written in made by the staging).
            if by_the_self_test {
                config.cancel(&session);
                assert_eq!(config.rows[index].staged, None);
                assert!(config.stage(&name, "w"));
            } else {
                let _ = click(&mut config, Rect::middle(field), setup, &session);
                let _ = config.event(Event::Text("x"), setup, &session);
                let _ = config.event(Event::Key(Key::Enter, Mods::NONE), setup, &session);
            }
            let waiting = config.rows[index].staged.clone();
            assert!(waiting.is_some());
            // Typed again then given up, twice, the second time longer: no allocation, from the
            // first key of each edit to its Escape.
            let mut counted = 0;
            for typed in ["y", "a longer text, typed after the first was given up"] {
                let _ = click(&mut config, Rect::middle(field), setup, &session);
                counted += allocation_counter::measure(|| {
                    for letter in typed.split_inclusive(|_| true) {
                        let _ = config.event(Event::Text(letter), setup, &session);
                    }
                    let _ = config.event(escape, setup, &session);
                })
                .count_total;
                assert_eq!(config.rows[index].staged, waiting, "{typed}: waits again");
            }
            assert_eq!(
                counted, 0,
                "an edit allocates nothing (self-test: {by_the_self_test})"
            );
        }
    }

    #[test]
    fn apply_while_a_text_is_typed_reserves_no_room() {
        let (_host, session, _on) = opened();
        let text = crate::test_kit::loaded();
        let look = crate::test_kit::look(1.0);
        let setup = (&text, &look);
        let (mut config, index, field) = first_line(&session, setup, PageId::Project, &is_text);
        let name = config.rows[index].name.to_string();
        // A text typed from nothing waiting, applied while typed.
        let _ = click(&mut config, Rect::middle(field), setup, &session);
        let _ = config.event(Event::Text("p"), setup, &session);
        let Some(Value::Text(words)) = config.rows[index].staged.clone() else {
            panic!("a text waits");
        };
        let typed = allocation_counter::measure(|| {
            let _ = config.take_staged();
        });
        // The same text staged as the self-test does, then applied: the same cost, the room the
        // typed text waited in given back for the rest of the edit.
        assert!(config.stage(&name, &words));
        let staged = allocation_counter::measure(|| {
            let _ = config.take_staged();
        });
        assert_eq!(typed.bytes_total, staged.bytes_total);
        assert!(
            config.typed_before.capacity() >= TEXT_BYTES,
            "the room back"
        );
    }

    #[test]
    fn a_number_or_a_choice_left_as_it_was_waits_for_nothing() {
        let (_host, session, _on) = opened();
        let text = crate::test_kit::loaded();
        let look = crate::test_kit::look(1.0);
        let setup = (&text, &look);
        let (mut config, index, field) = first_line(&session, setup, PageId::General, &is_number);
        let away = Rect::middle(config.layout.title);
        let _ = click(&mut config, Rect::middle(field), setup, &session);
        let _ = click(&mut config, away, setup, &session);
        assert_eq!(
            config.rows[index].staged, None,
            "a number clicked then left"
        );
        // Its value typed again in other words (plus nothing): nothing changed.
        let _ = click(&mut config, Rect::middle(field), setup, &session);
        let _ = config.event(Event::Key(Key::End, Mods::NONE), setup, &session);
        let _ = config.event(Event::Text("+0"), setup, &session);
        let _ = config.event(Event::Key(Key::Enter, Mods::NONE), setup, &session);
        assert_eq!(config.rows[index].staged, None, "the same number typed");
        // The list of the language opened, its line chosen again.
        assert!(config.press("general.language", setup, &session));
        let language = row_named(&config, "general.language");
        let Some(surface) = config.surface(setup) else {
            panic!("the list open");
        };
        let size = surface.size;
        let Control::Choice(_, _, chosen) = config.rows[language].control else {
            panic!("a list");
        };
        let rank = i64::try_from(chosen).unwrap_or_default();
        let point = (
            (size.0 / 2) as f32,
            (look.menu_padding + rank * (look.control + look.menu_gap) + look.control / 2) as f32,
        );
        for event in [
            Event::Move(point, Mods::NONE),
            Event::Down(point, Mods::NONE),
            Event::Up(point, Mods::NONE),
        ] {
            config.event_surface(event, &look, size);
        }
        assert!(config.surface(setup).is_none(), "the list closed");
        assert_eq!(config.rows[language].staged, None, "its line chosen again");
    }

    #[test]
    fn a_search_validated_keeps_the_keys_while_its_caret_shows() {
        let (_host, session, _on) = opened();
        let text = crate::test_kit::loaded();
        let look = crate::test_kit::look(1.0);
        let setup = (&text, &look);
        let mut config = window(&session, setup, PageId::General);
        let search = Rect::middle(config.layout.top);
        let _ = click(&mut config, search, setup, &session);
        let _ = config.event(Event::Text("max"), setup, &session);
        let _ = config.event(Event::Key(Key::Enter, Mods::NONE), setup, &session);
        assert!(config.search.is_editing(), "validated, it is edited still");
        // The next letter goes to it, not to the list of the pages.
        let _ = config.event(Event::Text("_"), setup, &session);
        assert_eq!(config.search.text(), "max_");
        assert_eq!(config.focus, Some(Focus::Search));
    }

    #[test]
    fn a_field_scrolled_out_of_view_comes_back_whole_to_take_the_key() {
        let (_host, session, _on) = opened();
        let text = crate::test_kit::loaded();
        let look = crate::test_kit::look(1.0);
        let setup = (&text, &look);
        let (mut config, index, field) = first_line(&session, setup, PageId::General, &is_number);
        let _ = click(&mut config, Rect::middle(field), setup, &session);
        assert!(config.row_edited(index));
        // Its window made low enough for its page to scroll, then scrolled by the wheel to an end
        // of the page where its line is not whole.
        config.resize(Rect::new(0, 0, 1520, 230), &text, &look);
        let view = config.layout.content;
        for down in [1.0e6, -1.0e6] {
            let _ = config.event(Event::Wheel(Rect::middle(view), down), setup, &session);
            config.place(&look);
            if config.control_of(index).is_none() {
                break;
            }
        }
        assert!(config.control_of(index).is_none(), "scrolled away");
        // The key goes to it, and its line shows whole again.
        let _ = config.event(Event::Key(Key::End, Mods::NONE), setup, &session);
        let _ = config.event(Event::Text("5"), setup, &session);
        assert!(config.control_of(index).is_some(), "whole again");
        let _ = config.event(Event::Key(Key::Enter, Mods::NONE), setup, &session);
        assert!(!config.row_edited(index), "validated");
        assert!(config.rows[index].staged.is_some(), "the digit typed waits");
    }

    /// The window on a page higher than its view, every section open, at its top.
    fn long_page(session: &Session, (text, look): (&Text, &Look)) -> Config {
        let mut config = Config::open(
            session,
            (Language::French, look, text),
            Rect::new(0, 0, 1520, 1080),
            Some(PageId::Rendering),
        );
        for section in &mut config.sections {
            section.head.open = true;
        }
        config.show(text, look);
        config.place(look);
        let view = config.layout.content.h;
        assert!(config.content > 2 * view, "{} in {view}", config.content);
        assert_eq!(config.scroll.offset, 0);
        config
    }

    /// The wheel scrolls the page, a slow move of a touchpad too, and stops at its ends (issue
    /// 282); out of the page, it scrolls nothing.
    #[test]
    fn the_wheel_scrolls_the_page_between_its_ends() {
        let (_host, session, _on) = opened();
        let (text, look) = (crate::test_kit::loaded(), crate::test_kit::look(1.0));
        let setup = (&text, &look);
        let mut config = long_page(&session, setup);
        let over = Rect::middle(config.layout.content);
        let most = widgets::scroll_most(config.content, config.layout.content.h);
        for (down, seen) in [
            (0.25, 0),
            (0.25, 1),
            (0.5, 1),
            (40.0, 41),
            (-100.0, 0),
            (1e9, most),
            (5.0, most),
        ] {
            let _ = config.event(Event::Wheel(over, down), setup, &session);
            assert_eq!(config.scroll.offset, seen, "after {down}");
        }
        let _ = config.event(Event::Wheel((-5.0, -5.0), -40.0), setup, &session);
        assert_eq!(config.scroll.offset, most, "out of the page");
    }

    /// The thumb of the bar dragged scrolls the page; its press and its release are not those of
    /// the lines under it (issue 282).
    #[test]
    fn the_bar_dragged_scrolls_the_page() {
        let (_host, session, _on) = opened();
        let (text, look) = (crate::test_kit::loaded(), crate::test_kit::look(1.0));
        let setup = (&text, &look);
        let mut config = long_page(&session, setup);
        let view = config.layout.content;
        let x = (view.right() - look.scroll_inset - 2) as f32;
        let top = (view.y + look.scroll_inset + 2) as f32;
        let mods = Mods::default();
        let _ = config.event(Event::Down((x, top), mods), setup, &session);
        assert_eq!(config.scroll.offset, 0, "held, not moved");
        let _ = config.event(Event::Move((x, top + 30.0), mods), setup, &session);
        let dragged = config.scroll.offset;
        assert!(dragged > 0, "dragged down");
        let _ = config.event(Event::Up((x, top + 30.0), mods), setup, &session);
        let _ = config.event(Event::Move((x, top), mods), setup, &session);
        assert_eq!(config.scroll.offset, dragged, "let go");
        assert!(
            !config.pending() && config.focus.is_none(),
            "no line played"
        );
    }

    /// The field the keys reach comes whole into the view, the page scrolled the least (issue 282).
    #[test]
    fn the_keys_bring_the_field_they_reach_into_the_view() {
        let (_host, session, _on) = opened();
        let (text, look) = (crate::test_kit::loaded(), crate::test_kit::look(1.0));
        let setup = (&text, &look);
        let mut config = long_page(&session, setup);
        // From no field, Shift and Tab reach the last one, under the view.
        walk_to_a_field(&mut config, Mods::NONE.with_shift(true), setup, &session);
        let Some(Focus::Row(last)) = config.focus else {
            panic!("a line: {:?}", config.focus);
        };
        let low = config.scroll.offset;
        assert!(low > 0, "scrolled down to it");
        assert!(config.control_of(last).is_some(), "shown whole");
        // Then the search, and the first field, back at the top.
        for _ in 0..2 {
            walk_to_a_field(&mut config, Mods::NONE, setup, &session);
        }
        let Some(Focus::Row(first)) = config.focus else {
            panic!("a line: {:?}", config.focus);
        };
        assert!(config.scroll.offset < low, "scrolled up to it");
        assert!(config.control_of(first).is_some(), "shown whole");
    }

    /// The window on the list `name` of the engine, its section open, and its rank.
    fn on_list(session: &Session, name: &str, setup: (&Text, &Look)) -> (Config, usize) {
        let mut config = window(session, setup, PageId::General);
        let index = row_named(&config, name);
        let (page, section) = (config.rows[index].page, config.rows[index].section);
        if let Some(section) = section {
            config.sections[section].head.open = true;
        }
        config.show_page(page, setup);
        assert!(config.go_to(name, setup), "{name} is seen");
        (config, index)
    }

    /// The JSON of the value the line `index` shows and the height of the line.
    fn list_shown(
        config: &mut Config,
        index: usize,
        (text, look): (&Text, &Look),
    ) -> (String, i64) {
        config.laid(text, look);
        config.place(look);
        let Control::Shaped(shaped) = &config.rows[index].control else {
            panic!("a list");
        };
        let shown = config
            .visible
            .iter()
            .find(|(item, _)| *item == Item::Row(index));
        (shaped.json(), shown.map_or(0, |(_, rect)| rect.h))
    }

    /// A line added to a list then taken back by the button of the line, which wrote nothing: the
    /// line is as high as before. Fault caught: a hole left under the list.
    #[test]
    fn a_list_taken_back_before_apply_takes_its_height_back() {
        let (_host, session, _on) = opened();
        let (text, look) = (crate::test_kit::loaded(), crate::test_kit::look(1.0));
        let setup = (&text, &look);
        let name = t3dd_controls::settings::TextValues::MONO_FALLBACKS_NAME;
        let (mut config, index) = on_list(&session, name, setup);
        let before = list_shown(&mut config, index, setup);
        let rect = |config: &Config| match config
            .visible
            .iter()
            .find(|(item, _)| *item == Item::Row(index))
        {
            Some((_, rect)) => config.line_at(index, *rect),
            None => panic!("{name} is seen"),
        };
        let body = rect(&config).body;
        let add = (
            body.x as f32 + 8.0,
            (body.bottom() - look.control / 2) as f32,
        );
        let _ = click(&mut config, add, setup, &session);
        let _ = config.event(Event::Text("Mono Bis"), setup, &session);
        let _ = config.event(Event::Key(Key::Enter, Mods::NONE), setup, &session);
        let grown = list_shown(&mut config, index, setup);
        assert!(grown.1 > before.1 && grown.0 != before.0);
        let reset = Rect::middle(rect(&config).reset);
        let _ = click(&mut config, reset, setup, &session);
        assert!(config.rows[index].staged.is_none(), "nothing waits");
        assert_eq!(list_shown(&mut config, index, setup), before);
    }

    /// A line of a list emptied, then a button of the line under it pressed: that line is the one
    /// played. Fault caught: the empty line gone at the press, the button of the next one under
    /// the pointer.
    #[test]
    fn a_button_pressed_beside_a_line_left_empty_plays_its_own_line() {
        let (_host, session, _on) = opened();
        let (text, look) = (crate::test_kit::loaded(), crate::test_kit::look(1.0));
        let setup = (&text, &look);
        let name = t3dd_controls::settings::TextValues::MONO_FALLBACKS_NAME;
        let (mut config, index) = on_list(&session, name, setup);
        let Control::Shaped(shaped) = &mut config.rows[index].control else {
            panic!("a list");
        };
        shaped.show(r#"["a","b","c","d"]"#);
        config.show(&text, &look);
        assert!(config.go_to(name, setup));
        let Some(rect) = config.control_of(index) else {
            panic!("{name} is seen");
        };
        let pitch = look.control + look.gap / 2;
        let line = |rank: i64| (rect.y + rank * pitch + look.control / 2) as f32;
        let _ = click(
            &mut config,
            (rect.x as f32 + 20.0, line(1)),
            setup,
            &session,
        );
        assert!(config.row_edited(index), "the second line is typed");
        let whole = Mods::NONE.with_shift(true);
        let _ = config.event(Event::Key(Key::End, Mods::NONE), setup, &session);
        let _ = config.event(Event::Key(Key::Home, whole), setup, &session);
        let _ = config.event(Event::Key(Key::Backspace, Mods::NONE), setup, &session);
        // The last button of the third line removes it.
        let remove = (rect.right() as f32 - 8.0, line(2));
        let _ = click(&mut config, remove, setup, &session);
        assert_eq!(list_shown(&mut config, index, setup).0, r#"["a","d"]"#);
    }

    /// The picker of a color of the engine opened and shut on the color it showed: the value stays
    /// whole, and nothing waits. Fault caught: the value rounded to the bytes of its swatch.
    #[test]
    fn a_color_of_the_engine_left_as_it_was_waits_for_nothing() {
        let (_host, session, _on) = opened();
        let (text, look) = (crate::test_kit::loaded(), crate::test_kit::look(1.0));
        let mut config = window(&session, (&text, &look), PageId::Debug);
        let index = row_named(&config, "debug_panel.ground_color");
        let shown = |config: &Config| match &config.rows[index].control {
            Control::Shaped(shaped) => shaped.json(),
            other => panic!("a color: {other:?}"),
        };
        let before = shown(&config);
        let Some(held) = config.colour_field(index).map(|(field, _)| field.color()) else {
            panic!("a color");
        };
        config.picked(index, ColorIntent::Committed(held), &session);
        assert_eq!(config.rows[index].staged, None, "kept as it was");
        assert_eq!(shown(&config), before);
    }

    /// A list of the engine is edited in the window by its lines and its button, waits as one
    /// value, is written whole, and goes back to its default (issue 369); its line grows with it.
    /// Fault caught: a list only read, or a line added over the one under it.
    #[test]
    fn a_list_of_the_engine_is_edited_applied_and_put_back() {
        let (mut host, mut session, mut on) = opened();
        let text = crate::test_kit::loaded();
        let look = crate::test_kit::look(1.0);
        let setup = (&text, &look);
        let name = t3dd_controls::settings::TextValues::MONO_FALLBACKS_NAME;
        let mut config = window(&session, setup, PageId::General);
        let line_seen = |config: &mut Config| {
            assert!(config.go_to(name, setup), "{name} is seen");
            let index = row_named(config, name);
            let row = config
                .visible
                .iter()
                .find(|(item, _)| *item == Item::Row(index));
            let Some((_, rect)) = row else {
                panic!("{name} is seen");
            };
            (index, config.line_at(index, *rect))
        };
        // Its section unfolded, as a click on its head does.
        let row = &config.rows[row_named(&config, name)];
        let (page, section) = (row.page, row.section);
        if let Some(section) = section {
            config.sections[section].head.open = true;
        }
        config.show_page(page, setup);
        let (index, line) = line_seen(&mut config);
        assert!(!config.rows[index].said.bounds().is_empty(), "its bounds");
        let field = |config: &Config| match &config.rows[index].control {
            Control::Shaped(shaped) => (shaped.field.lines(), shaped.json()),
            other => panic!("a list: {other:?}"),
        };
        let (count, before) = field(&config);
        assert!(count > 0, "{before}");
        // The button that adds is at the start of the last row of the list.
        let foot = line.body.bottom() - look.control / 2;
        let add = (line.body.x as f32 + 8.0, foot as f32);
        let _ = click(&mut config, add, setup, &session);
        assert!(config.row_edited(index), "typed at once");
        let _ = config.event(Event::Text("Mono Neuf"), setup, &session);
        let _ = config.event(Event::Key(Key::Enter, Mods::NONE), setup, &session);
        config.place(&look);
        let (_, grown) = line_seen(&mut config);
        assert_eq!(field(&config).0, count + 1);
        assert!(grown.row.h > line.row.h, "its line is higher");
        assert!(config.rows[index].staged.is_some(), "it waits");
        apply_staged(&mut config, (&mut host, &mut session, &mut on));
        let written = field(&config).1;
        assert_eq!(
            written,
            before.replace(']', r#","Mono Neuf"]"#),
            "the host holds the list as edited"
        );
        // Its button puts the default back.
        play(
            (&mut host, &mut session, &mut on),
            vec![(name.to_owned(), None)],
        );
        assert!(config.follow(&session));
        assert_eq!(field(&config), (count, before));
    }

    #[test]
    fn a_press_under_the_view_never_gives_the_keys_to_a_line_it_cuts() {
        let (_host, session, _on) = opened();
        let text = crate::test_kit::loaded();
        let look = crate::test_kit::look(1.0);
        let setup = (&text, &look);
        let mut config = window(&session, setup, PageId::General);
        // A height at which the view cuts a field at its bottom: a press on what of the field
        // passes under the view.
        let cut = (200..900).find_map(|height| {
            config.resize(Rect::new(0, 0, 1520, height), &text, &look);
            let layout = config.layout;
            config.place(&look);
            let view = layout.content;
            config.visible.iter().find_map(|(item, rect)| match *item {
                Item::Row(index)
                    if matches!(
                        config.rows[index].control,
                        Control::Text(_) | Control::Number(..)
                    ) =>
                {
                    let control = config.own_control(index, *rect);
                    (control.y < view.bottom() && control.bottom() > view.bottom() + 1)
                        .then(|| (index, (control.middle().0, (view.bottom() + 1) as f32)))
                }
                _ => None,
            })
        });
        let Some((index, under)) = cut else {
            panic!("a field cut by the bottom of the view");
        };
        let _ = click(&mut config, under, setup, &session);
        assert_ne!(
            config.focus,
            Some(Focus::Row(index)),
            "the cut line has no keys"
        );
        assert!(!config.row_edited(index));
    }

    #[test]
    fn another_page_shown_closes_the_warning_of_a_shortcut_held() {
        let (_host, session, _on) = opened();
        let text = crate::test_kit::loaded();
        let look = crate::test_kit::look(1.0);
        let setup = (&text, &look);
        let mut config = window(&session, setup, PageId::Shortcuts);
        let [Some((pause, mods)), _] = command::defaults(Action::TogglePause) else {
            panic!("the pause has a key");
        };
        assert!(config.press_shortcut((Action::Undo, 0), setup, &session));
        let _ = config.event(Event::Key(pause, mods), setup, &session);
        assert_eq!(
            config.capture_seen(Action::Undo),
            Some(CaptureSeen::Conflict)
        );
        // The arrow of the list of the pages shows the next page: the warning goes with its page.
        let down = Event::Key(Key::Down, Mods::NONE);
        let _ = config.event(down, setup, &session);
        assert_ne!(config.page_id(), Some(PageId::Shortcuts));
        assert_ne!(
            config.capture_seen(Action::Undo),
            Some(CaptureSeen::Conflict)
        );
        // Escape then closes the window.
        let escape = Event::Key(Key::Escape, Mods::NONE);
        assert_eq!(config.event(escape, setup, &session), ConfigIntent::Close);
    }

    #[test]
    fn the_page_of_the_rendering_opens_with_its_groups_and_takes_the_choice_when_they_fold() {
        let (_host, session, _on) = opened();
        let text = crate::test_kit::loaded();
        let look = crate::test_kit::look(1.0);
        let setup = (&text, &look);
        // Opened on it (`--settings rendering`): its groups under it, as when it is chosen.
        let mut config = window(&session, setup, PageId::Rendering);
        assert_eq!(config.nav_pages.len(), PAGES.len() + RENDER_GROUPS.len());
        // One of its groups shown, then its groups folded by its chevron: its page is chosen.
        let rendering = config.page;
        config.choose(rendering + 1, &text, &look);
        assert!(config.nav_intent(NavIntent::Fold(rendering, false), &text, &look));
        assert_eq!(config.page, rendering);
        assert_ne!(config.nav_chosen(), usize::MAX, "a line of the list chosen");
    }

    #[test]
    fn another_language_keeps_what_waits_and_where_the_window_stands() {
        let (_host, session, _on) = opened();
        let text = crate::test_kit::loaded();
        let look = crate::test_kit::look(1.0);
        let setup = (&text, &look);
        let bounds = Rect::new(0, 0, 3000, 2000);
        let mut config = window(&session, setup, PageId::Shortcuts);
        // A shortcut captured, not applied.
        assert!(config.press_shortcut((Action::Remove, 1), setup, &session));
        let _ = config.event(Event::Text("j"), setup, &session);
        let Some(CaptureSeen::Shows(captured)) = config.capture_seen(Action::Remove) else {
            panic!("the shortcut of removing shown");
        };
        // A switch changed, not applied, its section folded; then a search typed.
        let is_switch = |row: &Row| {
            row.settable()
                && matches!(row.source, Source::Sample(_))
                && matches!(row.control, Control::Toggle(..))
        };
        let (index, control) = shown_line(&mut config, PageId::Debug, &is_switch, setup);
        let switch = Rect::middle(Toggle::at_end(&look, control, 0));
        let _ = click(&mut config, switch, setup, &session);
        let waiting = config.rows[index].staged.clone();
        assert!(waiting.is_some(), "the switch waits");
        let folded = config.sections.iter().position(|section| section.head.open);
        if let Some(section) = folded {
            config.sections[section].head.open = false;
        }
        let search = Rect::middle(config.layout.top);
        let _ = click(&mut config, search, setup, &session);
        let _ = config.event(Event::Text("stats"), setup, &session);
        let (page, items) = (config.page, config.items.clone());
        // The window in English: the same values waiting, shown; the same capture, search, page
        // and sections.
        let english = config.in_language(&session, (Language::English, &look, &text), bounds);
        assert_eq!(english.words[2], Label::SetOk.text(Language::English));
        assert_eq!(english.rows[index].staged, waiting);
        assert!(matches!(
            (&english.rows[index].control, &waiting),
            (Control::Toggle(_, on), Some(Value::Bool(wanted))) if on == wanted
        ));
        assert_eq!(
            english.capture_seen(Action::Remove),
            Some(CaptureSeen::Shows(captured))
        );
        assert_eq!(english.search.text(), "stats");
        assert_eq!((english.page, &english.items), (page, &items));
        if let Some(section) = folded {
            assert!(!english.sections[section].head.open, "folded still");
        }
    }

    #[test]
    fn closing_asks_once_before_dropping_what_waits_and_ends_an_edit_first() {
        let (_host, session, _on) = opened();
        let text = crate::test_kit::loaded();
        let look = crate::test_kit::look(1.0);
        let setup = (&text, &look);
        let mut config = window(&session, setup, PageId::Project);
        assert_eq!(config.close(setup), ConfigIntent::Close, "nothing waits");
        // A text typed, its field edited still: closing (the button of the system) ends the
        // edit, the text waiting, and asks.
        let (index, field) = shown_line(&mut config, PageId::Project, &is_text, setup);
        let _ = click(&mut config, Rect::middle(field), setup, &session);
        let _ = config.event(Event::Text("abc"), setup, &session);
        assert!(matches!(config.close(setup), ConfigIntent::Ask(_)));
        assert!(!config.row_edited(index), "the edit ended");
        assert!(config.rows[index].staged.is_some(), "the text waits");
        // Asked again while the question is open: it is not asked twice.
        assert_eq!(config.close(setup), ConfigIntent::None);
        assert_eq!(config.answer(true, &session), ConfigIntent::Close);
    }

    // It reads an aid of the tests of the controls, held only with the debug assertions.
    #[cfg(debug_assertions)]
    #[test]
    fn a_move_lays_nothing_out_and_a_key_in_the_search_allocates_nothing() {
        let (_host, session, _on) = opened();
        let text = crate::test_kit::loaded();
        // The font of dots counts no layout: without the font of the system, nothing to see.
        if !text.smooth() {
            return;
        }
        let look = crate::test_kit::look(1.0);
        let setup = (&text, &look);
        let mut config = window(&session, setup, PageId::General);
        let search = Rect::middle(config.layout.top);
        // The pointer moving over the window, and the shape it takes there: nothing laid out
        // again, the window unchanged.
        let _ = config.event(Event::Move((5.0, 5.0), Mods::NONE), setup, &session);
        let before = text.laid();
        let counted = allocation_counter::measure(|| {
            for x in 0..20 {
                let point = (search.0 + x as f32, search.1);
                let _ = config.event(Event::Move(point, Mods::NONE), setup, &session);
                let _ = config.cursor_at(setup.1, point);
            }
        });
        assert_eq!(text.laid() - before, 0, "nothing laid out for a move");
        assert_eq!(counted.count_total, 0, "nothing made for a move");
        // Typing in the search: no allocation for a key.
        let _ = click(&mut config, search, setup, &session);
        // The first keys fill the storages and the caches of the words measured.
        for typed in ["m", "a", "x"] {
            let _ = config.event(Event::Text(typed), setup, &session);
        }
        let counted = allocation_counter::measure(|| {
            for typed in ["_", "s", "t", "e"] {
                let _ = config.event(Event::Text(typed), setup, &session);
            }
        });
        assert_eq!(
            counted.count_total, 0,
            "a key in the search allocates nothing"
        );
    }

    #[test]
    fn a_control_is_measured_once_for_a_look_and_a_text() {
        let (_host, session, _on) = opened();
        let text = crate::test_kit::loaded();
        let look = crate::test_kit::look(1.0);
        let setup = (&text, &look);
        let mut config = window(&session, setup, PageId::General);
        let is_list = |row: &Row| matches!(row.control, Control::Choice(..));
        let (index, _) = shown_line(&mut config, PageId::General, &is_list, setup);
        let measured = config.rows[index].width;
        assert!(measured.is_some(), "a list has a width");
        // A width no measure gives, to see whether the line is measured again.
        let unmeasured = Some(-1);
        config.rows[index].width = unmeasured;
        // Typed in the search, the line found still: not measured again.
        let search = Rect::middle(config.layout.top);
        let _ = click(&mut config, search, setup, &session);
        let words = config.rows[index].words.clone();
        let _ = config.event(Event::Text(&words[..1]), setup, &session);
        assert!(config.items.contains(&Item::Row(index)), "found");
        assert_eq!(
            config.rows[index].width, unmeasured,
            "a key measures nothing"
        );
        // Another look (the next event lays the window out for it): measured again.
        let larger = crate::test_kit::look(1.5);
        let _ = config.event(
            Event::Move((5.0, 5.0), Mods::NONE),
            (&text, &larger),
            &session,
        );
        assert_ne!(config.rows[index].width, unmeasured, "another look");
        // The text of another size: measured again.
        config.rows[index].width = unmeasured;
        config.text_resized(&text, &larger);
        assert_ne!(config.rows[index].width, unmeasured, "another text");
    }

    #[test]
    fn a_clash_is_worked_out_again_when_a_place_changes() {
        let (_host, session, _on) = opened();
        let text = crate::test_kit::loaded();
        let look = crate::test_kit::look(1.0);
        let setup = (&text, &look);
        let mut config = window(&session, setup, PageId::Shortcuts);
        let (Some(remove), Some(undo)) = (
            config.shortcut_row(Action::Remove),
            config.shortcut_row(Action::Undo),
        ) else {
            panic!("the lines of removing and of the undo");
        };
        // The undo given the second key of removing: both hold it, each says so.
        assert!(config.press(REPLACED_SHORTCUT, setup, &session));
        assert!(config.press_shortcut_reset(Action::Remove, setup, &session));
        assert_eq!(config.clashing(remove), [false, true]);
        assert_eq!(config.clashing(undo), [false, true]);
        // The window in another language says so too.
        let bounds = config.room;
        let mut config = config.in_language(&session, (Language::English, &look, &text), bounds);
        assert_eq!(config.clashing(remove), [false, true]);
        assert_eq!(config.clashing(undo), [false, true]);
        // Another key captured in the second place of removing: neither clashes any more.
        let _ = config.event(Event::Key(Key::Escape, Mods::NONE), setup, &session);
        assert!(config.press_shortcut((Action::Remove, 1), setup, &session));
        let _ = config.event(Event::Text("k"), setup, &session);
        assert_eq!(config.clashing(remove), [false; SLOTS]);
        assert_eq!(config.clashing(undo), [false; SLOTS]);
    }

    #[test]
    fn the_window_reads_the_values_again_only_once_one_was_written() {
        let (mut host, mut session, mut on) = opened();
        let text = crate::test_kit::loaded();
        let look = crate::test_kit::look(1.0);
        let mut config = window(&session, (&text, &look), PageId::General);
        assert!(!config.follow(&session), "nothing written since it opened");
        // A value of example, then one of the engine, written by their commands.
        for (name, value) in [
            ("debug.stats", "true"),
            (
                t3dd_engine::settings::command::ScriptSettings::STOP_ON_ERROR_NAME,
                "true",
            ),
        ] {
            play(
                (&mut host, &mut session, &mut on),
                vec![(name.to_owned(), Some(value.to_owned()))],
            );
            assert!(config.follow(&session), "{name} written");
            assert!(!config.follow(&session), "read once");
        }
        // A value refused is read again too: the line shows the one kept.
        let answer = host.lend(
            "editor.sample.set",
            &SettingArgs {
                name: "debug.stats".to_owned(),
                value: "maybe".to_owned(),
            },
        );
        assert!(answer.is_none());
        let _ = host.boundary(&mut session);
        assert!(config.follow(&session), "a write refused");
    }

    #[test]
    fn a_value_written_while_its_line_is_edited_shows_once_the_edit_ends_with_nothing_waiting() {
        let (mut host, mut session, mut on) = opened();
        let text = crate::test_kit::loaded();
        let look = crate::test_kit::look(1.0);
        let setup = (&text, &look);
        // A number clicked in, written by the terminal meanwhile, then left as it was.
        let (mut config, index, field) = first_line(&session, setup, PageId::General, &is_number);
        let Control::Number(number, spec) = &config.rows[index].control else {
            panic!("a number");
        };
        let before = number.value();
        let mut wanted = spec.constrain(before + 1.0);
        if wanted == before {
            wanted = spec.constrain(before - 1.0);
        }
        let words = value_words(&Value::Number(wanted), config.rows[index].whole);
        let name = config.rows[index].name.to_string();
        let _ = click(&mut config, Rect::middle(field), setup, &session);
        play((&mut host, &mut session, &mut on), vec![(name, words)]);
        assert!(config.follow(&session));
        let away = Rect::middle(config.layout.title);
        let _ = click(&mut config, away, setup, &session);
        assert_eq!(config.rows[index].staged, None);
        let Control::Number(number, _) = &config.rows[index].control else {
            panic!("a number");
        };
        assert_eq!(number.value(), wanted, "the number written shows");
        // A text typed, written by the terminal meanwhile, then given up by Escape.
        let (mut config, index, field) = first_line(&session, setup, PageId::Project, &is_text);
        let name = config.rows[index].name.to_string();
        let _ = click(&mut config, Rect::middle(field), setup, &session);
        let _ = config.event(Event::Text("abc"), setup, &session);
        play(
            (&mut host, &mut session, &mut on),
            vec![(name, Some("written".to_owned()))],
        );
        assert!(config.follow(&session));
        let _ = config.event(Event::Key(Key::Escape, Mods::NONE), setup, &session);
        assert_eq!(config.rows[index].staged, None);
        let Control::Text(typed) = &config.rows[index].control else {
            panic!("a text");
        };
        assert_eq!(typed.text(), "written", "the text written shows");
    }

    #[test]
    fn the_button_of_the_default_plays_by_one_rule_for_every_line() {
        let (_host, session, _on) = opened();
        let text = crate::test_kit::loaded();
        let look = crate::test_kit::look(1.0);
        let setup = (&text, &look);
        let mut config = window(&session, setup, PageId::Shortcuts);
        let differs = |config: &Config, pick: &dyn Fn(&Row) -> bool| {
            config
                .rows
                .iter()
                .find(|row| pick(row))
                .map(Row::reset_differs)
        };
        // A button that acts, what is only shown: none.
        let action = |row: &Row| matches!(row.control, Control::Action(..));
        let shown = |row: &Row| matches!(row.control, Control::None);
        assert_eq!(differs(&config, &action), Some(None));
        assert_eq!(differs(&config, &shown), Some(None));
        // A value at its default, then waiting: it plays once it waits.
        let value = |row: &Row| row.name == "debug.stats";
        assert_eq!(differs(&config, &value), Some(Some(false)));
        let stats = row_named(&config, "debug.stats");
        config.rows[stats].staged = Some(Value::Bool(true));
        assert_eq!(differs(&config, &value), Some(Some(true)));
        // A shortcut at its defaults, then given another key.
        let Some(undo) = config.shortcut_row(Action::Undo) else {
            panic!("the line of the undo");
        };
        let shortcut = |row: &Row| matches!(&row.control, Control::Capture(shortcut) if shortcut.action == Action::Undo);
        assert_eq!(differs(&config, &shortcut), Some(Some(false)));
        assert!(config.press_shortcut((Action::Undo, 1), setup, &session));
        let _ = config.event(Event::Text("k"), setup, &session);
        assert_eq!(config.rows[undo].reset_differs(), Some(true));
    }

    #[test]
    fn a_command_never_holds_one_combination_in_both_its_places() {
        let (_host, session, _on) = opened();
        let text = crate::test_kit::loaded();
        let look = crate::test_kit::look(1.0);
        let setup = (&text, &look);
        let mut config = window(&session, setup, PageId::Shortcuts);
        let [Some((key, mods)), second] = command::defaults(Action::Undo) else {
            panic!("the undo has a key");
        };
        // Its first combination pressed in its second place: nothing changes.
        assert!(config.press_shortcut((Action::Undo, 1), setup, &session));
        let _ = config.event(Event::Key(key, mods), setup, &session);
        assert_eq!(
            config.capture_seen(Action::Undo),
            Some(CaptureSeen::Shows([Some((key, mods)), second]))
        );
    }

    #[test]
    fn a_search_that_finds_nothing_says_so() {
        let (_host, session, _on) = opened();
        let text = crate::test_kit::loaded();
        let look = crate::test_kit::look(1.0);
        let setup = (&text, &look);
        let mut config = window(&session, setup, PageId::General);
        let search = Rect::middle(config.layout.top);
        let _ = click(&mut config, search, setup, &session);
        let _ = config.event(Event::Text("zzzz"), setup, &session);
        assert_eq!(config.items, vec![Item::Empty]);
    }

    #[test]
    fn a_colour_given_up_in_its_picker_never_brings_back_what_cancel_or_apply_ended() {
        let (_host, session, _on) = opened();
        let text = crate::test_kit::loaded();
        let look = crate::test_kit::look(1.0);
        let setup = (&text, &look);
        let mut config = window(&session, setup, PageId::Appearance);
        let (index, _) = colour_line(&mut config, setup);
        let (kept, dragged) = (
            t3dd_controls::canvas::rgb(1, 2, 3),
            t3dd_controls::canvas::rgb(4, 5, 6),
        );
        for ends_by_apply in [false, true] {
            // A colour waits; the picker drags another; then Cancel, or Apply.
            config.picked(index, ColorIntent::Committed(kept), &session);
            config.picked(index, ColorIntent::Changed(dragged), &session);
            if ends_by_apply {
                let _ = config.take_staged();
            } else {
                config.cancel(&session);
            }
            // Given up in the picker: nothing waits again.
            config.picked(index, ColorIntent::Cancelled(kept), &session);
            assert_eq!(config.rows[index].staged, None, "by Apply: {ends_by_apply}");
        }
        // Dragged, back to the colour it opened with, the session's, then closed: nothing waits.
        let Some(held) = colour_held(&config, index, &session) else {
            panic!("a colour");
        };
        config.picked(index, ColorIntent::Changed(dragged), &session);
        config.picked(index, ColorIntent::Changed(held), &session);
        config.picked(index, ColorIntent::Closed, &session);
        assert_eq!(config.rows[index].staged, None, "closed as it opened");
    }

    /// The window of the picker of a colour: its size and the words of its buttons.
    fn picker_window(look: &Look) -> ((i64, i64), (&'static str, &'static str)) {
        (
            ColorField::window_size(look),
            (
                Label::SetOk.text(Language::French),
                Label::SetCancel.text(Language::French),
            ),
        )
    }

    /// `event` to the picker of the colour of the line `index`; what it meant, played by the
    /// window.
    fn to_picker(
        config: &mut Config,
        index: usize,
        event: Event<'_>,
        setup: (&Text, &Look),
        session: &Session,
    ) {
        let window = picker_window(setup.1);
        let Some((field, _)) = config.colour_field(index) else {
            panic!("a colour");
        };
        let intent = field.event_window(event, setup, window);
        config.picked(index, intent, session);
    }

    /// A drag in the square of the picker of the line `index`, to the point `share` of its width
    /// and of its height.
    fn drag_in_picker(
        config: &mut Config,
        index: usize,
        share: f32,
        setup: (&Text, &Look),
        session: &Session,
    ) {
        let look = setup.1;
        let ((width, _), _) = picker_window(look);
        let (_, square_height, _) = look.picker;
        let point = (
            look.gap as f32 + (width - 2 * look.gap) as f32 * share,
            look.gap as f32 + square_height as f32 * share,
        );
        for event in [Event::Down(point, Mods::NONE), Event::Up(point, Mods::NONE)] {
            to_picker(config, index, event, setup, session);
        }
    }

    /// The colour of the line `index` in `session`.
    fn colour_held(config: &Config, index: usize, session: &Session) -> Option<Pixel> {
        let Source::Sample(rank) = config.rows[index].source else {
            return None;
        };
        match session.samples.value(rank) {
            Some(Value::Color(color)) => Some(*color),
            _ => None,
        }
    }

    /// The colour the swatch of the line `index` shows.
    fn colour_shown(config: &Config, index: usize) -> Option<Pixel> {
        match &config.rows[index].control {
            Control::Color(field) => Some(field.color()),
            _ => None,
        }
    }

    #[test]
    fn a_colour_given_up_in_its_picker_after_apply_or_cancel_shows_what_the_session_holds() {
        let (mut host, mut session, mut on) = opened();
        let text = crate::test_kit::loaded();
        let look = crate::test_kit::look(1.0);
        let setup = (&text, &look);
        let mut config = window(&session, setup, PageId::Appearance);
        let (index, swatch) = colour_line(&mut config, setup);
        let escape = Event::Key(Key::Escape, Mods::NONE);
        for ends_by_apply in [false, true] {
            // A colour waits, kept from the picker, when it opens again.
            let _ = click(&mut config, Rect::middle(swatch), setup, &session);
            drag_in_picker(&mut config, index, 0.2, setup, &session);
            to_picker(
                &mut config,
                index,
                Event::Key(Key::Enter, Mods::NONE),
                setup,
                &session,
            );
            assert!(config.pending());
            let _ = click(&mut config, Rect::middle(swatch), setup, &session);
            assert!(config.colours_open().any(|open| open == index), "open");
            // A drag; then Apply or Cancel in the window; a drag again, given up in the picker.
            drag_in_picker(&mut config, index, 0.5, setup, &session);
            if ends_by_apply {
                apply_staged(&mut config, (&mut host, &mut session, &mut on));
            } else {
                config.cancel(&session);
            }
            drag_in_picker(&mut config, index, 0.8, setup, &session);
            to_picker(&mut config, index, escape, setup, &session);
            // Nothing waits, and the swatch shows the colour the session holds.
            assert_eq!(config.rows[index].staged, None, "by Apply: {ends_by_apply}");
            assert_eq!(
                colour_shown(&config, index),
                colour_held(&config, index, &session),
                "by Apply: {ends_by_apply}"
            );
        }
    }

    #[test]
    fn a_colour_kept_in_its_picker_on_the_colour_it_opened_with_after_apply_waits() {
        let (mut host, mut session, mut on) = opened();
        let text = crate::test_kit::loaded();
        let look = crate::test_kit::look(1.0);
        let setup = (&text, &look);
        let mut config = window(&session, setup, PageId::Appearance);
        let (index, swatch) = colour_line(&mut config, setup);
        let enter = Event::Key(Key::Enter, Mods::NONE);
        let mut apply = |config: &mut Config, session: &mut Session| {
            apply_staged(config, (&mut host, session, &mut on));
        };
        // A colour a drag reaches, kept from the picker and applied: the session holds it.
        let _ = click(&mut config, Rect::middle(swatch), setup, &session);
        drag_in_picker(&mut config, index, 0.2, setup, &session);
        to_picker(&mut config, index, enter, setup, &session);
        apply(&mut config, &mut session);
        let Some(opened_with) = colour_held(&config, index, &session) else {
            panic!("a colour");
        };
        // Opened on it, another colour dragged and applied; then the colour it opened with
        // dragged again, and kept.
        let _ = click(&mut config, Rect::middle(swatch), setup, &session);
        drag_in_picker(&mut config, index, 0.5, setup, &session);
        apply(&mut config, &mut session);
        drag_in_picker(&mut config, index, 0.2, setup, &session);
        assert_eq!(colour_shown(&config, index), Some(opened_with), "back");
        to_picker(&mut config, index, enter, setup, &session);
        // It waits for Apply, shown, the session holding the other.
        assert_eq!(config.rows[index].staged, Some(Value::Color(opened_with)));
        assert_eq!(colour_shown(&config, index), Some(opened_with));
        assert_ne!(colour_held(&config, index, &session), Some(opened_with));
    }

    #[test]
    fn a_colour_applied_from_its_picker_then_kept_waits_for_nothing() {
        let (mut host, mut session, mut on) = opened();
        let text = crate::test_kit::loaded();
        let look = crate::test_kit::look(1.0);
        let setup = (&text, &look);
        let mut config = window(&session, setup, PageId::Appearance);
        let (index, swatch) = colour_line(&mut config, setup);
        // Opened, another colour dragged and applied, then kept by Enter: the session holds the
        // colour kept, which waits for nothing.
        let _ = click(&mut config, Rect::middle(swatch), setup, &session);
        drag_in_picker(&mut config, index, 0.3, setup, &session);
        apply_staged(&mut config, (&mut host, &mut session, &mut on));
        let enter = Event::Key(Key::Enter, Mods::NONE);
        to_picker(&mut config, index, enter, setup, &session);
        assert!(!config.colours_open().any(|open| open == index), "closed");
        assert_eq!(config.rows[index].staged, None);
        assert!(!config.pending());
        assert_eq!(
            colour_shown(&config, index),
            colour_held(&config, index, &session)
        );
    }

    #[test]
    fn escape_after_apply_puts_back_what_the_session_holds_from_any_colour_reached() {
        let (mut host, mut session, mut on) = opened();
        let text = crate::test_kit::loaded();
        let look = crate::test_kit::look(1.0);
        let setup = (&text, &look);
        let mut config = window(&session, setup, PageId::Appearance);
        let (index, swatch) = colour_line(&mut config, setup);
        let escape = Event::Key(Key::Escape, Mods::NONE);
        let mut apply = |config: &mut Config, session: &mut Session| {
            apply_staged(config, (&mut host, session, &mut on));
        };
        let enter = Event::Key(Key::Enter, Mods::NONE);
        for back_to_where_it_opened in [false, true] {
            // A colour a drag reaches, kept and applied: the picker opens on it next.
            let _ = click(&mut config, Rect::middle(swatch), setup, &session);
            drag_in_picker(&mut config, index, 0.2, setup, &session);
            to_picker(&mut config, index, enter, setup, &session);
            apply(&mut config, &mut session);
            // Opened, another colour dragged and applied; then a third colour, or the one it
            // opened with, dragged; then Escape.
            let _ = click(&mut config, Rect::middle(swatch), setup, &session);
            let opened_with = colour_shown(&config, index);
            drag_in_picker(&mut config, index, 0.5, setup, &session);
            apply(&mut config, &mut session);
            let reached = if back_to_where_it_opened { 0.2 } else { 0.8 };
            drag_in_picker(&mut config, index, reached, setup, &session);
            if back_to_where_it_opened {
                assert_eq!(colour_shown(&config, index), opened_with, "back");
            }
            to_picker(&mut config, index, escape, setup, &session);
            // Either way, nothing waits, and the swatch shows what the session holds.
            let case = format!("back where it opened: {back_to_where_it_opened}");
            assert_eq!(config.rows[index].staged, None, "{case}");
            assert_eq!(
                colour_shown(&config, index),
                colour_held(&config, index, &session),
                "{case}"
            );
        }
    }

    #[test]
    fn every_page_has_a_name_on_the_command_line() {
        for decl in &PAGES {
            assert_eq!(page_named(decl.name), Some(decl.id), "{}", decl.name);
        }
        assert_eq!(page_named("rendering"), Some(PageId::Rendering));
        assert_eq!(page_named("rendering-1"), None);
    }

    /// The editor's own settings are on the page their category names, a section a set: the
    /// navigation on the page of the view, the full screen on General, the presentation on
    /// Rendering (finding 17).
    #[test]
    fn the_settings_of_the_editor_are_on_the_page_their_category_names() {
        let (_host, session, _on) = opened();
        let text = crate::test_kit::loaded();
        let look = crate::test_kit::look(1.0);
        let config = window(&session, (&text, &look), PageId::General);
        for (name, page) in [
            (NavigationSettings::BOOST_KEY_NAME, PageId::Three),
            (
                t3dd_system_ui::FullScreenSettings::HOLD_HEAD_NAME,
                PageId::General,
            ),
            (
                t3dd_system_ui::ButtonsSettings::FOLLOW_HEADER_NAME,
                PageId::General,
            ),
            (
                t3dd_system_ui::HeaderSettings::DOUBLE_CLICK_NAME,
                PageId::General,
            ),
            (PresentSettings::IMAGES_IN_FLIGHT_NAME, PageId::Rendering),
            (HistorySettings::DEPTH_NAME, PageId::General),
        ] {
            let row = row_named(&config, name);
            assert_eq!(config.rows[row].page, page, "{name}");
        }
        let navigation = row_named(&config, NavigationSettings::BOOST_KEY_NAME);
        let Some(section) = config.rows[navigation].section else {
            panic!("in a section");
        };
        assert_eq!(
            config.sections[section].title, "Navigation",
            "finding B5: its declared title"
        );
    }

    /// Where the engine does not ask the bubbles of the system, it is said on the choice of
    /// `editor.tooltip.host`, and listed with the reduced motion by `editor.unbuilt.list` (M5).
    /// « Not yet » is said under Windows alone: Linux has none. Fault seen failing: said on macOS, which
    /// has them.
    #[test]
    fn the_bubbles_of_the_system_are_said_missing_only_where_they_are() {
        let missing = !cfg!(target_os = "macos");
        let not_yet = cfg!(target_os = "windows");
        let (mut host, mut session, _on) = opened();
        let text = crate::test_kit::loaded();
        let look = crate::test_kit::look(1.0);
        let config = window(&session, (&text, &look), PageId::General);
        let row = &config.rows[row_named(&config, TooltipSettings::HOST_NAME)];
        let Control::Choice(_, options, _) = &row.control else {
            panic!("a choice");
        };
        for (label, said) in [
            (Label::SystemBubblesNotYet, not_yet),
            (Label::SystemBubblesNone, missing && !not_yet),
        ] {
            let text = label.text(Language::French);
            assert_eq!(options.contains(&text), said, "{options:?}");
        }
        let list = unbuilt_list(&mut host, &mut session);
        for (setting, listed) in [
            (TooltipSettings::HOST_NAME, missing),
            (LookSettings::REDUCE_MOTION_NAME, true),
        ] {
            assert_eq!(
                list.fields.iter().any(|field| {
                    field.panel == crate::command::UNBUILT_SETTINGS_PANEL
                        && field.section == setting
                }),
                listed,
                "{setting}"
            );
        }
    }

    /// The answer of `editor.unbuilt.list`, as a terminal reads it: called, then answered at the
    /// boundary.
    fn unbuilt_list(
        host: &mut crate::session::Host,
        session: &mut Session,
    ) -> crate::command::UnbuiltList {
        assert!(
            host.call_json("editor.unbuilt.list", "{}").is_none(),
            "at the boundary"
        );
        host.boundary(session);
        let Some(envelope) = host.answer() else {
            panic!("the list answers");
        };
        match envelope.result_as::<crate::command::UnbuiltList>() {
            Some(list) => list.clone(),
            None => panic!("a list: {:?}", envelope.status),
        }
    }

    /// Every line of a setting of the engine the window greys, because the editor does not apply
    /// it yet or only the project sets it, is listed by `editor.unbuilt.list` with what its line
    /// says (§9, §14.1 E2): one the editor does not apply among them.
    #[test]
    fn the_list_of_what_is_not_built_gives_each_setting_greyed_and_why() {
        let (mut host, mut session, _on) = opened();
        let text = crate::test_kit::loaded();
        let look = crate::test_kit::look(1.0);
        let english = Language::English;
        let not_applied = Label::SetNotAppliedYet.text(english);
        let greyed: Vec<(String, &str)> = session
            .settings
            .all_greyed()
            .map(|(name, why)| (name.to_owned(), why.text(english)))
            .collect();
        assert!(
            greyed.iter().any(|(_, why)| *why == not_applied),
            "a setting the editor does not apply"
        );
        // The window greys these lines, and no other line of the engine.
        let config = window(&session, (&text, &look), PageId::General);
        for row in config
            .rows
            .iter()
            .filter(|row| matches!(row.source, Source::Engine(_)))
        {
            let listed = greyed.iter().any(|(name, _)| *name == row.name);
            assert_eq!(row.greyed.is_some(), listed, "{}", row.name);
        }
        let list = unbuilt_list(&mut host, &mut session);
        for (name, why) in &greyed {
            assert!(
                list.fields.iter().any(|field| {
                    field.panel == crate::command::UNBUILT_SETTINGS_PANEL
                        && field.section == *name
                        && field.field == *why
                }),
                "{name}: {why}"
            );
        }
    }

    /// `value` as a field of `spec` writes it with the decimal sign of `look`.
    fn written(value: f64, spec: &NumberSpec, look: &Look) -> String {
        let mut words = String::new();
        let _ = widgets::write_number(&mut words, value, spec.decimals, look.decimal);
        words
    }

    /// The line `name` of `page`, shown and placed: its rank and its parts where the view shows it.
    fn seen_line(
        config: &mut Config,
        page: PageId,
        name: &str,
        setup: (&Text, &Look),
    ) -> (usize, SettingLine) {
        // Its section unfolded, as a click on its head does.
        if let Some(section) = config.rows[row_named(config, name)].section {
            config.sections[section].head.open = true;
        }
        let (index, _) = shown_line(config, page, &|row| row.name == name, setup);
        let Some(rect) = config
            .visible
            .iter()
            .find_map(|(item, rect)| (*item == Item::Row(index)).then_some(*rect))
        else {
            panic!("{name} is seen");
        };
        (index, config.line_at(index, rect))
    }

    /// The line of `editor.key_turn` seen on the page of the general settings of `config`: its
    /// rank, the rail of its slider and the room of its field.
    fn key_turn_slider(config: &mut Config, setup: (&Text, &Look)) -> (usize, Rect, Rect) {
        let turn = EditorSettings::KEY_TURN_NAME;
        let (index, line) = seen_line(config, PageId::General, turn, setup);
        let control = config.own_control(index, line.row);
        let look = setup.1;
        let field = measured_field(&config.rows[index], look);
        let (rail, room) = SliderField::parts(look, control, field);
        (index, rail, room)
    }

    /// The window of the settings open on the page of the physics, the box of its first number
    /// pressed and given the keys: the window and the rank of that line.
    fn pressed_number(session: &Session, setup: (&Text, &Look)) -> (Config, usize) {
        let (mut config, first, field) = first_line(session, setup, PageId::Physics, &is_number);
        let _ = config.event(
            Event::Down(Rect::middle(field), Mods::default()),
            setup,
            session,
        );
        config.focus = Some(Focus::Row(first));
        (config, first)
    }

    /// The value the box of the number of the line `index` of `config` shows.
    fn number_value(config: &Config, index: usize) -> f64 {
        match &config.rows[index].control {
            Control::Number(field, _) => field.value(),
            other => panic!("a number: {other:?}"),
        }
    }

    /// The value the field of the slider of the line `index` of `config` shows.
    fn slider_field_value(config: &Config, index: usize) -> f64 {
        match &config.rows[index].control {
            Control::SliderField(pair, _) => pair.field.value(),
            other => panic!("a slider and its field: {other:?}"),
        }
    }

    /// The first line of the engine whose declaration `pick` takes, with its key.
    fn engine_line(
        config: &Config,
        session: &Session,
        pick: &dyn Fn(&settings_origin::Declared, SettingKey) -> bool,
    ) -> Option<(usize, SettingKey)> {
        config
            .rows
            .iter()
            .enumerate()
            .find_map(|(index, row)| match row.source {
                Source::Engine(key)
                    if session
                        .settings
                        .declared(key)
                        .is_some_and(|declared| pick(declared, key)) =>
                {
                    Some((index, key))
                }
                _ => None,
            })
    }

    /// Each line of the engine says which level gives its value: the default, the project's file,
    /// the trial; the mark is laid after the title.
    #[test]
    fn each_line_names_the_source_that_gives_its_value() {
        // The fault: a source invisible, the line only « modified » or not.
        let (_host, mut session, mut on) = opened();
        let text = crate::test_kit::loaded();
        let look = crate::test_kit::look(1.0);
        let setup = (&text, &look);
        let trial = t3dd_settings::commands::FileSettings::LIST_PAGE_SIZE_NAME;
        assert_eq!(session.settings.set(trial, "77"), Ok(()));
        crate::test_kit::settle(&mut session, &mut on.link);
        let mut config = window(&session, setup, PageId::Project);
        let level = |config: &Config, name: &str| {
            config.rows[row_named(config, name)]
                .said
                .level()
                .map(|(words, ink)| (words.to_owned(), ink))
        };
        assert_eq!(
            level(&config, trial),
            Some((String::from("Essai"), settings_origin::Ink::Accent))
        );
        assert_eq!(
            level(&config, crate::test_kit::PROJECT_VALUE.0),
            Some((String::from("Projet"), settings_origin::Ink::Text))
        );
        assert_eq!(
            level(
                &config,
                t3dd_settings::RegistrySettings::MAX_TEXT_BYTES_NAME
            ),
            Some((String::from("Défaut"), settings_origin::Ink::Muted))
        );
        let (_, line) = seen_line(&mut config, PageId::Project, trial, setup);
        assert!(line.level.w > 0, "the mark is laid");
        assert!(line.level.x >= line.name.right(), "after the title");
        // Taken back: the line says the default gives its value again.
        assert_eq!(session.settings.reset(trial), Ok(()));
        crate::test_kit::settle(&mut session, &mut on.link);
        assert!(config.follow(&session));
        assert_eq!(
            level(&config, trial),
            Some((String::from("Défaut"), settings_origin::Ink::Muted))
        );
    }

    /// The sentence of a line is written under its title, always, and its technical name in small
    /// under it when the title is not that name.
    #[test]
    fn each_line_shows_its_description_under_its_name() {
        // The fault: a help hidden in a bubble, a title the technical name only.
        let (_host, session, _on) = opened();
        let text = crate::test_kit::text(1.0);
        let look = crate::test_kit::look(1.0);
        let setup = (&text, &look);
        let mut config = window(&session, setup, PageId::General);
        let titled = EditorSettings::MOST_BOXES_NAME;
        let (index, line) = seen_line(&mut config, PageId::General, titled, setup);
        let said = &config.rows[index].said;
        assert_eq!(said.title(), "Most boxes");
        assert_eq!(said.technical(), titled);
        assert!(!said.help().is_empty(), "its sentence");
        assert!(
            line.help.h > 0 && line.help.y >= line.name.bottom(),
            "{:?} under {:?}",
            line.help,
            line.name
        );
        assert!(
            line.technical.h > 0 && line.technical.y >= line.help.bottom(),
            "{:?} under {:?}",
            line.technical,
            line.help
        );
        // A setting whose declaration has no title yet: its name, once.
        let bare = t3dd_engine::settings::command::HistorySettings::MAX_STEPS_NAME;
        let said = &config.rows[row_named(&config, bare)].said;
        assert_eq!((said.title(), said.technical()), (bare, ""));
        assert!(!said.help().is_empty(), "its sentence");
    }

    /// Each line of the engine has the component of its kind: a switch, a list, a field of a
    /// number with its unit, a slider between two bounds with its unit and a readout as wide as
    /// its widest value, a field of text.
    #[test]
    fn each_control_is_a_form_component_of_its_kind() {
        // The fault: a field drawn by hand, or the wrong control for the type.
        let (_host, session, _on) = opened();
        let text = crate::test_kit::loaded();
        let look = crate::test_kit::look(1.0);
        let setup = (&text, &look);
        let mut config = window(&session, setup, PageId::General);
        let settings = &session.settings;
        for row in &config.rows {
            let Source::Engine(key) = row.source else {
                continue;
            };
            let bounded = settings
                .range(key)
                .is_some_and(|(min, max)| min.is_finite() && max.is_finite());
            let fits = match (settings.kind(key), &row.control) {
                (Some(LineKind::Bool), Control::Toggle(..))
                | (Some(LineKind::Choice), Control::Choice(..))
                | (Some(LineKind::Whole { .. }), Control::Number(..) | Control::SliderField(..))
                | (Some(LineKind::Text | LineKind::WideWhole { .. }), Control::Text(_))
                | (Some(LineKind::MaybeChoice), Control::Choice(..))
                | (Some(LineKind::Shaped), Control::Shaped(_)) => true,
                (Some(LineKind::Decimal), Control::SliderField(..)) => bounded,
                (Some(LineKind::Decimal), Control::Number(..)) => !bounded,
                _ => false,
            };
            assert!(fits, "{}: {:?}", row.name, settings.kind(key));
        }
        // A number in bytes: its unit, in the words of the language, written by its field.
        let bytes = &config.rows[row_named(
            &config,
            t3dd_settings::RegistrySettings::MAX_TEXT_BYTES_NAME,
        )]
        .control;
        assert!(
            matches!(bytes, Control::Number(_, spec) if spec.unit == "octets"),
            "{bytes:?}"
        );
        // A decimal in radians between two bounds: a slider and the field of its number, with its
        // unit and the decimals of a number of the engine.
        let turn = EditorSettings::KEY_TURN_NAME;
        let index = row_named(&config, turn);
        let Control::SliderField(_, spec) = &config.rows[index].control else {
            panic!(
                "{turn} is a slider and its field: {:?}",
                config.rows[index].control
            );
        };
        assert_eq!((spec.unit, spec.decimals), ("rad", usual().decimals));
        // Its field holds its widest value and its unit, measured with the line.
        let _ = seen_line(&mut config, PageId::General, turn, setup);
        let row = &config.rows[index];
        let Control::SliderField(_, spec) = &row.control else {
            return;
        };
        let widest = text.width(look.value_style, &written(spec.max, spec, &look));
        assert!(measured_field(row, &look) >= widest + text.width(look.value_style, " rad"));
        // A whole number shown as a slider writes no decimal.
        let Control::SliderField(_, whole) = engine_pair((0.0, 16.0), true, ("", usual())) else {
            panic!("a slider and its field");
        };
        assert_eq!(whole.decimals, 0);
        // A slider of a line of example keeps its readout, of the look's width.
        assert!(config.rows.iter().any(|row| matches!(
            (row.source, &row.control),
            (Source::Sample(_), Control::Slider(..))
        )));
    }

    /// A note of the window that has nothing to say yet (a value masked whose masking value is not
    /// read) leaves the note of the state of the value said; a note of the window that says
    /// something comes first. Fault caught: a reload awaited hidden by an empty note.
    #[test]
    fn a_note_of_the_window_that_says_nothing_leaves_the_note_of_the_state() {
        let masked = LineNote::Masked {
            written: Level::Project,
            words: Box::from("8"),
            kept: false,
            by: Box::from("user"),
            value: Box::default(),
        };
        let state = StateNote::Waiting {
            running: Box::from("4"),
            waiting: Box::from("8"),
            reload: settings_origin::Reload::Host,
            module: Box::from(crate::session::MODULE.0),
            reloadable: false,
        };
        let said = line_note(Some(&masked), Some(&state), Language::English);
        let Some(((words, ..), _)) = said else {
            panic!("the state is said");
        };
        assert!(words.contains("4 now"), "{words}");
        let refused = LineNote::Refused(Box::from("no"));
        let said = line_note(Some(&refused), Some(&state), Language::English);
        assert!(said.is_some_and(|((words, ..), _)| !words.contains("4 now")));
    }

    /// The menu of a line of the engine copies its technical name, for a terminal (§3.5). Fault
    /// caught: a name a person must type again.
    #[test]
    fn the_menu_of_a_line_copies_its_technical_name() {
        let (_host, session, _on) = opened();
        let text = crate::test_kit::loaded();
        let look = crate::test_kit::look(1.0);
        let setup = (&text, &look);
        let mut config = window(&session, setup, PageId::Project);
        let name = t3dd_settings::RegistrySettings::MAX_TEXT_BYTES_NAME;
        let (_, line) = seen_line(&mut config, PageId::Project, name, setup);
        let mods = Mods::default();
        let _ = config.event(
            Event::Secondary(Rect::middle(line.help), mods),
            setup,
            &session,
        );
        assert!(config.surface(setup).is_some(), "its menu opens");
        let _ = config.event(Event::Key(Key::Down, mods), setup, &session);
        let chosen = config.event(Event::Key(Key::Enter, mods), setup, &session);
        assert_eq!(
            chosen,
            ConfigIntent::Settings(SettingsAsk::CopyName(name.to_owned()))
        );
    }

    /// « Copy the name » plays a command of the editor, `editor.setting.copy_name`, which the
    /// terminal, MCP and UTCP play alike: the name of a setting of the host is given to the editor
    /// to put on the clipboard of the system; a name no setting has is refused. Fault caught: an
    /// action of the window that is no command.
    #[test]
    fn copying_the_name_of_a_setting_is_a_command_of_the_editor() {
        let (mut host, mut session, _on) = opened();
        let name = t3dd_engine::settings::command::HistorySettings::MAX_STEPS_NAME;
        let refused = host.lend(
            "editor.setting.copy_name",
            &SettingNameArgs {
                name: String::from("no.such.setting"),
            },
        );
        assert!(refused.is_none(), "taken, refused at its boundary");
        let _ = host.boundary(&mut session);
        assert_eq!(
            session.editor.copied, None,
            "nothing copied for a name unknown"
        );
        let asked = host.lend(
            "editor.setting.copy_name",
            &SettingNameArgs {
                name: name.to_owned(),
            },
        );
        assert!(asked.is_none(), "{asked:?}");
        assert!(host.boundary(&mut session) > 0);
        assert_eq!(session.editor.copied.as_deref(), Some(name));
    }

    /// The readout of a slider of example takes the narrower of the room the line keeps for it and
    /// the width of a readout: neither setting gives a room the other cuts. Fault caught: a value
    /// cut once the room is set wider than a readout.
    #[test]
    fn the_readout_of_a_slider_takes_the_narrower_of_its_two_settings() {
        let mut look = crate::test_kit::look(1.0);
        let control = Rect::new(0, 0, 1000, look.control);
        look.setting_controls.slider.1 = look.readout_width + 24;
        assert_eq!(slider_parts(control, &look).1.w, look.readout_width);
        look.setting_controls.slider.1 = look.readout_width - 8;
        assert_eq!(
            slider_parts(control, &look).1.w,
            look.setting_controls.slider.1
        );
    }

    /// A gesture whose release was lost ends when the window loses the pointer and the keys, even
    /// with no field of the line holding the keys: its line is read again. Fault caught: a drag
    /// left open that keeps the line from every reading.
    #[test]
    fn a_drag_ends_when_the_window_loses_its_focus() {
        let (_host, session, _on) = opened();
        let text = crate::test_kit::text(1.0);
        let look = crate::test_kit::look(1.0);
        let setup = (&text, &look);
        let mut config = window(&session, setup, PageId::General);
        let (index, rail, _) = key_turn_slider(&mut config, setup);
        let at = (rail.x as f32 + rail.w as f32 / 3.0, rail.centre().1 as f32);
        let _ = config.event(Event::Down(at, Mods::default()), setup, &session);
        assert!(pointer_gesture(&config.rows[index].control), "dragged");
        // Scrolled away: the line is no longer shown, its release lost.
        config.scroll.offset = config.content;
        config.placed = None;
        // A reading of the session came under the drag: it skipped the line.
        config.skipped = Some(index);
        // What the editor plays when the window of settings alone loses the focus
        // (`WindowEvent::Focused(false)`, then `Running::settings_keys_gone`); a test cannot make
        // that window of the system.
        assert!(config.keys_gone(setup, &session), "a gesture ended");
        assert!(
            !pointer_gesture(&config.rows[index].control),
            "the drag ended"
        );
        // Fault caught: the line skipped left unread until another event of the window.
        assert_eq!(config.skipped, None, "the line read at once");
    }

    /// A line in a gesture of the pointer holds it: the wheel scrolls
    /// nothing; its line gone from the view, its moves and its release still reach it; and the box
    /// of a number held by the pointer, with the keys, ends when the window loses them. Faults
    /// caught: a drag left open once its line leaves the view; a box pressed skipped as if typed.
    #[test]
    fn a_line_in_a_gesture_holds_the_pointer_and_a_pressed_box_ends_with_the_keys() {
        let (_host, session, _on) = opened();
        let text = crate::test_kit::text(1.0);
        let look = crate::test_kit::look(1.0);
        let setup = (&text, &look);
        let mut config = window(&session, setup, PageId::General);
        // A window low enough for its page to scroll, made before the press (a window laid again
        // ends a gesture).
        config.resize(Rect::new(0, 0, 3000, LOW_WINDOW), &text, &look);
        let (index, rail, _) = key_turn_slider(&mut config, setup);
        let at = (rail.x as f32 + rail.w as f32 / 3.0, rail.centre().1 as f32);
        let _ = config.event(Event::Down(at, Mods::default()), setup, &session);
        assert!(pointer_gesture(&config.rows[index].control), "dragged");
        let offset = config.scroll.offset;
        assert!(config.content > config.layout.content.h, "room to scroll");
        let down = if offset > 0 { -40.0 } else { 40.0 };
        let middle = Rect::middle(config.layout.content);
        let _ = config.event(Event::Wheel(middle, down), setup, &session);
        assert_eq!(config.scroll.offset, offset, "no scroll under a drag");
        // Its line gone from the view: the release still ends the drag.
        config.scroll.offset = config.content;
        config.placed = None;
        let below = (at.0, config.layout.content.bottom() as f32 + 50.0);
        let _ = config.event(Event::Move(below, Mods::default()), setup, &session);
        let _ = config.event(Event::Up(below, Mods::default()), setup, &session);
        assert!(
            !pointer_gesture(&config.rows[index].control),
            "the drag ended"
        );
        // A box of a number pressed, the keys its own: it ends when the window loses them.
        let (mut config, first) = pressed_number(&session, setup);
        assert!(pointer_gesture(&config.rows[first].control), "pressed");
        // A reading of the session came under the press: it skipped the line.
        config.skipped = Some(first);
        assert!(config.keys_gone(setup, &session), "a gesture ended");
        // Fault caught: the focus left on the box kept its stale value from every reading.
        assert_eq!(config.skipped, None, "the box read, its focus kept");
        assert!(
            !pointer_gesture(&config.rows[first].control),
            "the press ended"
        );
    }

    /// A window is not made again for a schema come while a line is held, and is made again at
    /// its release; made again for its language under a drag, it ends the drag first and keeps the
    /// value dragged, waiting. Faults caught: the drag lost under a window made again.
    #[test]
    fn a_window_made_again_waits_for_a_drag_or_keeps_what_it_dragged() {
        let mut turn = crate::test_kit::host_turn();
        let mut link = turn.link();
        let settings = crate::engine_settings::EngineSettings::of_host(turn.follows());
        let (_host, mut session) = crate::test_kit::opened_on(settings, 0);
        let text = crate::test_kit::text(1.0);
        let look = crate::test_kit::look(1.0);
        let setup = (&text, &look);
        // A box of a number of example: a line before the schema of the host comes.
        let (mut config, index, field) = first_line(&session, setup, PageId::Physics, &is_number);
        let name = config.rows[index].name.to_string();
        let name = name.as_str();
        let middle = Rect::middle(field);
        let right = (middle.0 + 60.0, middle.1);
        let value = |config: &Config| number_value(config, row_named(config, name));
        let before = value(&config);
        let _ = config.event(Event::Down(middle, Mods::default()), setup, &session);
        let _ = config.event(Event::Move(right, Mods::default()), setup, &session);
        let dragged = value(&config);
        assert_ne!(dragged, before, "dragged");
        // The schema comes under the drag: the window waits for its end.
        session.settings.read_schema_now(&mut link);
        assert!(config.schema_moved(&session));
        assert!(config.holding());
        assert!(
            !config.remade_for_schema(&session),
            "not made again under a drag"
        );
        let _ = config.event(Event::Up(right, Mods::default()), setup, &session);
        assert!(
            config.remade_for_schema(&session),
            "made again at its release"
        );
        // A rail dragged (it takes no keys), then the window made again for its language: the
        // drag ends, its value kept, waiting for Apply.
        let is_slider = |row: &Row| row.settable() && matches!(row.control, Control::Slider(..));
        let (index, control) = shown_line(&mut config, PageId::Appearance, &is_slider, setup);
        let name = config.rows[index].name.to_string();
        let name = name.as_str();
        let (rail, _) = slider_parts(control, &look);
        let y = rail.centre().1 as f32;
        let ends = [(rail.x as f32 + 1.0, y), (rail.right() as f32 - 1.0, y)];
        let shown = |config: &Config| match &config.rows[row_named(config, name)].control {
            Control::Slider(_, _, value, _) => *value,
            other => panic!("a slider: {other:?}"),
        };
        let before = shown(&config);
        let from = if before > 0.0 { ends[1] } else { ends[0] };
        let to = if before > 0.0 { ends[0] } else { ends[1] };
        let _ = config.event(Event::Down(from, Mods::default()), setup, &session);
        let _ = config.event(Event::Move(to, Mods::default()), setup, &session);
        let dragged = shown(&config);
        assert_ne!(dragged, before, "dragged");
        assert_eq!(config.focus, None, "a rail takes no keys");
        let bounds = config.room;
        let config = config.in_language(&session, (Language::English, &look, &text), bounds);
        assert!(!config.holding());
        assert_eq!(shown(&config), dragged, "the value dragged kept");
        assert!(
            config.rows[row_named(&config, name)].staged.is_some(),
            "waiting for Apply"
        );
    }

    /// A key pressed while the box of a number is pressed goes nowhere: the box keeps its value
    /// and its focus, nothing waits, the view stays. Fault caught: the key moving the value shown
    /// apart from the value waiting.
    #[test]
    fn a_key_during_the_press_of_a_box_goes_nowhere() {
        let (_host, session, _on) = opened();
        let text = crate::test_kit::text(1.0);
        let look = crate::test_kit::look(1.0);
        let setup = (&text, &look);
        let (mut config, first) = pressed_number(&session, setup);
        let value = |config: &Config| number_value(config, first);
        let (before, offset) = (value(&config), config.scroll.offset);
        let _ = config.event(Event::Key(Key::Up, Mods::NONE), setup, &session);
        assert_eq!(value(&config), before, "the value kept");
        assert_eq!(config.rows[first].staged, None, "nothing waits");
        assert_eq!(config.focus, Some(Focus::Row(first)), "its focus kept");
        assert_eq!(config.scroll.offset, offset);
        assert!(config.holding(), "still pressed");
    }

    /// The height of a window whose page of the general settings scrolls, the line of the turn
    /// of the keys still shown whole.
    const LOW_WINDOW: i64 = 1200;

    /// A rail pressed on a line the foot of the view cuts is dragged to where the pointer goes and
    /// let go there: the line holds the rectangle of its press. Fault caught: an empty rectangle
    /// given to a line not shown whole, the thumb frozen under the drag.
    #[test]
    fn a_rail_cut_by_the_foot_of_the_view_follows_its_drag() {
        let (_host, session, _on) = opened();
        let text = crate::test_kit::text(1.0);
        let look = crate::test_kit::look(1.0);
        let setup = (&text, &look);
        let mut config = window(&session, setup, PageId::General);
        let turn = EditorSettings::KEY_TURN_NAME;
        let (index, line) = seen_line(&mut config, PageId::General, turn, setup);
        // A window low enough to scroll, the view scrolled for its foot to cut the line a third up
        // from its bottom.
        let in_page = line.row.y - config.layout.content.y + config.scroll.offset;
        config.resize(Rect::new(0, 0, 3000, 600), &text, &look);
        let view = config.layout.content;
        let cut = view.bottom() - line.row.h * 2 / 3 - view.y;
        assert!(in_page > cut, "a line far enough down: {in_page} {cut}");
        config.scroll.offset = in_page - cut;
        config.placed = None;
        config.place(&look);
        let Some(row) = config
            .visible
            .iter()
            .find_map(|(item, rect)| (*item == Item::Row(index)).then_some(*rect))
        else {
            panic!("{turn} is seen");
        };
        assert!(row.bottom() > view.bottom(), "cut by the foot");
        assert_eq!(config.control_of(index), None, "not shown whole");
        let control = config.own_control(index, row);
        let (rail, _) =
            SliderField::parts(&look, control, measured_field(&config.rows[index], &look));
        let y = rail.centre().1 as f32;
        assert!(view.contains((rail.x as f32 + 1.0, y)), "the rail is seen");
        let value = |config: &Config| slider_field_value(config, index);
        let before = value(&config);
        let left = (rail.x as f32 + 1.0, y);
        let right = (rail.right() as f32 - 1.0, y);
        let _ = config.event(Event::Down(left, Mods::default()), setup, &session);
        let _ = config.event(Event::Move(right, Mods::default()), setup, &session);
        let dragged = value(&config);
        assert!(
            dragged > before,
            "the thumb follows: {before} then {dragged}"
        );
        // The pointer captured keeps the look of the rail, out of the view as well.
        let away = (rail.x as f32, view.bottom() as f32 + 50.0);
        assert_eq!(config.cursor_at(&look, away), Cursor::hand(false));
        let _ = config.event(Event::Up(right, Mods::default()), setup, &session);
        assert!(!pointer_gesture(&config.rows[index].control), "let go");
        assert_eq!(config.held, None);
    }

    /// The box of the field of a slider pressed is a gesture of the pointer: it captures the
    /// pointer, the wheel scrolls nothing, and it ends when the window loses the keys. Fault
    /// caught: a press left open under a change of application, the view scrolled under it.
    #[test]
    fn the_box_of_a_slider_field_pressed_ends_when_the_keys_go() {
        let (_host, session, _on) = opened();
        let text = crate::test_kit::text(1.0);
        let look = crate::test_kit::look(1.0);
        let setup = (&text, &look);
        let mut config = window(&session, setup, PageId::General);
        // A window low enough for its page to scroll, made before the press (a window laid again
        // ends a gesture).
        config.resize(Rect::new(0, 0, 3000, LOW_WINDOW), &text, &look);
        let (index, _, room) = key_turn_slider(&mut config, setup);
        let _ = config.event(
            Event::Down(Rect::middle(room), Mods::default()),
            setup,
            &session,
        );
        assert!(pointer_gesture(&config.rows[index].control), "pressed");
        assert!(config.held.is_some_and(|held| held.index == index));
        let offset = config.scroll.offset;
        assert!(config.content > config.layout.content.h, "room to scroll");
        let down = if offset > 0 { -40.0 } else { 40.0 };
        let middle = Rect::middle(config.layout.content);
        let _ = config.event(Event::Wheel(middle, down), setup, &session);
        assert_eq!(config.scroll.offset, offset, "no scroll under a press");
        assert!(config.keys_gone(setup, &session), "a gesture ended");
        assert!(
            !pointer_gesture(&config.rows[index].control),
            "the press ended"
        );
        assert_eq!(config.held, None);
    }

    /// The numbers as the editor writes them by default.
    fn usual() -> NumberWays {
        NumberWays::of(&EditorSettings::default())
    }

    /// The step of the rail of a setting of the engine comes from its range: a power of ten times
    /// 1, 2 or 5 near a hundredth of it, and its field writes the decimals it needs. Fault caught:
    /// one step for every range, 0.01 on a range of 0.001 to 0.005 (no value between its ends).
    #[test]
    fn the_step_of_a_rail_follows_its_range() {
        let (tiny, decimals) = rail_step((0.001, 0.005), false, usual());
        assert!((tiny - 0.000_05).abs() < 1e-12, "{tiny}");
        assert_eq!(decimals, 5);
        let ways = usual();
        assert_eq!(rail_step((0.0, 1.0), false, ways), (0.01, 3));
        assert_eq!(rail_step((0.0, 1000.0), false, ways), (10.0, 3));
        assert_eq!(rail_step((0.0, 16.0), true, ways), (1.0, 0));
        assert_eq!(rail_step((0.0, 5000.0), true, ways), (50.0, 0));
        // As the person chose them: a finer slider, a field that shows fewer decimals, and the step
        // of a number without bounds.
        let chosen = NumberWays {
            step: 0.5,
            decimals: 1,
            slider_steps: 1000.0,
        };
        assert_eq!(rail_step((0.0, 1000.0), false, chosen), (1.0, 1));
        assert_eq!(rail_step((0.0, f64::INFINITY), false, chosen), (0.5, 1));
    }

    /// The field of a number without bounds shows what an arrow of it adds. Fault caught: the
    /// decimals chosen alone, a step of a quarter shown with one, or with none.
    #[test]
    fn a_number_shows_every_decimal_of_its_step() {
        let shown = |step: f64, decimals: usize| {
            NumberWays {
                step,
                decimals,
                ..usual()
            }
            .decimals_shown()
        };
        assert_eq!(shown(0.25, 0), 2);
        assert_eq!(shown(0.000_1, 3), 4);
        assert_eq!(shown(0.01, 3), 3);
        assert_eq!(shown(10.0, 0), 0);
    }

    /// A slider of the engine dragged keeps the value of the drag while the host's value moves;
    /// a value waiting for Apply is shown again in its slider and its field.
    #[test]
    fn a_slider_dragged_keeps_its_value_while_the_host_moves_it_and_a_value_waiting_is_shown_again()
    {
        // The faults: the host's value put in the field under a drag; a value waiting for Apply
        // shown back at its least value once the window is made again.
        let (_host, mut session, mut on) = opened();
        let text = crate::test_kit::text(1.0);
        let look = crate::test_kit::look(1.0);
        let setup = (&text, &look);
        let mut config = window(&session, setup, PageId::General);
        let turn = EditorSettings::KEY_TURN_NAME;
        let (index, rail, _) = key_turn_slider(&mut config, setup);
        let at = (rail.x as f32 + rail.w as f32 / 2.0, rail.centre().1 as f32);
        let value = |config: &Config| slider_field_value(config, index);
        // Where the thumb stands before the drag: where the drag ends, brought back.
        let start = value(&config);
        let Control::SliderField(_, spec) = &config.rows[index].control else {
            return;
        };
        let share = (start - spec.min) / (spec.max - spec.min);
        let reach = (rail.w - look.slider_thumb) as f64;
        let back = (
            (rail.x as f64 + look.slider_thumb as f64 / 2.0 + share * reach) as f32,
            rail.centre().1 as f32,
        );
        let _ = config.event(Event::Down(at, Mods::default()), setup, &session);
        let dragged = value(&config);
        assert_ne!(dragged, start, "the drag moved it");
        // Another writer moves it meanwhile: the drag keeps its value.
        assert_eq!(session.settings.set(turn, "0.5"), Ok(()));
        crate::test_kit::settle(&mut session, &mut on.link);
        assert!(config.follow(&session));
        assert_eq!(value(&config), dragged);
        // Brought back and let go where it began: nothing waits, and the host's value is read at
        // once.
        let _ = config.event(Event::Move(back, Mods::default()), setup, &session);
        let _ = config.event(Event::Up(back, Mods::default()), setup, &session);
        assert!(config.rows[index].staged.is_none(), "nothing waits");
        assert_eq!(
            value(&config),
            0.5,
            "the host's value once the gesture ended"
        );
        // A value waiting, shown again in a slider and its field.
        let mut pair = engine_pair((0.0, 1.0), false, ("", usual()));
        show_value(&mut pair, &Value::Number(0.75));
        assert!(matches!(&pair, Control::SliderField(pair, _) if pair.field.value() == 0.75));
        assert_eq!(session.settings.reset(turn), Ok(()));
        crate::test_kit::settle(&mut session, &mut on.link);
    }

    /// The value a slider of the engine writes is the one its field shows: dragged, on its step
    /// counted from zero (0.25 on `editor.key_turn`, whose start is 0.001, never 0.251); typed in
    /// its field, exactly as typed.
    #[test]
    fn a_slider_of_the_engine_writes_the_value_its_field_shows() {
        // The fault: a step counted from the start, 0.251 written under « 0.25 »; no value typed.
        let (_host, session, _on) = opened();
        let text = crate::test_kit::text(1.0);
        let look = crate::test_kit::look(1.0);
        let setup = (&text, &look);
        let mut config = window(&session, setup, PageId::General);
        let turn = EditorSettings::KEY_TURN_NAME;
        let (index, rail, room) = key_turn_slider(&mut config, setup);
        let Control::SliderField(_, spec) = &config.rows[index].control else {
            panic!("{turn} is a slider and its field");
        };
        // The point of the rail where the value is a quarter of a radian, give or take a pixel.
        let share = (0.25 - spec.min) / (spec.max - spec.min);
        let reach = (rail.w - look.slider_thumb) as f64;
        let x = rail.x as f64 + look.slider_thumb as f64 / 2.0 + share * reach;
        let at = (x as f32, rail.centre().1 as f32);
        let mods = Mods::default();
        let _ = config.event(Event::Down(at, mods), setup, &session);
        let _ = config.event(Event::Up(at, mods), setup, &session);
        let Some(Value::Number(dragged)) = config.rows[index].staged.clone() else {
            panic!("a value waits: {:?}", config.rows[index].staged);
        };
        let steps = dragged / usual().step;
        assert!(
            (steps - steps.round()).abs() < 1e-9,
            "{dragged} is on a step counted from zero"
        );
        let Control::SliderField(pair, spec) = &config.rows[index].control else {
            return;
        };
        let shown = written(pair.field.value(), spec, &look);
        let read = shown.replace(look.decimal, ".");
        assert_eq!(
            read.parse::<f64>().ok(),
            Some(dragged),
            "the field shows {shown}"
        );
        // Typed in its field: the value as typed, more precise than the step.
        let _ = click(&mut config, Rect::middle(room), setup, &session);
        let _ = config.event(Event::Key(Key::End, mods), setup, &session);
        for _ in 0..16 {
            let _ = config.event(Event::Key(Key::Backspace, mods), setup, &session);
        }
        let typed = format!("0{}1234", look.decimal);
        let _ = config.event(Event::Text(&typed), setup, &session);
        let _ = config.event(Event::Key(Key::Enter, mods), setup, &session);
        assert_eq!(config.rows[index].staged, Some(Value::Number(0.1234)));
    }

    /// The bubble of the mark of a line lists every position that gives a value, from the
    /// strongest, the masked ones said, where each was posed, and what would come back.
    #[test]
    fn the_origin_lists_every_source_and_what_would_come_back() {
        // The fault: a provenance in part, the winning level alone.
        let (_host, mut session, mut on) = opened();
        let text = crate::test_kit::loaded();
        let look = crate::test_kit::look(1.0);
        let setup = (&text, &look);
        let name = crate::test_kit::PROJECT_VALUE.0;
        assert_eq!(session.settings.set(name, "12"), Ok(()));
        crate::test_kit::settle(&mut session, &mut on.link);
        let mut config = window(&session, setup, PageId::General);
        let (_, line) = seen_line(&mut config, PageId::General, name, setup);
        let mods = Mods::default();
        let mark = Rect::middle(line.level);
        let hover = (name, mark, "D’où vient sa valeur");
        hovered_asks_origin(&mut config, (&mut session, &mut on), setup, hover);
        // The pointer at rest: the bubble says the provenance once it came, with no move.
        assert_eq!(config.take_asked(), None, "asked once");
        let Some((_, tip)) = config.tip() else {
            panic!("its mark has a bubble");
        };
        let rested = tip.explains.to_owned();
        let again = config.event(Event::Move(mark, mods), setup, &session);
        assert_eq!(again, ConfigIntent::None, "asked once");
        let Some((_, tip)) = config.tip() else {
            panic!("its mark has a bubble");
        };
        assert_eq!(tip.explains, rested, "said before the pointer moved");
        for part in [
            "Essai : 12",
            "Projet : 777",
            "masquée",
            "Défaut : ",
            "Revient : Projet (777)",
        ] {
            assert!(tip.explains.contains(part), "{} says {part}", tip.explains);
        }
        let (trial, project) = (
            tip.explains.find("Essai").unwrap_or(usize::MAX),
            tip.explains.find("Projet").unwrap_or(0),
        );
        assert!(trial < project, "from the strongest: {}", tip.explains);
        assert_eq!(session.settings.reset(name), Ok(()));
        crate::test_kit::settle(&mut session, &mut on.link);
    }

    /// A value that waits for its target to reload shows the value that runs, the one that waits
    /// and what it waits for; a module it waits for has its button that reloads it.
    #[test]
    fn a_value_waiting_for_a_reload_shows_both_values_and_its_target() {
        // The fault: a reload forgotten, the value written shown as if it ran.
        let (_host, mut session, mut on) = opened();
        let text = crate::test_kit::loaded();
        let look = crate::test_kit::look(1.0);
        let setup = (&text, &look);
        let config = window(&session, setup, PageId::General);
        let Some((index, key)) = engine_line(&config, &session, &|declared, key| {
            matches!(declared.effect, Effect::Reload(_))
                && session.settings.settable(key)
                && matches!(session.settings.kind(key), Some(LineKind::Whole { .. }))
                && session.settings.range(key).is_some()
        }) else {
            panic!("a whole number of the engine that waits for a reload");
        };
        let name = config.rows[index].name.to_string();
        let Some((least, most)) = session.settings.range(key) else {
            return;
        };
        let running = session.settings.value(key).cloned();
        let other = if running == Some(SettingValue::Unsigned(least as u64))
            || running == Some(SettingValue::Signed(least as i64))
        {
            most
        } else {
            least
        };
        let other = format!("{other:.0}");
        assert_eq!(session.settings.set(&name, &other), Ok(()));
        crate::test_kit::settle(&mut session, &mut on.link);
        let mut config = window(&session, setup, PageId::General);
        let row = &config.rows[row_named(&config, &name)];
        let Some((words, action, _)) = row.said.note() else {
            panic!(
                "{name} says it waits: {:?}",
                session.settings.state_note(key)
            );
        };
        assert!(words.contains("maintenant"), "{words}");
        assert!(words.contains(&other), "the value that waits: {words}");
        let declared = session
            .settings
            .declared(key)
            .map(|declared| &declared.effect);
        match declared {
            Some(Effect::Reload(settings_origin::Reload::Module)) => {
                assert_eq!(action, "Recharger le module");
            }
            Some(Effect::Reload(settings_origin::Reload::Host)) => {
                assert!(words.contains("prochain lancement"), "{words}");
            }
            _ => assert_eq!(action, ""),
        }
        assert_eq!(session.settings.reset(&name), Ok(()));
        crate::test_kit::settle(&mut session, &mut on.link);
        let _ = config.follow(&session);
        let row = &config.rows[row_named(&config, &name)];
        assert_eq!(row.said.note(), None, "nothing waits once taken back");
    }

    /// A setting the build fixes is greyed, and its bubble says why, as its declaration says it,
    /// and how it changes: the configuration of the build, never a file of the project.
    #[test]
    fn a_build_setting_says_how_it_changes() {
        // The fault: the bubble of before, « only the files of the project set it ».
        let (_host, session, _on) = opened();
        let text = crate::test_kit::loaded();
        let look = crate::test_kit::look(1.0);
        let setup = (&text, &look);
        let mut config = window(&session, setup, PageId::Project);
        let name = t3dd_settings::RegistrySettings::AUTHOR_FILES_NAME;
        let Some(Effect::Build(reason)) = session
            .settings
            .key(name)
            .and_then(|key| session.settings.declared(key))
            .map(|declared| declared.effect.clone())
        else {
            panic!("{name} is fixed by the build");
        };
        let (index, line) = seen_line(&mut config, PageId::Project, name, setup);
        assert!(!config.rows[index].settable(), "its control inactive");
        let _ = config.event(
            Event::Move(Rect::middle(line.name), Mods::default()),
            setup,
            &session,
        );
        let Some((_, tip)) = config.tip() else {
            panic!("a line the build fixes says why");
        };
        assert!(tip.explains.contains("Fixé au build"), "{}", tip.explains);
        assert!(tip.explains.contains(&*reason), "{}", tip.explains);
        assert!(
            tip.explains.contains("project.build_setting.set"),
            "{}",
            tip.explains
        );
        assert!(
            !tip.explains.contains("fichiers du projet"),
            "{}",
            tip.explains
        );
    }

    /// A setting that decides what an agent may do, or where files come from, carries a lock after
    /// its title, whose bubble says what it is; another has none.
    #[test]
    fn an_admin_setting_is_marked() {
        // The fault: a setting of rights taken for another.
        let (_host, session, _on) = opened();
        let text = crate::test_kit::loaded();
        let look = crate::test_kit::look(1.0);
        let setup = (&text, &look);
        let mut config = window(&session, setup, PageId::Project);
        let admin = t3dd_settings::RegistrySettings::MAX_TEXT_BYTES_NAME;
        let (index, line) = seen_line(&mut config, PageId::Project, admin, setup);
        assert_eq!(config.rows[index].said.glyph(), Some(Icon::Padlock));
        assert!(line.glyph.w > 0, "the lock is laid");
        let _ = config.event(
            Event::Move(Rect::middle(line.glyph), Mods::default()),
            setup,
            &session,
        );
        let Some((_, tip)) = config.tip() else {
            panic!("the lock has a bubble");
        };
        assert_eq!(tip.name, "Réglage d’administration");
        assert!(tip.explains.contains("agent"), "{}", tip.explains);
        let plain = &config.rows[row_named(
            &config,
            t3dd_settings::commands::FileSettings::LIST_PAGE_SIZE_NAME,
        )];
        assert_eq!(plain.said.glyph(), None);
    }
}
