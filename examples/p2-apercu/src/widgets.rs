//! The controls of the window, each written once: every field, list, switch, button, menu, tab
//! or line of the interface is one of these, and nothing draws a control by hand.
//!
//! # How to place a control
//!
//! 1. Keep its state where the panel keeps its data, made once off the images (`new`, or
//!    `default`): its value lives in it (`value()`, `color()`, `text()`; `set` puts back a value
//!    from an undo).
//! 2. Give it every event of the window (`Event`), with its rectangle: `event(...)` gives what the
//!    user meant (`Intent`, or the control's own intent), which the panel turns into a command.
//! 3. Draw it at the same rectangle with `draw(...)`. What opens over the content (a list, a menu,
//!    a picker, a tooltip) is never drawn in its window: `surface()` describes it, the host opens
//!    a window of the system without a frame placed by `Surface::place`, gives it its events in its
//!    own pixels (`event_surface`) and has it drawn from (0, 0) (`draw_surface`); the window that
//!    opened it gives its own events to `event_field` (`event_button`, `event_bar`, `event_form`).
//!    Nothing is ever drawn floating in the window that opens it.
//! 4. Take the look from `Look::chart(scale)` (the colors and measures of the chart at a density).
//! 5. Keys and text go to the control that has the focus; the pointer goes to all.
//!
//! ```text
//! let mut field = NumberField::new(1.0);                      // once, in the state of the panel
//! match field.event(event, rect, &NumberSpec::new(0.1, 2), &look, &text) {
//!     Intent::Changed(value) => preview(value),               // as typed, dragged, stepped
//!     Intent::Committed(value) => command("set", value),      // one step of undo
//!     _ => {}
//! }
//! field.draw(&mut canvas, &text, &look, &NumberSpec::new(0.1, 2), rect);
//! ```
//!
//! # The components, one line each
//!
//! | Component | What it is | How it is placed |
//! |---|---|---|
//! | `TextField` | a line of text, a search | `event` → `Edited`, `Submitted`, `Reverted`; `draw` |
//! | `FileNameField` | the name of a file to create: its name above, the field, its extension after | `event` → the field's intents; `draw`; `height` |
//! | `FolderColumns` (with `FolderTree`) | the folders in columns, each the content of the one chosen before it; the path above | `event` → `Chosen`; `draw` |
//! | `NumberField`, `VectorField` | a number dragged or typed; X Y Z | `event` → `Changed`, `Committed` |
//! | `Slider` | a value on a rail | `event` → `Changed`, `Committed` |
//! | `Select` | a list to choose from | `event_field` → `Opened`, `Chosen`; `draw`; its list: `surface`, `event_surface`, `draw_surface` |
//! | `Menu` | the list of a menu, a submenu (`Level`) | `open_under`, `open_beside`; `event_opener`; `surface`, `sub_surface`, `event_surface` → `Chosen`, `ChosenIn` |
//! | `ColorField` | a swatch, its value, its picker | `event_field` → `ColorIntent`; `draw`; its picker, in a window of its own, one open at a time: `window_size`, `event_window`, `draw_window`, `close_window` |
//! | `AssetField` | a file of the project | `event_field` → `AssetIntent`; `draw`; its search and list: `surface`, `event_surface`, `draw_surface` |
//! | `Button`, `ToolButton`, `ButtonState` | a button with words, with a glyph | `ButtonState::event` → `Pressed` |
//! | `Toggle` | on or off | `event` → `Toggled` |
//! | `RadioList` | a question of a window: one answer out of a column of rounds, each with what it does under it | `event` → `Chosen`; `height`, `cursor_at` |
//! | `BrowserBar` | the bar of a collection: the caller's tools, search, order, icons, list, tile size, « ⋯ » where each folds at its rank | `event_bar` → `BarIntent`; its menus: `surface`, `event_surface`, `draw_surface`; `search_tip_at` |
//! | `ModelChoice` (with `Models`) | the model in use, and the list that floats to change it | `event_field` → `ModelIntent`; `draw`; its list: `surface`, `event_surface`, `draw_surface` |
//! | `MenuButton`, `OneMenu` | a button that opens a menu; the one menu of buttons a window keeps open | `event_button` (a click opens it), `event_hover` (the pointer over it opens it) → `Opened`, `Chosen`; its menu: `surface`, `event_surface`, `draw_surface`; `OneMenu::see`, `OneMenu::keep` |
//! | `DialogWords` | what an alert of the system says: its title, its message, its buttons | given to the system's alert |
//! | `Shelves` (with `Catalog`) | things to add by category: a search, the list of categories at its end, sections, lines, greyed lines | `event_listed` → `ShelfIntent` (`None` when nothing seen changed, `Changed` to draw again); `draw_listed`; its list: `surface`, `event_surface`, `draw_surface` |
//! | `Tiles` (with `TileSpec`) | lines with a tile; a grid of tiles | `event` → `TileIntent`; a `TextField` renames |
//! | `TileCard` | the card of a thing chosen among tiles: its picture, its title, a line, its button | drawn only; gives where its button lies |
//! | `KeyCapture` (with `KeyWords`) | a shortcut replaced by the next combination pressed, on a button | `event` → `CaptureIntent`; `draw_with_help`; `shortcut_words` |
//! | `Chip`, `draw_keys` | a filter, the keys of a shortcut | `ButtonState` for the first |
//! | `Form` (with `FormField`) | a form drawn from a schema: a line of property per field | `event_form` → `FormIntent`; `value`; `draw` |
//! | `PropertyLine`, `ResetButton` | a line of property | `PropertyLine::at(look, row)` gives its parts |
//! | `SettingLine` | a line of a window of settings | `SettingLine::at`, then its control and reset |
//! | `AlertLine` | a line of alert with a button that acts on it (a shortcut held: replace it) | under a setting at `SettingLine::alert_row`; `event` → `Pressed`; `draw`; `parts` |
//! | `SectionHead` | the head of a section that folds | `event` → `Opened`, `Closed`, `Toggled` |
//! | `TabStrip`, `NavList` | tabs; the categories of a window, two levels, scrolling | `event` → `TabIntent`; `Chosen`; `event_pages` → `NavIntent` |
//! | `Table` (with `Cells`) | a table whose heads sort | `event` → `TableIntent` |
//! | `ColumnHead` | the titles of columns that sort, over a table or a tree | `event` → the new sort |
//! | `TreeRow` | a row of a tree, a button at its end if asked | `event` (`event_with` for the button) → `RowIntent`; renamed by a `NameEdit` at `rename_rect` |
//! | `NameEdit` | a name typed over where it is read: all selected, kept by Enter or a press elsewhere, left by Escape | `open`; `event` → `NameIntent`; `field` drawn by the row |
//! | `ScrolledTree` (with `Branches`) | a tree that scrolls, only its rows in view read; a row greyed, a button at the end of a row; flat under a head of columns, a list | `in_view` (the rows to read); `event` → `TreeIntent`; `draw`, `draw_columns`; `cursor_at` |
//! | `Crumbs` | a trail of folders | `event` → `Chosen` (the last too: shown whole again) |
//! | `Toolbar` (with `Tool`, `ToolList`) | a bar of tools in its frame: tools (on in the accent, with modes), lists, rules | `event` → `ToolIntent`; `tip` names the item under the pointer; its lists: `surface`, `event_surface`, `draw_surface` |
//! | `ScrollBar`, `Sash` | scrolling; the handle between panels | `event` → `Changed`, `Committed` |
//! | `RailDrag` | the icon of a rail carried by the pointer, and where it lands | `draw_slot`, `draw_empty`, `draw_zone`, `draw_ghost`, `draw_carried` |
//! | `Tooltip` (with `Tip`, `Placement`) | the bubble of help: one sentence and its shortcut, after a delay, in a window of its own | `follow` the control under the pointer and the clock; `event` puts it away; `say`; `surface`, `draw_surface`; `due` |
//! | `WindowHead` | the head of every window of the editor: the main one's, or the band under the system's bar of title | `MAIN`, `WINDOW`, `DIALOG`; `height`; `draw`; `part_at` (content, pulled, button, edge); `event` → a button |
//! | `AppMark` | the mark of the program, provisional | `draw` at a side |
//! | `AboutCard` | what the program is: the mark, the name, the version, the rights, the button to the licences | `draw`; `button` |
//! | `draw_unsaved_mark` | the mark of a file not saved | drawn only |
//! | `EmptyState`, `draw_task` | waiting and empty | drawn only |
//! | `draw_status_task`, `status_task_width` | the face of a task under way in the status bar | drawn only |
//! | `StatusFlyout` (with `StatusLine`) | the flyout a face of the status bar opens: tasks, activity | `event_face` → `Opened`, `Closed`; `surface`, `event_surface` → `Chosen`, `Closed`; `draw_surface` |
//! | `draw_readout`, `draw_help`, `draw_block` | words of a line | drawn only |
//! | `draw_field_name` | the name over a field of a form | drawn only |
//! | `draw_legend`, `legend_height` | the legend of a page, wrapped on its lines | drawn only |
//! | `draw_about`, `about_height` | the sentence of a section, wrapped on its lines | drawn only |
//! | `draw_page_title`, `page_title_height`, `draw_value` | the title of a page; a value read only | drawn only |
//! | `Words`, `Glyph`, `Tagged` | a line of words; a glyph; a glyph with its words | drawn only |
//! | `Rule`, `Ground` | a rule; the ground of a window, a bar, a card | drawn only |
//! | `AxisMark` | the mark of the axes over the view, turned with the camera, and the readout of the camera under it | drawn only |
//! | `ModuleLine` | a line of the list of modules: its name, its sentence, what it needs, its switch, its rule | `height`; `draw` |
//!
//! Written once and shared by them: the editing of a line of text (`edit`, inside the one field
//! of text, which the number, the value of a color and a renamed name use bare); the pointer over
//! a part (`pointer`); one answer out of several (`choice`); the frame of a field and the surface
//! of what floats (`paint`); the floating list (`menu`: the context menu, a submenu, the list of
//! a select, the list of a file, the proposals of a field); the filter of a list by the words
//! typed (`found::Found`); the lines in view of a list, a table, a tree, a grid (`scroll::Rows`).
//!
//! Drawing a control already seen allocates nothing; the text a field edits lives in storage
//! reserved when its state is made. No ring of focus (the chart forbids it): a field being edited
//! shows its caret and its selection.

mod about;
mod asset;
mod axis_mark;
mod browser_bar;
mod button;
mod capture;
mod category;
mod chip;
mod choice;
mod color;
mod crumbs;
mod dialog;
mod edit;
mod empty;
mod field;
mod file_name;
mod folders;
mod form;
mod found;
mod log_bar;
mod marks;
mod menu;
mod menu_button;
mod model;
mod module_line;
mod name;
mod number;
mod paint;
mod panel_head;
mod pointer;
mod progress;
mod property;
mod rail_drag;
mod rename;
mod sash;
mod scroll;
mod section;
mod select;
mod setting;
mod slider;
mod status;
mod surface;
mod table;
mod tabs;
mod tick;
mod tile;
mod toolbar;
mod tooltip;
mod tree;
mod vector;
mod window;

pub(crate) use about::{AboutCard, AboutWords};
pub(crate) use asset::{AssetField, AssetIntent, AssetSpec};
pub(crate) use axis_mark::{AxisMark, AxisMarkLook};
pub(crate) use browser_bar::{BarIntent, BarLay, BarPart, BarTool, BarView, BarWords, BrowserBar};
pub(crate) use button::{Button, ButtonKind, ButtonState, ToolButton, ToolHost};
pub(crate) use capture::{CaptureIntent, KeyCapture, KeyWords};
pub(crate) use category::{Catalog, ShelfIntent, Shelves};
pub(crate) use chip::{Chip, draw_keys};
pub(crate) use choice::{Answer, RadioList, Round};
pub(crate) use color::{ColorField, ColorIntent};
pub(crate) use crumbs::Crumbs;
pub(crate) use dialog::DialogWords;
pub(crate) use empty::EmptyState;
pub(crate) use field::{FieldFace, FieldKind, TextField};
pub(crate) use file_name::FileNameField;
pub(crate) use folders::{FolderColumns, FolderTree};
pub(crate) use form::{Form, FormField, FormKind, FormValue};
pub(crate) use log_bar::{FACETS, Facet, LogBar, LogIntent, LogWords, bit};
pub(crate) use marks::{
    Glyph, Ground, Rule, Tagged, Words, draw_page_title, draw_value, page_title_height,
};
pub(crate) use menu::{Level, Menu, MenuEntry, MenuItem};
pub(crate) use menu_button::{MenuButton, OneMenu};
pub(crate) use model::{ModelChoice, ModelIntent, Models};
pub(crate) use module_line::{ModuleLine, ModuleWords};
pub(crate) use name::draw_unsaved_mark;
pub(crate) use number::{NumberField, NumberSpec};
pub(crate) use paint::floating;
pub(crate) use panel_head::PanelHead;
pub(crate) use progress::{draw_status_task, draw_task, status_task_width};
pub(crate) use property::{
    AlertLine, ChooserColumns, PropertyLine, ResetButton, about_height, draw_about, draw_block,
    draw_field_name, draw_legend, draw_readout, legend_height,
};
pub(crate) use rail_drag::RailDrag;
pub(crate) use rename::{NameEdit, NameIntent};
pub(crate) use sash::{Sash, SashAxis, SashSpec};
pub(crate) use scroll::{ScrollBar, ScrollShown};
pub(crate) use section::{FoldShown, SectionHead, SectionSpec};
pub(crate) use select::Select;
pub(crate) use setting::SettingLine;
pub(crate) use slider::{Slider, SliderSpec};
pub(crate) use status::{StatusFlyout, StatusLine};
pub(crate) use surface::Surface;
pub(crate) use table::{Cells, Column, ColumnHead, Order, Table, TableIntent};
pub(crate) use tabs::{NavIntent, NavList, NavPage, Tab, TabIntent, TabStrip};
pub(crate) use tick::Toggle;
pub(crate) use tile::{TileCard, TileIntent, TileLay, TileSpec, Tiles};
pub(crate) use toolbar::{Lay, Tool, ToolIntent, ToolItem, ToolList, Toolbar};
pub(crate) use tooltip::{Placement, Tip, Tooltip};
pub(crate) use tree::{Branches, RowIntent, ScrolledTree, TreeIntent, TreeRow, TreeSpec};
pub(crate) use vector::{VectorField, VectorIntent};
pub(crate) use window::{SYSTEM_BUTTONS, WindowButton, WindowHead, WindowPart};

use crate::canvas::{Pixel, rgb};
use crate::text::Style;
use crate::theme;

/// A rectangle of the canvas, in pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Rect {
    /// Its left.
    pub(crate) x: i64,
    /// Its top.
    pub(crate) y: i64,
    /// Its width.
    pub(crate) w: i64,
    /// Its height.
    pub(crate) h: i64,
}

impl Rect {
    /// The rectangle of corner `x`, `y` and of size `w` by `h`.
    pub(crate) const fn new(x: i64, y: i64, w: i64, h: i64) -> Self {
        Self { x, y, w, h }
    }

    /// Whether the point `x`, `y` (in pixels) is inside.
    pub(crate) fn contains(&self, (x, y): (f32, f32)) -> bool {
        x >= self.x as f32
            && x < (self.x + self.w) as f32
            && y >= self.y as f32
            && y < (self.y + self.h) as f32
    }

    /// Its right edge.
    pub(crate) const fn right(&self) -> i64 {
        self.x + self.w
    }

    /// Its bottom edge.
    pub(crate) const fn bottom(&self) -> i64 {
        self.y + self.h
    }

    /// Its middle, on the pixel grid (half its size rounded down): where a press, a move or a
    /// turn of the wheel aimed at it falls.
    pub(crate) fn middle(self) -> (f32, f32) {
        ((self.x + self.w / 2) as f32, (self.y + self.h / 2) as f32)
    }

    /// The square of side `side` at its end, centred down: a button at the end of a field.
    pub(crate) const fn square_at_end(&self, side: i64) -> Self {
        Self::new(
            self.right() - side,
            self.y + (self.h - side) / 2,
            side,
            side,
        )
    }

    /// Moved the least to lie inside `bounds`: its start kept when it is larger than them.
    pub(crate) fn kept_within(self, bounds: Self) -> Self {
        Self {
            x: self
                .x
                .clamp(bounds.x, (bounds.right() - self.w).max(bounds.x)),
            y: self
                .y
                .clamp(bounds.y, (bounds.bottom() - self.h).max(bounds.y)),
            ..self
        }
    }
}

/// The middle of `rect` ([`Rect::middle`]), in the pixels of the window the pointer moves in.
pub(crate) fn middle_of(rect: Rect) -> (f64, f64) {
    let (x, y) = rect.middle();
    (f64::from(x), f64::from(y))
}

/// The keys of modification held, and what a press carries besides its point.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Mods {
    /// Shift: steps ten times larger, a selection that grows.
    pub(crate) shift: bool,
    /// Command on a Mac, Control elsewhere: the shortcuts of a field.
    pub(crate) command: bool,
    /// Option on a Mac, Alt elsewhere.
    pub(crate) alt: bool,
    /// A press that is the second of a double click, as the host counts them by the interval of
    /// the system: a row renames or opens.
    pub(crate) double: bool,
}

impl Mods {
    /// No key held. The keys are added one by one (`Mods::NONE.with_shift(…)`), so that a key
    /// told apart later changes no caller.
    pub(crate) const NONE: Self = Self {
        shift: false,
        command: false,
        alt: false,
        double: false,
    };

    /// The same, the press the second of a double click when `double`.
    pub(crate) const fn with_double(self, double: bool) -> Self {
        Self { double, ..self }
    }

    /// The same, Shift held when `held`.
    pub(crate) const fn with_shift(self, held: bool) -> Self {
        Self {
            shift: held,
            ..self
        }
    }

    /// The same, Command (Control where there is no Command key) held when `held`.
    pub(crate) const fn with_command(self, held: bool) -> Self {
        Self {
            command: held,
            ..self
        }
    }

    /// The same, Option (Alt where there is no Option key) held when `held`.
    pub(crate) const fn with_alt(self, held: bool) -> Self {
        Self { alt: held, ..self }
    }
}

/// A key pressed, as a control reads it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Key {
    /// Validates.
    Enter,
    /// Cancels, closes.
    Escape,
    /// Moves the focus away.
    Tab,
    /// Removes before the caret.
    Backspace,
    /// Removes after the caret.
    Delete,
    /// Left.
    Left,
    /// Right.
    Right,
    /// Up: one step more.
    Up,
    /// Down: one step less.
    Down,
    /// The start.
    Home,
    /// The end.
    End,
    /// A page up: as many rows as the view shows.
    PageUp,
    /// A page down: as many rows as the view shows.
    PageDown,
    /// A space: presses a button, a switch.
    Space,
    /// A letter with Command: select all (`a`), copy (`c`), cut (`x`). Pasting is text given.
    Letter(char),
    /// Rename what is chosen (F2).
    Rename,
}

/// An event, in pixels of the canvas.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Event<'a> {
    /// The main button of the pointer went down at a point.
    Down((f32, f32), Mods),
    /// The pointer moved to a point.
    Move((f32, f32), Mods),
    /// The main button of the pointer went up at a point.
    Up((f32, f32), Mods),
    /// The second button of the pointer (or a press with Control on a Mac) went down at a point:
    /// a context menu.
    Secondary((f32, f32), Mods),
    /// The wheel turned, in pixels down.
    Wheel((f32, f32), f32),
    /// A key went down (to the control that has the focus).
    Key(Key, Mods),
    /// Text was typed or pasted (to the control that has the focus).
    Text(&'a str),
    /// The control lost the focus to something else.
    FocusLost,
    /// Time passes: the milliseconds since an origin of the caller (for the delay of a tooltip).
    Tick(u64),
}

/// What a window says to its controls when the pointer leaves it: the pointer is now nowhere over
/// them. What it lit goes out; what a click opened (a menu, a list, in a window of its own the
/// pointer may be going to) stays open: only a choice, a press elsewhere, Escape or the loss of
/// the focus close it.
pub(crate) const fn pointer_gone(mods: Mods) -> Event<'static> {
    Event::Move(NOWHERE, mods)
}

/// Fixed (geometry): the point of [`pointer_gone`], outside every window.
const NOWHERE: (f32, f32) = (f32::MIN, f32::MIN);

impl Event<'_> {
    /// Whether it is [`pointer_gone`]: a move to no point, which lights nothing out and drags
    /// nothing to.
    pub(crate) fn is_pointer_gone(&self) -> bool {
        matches!(self, Self::Move(point, _) if *point == NOWHERE)
    }

    /// Whether it comes from the pointer (a press, a move, a release, the wheel): what a part of
    /// a control takes; keys and text go only to the part that has the focus.
    pub(crate) fn is_pointer(&self) -> bool {
        matches!(
            self,
            Self::Down(..) | Self::Move(..) | Self::Up(..) | Self::Secondary(..) | Self::Wheel(..)
        )
    }
}

/// What the user meant, for the caller to act on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Intent {
    /// Nothing to do (the state may have changed: a hover, a caret).
    None,
    /// A value changed, as typed, stepped or dragged: the caller shows it; the step of undo stays
    /// open until [`Intent::Committed`] or [`Intent::Cancelled`].
    Changed(f64),
    /// The value is final: one step of undo.
    Committed(f64),
    /// The edit was undone: the value before it, to put back.
    Cancelled(f64),
    /// The text of a field changed (read it from its state).
    Edited,
    /// The text of a field is final.
    Submitted,
    /// The edit of a text was undone, its text put back.
    Reverted,
    /// The selection of a field was copied: put the clip of the field on the clipboard.
    Copy,
    /// The selection of a field was cut: put the clip of the field on the clipboard; the text
    /// changed.
    Cut,
    /// A list opened, or a section unfolded.
    Opened,
    /// A list closed, or a section folded.
    Closed,
    /// A choice of a list, by its index.
    Chosen(usize),
    /// A choice of a submenu: the index of the submenu in its menu, and of the line in it.
    ChosenIn(usize, usize),
    /// A switch or a box turned on or off.
    Toggled(bool),
    /// A button was pressed.
    Pressed,
    /// The place of a view that scrolls, in pixels from its top.
    Scrolled(f64),
}

/// What the pointer should look like over a control.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Cursor {
    /// The arrow.
    Default,
    /// The hand of what can be pressed.
    Pointer,
    /// The bar of text.
    Text,
    /// The double arrow of a value that drags left and right.
    ResizeHorizontal,
    /// The bar between two columns that moves left and right.
    ColumnResize,
    /// The bar between two rows that moves up and down.
    RowResize,
    /// Not allowed.
    NotAllowed,
    /// The open hand of what can be taken and moved (the empty band of the tabs).
    Grab,
}

impl Cursor {
    /// Over a control that is pressed or dragged: the hand, or not allowed when it cannot be
    /// played. The one writing for every such control.
    pub(crate) const fn hand(disabled: bool) -> Self {
        if disabled {
            Self::NotAllowed
        } else {
            Self::Pointer
        }
    }
}

/// The widths of the controls of a line of a setting, in pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SettingControls {
    /// The most a list takes (as wide as its widest choice below).
    pub(crate) most: i64,
    /// A field of text or of a number.
    pub(crate) field: i64,
    /// A slider, and its value after it.
    pub(crate) slider: (i64, i64),
    /// A button of a shortcut.
    pub(crate) shortcut: i64,
    /// The swatch of a colour, alone.
    pub(crate) swatch: i64,
}

/// The look of what floats in a window of the system of its own (a menu, a list, a bubble), whose
/// window lets what is under it show: the surface has the rounded corners of a menu and its own
/// shadow, drawn in a margin around it whose pixels show what lies under.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Floating {
    /// The shadow: its colour (its alpha the darkest it gets), its blur and how far it drops, in
    /// pixels.
    pub(crate) shadow: (Pixel, i64, i64),
}

impl Floating {
    /// The margin around the surface its window holds for the shadow, in pixels: left, top, right,
    /// bottom.
    pub(crate) fn margins(&self) -> (i64, i64, i64, i64) {
        let (_, blur, drop) = self.shadow;
        (blur, (blur - drop).max(0), blur, blur + drop)
    }
}

/// The look of the controls: colors and measures, in pixels at one density. The caller fills it
/// from its settings; [`Look::chart`] gives the values of the chart of the interface.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Look {
    /// The pixels to the point it is made for.
    pub(crate) scale: f64,
    /// The frame of the window, the ground of a floating window.
    pub(crate) chassis: Pixel,
    /// The surface the controls sit on.
    pub(crate) panel: Pixel,
    /// A control: a field, a button at rest, a menu, a tooltip.
    pub(crate) surface: Pixel,
    /// A button under the pointer or held, a tool on.
    pub(crate) elevated: Pixel,
    /// Edges.
    pub(crate) border: Pixel,
    /// Text.
    pub(crate) text: Pixel,
    /// Text that names or helps, a glyph at rest.
    pub(crate) muted: Pixel,
    /// The accent.
    pub(crate) accent: Pixel,
    /// Text on the accent.
    pub(crate) accent_content: Pixel,
    /// The accent under the pointer.
    pub(crate) accent_hover: Pixel,
    /// The button that makes a project under the pointer, and the style of its words.
    pub(crate) project_hover: Pixel,
    pub(crate) project_button_style: Style,
    /// The button that creates (the « + » of the rail): its ground, under the pointer, its glyph.
    pub(crate) create: (Pixel, Pixel, Pixel),
    /// A selection of text, a chosen row.
    pub(crate) accent_soft: Pixel,
    /// The opacity of a control that cannot be played, out of 255.
    pub(crate) disabled_opacity: u8,
    /// The height of a control.
    pub(crate) control: i64,
    /// The height of a button in a row of a list.
    pub(crate) control_inline: i64,
    /// The side of a button of a rail of panels, and of its glyph.
    pub(crate) rail_button: (i64, i64),
    /// Where the icon of a rail carried lands: its dashes and their gaps, and its ground, the
    /// accent at this share of 255.
    pub(crate) rail_slot: (i64, u8),
    /// The share of the ground of an empty place a rail offers, and of the veil over the zone
    /// where the panel carried would open.
    pub(crate) rail_empty_share: u8,
    pub(crate) zone_veil_share: u8,
    /// The share of its glyph the ghost of an icon carried keeps, over the ground of its rail.
    pub(crate) rail_ghost_share: u8,
    /// The space at the start of the head of a panel (before its title) and at its end.
    pub(crate) panel_head_inset: (i64, i64),
    /// A card (a template of a new document): its glyph, the space between two cards and between
    /// its glyph and its name, and the space inside it.
    pub(crate) card: (i64, i64, i64),
    /// The space between two buttons of the head of a panel.
    pub(crate) panel_head_gap: i64,
    /// The rule before the button that closes a panel: its height, and the space at each side.
    pub(crate) panel_head_rule: (i64, i64),
    /// The side of a box to check.
    pub(crate) tick: i64,
    /// The width and the height of a switch.
    pub(crate) toggle: (i64, i64),
    /// The small radius: a field, a box, a row.
    pub(crate) radius_small: i64,
    /// The middle radius: a button, a line of a menu, a tooltip.
    pub(crate) radius_middle: i64,
    /// The large radius: a menu.
    pub(crate) radius_large: i64,
    /// What floats in a window of its own: a menu, a list, a bubble.
    pub(crate) floating: Floating,
    /// An edge.
    pub(crate) edge: i64,
    /// The rule parting two groups of a row: the space on each side of it, its length across
    /// ([`Rule::parting`]).
    pub(crate) parting: (i64, i64),
    /// The space between the edge of a field and its text.
    pub(crate) field_padding: i64,
    /// The space between the edge of a field of text or of a number and its words.
    pub(crate) input_padding: i64,
    /// The space between the edge of a search and its words, its lens before them.
    pub(crate) search_inset: i64,
    /// The edge of a field at rest (being edited, it takes the color of text).
    pub(crate) field_edge: Pixel,
    /// The space between the edge of a button and its text.
    pub(crate) button_padding: i64,
    /// The space between two things in a row.
    pub(crate) gap: i64,
    /// The space inside a menu around its lines, and between them.
    pub(crate) menu_padding: i64,
    /// The space between two lines of a menu.
    pub(crate) menu_gap: i64,
    /// The smallest width of a menu.
    pub(crate) menu_min_width: i64,
    /// The tallest a menu or a list grows (it scrolls beyond).
    pub(crate) menu_most: i64,
    /// The words of the shortcut of a line of a menu, and the space between them and the words of
    /// the line.
    pub(crate) menu_shortcut_style: Style,
    pub(crate) menu_shortcut_gap: i64,
    /// The tallest a flyout of the status bar or a list of models grows (it scrolls beyond).
    pub(crate) flyout_height: i64,
    /// A glyph of a bar of tools.
    pub(crate) glyph_bar: i64,
    /// A glyph of a row, a header, a menu, a chevron of a section.
    pub(crate) glyph_row: i64,
    /// A small glyph: the chevron of a list, a tick of a menu.
    pub(crate) glyph_small: i64,
    /// The band of an axis at the start of a field.
    pub(crate) axis_band: i64,
    /// The slot of the letter of an axis before the field of a value, and the space between it and
    /// the field.
    pub(crate) letter_slot: (i64, i64),
    /// The height of the rail of a slider.
    pub(crate) slider_rail: i64,
    /// The diameter of the thumb of a slider.
    pub(crate) slider_thumb: i64,
    /// The steps a key moves a slider without a step across its whole length.
    pub(crate) slider_keyboard_steps: f64,
    /// The most steps a bounded number of a form shows a slider for; beyond, it is typed only.
    pub(crate) slider_most_steps: f64,
    /// The width of the thumb of a bar of scrolling, its width under the pointer or held (the
    /// room the pointer finds it in), and its smallest length.
    pub(crate) scroll_thumb: (i64, i64, i64),
    /// The space between a bar of scrolling and the edge of its view.
    pub(crate) scroll_inset: i64,
    /// The ink of the thumb of a bar of scrolling: the text, partly clear.
    pub(crate) scroll_ink: Pixel,
    /// The room a list that scrolls keeps at its end, for the bar drawn over it.
    pub(crate) scroll_room: i64,
    /// When the bars of scrolling show: the setting of the computer, given by the host after
    /// [`Look::chart`].
    pub(crate) scroll_shown: ScrollShown,
    /// The milliseconds a bar that shows only while scrolling stays after the last scroll.
    pub(crate) scroll_linger: u64,
    /// Whether a press on the track of a bar beside its thumb moves the view a page toward the
    /// press (`true`), or brings the thumb under the pointer: the setting of the computer, given
    /// by the host after [`Look::chart`].
    pub(crate) track_pages: bool,
    /// The milliseconds within which a second press makes a double click: the setting of the
    /// computer, given by the host after [`Look::chart`].
    pub(crate) double_click: u64,
    /// The milliseconds the pointer rests on a line of a list before its submenu opens, or the
    /// submenu open closes for a plain line.
    pub(crate) submenu_delay: u64,
    /// The milliseconds a menu the pointer opened (or a click) stays once the pointer has left its
    /// button, its list and its submenu: the time to cross from one window to the other.
    pub(crate) menu_grace: u64,
    /// The pixels the pointer moves before a press on a number becomes a drag.
    pub(crate) drag_threshold: f32,
    /// How much Shift multiplies a step, and the steps of a page key on the box of a slider.
    pub(crate) shift_factor: f64,
    /// The decimal sign of the regional format of the computer (a comma in France), shown and read
    /// by a field of a number; given by the host after [`Look::chart`], never taken from the
    /// language of the interface.
    pub(crate) decimal: char,
    /// Whether the language of the interface runs from right to left: the box of a slider then
    /// fills from its right edge, a drag and the sideways arrows read from there.
    pub(crate) right_to_left: bool,
    /// The delay before a tooltip opens, in milliseconds.
    pub(crate) tooltip_delay: u64,
    /// The space between a tooltip and what it explains.
    pub(crate) tooltip_offset: i64,
    /// The space inside a tooltip, across and down.
    pub(crate) tooltip_padding: (i64, i64),
    /// The widest a tooltip grows, its padding and its edges in.
    pub(crate) tooltip_most: i64,
    /// The style of the text of a field (11 points: `--text-tiny`, every field of the web
    /// editor's).
    pub(crate) field_style: Style,
    /// The style of the words of the form of a new document: the names over its fields, its
    /// name, its folders (12 points: `text-xs`, where a field elsewhere writes 11).
    pub(crate) form_style: Style,
    /// The style of the value of a number.
    pub(crate) value_style: Style,
    /// The style of a button.
    pub(crate) button_style: Style,
    /// The style of a line of a menu, a tooltip.
    pub(crate) menu_style: Style,
    /// The style of the title of a section.
    pub(crate) section_style: Style,
    /// The accent written as text: a link.
    pub(crate) accent_ink: Pixel,
    /// A refusal, an error.
    pub(crate) danger: Pixel,
    /// A warning, a document not saved.
    pub(crate) warning: Pixel,
    /// A success.
    pub(crate) success: Pixel,
    /// The colors of the axes x, y and z.
    pub(crate) axes: [Pixel; 3],
    /// The shadow of a bar of tools, its alpha its opacity, and its blur and drop.
    pub(crate) furniture_shadow: (Pixel, i64, i64),
    /// The space at the start of a band of tabs, and between two panels.
    pub(crate) gutter: i64,
    /// The height of the band of the tabs of documents.
    pub(crate) tab_band: i64,
    /// The space around a tab, down and across.
    pub(crate) tab_margin: (i64, i64),
    /// The space inside a tab, across.
    pub(crate) tab_padding: i64,
    /// The side of the button that closes a tab, and the room after it before the padding of
    /// the tab.
    pub(crate) tab_close: (i64, i64),
    /// One step of indent of a tree.
    pub(crate) indent: i64,
    /// The space inside a line of a list across, and around the tile of a line.
    pub(crate) row_padding: i64,
    /// The share of a line of property its name takes, in thousandths, and the most it takes.
    pub(crate) label_share: (i64, i64),
    /// The buttons the end of a line of property keeps room for.
    pub(crate) line_actions: i64,
    /// The columns of a chooser in a panel where a line holds a file: the side of the box of its
    /// glyph, the space between its columns and its tools, how many tools it keeps room for and
    /// the side of the slot of each.
    pub(crate) field_columns: (i64, i64, i64, i64),
    /// The width of the lines of a section under which the fields of a file of the section fold
    /// their tools into one « ⋯ », and under which a plain list gives way of its glyph.
    pub(crate) field_narrow: (i64, i64),
    /// The space between the chevron or the glyph of the name of a line of property and the name.
    pub(crate) label_glyph_gap: i64,
    /// The width of a readout at the end of a line.
    pub(crate) readout_width: i64,
    /// The width of the swatch of a color, and the space inside it.
    pub(crate) swatch: (i64, i64),
    /// The picker of a color: its width, the height of its square, the height of its band of hues.
    pub(crate) picker: (i64, i64, i64),
    /// The height of a bar of progress, and its width in an empty panel.
    pub(crate) progress: (i64, i64),
    /// The width of the bar of a task in the status bar.
    pub(crate) status_progress: i64,
    /// The width of a flyout of the status bar (its height is at most `flyout_height`).
    pub(crate) flyout_width: i64,
    /// The glyph of an empty panel, and its opacity out of 255.
    pub(crate) empty_glyph: (i64, u8),
    /// The widest a sentence of an empty panel runs.
    pub(crate) empty_width: i64,
    /// The pixels the keys move a bar between two panels.
    pub(crate) sash_step: i64,
    /// The milliseconds of one turn of a spinner.
    pub(crate) spinner_period: u64,
    /// The height of the bar of the title of a window, of a header of a panel.
    pub(crate) title_bar: i64,
    /// The room the title of a window other than the main one keeps clear at each end of its bar.
    pub(crate) window_title_room: i64,
    /// The height of the bar of title the system draws over a window other than the main one,
    /// read from the system when the editor opens: none until then, and where it draws none.
    pub(crate) window_bar: i64,
    /// The width of the list of categories of a window, the space inside it, and the space a line
    /// of a list of wide lines keeps before its words (the pages of the settings).
    pub(crate) nav: (i64, i64, i64),
    /// The rule at the end of that list.
    pub(crate) nav_rule: Pixel,
    /// The space above and under a line of a setting.
    pub(crate) setting_padding: i64,
    /// The share of a line of a setting its name takes, in thousandths.
    pub(crate) setting_share: i64,
    /// The widths of the controls of a line of a setting: the most a list takes, a field, a
    /// slider and its value, a button of a shortcut.
    pub(crate) setting_controls: SettingControls,
    /// The style of the name of a setting.
    pub(crate) setting_style: Style,
    /// The words that explain a line of a window, and their style.
    pub(crate) caption: (Pixel, Style),
    /// A round of a list of answers: its drop under the top of the line of its words, the radius
    /// of its dot as a share of its side, its edge at rest.
    pub(crate) round: (i64, f32, Pixel),
    /// The side of a button of a glyph in a line of a window.
    pub(crate) window_button: i64,
    /// How much of the muted ink the glyph of a frame of a picture with none takes, out of 255.
    pub(crate) picture_glyph: u8,
    /// The space between the name of a field of a form of a window and the field under it.
    pub(crate) field_label_gap: i64,
    /// The width of a column of folders, and the least height of their frame.
    pub(crate) folder_columns: (i64, i64),
    /// The diameter of the mark of a value changed from its default.
    pub(crate) modified_mark: i64,
    /// The space at each end of a chip.
    pub(crate) chip_padding: i64,
    /// The space across and down inside a tag.
    pub(crate) tag_padding: (i64, i64),
    /// The space across inside a key of a shortcut, and between two keys.
    pub(crate) key_padding: (i64, i64),
    /// The style of the word of a chip.
    pub(crate) chip_style: Style,
    /// The style of the word of a tag.
    pub(crate) tag_style: Style,
    /// The style of a key of a shortcut.
    pub(crate) key_style: Style,
    /// The style of the keys on the button of a shortcut.
    pub(crate) shortcut_style: Style,
    /// A quiet button under the pointer (its ground at rest the panel's).
    pub(crate) quiet_hover: Pixel,
    /// The danger under the pointer.
    pub(crate) danger_hover: Pixel,
    /// What is written on the danger's color.
    pub(crate) danger_content: Pixel,
    /// The widest the legend of a page runs before it wraps.
    pub(crate) legend_width: i64,
    /// The width of a dialog, and the space inside it.
    pub(crate) dialog_width: i64,
    /// The space inside a dialog.
    pub(crate) dialog_padding: i64,
    /// The side of a swatch of a palette.
    pub(crate) palette_swatch: i64,
    /// The height of a line with a tile (a picture, a title, a sentence).
    pub(crate) tile_row: i64,
    /// The side of the tile of such a line, and of its glyph.
    pub(crate) tile_mark: (i64, i64),
    /// The space between two lines of a list of things under a head.
    pub(crate) row_gap: i64,
    /// The space the ground of a row of a tree keeps clear above and under it.
    pub(crate) row_clear: i64,
    /// The space such a list keeps at its start and at its end, besides the room of its bar.
    pub(crate) list_inset: (i64, i64),
    /// The space under the last line of a section, above the rule of the next.
    pub(crate) section_foot: i64,
    /// The side of a tile of a grid, and its least and greatest.
    pub(crate) tile: (i64, i64, i64),
    /// The side of the glyph of a kind on the picture of a card ([`TileCard`]).
    pub(crate) card_glyph: i64,
    /// How much of the color of its kind the ground of a tile takes, out of 255.
    pub(crate) tile_tint: u8,
    /// How much of the raised surface a flat button of the title bar takes under the pointer, out
    /// of 255.
    pub(crate) ghost_hover: u8,
    /// The band along the edges of a window with no frame of the system that resizes it.
    pub(crate) window_grip: i64,
    /// The pixels a press on smaller or larger changes the side of a tile by.
    pub(crate) tile_step: i64,
    /// The width of the search in the title of a panel, and the least it shrinks to.
    pub(crate) header_search: (i64, i64),
    /// A button of a glyph that also writes its words (a menu of filters in the title of a
    /// panel): the room at its two ends, and between its glyph and its words.
    pub(crate) labelled_tool: (i64, i64),
    /// A list of a bar of tools: the room at its two ends, and between its glyph, its value and
    /// its chevron.
    pub(crate) bar_list: (i64, i64),
    /// The space between the end of the words of the closed box of a list and its chevron.
    pub(crate) list_chevron_gap: i64,
    /// The outline of a place a drag is over, and of a zone of a list (also the rule of insertion).
    pub(crate) drop_edge: (i64, i64),
    /// The milliseconds a drag rests on a folded folder before it opens.
    pub(crate) drop_open_delay: u64,
    /// The width of a list to choose from at the end of a bar (the category of a panel of things
    /// to add).
    pub(crate) category_width: i64,
    /// The mark of the axes over the view, and the readout of the camera under it.
    pub(crate) axis_mark: AxisMarkLook,
}

/// Default (setting): the danger under the pointer, a little lighter.
const DANGER_HOVER: Pixel = crate::canvas::rgb(0xff, 0x8a, 0x78);
/// Default (setting): the shadow of a bar of tools, black at 25 % (the chart's `0 1px 2px`).
const FURNITURE_SHADOW: Pixel = [0, 0, 0, 64];
/// Default (setting): the accent under the pointer, as the chart gives it.
const ACCENT_HOVER: Pixel = rgb(0x2a, 0x58, 0xc2);
/// Default (setting): the opacity of what cannot be played, 40 %.
const DISABLED_OPACITY: u8 = 102;
/// Default (setting): the milliseconds a bar of scrolling that shows only while scrolling stays
/// after the last scroll (the chart does not say it).
const SCROLL_LINGER: u64 = 1000;
/// Default (setting): a press on the track of a bar beside its thumb moves the view a page, as a
/// computer left at its own default does (the host reads the setting of the computer).
const TRACK_PAGES: bool = true;
/// Default (setting): the milliseconds within which a second press makes a double click, half a
/// second, the default of the system where the computer says nothing (the host reads its setting).
const DOUBLE_CLICK: u64 = 500;
/// Default (setting): the milliseconds the pointer rests on a line of a list before its submenu
/// opens, as the web editor waits (short enough to feel at once, long enough that a sweep down the
/// list opens nothing on its way).
const SUBMENU_DELAY: u64 = 100;
/// Default (setting): the milliseconds a menu of a button stays once the pointer has left the
/// button and the menu, as the web editor waits: the pointer crosses from the button to the menu,
/// a window of its own, in a few milliseconds; a menu left behind closes almost at once.
const MENU_GRACE: u64 = 50;
/// Default (setting): the milliseconds of one turn of a spinner.
const SPINNER_PERIOD: u64 = 900;
/// Default (setting): the milliseconds a drag rests on a folded folder before it opens.
const DROP_OPEN_DELAY: u64 = 600;
/// Default (setting): the steps a key moves a slider without a step across its whole length.
const SLIDER_KEYBOARD_STEPS: f64 = 100.0;
/// Default (setting): the most steps a bounded number of a form shows a slider for; beyond, it is
/// typed only.
const SLIDER_MOST_STEPS: f64 = 1000.0;
/// Default (setting): the share of a line of a setting its name takes, in thousandths (40 %).
const SETTING_SHARE: i64 = 400;
/// Default (setting): the side of a box to check, and the height of a switch, in points.
const TICK: f64 = 16.0;
/// Default (setting): the size of a flyout of the status bar, in points: its width, and the
/// tallest it, or a list of models, grows before it scrolls.
const FLYOUT: f64 = 320.0;
/// Default (setting): the opacity of the glyph of an empty panel, 40 %.
const EMPTY_GLYPH_OPACITY: u8 = 102;

impl Look {
    /// The values of the chart (comfortable density, dark theme) at `scale` pixels to the point.
    pub(crate) fn chart(scale: f64) -> Self {
        let px = |points: f64| theme::px(points, scale);
        Self {
            scale,
            chassis: theme::CHASSIS,
            panel: theme::PANEL,
            surface: theme::SURFACE,
            elevated: theme::ELEVATED,
            border: theme::BORDER,
            text: theme::TEXT,
            muted: theme::MUTED,
            accent: theme::ACCENT,
            accent_content: theme::ACCENT_CONTENT,
            accent_hover: ACCENT_HOVER,
            project_hover: theme::PROJECT_HOVER,
            project_button_style: Style::Strong,
            create: (theme::CREATE, theme::CREATE_HOVER, theme::CREATE_CONTENT),
            accent_soft: theme::ACCENT_SOFT,
            disabled_opacity: DISABLED_OPACITY,
            control: px(theme::CONTROL),
            control_inline: px(theme::CONTROL_INLINE),
            rail_button: (px(theme::RAIL_BUTTON), px(theme::RAIL_ICON)),
            rail_slot: (px(theme::RAIL_SLOT.0), theme::RAIL_SLOT.1),
            rail_empty_share: theme::RAIL_EMPTY_SHARE,
            zone_veil_share: theme::ZONE_VEIL_SHARE,
            rail_ghost_share: theme::RAIL_GHOST_SHARE,
            panel_head_inset: (px(theme::PANEL_HEAD_INSET.0), px(theme::PANEL_HEAD_INSET.1)),
            card: (px(theme::CARD.0), px(theme::CARD.1), px(theme::CARD.2)),
            panel_head_gap: px(theme::PANEL_HEAD_GAP),
            panel_head_rule: (px(theme::PANEL_HEAD_RULE.0), px(theme::PANEL_HEAD_RULE.1)),
            tick: px(TICK),
            toggle: (px(theme::TOGGLE_WIDTH), px(TICK)),
            radius_small: px(theme::RADIUS_SMALL),
            radius_middle: px(theme::RADIUS_MIDDLE),
            radius_large: px(theme::RADIUS_LARGE),
            floating: Floating {
                shadow: (
                    theme::FLOATING_SHADOW,
                    px(theme::FLOATING_SHADOW_BLUR),
                    px(theme::FLOATING_SHADOW_DROP),
                ),
            },
            edge: px(theme::EDGE),
            parting: (px(theme::PARTING.0), px(theme::PARTING.1)),
            field_padding: px(theme::FIELD_PADDING),
            input_padding: px(theme::INPUT_PADDING),
            search_inset: px(theme::SEARCH_INSET),
            field_edge: crate::canvas::mix(
                theme::SURFACE,
                theme::FIELD_EDGE.0,
                theme::FIELD_EDGE.1,
            ),
            button_padding: px(theme::BUTTON_PADDING),
            gap: px(theme::GAP),
            menu_padding: px(theme::MENU_PADDING),
            menu_gap: px(theme::MENU_GAP),
            menu_min_width: px(theme::MENU_LEAST),
            menu_most: px(theme::MENU_MOST),
            menu_shortcut_style: Style::Caption,
            menu_shortcut_gap: px(theme::MENU_SHORTCUT_GAP),
            flyout_height: px(FLYOUT),
            glyph_bar: px(theme::ICON_BAR),
            glyph_row: px(theme::ICON_SMALL),
            glyph_small: px(theme::ICON_TINY),
            axis_band: px(theme::AXIS_BAND),
            letter_slot: (px(theme::GAP), px(theme::GAP)),
            slider_rail: px(theme::SLIDER.0),
            slider_thumb: px(theme::SLIDER.1),
            slider_keyboard_steps: SLIDER_KEYBOARD_STEPS,
            slider_most_steps: SLIDER_MOST_STEPS,
            scroll_thumb: (
                px(theme::SCROLL_THUMB.0),
                px(theme::SCROLL_THUMB.1),
                px(theme::SCROLL_THUMB.2),
            ),
            scroll_inset: px(theme::SCROLL_THUMB.3),
            scroll_ink: {
                let mut ink = theme::TEXT;
                ink[3] = theme::SCROLL_THUMB.4;
                ink
            },
            scroll_room: px(theme::SCROLL_ROOM),
            scroll_shown: ScrollShown::Always,
            scroll_linger: SCROLL_LINGER,
            track_pages: TRACK_PAGES,
            double_click: DOUBLE_CLICK,
            submenu_delay: SUBMENU_DELAY,
            menu_grace: MENU_GRACE,
            drag_threshold: (theme::DRAG_SLACK * scale) as f32,
            shift_factor: theme::FAST_STEPS,
            decimal: ',',
            right_to_left: false,
            tooltip_delay: theme::TOOLTIP_DELAY,
            tooltip_offset: px(theme::TOOLTIP.0),
            tooltip_padding: (px(theme::TOOLTIP.1), px(theme::TOOLTIP.2)),
            tooltip_most: px(theme::TOOLTIP.3),
            field_style: Style::Label,
            form_style: Style::Row,
            value_style: Style::Figures,
            button_style: Style::Button,
            menu_style: Style::Label,
            section_style: Style::Section,
            accent_ink: theme::ACCENT_INK,
            danger: theme::DANGER,
            warning: theme::WARNING,
            success: theme::SUCCESS,
            axes: [theme::AXIS_X, theme::AXIS_Y, theme::AXIS_Z],
            furniture_shadow: (
                FURNITURE_SHADOW,
                px(theme::FURNITURE_SHADOW_BLUR),
                px(theme::FURNITURE_SHADOW_DROP),
            ),
            gutter: px(theme::GUTTER),
            tab_band: px(theme::TAB),
            tab_margin: (px(theme::TAB_MARGIN.0), px(theme::TAB_MARGIN.1)),
            tab_padding: px(theme::TAB_PADDING),
            tab_close: (px(theme::TAB_CLOSE.0), px(theme::TAB_CLOSE.1)),
            indent: px(theme::INDENT),
            row_padding: px(theme::ROW_PADDING),
            label_share: ((theme::LABEL_SHARE * 1000.0) as i64, px(theme::LABEL_MAX)),
            line_actions: theme::LINE_ACTIONS,
            field_columns: (
                px(theme::FIELD_GLYPH),
                px(theme::FIELD_GAP),
                theme::FIELD_TOOLS,
                px(theme::FIELD_TOOL),
            ),
            // The preview draws at the normal density.
            field_narrow: (px(theme::FIELD_FOLD_ROW.0), px(theme::FIELD_YIELD_ROW.0)),
            label_glyph_gap: px(theme::LABEL_GLYPH_GAP),
            readout_width: px(theme::READOUT_WIDTH),
            swatch: (px(theme::SWATCH.0), px(theme::SWATCH.1)),
            picker: (
                px(theme::PICKER.0),
                px(theme::PICKER.1),
                px(theme::PICKER.2),
            ),
            progress: (px(theme::PROGRESS.0), px(theme::PROGRESS.1)),
            status_progress: px(theme::STATUS_PROGRESS),
            flyout_width: px(FLYOUT),
            empty_glyph: (px(theme::ICON_EMPTY), EMPTY_GLYPH_OPACITY),
            empty_width: px(theme::EMPTY_WIDTH),
            sash_step: px(theme::SASH_STEP),
            spinner_period: SPINNER_PERIOD,
            title_bar: px(theme::TITLE_BAR),
            window_title_room: px(theme::WINDOW_TITLE_ROOM),
            window_bar: 0,
            nav: (px(theme::NAV.0), px(theme::NAV.1), px(theme::NAV.2)),
            nav_rule: theme::ELEVATED,
            setting_padding: px(theme::SETTING_PADDING),
            setting_share: SETTING_SHARE,
            setting_controls: SettingControls {
                most: px(theme::SETTING_CONTROL_MOST),
                field: px(theme::SETTING_FIELD),
                slider: (px(theme::SETTING_SLIDER.0), px(theme::SETTING_SLIDER.1)),
                shortcut: px(theme::SHORTCUT_BUTTON),
                swatch: px(theme::SETTING_SWATCH),
            },
            setting_style: Style::Button,
            caption: (
                crate::canvas::mix(theme::CHASSIS, theme::TEXT, theme::CAPTION_SHARE),
                Style::Row,
            ),
            round: (
                px(theme::ROUND.0),
                theme::ROUND.1,
                crate::canvas::mix(theme::CHASSIS, theme::TEXT, theme::ROUND.2),
            ),
            window_button: px(theme::WINDOW_BUTTON),
            picture_glyph: theme::PICTURE_GLYPH_SHARE,
            field_label_gap: px(theme::FIELD_LABEL_GAP),
            folder_columns: (px(theme::FOLDER_COLUMNS.0), px(theme::FOLDER_COLUMNS.1)),
            modified_mark: px(theme::MODIFIED_MARK),
            chip_padding: px(theme::CHIP_PADDING),
            tag_padding: (px(theme::TAG_PADDING.0), px(theme::TAG_PADDING.1)),
            key_padding: (px(theme::KEY_PADDING), px(theme::GAP / 2.0)),
            chip_style: Style::Row,
            tag_style: Style::Label,
            key_style: Style::Readout,
            shortcut_style: Style::Shortcut,
            quiet_hover: crate::canvas::mix(theme::PANEL, rgb(0, 0, 0), theme::QUIET_HOVER_SHARE),
            danger_hover: DANGER_HOVER,
            danger_content: theme::DANGER_CONTENT,
            legend_width: px(theme::LEGEND_WIDTH),
            dialog_width: px(theme::DIALOG.0),
            dialog_padding: px(theme::DIALOG.1),
            palette_swatch: px(theme::PALETTE_SWATCH),
            tile_row: px(theme::TILE_ROW),
            tile_mark: (px(theme::TILE_MARK.0), px(theme::TILE_MARK.1)),
            row_gap: px(theme::ROW_GAP),
            row_clear: px(theme::ROW_CLEAR),
            list_inset: (px(theme::LIST_INSET.0), px(theme::LIST_INSET.1)),
            section_foot: px(theme::SECTION_FOOT),
            tile: (px(theme::TILE.0), px(theme::TILE.1), px(theme::TILE.2)),
            card_glyph: px(theme::PREVIEW_GLYPH),
            tile_tint: theme::TILE_SHARE,
            ghost_hover: theme::GHOST_HOVER,
            window_grip: px(theme::WINDOW_GRIP),
            tile_step: px(theme::TILE_STEP),
            header_search: (px(theme::PANEL_SEARCH.0), px(theme::PANEL_SEARCH.1)),
            labelled_tool: (px(theme::LABELLED_TOOL.0), px(theme::LABELLED_TOOL.1)),
            bar_list: (px(theme::BAR_LIST.0), px(theme::BAR_LIST.1)),
            list_chevron_gap: px(theme::LIST_CHEVRON_GAP),
            drop_edge: (px(theme::EDGE), px(theme::DROP_EDGE)),
            drop_open_delay: DROP_OPEN_DELAY,
            category_width: px(theme::CATEGORY_WIDTH),
            axis_mark: AxisMarkLook {
                arm: (theme::AXIS_MARK_ARM * scale) as f32,
                disc: (theme::AXIS_MARK_DISC * scale) as f32,
                dot: (theme::AXIS_MARK_DOT * scale) as f32,
                line: (theme::AXIS_MARK_LINE * scale) as f32,
                dot_opacity: theme::AXIS_MARK_DOT_OPACITY,
                from_end: (
                    px(theme::AXIS_MARK_FROM_END.0),
                    px(theme::AXIS_MARK_FROM_END.1),
                ),
                readout_from_end: (
                    px(theme::CAMERA_READOUT_FROM_END.0),
                    px(theme::CAMERA_READOUT_FROM_END.1),
                ),
                colors: theme::AXIS_COLORS,
                letter: theme::ACCENT_CONTENT,
            },
        }
    }

    /// `color` as a control that cannot be played shows it: faded over the panel.
    pub(crate) fn faded(&self, color: Pixel, disabled: bool) -> Pixel {
        if disabled {
            crate::canvas::mix(self.panel, color, self.disabled_opacity)
        } else {
            color
        }
    }

    /// A position of the pointer, in points from a position in pixels: for rates set in points.
    fn points(&self, pixels: f32) -> f64 {
        f64::from(pixels) / self.scale.max(f64::MIN_POSITIVE)
    }
}

/// A small text written on the stack, for a number shown or read: no allocation.
#[derive(Clone, Copy)]
pub(crate) struct Small {
    /// Its bytes.
    bytes: [u8; SMALL_BYTES],
    /// The bytes used.
    len: usize,
}

/// Fixed (format): the bytes of a [`Small`]: a number of any size, with its sign and decimals.
const SMALL_BYTES: usize = 64;

impl Small {
    /// An empty text.
    pub(crate) const fn new() -> Self {
        Self {
            bytes: [0; SMALL_BYTES],
            len: 0,
        }
    }

    /// `value` written whole (a count, a size): one longer than its room is cut at its end.
    pub(crate) fn of(value: impl std::fmt::Display) -> Self {
        use std::fmt::Write as _;
        let mut small = Self::new();
        // A number never outgrows the room: an error would only cut it.
        let _ = write!(small, "{value}");
        small
    }

    /// The text.
    pub(crate) fn as_str(&self) -> &str {
        std::str::from_utf8(&self.bytes[..self.len]).unwrap_or_default()
    }
}

impl std::fmt::Write for Small {
    fn write_str(&mut self, text: &str) -> std::fmt::Result {
        let end = self.len + text.len();
        let room = self.bytes.get_mut(self.len..end).ok_or(std::fmt::Error)?;
        room.copy_from_slice(text.as_bytes());
        self.len = end;
        Ok(())
    }
}

/// Fixed (format): the most decimals of a number written with its exponent (one too long to be
/// written whole), so that it fits in a [`Small`].
const EXPONENT_DIGITS: usize = 16;

/// Writes `value` with `places` decimals into `out`, its decimal sign `sign`: the one writing of a
/// number shown, whatever holds it (a [`Small`], a `String`). Never a negative zero (`-0,00`
/// reads as a value below zero); a number too long for a [`Small`] is written with its exponent.
/// No allocation but what `out` makes.
pub(crate) fn write_number(
    out: &mut dyn std::fmt::Write,
    value: f64,
    places: usize,
    sign: char,
) -> std::fmt::Result {
    use std::fmt::Write as _;
    let mut written = Small::new();
    if write!(written, "{value:.places$}").is_err() {
        written = Small::new();
        write!(written, "{value:.*e}", places.min(EXPONENT_DIGITS))?;
    }
    let mut digits = written.as_str();
    if let Some(unsigned) = digits.strip_prefix('-')
        && unsigned.bytes().all(|byte| byte == b'0' || byte == b'.')
    {
        digits = unsigned;
    }
    let mut parts = digits.split('.');
    if let Some(whole) = parts.next() {
        out.write_str(whole)?;
    }
    for part in parts {
        out.write_char(sign)?;
        out.write_str(part)?;
    }
    Ok(())
}

/// Reads `text` typed in a field of a number, its decimal sign `sign`: the one reading of a number
/// typed, whatever field holds it. A point is always a decimal sign, the decimal sign of the
/// regional format too; a comma that is not it makes no number (it never parts thousands). A simple
/// expression is worked out (`2*3`, `10/4`, `1+2-3`, brackets, a sign before a term), and
/// `+=`, `-=`, `*=`, `/=` before one act on `current`. `None` for what is no number, a division by
/// zero, or a value out of range. No allocation.
pub(crate) fn read_number(text: &str, sign: char, current: f64) -> Option<f64> {
    use std::fmt::Write as _;
    let mut plain = Small::new();
    // Whether a space came after a figure: a figure after it would part thousands, never read.
    let mut spaced_figure = false;
    for character in text.chars() {
        let character = match character {
            '\u{2212}' => '-',
            decimal if decimal == sign => '.',
            ',' => return None,
            space if space.is_whitespace() => {
                spaced_figure |= plain.as_str().ends_with(|kept: char| kept.is_ascii_digit());
                continue;
            }
            figure if figure.is_ascii_digit() && spaced_figure => return None,
            other if other.is_ascii() => other,
            _ => return None,
        };
        spaced_figure = false;
        plain.write_char(character).ok()?;
    }
    let bytes = plain.as_str().as_bytes();
    let (applied, expression) = match bytes {
        [operator @ (b'+' | b'-' | b'*' | b'/'), b'=', rest @ ..] => (Some(*operator), rest),
        _ => (None, bytes),
    };
    let mut reader = Expression {
        bytes: expression,
        at: 0,
    };
    let value = reader.sum()?;
    if reader.at != expression.len() {
        return None;
    }
    let value = match applied {
        None => value,
        Some(operator) => apply(operator, current, value)?,
    };
    value.is_finite().then_some(value)
}

/// `left` `operator` `right`, `None` for a division by zero.
fn apply(operator: u8, left: f64, right: f64) -> Option<f64> {
    match operator {
        b'+' => Some(left + right),
        b'-' => Some(left - right),
        b'*' => Some(left * right),
        _ => (right != 0.0).then(|| left / right),
    }
}

/// A simple expression read from its start: sums of products of numbers, signs and brackets.
struct Expression<'a> {
    /// Its bytes, ASCII, without spaces.
    bytes: &'a [u8],
    /// Where it is read.
    at: usize,
}

impl Expression<'_> {
    /// The byte at the place read, if any.
    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.at).copied()
    }

    /// Terms added and taken away.
    fn sum(&mut self) -> Option<f64> {
        let mut value = self.product()?;
        while let Some(operator @ (b'+' | b'-')) = self.peek() {
            self.at += 1;
            value = apply(operator, value, self.product()?)?;
        }
        Some(value)
    }

    /// Factors multiplied and divided.
    fn product(&mut self) -> Option<f64> {
        let mut value = self.factor()?;
        while let Some(operator @ (b'*' | b'/')) = self.peek() {
            self.at += 1;
            value = apply(operator, value, self.factor()?)?;
        }
        Some(value)
    }

    /// A number, a term in brackets, or either with a sign before it.
    fn factor(&mut self) -> Option<f64> {
        match self.peek()? {
            b'-' => {
                self.at += 1;
                Some(-self.factor()?)
            }
            b'+' => {
                self.at += 1;
                self.factor()
            }
            b'(' => {
                self.at += 1;
                let value = self.sum()?;
                (self.peek()? == b')').then_some(())?;
                self.at += 1;
                Some(value)
            }
            _ => self.number(),
        }
    }

    /// Digits, a decimal point, and an exponent.
    fn number(&mut self) -> Option<f64> {
        let start = self.at;
        while self
            .peek()
            .is_some_and(|byte| byte.is_ascii_digit() || byte == b'.')
        {
            self.at += 1;
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            let mark = self.at;
            self.at += 1;
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.at += 1;
            }
            if self.peek().is_some_and(|byte| byte.is_ascii_digit()) {
                while self.peek().is_some_and(|byte| byte.is_ascii_digit()) {
                    self.at += 1;
                }
            } else {
                self.at = mark;
            }
        }
        let digits = std::str::from_utf8(self.bytes.get(start..self.at)?).ok()?;
        digits.parse().ok()
    }
}

impl std::fmt::Debug for Small {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.as_str().fmt(formatter)
    }
}

#[cfg(test)]
mod chart_tests;
#[cfg(test)]
mod composed_tests;
#[cfg(test)]
mod surface_tests;
#[cfg(test)]
pub(crate) mod test_kit;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod web_tests;
