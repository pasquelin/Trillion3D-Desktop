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
//! 4. Take the look from `Look::chart(values, system, scale)` (the colors and measures of the chart
//!    at a density, with what the host read of the system).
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
//! | `NumberField`, `VectorField` | a number dragged or typed, its unit at its end (`NumberSpec::unit`); X Y Z | `event` → `Changed`, `Committed` |
//! | `Slider` | a value on a rail, on its steps counted from its start or from `step_base`; its readout | `event` → `Changed`, `Committed`; `draw`; `draw_readout` |
//! | `SliderField` | a slider and the field of its number at its end: dragged or typed exactly, one value, one `NumberSpec` | `event` → `Changed`, `Committed`; `draw`; `parts`; its field as wide as `NumberSpec::width_holding` |
//! | `Select` | a list to choose from | `event_field` → `Opened`, `Chosen`; `draw`; its list: `surface`, `event_surface`, `draw_surface` |
//! | `Menu` | the list of a menu, a submenu (`Level`) | `open_under`, `open_beside`; `event_opener`; `surface`, `sub_surface`, `event_surface` → `Chosen`, `ChosenIn` |
//! | `ListField` (with `ListSpec`), `CheckList` | several values, a line each: added, removed, moved up or down; or picked by their boxes among known ones | `event` → whether its values changed; `values`, `picked`; `height`; `draw` |
//! | `ValueField` (with `ValueSpec`) | the value of a setting no plain field holds: absent by its box « none », a rate, a color of light, a list | `event` → `ValueIntent`; `value`; `is_tall`, `width`, `height`; `draw` |
//! | `ColorField` | a swatch, its value, its picker | `event_field` → `ColorIntent`; `draw`; its picker, in a window of its own, one open at a time: `window_size`, `event_window`, `draw_window`, `close_window` |
//! | `AssetField` | a file of the project | `event_field` → `AssetIntent`; `draw`; its search and list: `surface`, `event_surface`, `draw_surface` |
//! | `Button`, `ToolButton`, `ButtonState` | a button with words, with a glyph | `ButtonState::event` → `Pressed` |
//! | `Toggle` | on or off, acting where it stands | `event` → `Toggled` |
//! | `Checkbox` | a box to check: a value on or off of a form | `event` → `Toggled`; `at_start`; `draw` |
//! | `RadioList` | a question of a window: one answer out of a column of rounds, each with what it does under it | `event` → `Chosen`; `height`, `cursor_at` |
//! | `BrowserBar` | the bar of a collection: the caller's tools, search, order, icons, list, tile size, « ⋯ » where each folds at its rank | `event_bar` → `BarIntent`; its menus: `surface`, `event_surface`, `draw_surface`; `search_tip_at` |
//! | `ModelChoice` (with `Models`) | the model in use, and the list that floats to change it | `event_field` → `ModelIntent`; `draw`; its list: `surface`, `event_surface`, `draw_surface` |
//! | `MenuButton`, `OneMenu` | a button that opens a menu; the one menu of buttons a window keeps open | `event_button` (a click opens it), `event_hover` (the pointer over it opens it) → `Opened`, `Chosen`; its menu: `surface`, `event_surface`, `draw_surface`; `OneMenu::see`, `OneMenu::keep` |
//! | `DialogWords` | what an alert of the system says: its title, its message, its buttons | given to the system's alert |
//! | `Shelves` (with `Catalog`) | things to add by category: a search, the list of categories at its end, sections, lines, greyed lines | `event_listed` → `ShelfIntent` (`None` when nothing seen changed, `Changed` to draw again); `draw_listed`; its list: `surface`, `event_surface`, `draw_surface` |
//! | `Tiles` (with `TileSpec`) | lines with a tile; a grid of tiles | `event` → `TileIntent`; a `TextField` renames |
//! | `TileCard` | the card of a thing chosen among tiles: its picture, its title, a line, its button | drawn only; gives where its button lies |
//! | `KeyCapture` (with `KeyWords`) | a shortcut replaced by the next combination pressed, on a button | `event` → `CaptureIntent`; `draw_with_help`; `shortcut_words` writes a combination, `single_key` reads one typed |
//! | `Chip` | a filter; its ground, its space and its style shared with `Tag` | `ButtonState` |
//! | `Form` (with `FormField`) | a form drawn from a schema: a line of property per field | `event_form` → `FormIntent`; `value`; `draw` |
//! | `PropertyLine`, `ResetButton` | a line of property | `PropertyLine::at(look, row)` gives its parts |
//! | `SettingLine` (with `SettingWords`) | a line of a window of settings: its name, after it a glyph (the lock) and the tag of the level its value comes from, its words that explain, its technical name in small under them, its note (an `ActionLine`) | `lay` once (its parts and its height, kept until the width or the words change), `at` at each place; then its control, its reset and the line of its note; `draw` |
//! | `ActionLine` (with `ActionWords`) | a line that acts on what it says: its words, in their ink, wrapped or cut, and its button (an alert under a setting, the note of a setting) | under a setting at `SettingLine::alert_row` or `SettingLine::note`; `event` → `Pressed`; or, for a host that notes its button itself, `lit` (the pointer over it, greyed or not); `draw`; `button_at` (where its button lies, no word of the line measured); `parts`, `height` (to lay it out) |
//! | `PanelHead` (with `PanelTitle`, `PanelNote`) | the head of a panel: its title (in the accent for the one chosen among its kind, a muted note after it, measured once, the title keeping at least `panel_title_least` of the room), its tools, the rule, the button that closes | `height`; `buttons` (where its tools and its close lie, which its host notes); `draw` with the one under the pointer; `draw_title` for a title alone |
//! | `SectionHead` | the head of a section that folds | `event` → `Opened`, `Closed`, `Toggled` |
//! | `Segmented` (with `Segment`) | one answer out of a few, side by side in a trough, as the web's switch of views: the one chosen on the accent, every segment played, each with its bubble (the layouts of a tab) | `Segment::new` (its words and its bubble, measured once); `width`, `height`, `places`; `event` → `Chosen` (a click on another, the arrows round the run, Home, End); `tip` (the bubble of the one under the pointer, and where it lies); `draw` |
//! | `TabStrip`, `NavList` | tabs; the categories of a window, two levels, scrolling | `event` → `TabIntent`; `Chosen`; `event_pages` → `NavIntent` |
//! | `Table` (with `Cells`) | a table whose heads sort | `event` → `TableIntent` |
//! | `ColumnHead` | the titles of columns that sort, over a table or a tree | `event` → the new sort |
//! | `TreeRow` | a row of a tree, a button at its end if asked | `event` (`event_with` for the button) → `RowIntent`; renamed by a `NameEdit` at `rename_rect` |
//! | `NameEdit` | a name typed over where it is read: all selected, kept by Enter or a press elsewhere, left by Escape | `open`; `event` → `NameIntent`; `field` drawn by the row |
//! | `ScrolledTree` (with `Branches`) | a tree that scrolls, only its rows in view read; a row greyed, a button at the end of a row; flat under a head of columns, a list | `in_view` (the rows to read); `event` → `TreeIntent`; `draw`, `draw_columns`; `cursor_at` |
//! | `Crumbs` | a trail of folders | `event` → `Chosen` (the last too: shown whole again) |
//! | `Toolbar` (with `Tool`, `ToolList`) | a bar of tools in its frame: tools (on in the accent, with modes), lists, rules | `event` → `ToolIntent`; `tip` names the item under the pointer; its lists: `surface`, `event_surface`, `draw_surface` |
//! | `Scroller` (with `revealed`) | the scrolling of a view: its place, its bar, the wheel; what brings a line into the view | `event` → whether the bar took it; `offset`; `by`; `tick`; `draw` |
//! | `Sash` | the handle between panels | `event` → `Changed`, `Committed` |
//! | `PaneSplit` (with `PaneLayout`) | a tab split in one to four panes, a handle in each gutter | `lay` (where each pane lies, the caller draws in it); `event` → `SplitIntent`; `set_layout`, `set_share` (a command, an undo); `focus`; `cursor_at`; `stale`; `draw` (the gutters) |
//! | `ImagePane` | an image received (red, green, blue, alpha), whole in its pane at its proportions; the empty state without one | `show`, `clear`; `prepare` (scaled off the loop); `stale`; `draw` |
//! | `CountCurve` | a count over the whole life of its pane, in a fixed memory: places joined two by two when full, each keeping its first, least, greatest and last value | `push`, `clear`; `stale`; `draw` |
//! | `LiveChart` (with `ChartSpec`, `ChartLay`), `ChartScale` | the last samples of a measure, live: lines or stacked bars over one scale, a limit across, a gap where nothing was measured; the round values of its scale, in words beside it | `push`; `at` (the sample under the pointer), `value`, `graduations`; `draw`; `ChartScale::parts`, `draw` |
//! | `MeasureLine`, `MeasurePill` (with `MeasureState`, `PillParts`), `ChartLegend` | a measure read live and how it stands, told by a glyph and an ink: a line of a panel; a small card over a view with its curve; the names of the series of a chart | `MeasureLine::draw`, `tool`; `MeasurePill::place` (in the view, off the bars), `parts`, `draw`; `ChartLegend::draw` |
//! | `RailDrag` | the icon of a rail carried by the pointer, and where it lands | `draw_slot`, `draw_empty`, `draw_zone`, `draw_ghost`, `draw_carried` |
//! | `Tooltip` (with `Tip`, `Placement`) | the bubble of help: one sentence and its shortcut, after a delay, in a window of its own | `follow` the control under the pointer and the clock; `event` puts it away; `say`; `surface`, `draw_surface`; `due` |
//! | `WindowHead` | the head of every window of the editor: the main one's, or the band under the system's bar of title | `MAIN`, `WINDOW`, `DIALOG`; `height`; `draw`; `part_at` (content, pulled, button); `event` → a button |
//! | `WindowFrame` (with `FrameSpec`, `WindowPlaces`, `WindowStop`) | the frame of every window but the main one: its head, its column, its page, its foot, their margins and their order, its least size, and what the keys do in it | `places`; `least`; `event_head`, `event_foot`; `key` → `WindowKey`; `next` (Tab); `draw`, `draw_keys` |
//! | `AppMark` | the mark of the program, provisional | `draw` at a side |
//! | `AboutCard` | what the program is: the mark, the name, the version, the rights, the button to the licences | `draw`; `button` |
//! | `draw_unsaved_mark` | the mark of a file not saved | drawn only |
//! | `EmptyState`, `draw_task` | waiting and empty | drawn only |
//! | `draw_status_task`, `status_task_width` | the face of a task under way in the status bar | drawn only |
//! | `StatusFlyout` (with `StatusLine`) | the flyout a face of the status bar opens: tasks, activity | `event_face` → `Opened`, `Closed`; `surface`, `event_surface` → `Chosen`, `Closed`; `draw_surface` |
//! | `draw_help`, `draw_block` | words of a line | drawn only |
//! | `draw_field_name` | the name over a field of a form | drawn only |
//! | `draw_legend`, `legend_height` | the legend of a page, wrapped on its lines | drawn only |
//! | `draw_about`, `about_height` | the sentence of a section, wrapped on its lines | drawn only |
//! | `draw_page_title`, `page_title_height`, `draw_value` | the title of a page; a value read only | drawn only |
//! | `Words`, `Glyph`, `Tagged` | a line of words; a glyph; a glyph with its words | drawn only |
//! | `Tag` | short words on a ground that say what a thing is (the level a value comes from), read and never played: no state, no event | `width`, `height`; drawn only |
//! | `Rule`, `Ground` | a rule; the ground of a window, a bar, a card | drawn only |
//! | `AxisMark` | the mark of the axes over the view, turned with the camera, and the readout of the camera under it | drawn only |
//! | `ModuleLine` | a line of the list of modules: its name, its sentence, what it needs, its switch, its rule | `height`; `draw` |
//!
//! Written once and shared by them: the editing of a line of text (`edit`, inside the one field
//! of text, which the number, the value of a color and a renamed name use bare); the pointer over
//! a part (`pointer`); one answer out of several (`choice`); the frame of a field and the surface
//! of what floats (`paint`); the floating list (`menu`: the context menu, a submenu, the list of
//! a select, the list of a file, the list of pictures of a model, the flyout of the status bar);
//! the clipboard of the system (`clipboard`); the walk of Tab between the fields of a window
//! (`tab_walk`); the filter of a list by the words
//! typed (`found::Found`); the lines in view of a list, a table, a tree, a grid (`scroll::Rows`).
//!
//! Drawing a control already seen allocates nothing; the text a field edits lives in storage
//! reserved when its state is made. A field being edited shows its caret and its selection; the part
//! of a window Tab walked to wears a thin edge in the ink of text (`WindowFrame::draw_keys`), which
//! a press of the pointer never shows.

mod about;
mod asset;
mod axis_mark;
mod browser_bar;
mod button;
mod capture;
mod category;
mod chip;
mod choice;
mod clipboard;
mod color;
mod count_curve;
mod crumbs;
mod dialog;
mod edit;
mod empty;
mod entry;
mod field;
mod file_name;
mod folders;
mod form;
mod found;
mod image_pane;
mod list;
mod live_chart;
mod log_bar;
mod marks;
mod measure;
mod menu;
mod menu_button;
mod model;
mod module_line;
mod name;
mod notice;
mod number;
mod paint;
mod panel_head;
mod panes;
mod pointer;
mod progress;
mod property;
mod rail_drag;
mod rename;
mod sash;
mod scroll;
mod section;
mod segmented;
mod select;
mod setting;
mod slider;
mod status;
mod surface;
mod tab_walk;
mod table;
mod tabs;
mod tick;
mod tile;
mod toolbar;
mod tooltip;
mod tree;
mod value;
mod vector;
mod window;
mod window_frame;

pub use about::{AboutCard, AboutWords};
pub use asset::{AssetField, AssetIntent, AssetSpec};
pub use axis_mark::{AxisMark, AxisMarkLook};
pub use browser_bar::{
    BAR_MENUS, BarIntent, BarLay, BarPart, BarTool, BarView, BarWords, BrowserBar,
};
pub use button::{Button, ButtonKind, ButtonState, ToolButton, ToolHost};
pub use capture::{
    CaptureIntent, KeyCapture, KeyWords, capital_letter, shortcut_words, single_key, small_letter,
};
pub use category::{Catalog, ShelfIntent, Shelves};
#[cfg(any(test, all(feature = "test-support", debug_assertions)))]
pub use category::{ShelfPart, WALKS};
pub use chip::{Chip, ChipRow};
pub use choice::{Answer, RadioList, Round};
pub use clipboard::{SystemClipboard, kept_units, use_system_clipboard};
pub use color::{ColorField, ColorIntent, PICKER_BUTTONS, PickerWords, parse_hex};
pub use count_curve::CountCurve;
pub use crumbs::Crumbs;
pub use dialog::DialogWords;
pub use empty::EmptyState;
pub use entry::{EntrySpec, EntryValue};
pub use field::{FieldFace, FieldKind, TextField};
pub use file_name::FileNameField;
pub use folders::{FolderColumns, FolderTree};
pub use form::{Form, FormField, FormIntent, FormKind, FormValue};
pub use found::holds;
pub use image_pane::{ImagePane, ImageRefused};
pub use list::{CheckList, EachPart, ListField, ListSpec};
pub use live_chart::{ChartLay, ChartScale, ChartSpec, ChartWays, GRADUATIONS, LiveChart};
pub use log_bar::{FACETS, Facet, LogBar, LogIntent, LogWords, bit};
pub use marks::{
    Glyph, Ground, Rule, Tag, Tagged, Words, draw_page_title, draw_value, page_title_height,
};
pub use measure::{ChartLegend, MeasureLine, MeasurePill, MeasureState, PillParts};
pub use menu::{Entries, Level, Lines, Menu, MenuEntry, MenuItem, Pictures};
pub use menu_button::{MenuButton, OneMenu};
pub use model::{ModelChoice, ModelIntent, Models};
pub use module_line::{ModuleLine, ModuleWords};
pub use name::draw_unsaved_mark;
pub use notice::Notice;
pub use number::{NumberField, NumberSpec};
pub use paint::{Shadow, floating};
pub use panel_head::{PanelHead, PanelNote, PanelTitle, ToolPlaces};
pub use panes::{MOST_PANES, PaneLayout, PaneSplit, PanesLaid, SplitEdge, SplitIntent};
pub use progress::{draw_status_task, draw_task, status_task_width};
pub use property::{
    ActionLine, ActionWords, ChooserColumns, PropertyLine, ResetButton, about_height, draw_about,
    draw_alert, draw_block, draw_field_name, draw_legend, legend_height,
};
pub use rail_drag::RailDrag;
pub use rename::{NameEdit, NameIntent};
pub use sash::{Sash, SashAxis, SashSpec};
// The bar alone is private: a window that scrolls takes [`Scroller`], which bounds the place, keeps
// the fraction of the wheel and holds the press.
#[cfg(test)]
use scroll::ScrollBar;
pub use scroll::{
    Rows, ScrollShown, Scroller, bounded as scroll_bounded, most as scroll_most, revealed,
};
pub use section::{FoldShown, SectionHead, SectionSpec};
pub use segmented::{Segment, SegmentPlaces, Segmented};
pub use select::Select;
pub use setting::{SettingLine, SettingWords};
pub use slider::{Slider, SliderField, SliderSpec};
pub use status::{StatusFlyout, StatusItem, StatusLine};
pub use surface::Surface;
pub use tab_walk::{TabPlace, tab_target, tab_way};
pub use table::{Cells, Column, ColumnHead, Order, Table, TableIntent};
pub use tabs::{NavIntent, NavList, NavPage, Tab, TabIntent, TabStrip};
pub use tick::{Checkbox, Toggle};
pub use tile::{TileCard, TileIntent, TileLay, TileSpec, Tiles};
pub use toolbar::{Lay, Tool, ToolIntent, ToolItem, ToolList, Toolbar, ToolbarFace};
pub use tooltip::{Placement, Tip, Tooltip};
pub use tree::{Branches, RowIntent, ScrolledTree, TreeIntent, TreeRow, TreeSpec};
pub use value::{FieldValue, ValueField, ValueIntent, ValueSpec};
pub use vector::{VectorField, VectorIntent};
pub use window::{WindowButton, WindowButtonLook, WindowHead, WindowPart};
pub use window_frame::{
    ACTIONS_MOST, ColumnSpec, FOOT_ROLES, FootButton, FootRole, FootSpec, FrameSpec, NoStop,
    PageSpec, StopId, StopRole, WindowFrame, WindowKey, WindowPlaces, WindowStop,
};

use crate::canvas::{Canvas, Pixel, rgb, rgb_word, with_alpha};
use crate::numbers::{AXES, HALVES, PERMILLE_F64, SPAN_ENDS, TWICE, centred_in};
use crate::settings::LookValues;
use crate::text::Style;
use crate::theme;

/// A rectangle of the canvas, in pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rect {
    /// Its left.
    pub x: i64,
    /// Its top.
    pub y: i64,
    /// Its width.
    pub w: i64,
    /// Its height.
    pub h: i64,
}

impl Rect {
    /// The rectangle of corner `x`, `y` and of size `w` by `h`.
    #[inline]
    pub const fn new(x: i64, y: i64, w: i64, h: i64) -> Self {
        Self { x, y, w, h }
    }

    /// Whether the point `x`, `y` (in pixels, as an event of the controls gives it) is inside:
    /// [`Rect::contains_exact`], the point widened without loss.
    #[inline]
    pub fn contains(&self, (x, y): (f32, f32)) -> bool {
        self.contains_exact((f64::from(x), f64::from(y)))
    }

    /// Its right edge, outside it, saturated at the end of the numbers.
    #[inline]
    pub const fn right(&self) -> i64 {
        self.x.saturating_add(self.w)
    }

    /// Its bottom edge, outside it, saturated at the end of the numbers.
    #[inline]
    pub const fn bottom(&self) -> i64 {
        self.y.saturating_add(self.h)
    }

    /// It in the plane of the foundation ([`t3dd_math::Rect`]), in double: the rectangle its
    /// tests of a point and its centre are written on.
    #[inline]
    fn plane(&self) -> t3dd_math::Rect {
        t3dd_math::Rect::of([self.x as f64, self.y as f64, self.w as f64, self.h as f64])
    }

    /// Whether the point `x`, `y` (in pixels, in double, as the window gives the pointer) is
    /// inside, as the plane of the foundation says it ([`t3dd_math::Rect::contains`]); the test
    /// of a point that every rectangle of the controls and of the editor takes. The edges being
    /// whole, the point falls in the same pixels as its floor.
    #[inline]
    pub fn contains_exact(&self, (x, y): (f64, f64)) -> bool {
        self.plane().contains([x, y])
    }

    /// Its centre, exact, in pixels in double, as the plane of the foundation gives it
    /// ([`t3dd_math::Rect::centre`]; [`Rect::middle`] rounds it down to the grid).
    #[inline]
    pub fn centre(&self) -> (f64, f64) {
        let [x, y] = self.plane().centre();
        (x, y)
    }

    /// Whether it holds a pixel and lies wholly in `canvas`.
    #[inline]
    pub fn fits(&self, canvas: &Canvas) -> bool {
        self.w > 0
            && self.h > 0
            && self.x >= 0
            && self.y >= 0
            && self.right() <= i64::from(canvas.width())
            && self.bottom() <= i64::from(canvas.height())
    }

    /// Whether it lies within `outer`.
    #[inline]
    pub const fn within(&self, outer: &Self) -> bool {
        self.x >= outer.x
            && self.y >= outer.y
            && self.right() <= outer.right()
            && self.bottom() <= outer.bottom()
    }

    /// Whether it and `other` share a pixel.
    #[inline]
    pub const fn overlaps(&self, other: &Self) -> bool {
        self.x < other.right()
            && other.x < self.right()
            && self.y < other.bottom()
            && other.y < self.bottom()
    }

    /// It, less `inset` pixels at its left and at its right; its width never below zero.
    #[inline]
    pub fn inset_x(&self, inset: i64) -> Self {
        Self {
            x: self.x + inset,
            w: (self.w - TWICE * inset).max(0),
            ..*self
        }
    }

    /// It, less `inset` pixels at its top and at its bottom; its height never below zero.
    #[inline]
    pub fn inset_y(&self, inset: i64) -> Self {
        Self {
            y: self.y + inset,
            h: (self.h - TWICE * inset).max(0),
            ..*self
        }
    }

    /// It, less `inset` pixels on every side.
    #[inline]
    pub fn inset(&self, inset: i64) -> Self {
        self.inset_x(inset).inset_y(inset)
    }

    /// Its band of `height` pixels from its top, and the rest under it; a height below zero is
    /// an empty rectangle, whose band and rest are empty.
    #[inline]
    pub fn split_top(&self, height: i64) -> (Self, Self) {
        let whole = self.h.max(0);
        let height = height.clamp(0, whole);
        (
            Self::new(self.x, self.y, self.w, height),
            Self::new(self.x, self.y + height, self.w, whole - height),
        )
    }

    /// Its two halves side by side, `gap` apart between them: the first from its left, the second
    /// ending at its right, each half of what the gap leaves (rounded down), never below zero.
    #[inline]
    pub const fn halves_apart(&self, gap: i64) -> [Self; SPAN_ENDS] {
        let half = (self.w - gap) / HALVES;
        let half = if half > 0 { half } else { 0 };
        [
            Self::new(self.x, self.y, half, self.h),
            Self::new(self.right() - half, self.y, half, self.h),
        ]
    }

    /// Its column from `x` across, `w` wide, kept within it: neither its start nor its end past
    /// its edges, and no width below zero. A width below zero is an empty rectangle, ending where
    /// it starts: its column is empty, at its left.
    #[inline]
    pub fn span_x(&self, x: i64, w: i64) -> Self {
        let end = self.right().max(self.x);
        let left = x.clamp(self.x, end);
        let right = x.saturating_add(w).clamp(left, end);
        Self::new(left, self.y, right - left, self.h)
    }

    /// The rest above, and its band of `height` pixels at its bottom: a foot; both empty when
    /// its height is below zero.
    #[inline]
    pub fn split_bottom(&self, height: i64) -> (Self, Self) {
        let whole = self.h.max(0);
        self.split_top(whole - height.clamp(0, whole))
    }

    /// Its middle on the pixel grid, in whole pixels (half its size rounded down): the one
    /// writing of it, which [`Rect::middle`] gives in single precision ([`Rect::centre`] is the
    /// exact one).
    #[inline]
    pub const fn middle_px(&self) -> (i64, i64) {
        (self.x + self.w / HALVES, self.y + self.h / HALVES)
    }

    /// Its middle, on the pixel grid (half its size rounded down): where a press, a move or a
    /// turn of the wheel aimed at it falls.
    #[inline]
    pub fn middle(self) -> (f32, f32) {
        let (x, y) = self.middle_px();
        (x as f32, y as f32)
    }

    /// The left of a thing `w` wide centred across it, on the pixel grid (half the room left
    /// rounded down).
    #[inline]
    pub const fn centred_x(&self, w: i64) -> i64 {
        centred_in(self.x, self.w, w)
    }

    /// The top of a thing `h` high centred down it, on the pixel grid (half the room left rounded
    /// down): the one writing of a centring in a rectangle.
    #[inline]
    pub const fn centred_y(&self, h: i64) -> i64 {
        centred_in(self.y, self.h, h)
    }

    /// The rectangle of `w` by `h` centred in it: a glyph or a button in the middle of its place.
    #[inline]
    pub const fn centred(&self, w: i64, h: i64) -> Self {
        Self::new(self.centred_x(w), self.centred_y(h), w, h)
    }

    /// The square of side `side` at its start, centred down: a swatch at the start of a field.
    #[inline]
    pub const fn square_at_start(&self, side: i64) -> Self {
        Self::new(self.x, self.centred_y(side), side, side)
    }

    /// The square of side `side` at its end, centred down: a button at the end of a field.
    #[inline]
    pub const fn square_at_end(&self, side: i64) -> Self {
        Self::new(self.right() - side, self.centred_y(side), side, side)
    }

    /// The rectangle that bounds it and `other`, saturated at the ends of the numbers.
    #[inline]
    pub fn bounding(&self, other: &Self) -> Self {
        let (x, y) = (self.x.min(other.x), self.y.min(other.y));
        let (right, bottom) = (
            self.right().max(other.right()),
            self.bottom().max(other.bottom()),
        );
        Self::new(x, y, right.saturating_sub(x), bottom.saturating_sub(y))
    }

    /// Its pixels, saturated; none for a rectangle with no width or no height.
    #[inline]
    pub fn pixels(&self) -> u64 {
        self.w
            .max(0)
            .unsigned_abs()
            .saturating_mul(self.h.max(0).unsigned_abs())
    }

    /// Its corner, its width and its height, as the canvas takes a rectangle (it lies below the
    /// controls).
    #[inline]
    pub const fn numbers(&self) -> (i64, i64, i64, i64) {
        (self.x, self.y, self.w, self.h)
    }

    /// The part of it inside `bounds`, if it has one.
    pub fn cut_to(self, bounds: Self) -> Option<Self> {
        let (x, y) = (self.x.max(bounds.x), self.y.max(bounds.y));
        let (right, bottom) = (
            self.right().min(bounds.right()),
            self.bottom().min(bounds.bottom()),
        );
        (right > x && bottom > y).then(|| Self::new(x, y, right - x, bottom - y))
    }

    /// Moved the least to lie inside `bounds`: its start kept when it is larger than them.
    pub fn kept_within(self, bounds: Self) -> Self {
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

/// The keys of modification held, and what a press carries besides its point.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Mods {
    /// Shift: steps ten times larger, a selection that grows.
    pub shift: bool,
    /// Command on a Mac, Control elsewhere: the shortcuts of a field.
    pub command: bool,
    /// Option on a Mac, Alt elsewhere.
    pub alt: bool,
    /// Control, as the system reads it (on a Mac, beside Command): Tab held with it walks
    /// between no fields ([`tab_way`]).
    pub control: bool,
    /// A press that is the second of a double click, as the host counts them by the interval of
    /// the system: a row renames or opens.
    pub double: bool,
}

impl Mods {
    /// No key held. The keys are added one by one (`Mods::NONE.with_shift(…)`), so that a key
    /// told apart later changes no caller.
    pub const NONE: Self = Self {
        shift: false,
        command: false,
        alt: false,
        control: false,
        double: false,
    };

    /// The same, the press the second of a double click when `double`.
    pub const fn with_double(self, double: bool) -> Self {
        Self { double, ..self }
    }

    /// The same, Shift held when `held`.
    pub const fn with_shift(self, held: bool) -> Self {
        Self {
            shift: held,
            ..self
        }
    }

    /// The same, Command (Control where there is no Command key) held when `held`.
    pub const fn with_command(self, held: bool) -> Self {
        Self {
            command: held,
            ..self
        }
    }

    /// The same, Option (Alt where there is no Option key) held when `held`.
    pub const fn with_alt(self, held: bool) -> Self {
        Self { alt: held, ..self }
    }

    /// The same, Control held when `held`.
    pub const fn with_control(self, held: bool) -> Self {
        Self {
            control: held,
            ..self
        }
    }
}

/// A key pressed, as a control reads it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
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
    /// A letter with Command: select all (`a`), copy (`c`), cut (`x`), paste (`v`) in a field
    /// edited; any other control takes it as the key it is.
    Letter(char),
    /// A digit of the keypad, apart from the same digit of the row of the letters.
    Keypad(char),
    /// Rename what is chosen (F2).
    Rename,
}

/// An event, in pixels of the canvas.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event<'a> {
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
    /// Text was typed (to the control that has the focus); a paste comes as its key, Command-V,
    /// which a field edited reads from the clipboard ([`Key::Letter`]).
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
pub const fn pointer_gone(mods: Mods) -> Event<'static> {
    Event::Move(NOWHERE, mods)
}

/// Fixed (geometry): the point of [`pointer_gone`], outside every window.
const NOWHERE: (f32, f32) = (f32::MIN, f32::MIN);

impl Event<'_> {
    /// Whether it is [`pointer_gone`]: a move to no point, which lights nothing out and drags
    /// nothing to.
    pub fn is_pointer_gone(&self) -> bool {
        matches!(self, Self::Move(point, _) if *point == NOWHERE)
    }

    /// Whether it comes from the pointer (a press, a move, a release, the wheel): what a part of
    /// a control takes; keys and text go only to the part that has the focus.
    pub fn is_pointer(&self) -> bool {
        matches!(
            self,
            Self::Down(..) | Self::Move(..) | Self::Up(..) | Self::Secondary(..) | Self::Wheel(..)
        )
    }
}

/// What the user meant, for the caller to act on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Intent {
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
pub enum Cursor {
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
    pub const fn hand(disabled: bool) -> Self {
        if disabled {
            Self::NotAllowed
        } else {
            Self::Pointer
        }
    }
}

/// The widths of the controls of a line of a setting, in pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SettingControls {
    /// The most a list takes (as wide as its widest choice below).
    pub most: i64,
    /// A field of text or of a number.
    pub field: i64,
    /// A slider, and its value after it.
    pub slider: (i64, i64),
    /// A button of a shortcut.
    pub shortcut: i64,
    /// The swatch of a colour, alone.
    pub swatch: i64,
}

/// The look of what floats in a window of the system of its own (a menu, a list, a bubble), whose
/// window lets what is under it show: the surface has the rounded corners of a menu and its own
/// shadow, drawn in a margin around it whose pixels show what lies under.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Floating {
    /// The shadow: its colour (its alpha the darkest it gets), its blur and how far it drops, in
    /// pixels.
    pub shadow: (Pixel, i64, i64),
}

impl Floating {
    /// The margin around the surface its window holds for the shadow, in pixels: left, top, right,
    /// bottom.
    pub fn margins(&self) -> (i64, i64, i64, i64) {
        let (_, blur, drop) = self.shadow;
        (blur, (blur - drop).max(0), blur, blur + drop)
    }
}

/// The look of the controls: colors and measures, in pixels at one density. The caller fills it
/// from its settings; [`Look::chart`] gives the values of the chart of the interface.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    /// The pixels to the point it is made for.
    pub scale: f64,
    /// The frame of the window, the ground of a floating window.
    pub chassis: Pixel,
    /// The surface the controls sit on.
    pub panel: Pixel,
    /// A control: a field, a button at rest, a menu, a tooltip.
    pub surface: Pixel,
    /// A button under the pointer or held, a tool on.
    pub elevated: Pixel,
    /// Edges.
    pub border: Pixel,
    /// Text.
    pub text: Pixel,
    /// Text that names or helps, a glyph at rest.
    pub muted: Pixel,
    /// The accent.
    pub accent: Pixel,
    /// Text on the accent.
    pub accent_content: Pixel,
    /// The accent under the pointer.
    pub accent_hover: Pixel,
    /// The button that makes a project under the pointer.
    pub project_hover: Pixel,
    /// The style of the words of the button that makes a project.
    pub project_button_style: Style,
    /// The button that creates (the « + » of the rail): its ground, under the pointer, its glyph.
    pub create: (Pixel, Pixel, Pixel),
    /// A selection of text, a chosen row.
    pub accent_soft: Pixel,
    /// The opacity of a control that cannot be played, out of 255.
    pub disabled_opacity: u8,
    /// The height of a control.
    pub control: i64,
    /// The height of a button in a row of a list.
    pub control_inline: i64,
    /// The side of a button of a rail of panels, and of its glyph.
    pub rail_button: (i64, i64),
    /// Where the icon of a rail carried lands: its dashes and their gaps, and its ground, the
    /// accent at this share of 255.
    pub rail_slot: (i64, u8),
    /// The share of the ground of an empty place a rail offers, out of 255.
    pub rail_empty_share: u8,
    /// The share of the veil over the zone where the panel carried would open, out of 255.
    pub zone_veil_share: u8,
    /// The share of its glyph the ghost of an icon carried keeps, over the ground of its rail.
    pub rail_ghost_share: u8,
    /// The space at the start of the head of a panel (before its title) and at its end.
    pub panel_head_inset: (i64, i64),
    /// A card (a template of a new document): its glyph, the space between two cards and between
    /// its glyph and its name, and the space inside it.
    pub card: (i64, i64, i64),
    /// The space between two buttons of the head of a panel.
    pub panel_head_gap: i64,
    /// The rule before the button that closes a panel: its height, and the space at each side.
    pub panel_head_rule: (i64, i64),
    /// The side of a box to check.
    pub tick: i64,
    /// The side of the mark of a box to check, at its middle.
    pub tick_mark: i64,
    /// The width and the height of a switch.
    pub toggle: (i64, i64),
    /// The small radius: a field, a box, a row.
    pub radius_small: i64,
    /// The middle radius: a button, a line of a menu, a tooltip.
    pub radius_middle: i64,
    /// The large radius: a menu.
    pub radius_large: i64,
    /// What floats in a window of its own: a menu, a list, a bubble.
    pub floating: Floating,
    /// An edge.
    pub edge: i64,
    /// The rule parting two groups of a row: the space on each side of it, its length across
    /// ([`Rule::parting`]).
    pub parting: (i64, i64),
    /// The space between the edge of a field and its text.
    pub field_padding: i64,
    /// The space between the edge of a field of text or of a number and its words.
    pub input_padding: i64,
    /// The space between the edge of a search and its words, its lens before them.
    pub search_inset: i64,
    /// The edge of a field at rest (being edited, it takes the color of text).
    pub field_edge: Pixel,
    /// The space between the edge of a button and its text.
    pub button_padding: i64,
    /// The space between two things in a row.
    pub gap: i64,
    /// The space inside a menu around its lines, and between them.
    pub menu_padding: i64,
    /// The space between two lines of a menu.
    pub menu_gap: i64,
    /// The smallest width of a menu.
    pub menu_min_width: i64,
    /// The tallest a menu or a list grows (it scrolls beyond).
    pub menu_most: i64,
    /// The words of the shortcut of a line of a menu.
    pub menu_shortcut_style: Style,
    /// The space between the words of the shortcut of a line of a menu and the words of the line.
    pub menu_shortcut_gap: i64,
    /// The share of the width of a list its rule between two groups of lines takes, centred, in
    /// thousandths.
    pub menu_rule_share: i64,
    /// The tallest a flyout of the status bar or a list of models grows (it scrolls beyond).
    pub flyout_height: i64,
    /// A glyph of a bar of tools.
    pub glyph_bar: i64,
    /// A glyph of a row, a header, a menu, a chevron of a section.
    pub glyph_row: i64,
    /// A small glyph: the chevron of a list, a tick of a menu.
    pub glyph_small: i64,
    /// The band of an axis at the start of a field.
    pub axis_band: i64,
    /// The slot of the letter of an axis before the field of a value, and the space between it and
    /// the field.
    pub letter_slot: (i64, i64),
    /// The height of the rail of a slider.
    pub slider_rail: i64,
    /// The diameter of the thumb of a slider.
    pub slider_thumb: i64,
    /// How the charts lay their values along their height.
    pub chart_ways: ChartWays,
    /// The width of the curve of a measure kept in view, in heights of a control.
    pub measure_curve: i64,
    /// The steps a key moves a slider without a step across its whole length.
    pub slider_keyboard_steps: f64,
    /// The most steps a bounded number of a form shows a slider for; beyond, it is typed only.
    pub slider_most_steps: f64,
    /// The width of the thumb of a bar of scrolling, its width under the pointer or held (the
    /// room the pointer finds it in), and its smallest length.
    pub scroll_thumb: (i64, i64, i64),
    /// The space between a bar of scrolling and the edge of its view.
    pub scroll_inset: i64,
    /// The ink of the thumb of a bar of scrolling: the text, partly clear.
    pub scroll_ink: Pixel,
    /// The room a list that scrolls keeps at its end, for the bar drawn over it.
    pub scroll_room: i64,
    /// When the bars of scrolling show: the setting of the computer, given by the host after
    /// [`Look::chart`].
    pub scroll_shown: ScrollShown,
    /// The milliseconds a bar that shows only while scrolling stays after the last scroll.
    pub scroll_linger: u64,
    /// Whether a press on the track of a bar beside its thumb moves the view a page toward the
    /// press (`true`), or brings the thumb under the pointer: the setting of the computer, given
    /// by the host after [`Look::chart`].
    pub track_pages: bool,
    /// The milliseconds within which a second press makes a double click: the setting of the
    /// computer, given by the host after [`Look::chart`].
    pub double_click: u64,
    /// The milliseconds the pointer rests on a line of a list before its submenu opens, or the
    /// submenu open closes for a plain line.
    pub submenu_delay: u64,
    /// The milliseconds a menu the pointer opened (or a click) stays once the pointer has left its
    /// button, its list and its submenu: the time to cross from one window to the other.
    pub menu_grace: u64,
    /// The pixels the pointer moves before a press on a number becomes a drag.
    pub drag_threshold: f32,
    /// How much Shift multiplies a step, and the steps of a page key on the box of a slider.
    pub shift_factor: f64,
    /// The share of its step the field of a number moves by while Option is held.
    pub fine_factor: f64,
    /// The decimal sign of the regional format of the computer (a comma in France), shown and read
    /// by a field of a number; given by the host after [`Look::chart`], never taken from the
    /// language of the interface.
    pub decimal: char,
    /// Whether the language of the interface runs from right to left: the box of a slider then
    /// fills from its right edge, a drag and the sideways arrows read from there.
    pub right_to_left: bool,
    /// Whether the motions of the interface are cut (a person, or the system, asked to reduce
    /// them): every transition of a control reads it, the one point they pass by, and goes at
    /// once while it holds. Off in the chart; the host sets it.
    pub reduce_motion: bool,
    /// The delay before a tooltip opens, in milliseconds.
    pub tooltip_delay: u64,
    /// The space between a tooltip and what it explains.
    pub tooltip_offset: i64,
    /// The space inside a tooltip, across and down.
    pub tooltip_padding: (i64, i64),
    /// The widest a tooltip grows, its padding and its edges in.
    pub tooltip_most: i64,
    /// The style of the text of a field (11 points: `--text-tiny`, every field of the web
    /// editor's).
    pub field_style: Style,
    /// The style of the words of the form of a new document: the names over its fields, its
    /// name, its folders (12 points: `text-xs`, where a field elsewhere writes 11).
    pub form_style: Style,
    /// The style of the value of a number.
    pub value_style: Style,
    /// The style of a button.
    pub button_style: Style,
    /// The style of a line of a menu, a tooltip.
    pub menu_style: Style,
    /// The style of the title of a section.
    pub section_style: Style,
    /// A refusal, an error.
    pub danger: Pixel,
    /// A warning, a document not saved.
    pub warning: Pixel,
    /// The colors of the axes x, y and z.
    pub axes: [Pixel; AXES],
    /// The shadow of a bar of tools, its alpha its opacity, and its blur and drop.
    pub furniture_shadow: (Pixel, i64, i64),
    /// The space at the start of a band of tabs, and between two panels.
    pub gutter: i64,
    /// The space around a tab, down and across.
    pub tab_margin: (i64, i64),
    /// The space inside a tab, across.
    pub tab_padding: i64,
    /// The side of the button that closes a tab, and the room after it before the padding of
    /// the tab.
    pub tab_close: (i64, i64),
    /// One step of indent of a tree.
    pub indent: i64,
    /// The space inside a line of a list across, and around the tile of a line.
    pub row_padding: i64,
    /// The share of a line of property its name takes, in thousandths, and the most it takes.
    pub label_share: (i64, i64),
    /// The buttons the end of a line of property keeps room for.
    pub line_actions: i64,
    /// The columns of a chooser in a panel where a line holds a file: the side of the box of its
    /// glyph, the space between its columns and its tools, how many tools it keeps room for and
    /// the side of the slot of each.
    pub field_columns: (i64, i64, i64, i64),
    /// The width of the lines of a section under which the fields of a file of the section fold
    /// their tools into one « ⋯ », and under which a plain list gives way of its glyph.
    pub field_narrow: (i64, i64),
    /// The space between the chevron or the glyph of the name of a line of property and the name.
    pub label_glyph_gap: i64,
    /// The width of a readout at the end of a line.
    pub readout_width: i64,
    /// The width of the swatch of a color, and the space inside it.
    pub swatch: (i64, i64),
    /// The picker of a color: its width, the height of its square, the height of its band of hues.
    pub picker: (i64, i64, i64),
    /// The height of a bar of progress, and its width in an empty panel.
    pub progress: (i64, i64),
    /// The width of the bar of a task in the status bar.
    pub status_progress: i64,
    /// The width of a flyout of the status bar (its height is at most `flyout_height`).
    pub flyout_width: i64,
    /// The glyph of an empty panel, and its opacity out of 255.
    pub empty_glyph: (i64, u8),
    /// The widest a sentence of an empty panel runs.
    pub empty_width: i64,
    /// The pixels the keys move a bar between two panels.
    pub sash_step: i64,
    /// A tab split in panes ([`PaneSplit`]): the least side of a pane, and the share of its
    /// room the first column and the first row take when the split is made.
    pub panes: (i64, f64),
    /// A curve of a count ([`CountCurve`]): the values it keeps, and the thickness of its line.
    pub curve: (usize, i64),
    /// Whether an image shown larger than it is keeps its pixels square ([`ImagePane`]).
    pub image_pixels_kept: bool,
    /// The height of the bar of the title of a window.
    pub title_bar: i64,
    /// The height of the head of a panel.
    pub panel_head: i64,
    /// The room the title of a window other than the main one keeps clear at each end of its bar.
    pub window_title_room: i64,
    /// The height of the bar of title the system draws over a window other than the main one, in
    /// pixels: [`SystemLook::title_bar`] at the density of the look.
    pub window_bar: i64,
    /// Whether the system puts the buttons of a window in its head: [`SystemLook::buttons`].
    pub system_buttons: bool,
    /// The width of the list of categories of a window, the space inside it, and the space a line
    /// of a list of wide lines keeps before its words (the pages of the settings).
    pub nav: (i64, i64, i64),
    /// The rule at the end of that list.
    pub nav_rule: Pixel,
    /// The space above and under a line of a setting.
    pub setting_padding: i64,
    /// The share of a line of a setting its name takes, in thousandths.
    pub setting_share: i64,
    /// The widths of the controls of a line of a setting: the most a list takes, a field, a
    /// slider and its value, a button of a shortcut.
    pub setting_controls: SettingControls,
    /// The style of the name of a setting.
    pub setting_style: Style,
    /// The words that explain a line of a window, and their style.
    pub caption: (Pixel, Style),
    /// A round of a list of answers: its drop under the top of the line of its words, the radius
    /// of its dot as a share of its side, its edge at rest.
    pub round: (i64, f32, Pixel),
    /// The side of a button of a glyph in a line of a window.
    pub window_button: i64,
    /// How much of the muted ink the glyph of a frame of a picture with none takes, out of 255.
    pub picture_glyph: u8,
    /// The space between the name of a field of a form of a window and the field under it.
    pub field_label_gap: i64,
    /// The width of a column of folders, and the least height of their frame.
    pub folder_columns: (i64, i64),
    /// The diameter of the mark of a value changed from its default.
    pub modified_mark: i64,
    /// The space at each end of a chip.
    pub chip_padding: i64,
    /// The least share of the room of the title of a head that holds a note the title keeps, in
    /// thousandths ([`PanelHead`]).
    pub panel_title_least: i64,
    /// The space inside the trough of a run of segments ([`Segmented`]), around them and between
    /// two.
    pub segment_inset: i64,
    /// The style of the words of a segment ([`Segmented`]): a row's, as the web writes them.
    pub segment_style: Style,
    /// The style of the word of a chip.
    pub chip_style: Style,
    /// The style of the keys on the button of a shortcut.
    pub shortcut_style: Style,
    /// A quiet button under the pointer (its ground at rest the panel's).
    pub quiet_hover: Pixel,
    /// What is written on the danger's color.
    pub danger_content: Pixel,
    /// The widest the legend of a page runs before it wraps.
    pub legend_width: i64,
    /// The space inside a dialog.
    pub dialog_padding: i64,
    /// The height of a line with a tile (a picture, a title, a sentence).
    pub tile_row: i64,
    /// The side of the tile of such a line, and of its glyph.
    pub tile_mark: (i64, i64),
    /// The space between two lines of a list of things under a head.
    pub row_gap: i64,
    /// The space the ground of a row of a tree keeps clear above and under it.
    pub row_clear: i64,
    /// The space such a list keeps at its start and at its end, besides the room of its bar.
    pub list_inset: (i64, i64),
    /// The space under the last line of a section, above the rule of the next.
    pub section_foot: i64,
    /// The side of a tile of a grid, and its least and greatest.
    pub tile: (i64, i64, i64),
    /// The side of the glyph of a kind on the picture of a card ([`TileCard`]).
    pub card_glyph: i64,
    /// How much of the color of its kind the ground of a tile takes, out of 255.
    pub tile_tint: u8,
    /// How much of the raised surface a flat button of the title bar takes under the pointer, out
    /// of 255.
    pub ghost_hover: u8,
    /// The pixels a press on smaller or larger changes the side of a tile by.
    pub tile_step: i64,
    /// The width of the search in the title of a panel, and the least it shrinks to.
    pub header_search: (i64, i64),
    /// A button of a glyph that also writes its words (a menu of filters in the title of a
    /// panel): the room at its two ends, and between its glyph and its words.
    pub labelled_tool: (i64, i64),
    /// A list of a bar of tools: the room at its two ends, and between its glyph, its value and
    /// its chevron.
    pub bar_list: (i64, i64),
    /// The space between the end of the words of the closed box of a list and its chevron.
    pub list_chevron_gap: i64,
    /// The width of a list to choose from at the end of a bar (the category of a panel of things
    /// to add).
    pub category_width: i64,
    /// The side of the mark of the program in « About ».
    pub about_mark: i64,
    /// The mark of the axes over the view, and the readout of the camera under it.
    pub axis_mark: AxisMarkLook,
}

/// What the host reads of the system for the look of the controls, given to [`Look::chart`] each
/// time it makes the look: kept by the host, never lost when the look is made again (a density, a
/// value changed). The controls name no system: the host says it (docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/010-editeur-architecture.md §3.2,
/// « Sur toutes les plateformes »). Its default is a system that draws neither: the head draws its
/// own buttons, at its end.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SystemLook {
    /// Whether the system puts the buttons of a window in its head (macOS: at its start, with its
    /// own bar of title over every window but the main one); where it does not, the head draws its
    /// own, at its end.
    pub buttons: bool,
    /// The height of the bar of title the system draws over a window other than the main one, in
    /// points, read from the system when the host opens: none until then, and where it draws none.
    pub title_bar: f64,
}

impl Look {
    /// The look of `values` (the settings `controls.look.*`; their defaults are the chart:
    /// comfortable density, dark theme) with what the host read of the system, `system`, at
    /// `scale` pixels to the point.
    pub fn chart(values: &LookValues, system: &SystemLook, scale: f64) -> Self {
        let v = values;
        let px = |points: f64| theme::px(points, scale);
        let color = rgb_word;
        let axes = [color(v.axis_x), color(v.axis_y), color(v.axis_z)];
        Self {
            scale,
            chassis: color(v.chassis),
            panel: color(v.panel),
            surface: color(v.surface),
            elevated: color(v.elevated),
            border: color(v.border),
            text: color(v.text),
            muted: color(v.muted),
            accent: color(v.accent),
            accent_content: color(v.accent_content),
            accent_hover: color(v.accent_hover),
            project_hover: color(v.project_hover),
            project_button_style: Style::Strong,
            create: (
                color(v.create),
                color(v.create_hover),
                color(v.create_content),
            ),
            accent_soft: color(v.accent_soft),
            disabled_opacity: v.disabled_opacity,
            control: px(v.control),
            control_inline: px(v.control_inline),
            rail_button: (px(v.rail_button), px(v.rail_icon)),
            rail_slot: (px(v.rail_slot_dash), v.rail_slot_share),
            rail_empty_share: v.rail_empty_share,
            zone_veil_share: v.zone_veil_share,
            rail_ghost_share: v.rail_ghost_share,
            panel_head_inset: (px(v.panel_head_inset_start), px(v.panel_head_inset_end)),
            card: (px(v.card_glyph), px(v.card_gap), px(v.card_padding)),
            panel_head_gap: px(v.panel_head_gap),
            panel_head_rule: (px(v.panel_head_rule_height), px(v.panel_head_rule_margin)),
            tick: px(v.tick),
            tick_mark: px(v.tick_mark),
            toggle: (px(v.toggle_width), px(v.tick)),
            radius_small: px(v.radius_small),
            radius_middle: px(v.radius_middle),
            radius_large: px(v.radius_large),
            floating: Floating {
                shadow: (
                    with_alpha(color(v.floating_shadow), v.floating_shadow_opacity),
                    px(v.floating_shadow_blur),
                    px(v.floating_shadow_drop),
                ),
            },
            edge: px(v.edge),
            parting: (px(v.parting_space), px(v.parting_length)),
            field_padding: px(v.field_padding),
            input_padding: px(v.input_padding),
            search_inset: px(v.search_inset),
            field_edge: crate::canvas::mix(
                color(v.surface),
                color(v.field_edge_ink),
                v.field_edge_share,
            ),
            button_padding: px(v.button_padding),
            gap: px(v.gap),
            menu_padding: px(v.menu_padding),
            menu_gap: px(v.menu_gap),
            menu_min_width: px(v.menu_least),
            menu_most: px(v.menu_most),
            menu_shortcut_style: Style::Caption,
            menu_shortcut_gap: px(v.menu_shortcut_gap),
            menu_rule_share: v.menu_rule_share,
            flyout_height: px(v.flyout),
            glyph_bar: px(v.icon_bar),
            glyph_row: px(v.icon_small),
            glyph_small: px(v.icon_tiny),
            axis_band: px(v.axis_band),
            letter_slot: (px(v.gap), px(v.gap)),
            slider_rail: px(v.slider_rail),
            slider_thumb: px(v.slider_thumb),
            chart_ways: ChartWays {
                headroom: v.chart_headroom as f32,
                rate_over_limit: v.chart_rate_over_limit as f32,
                graduations_least: v.chart_graduations_least.into(),
            },
            measure_curve: v.measure_curve.into(),
            slider_keyboard_steps: v.slider_keyboard_steps,
            slider_most_steps: v.slider_most_steps,
            scroll_thumb: (
                px(v.scroll_thumb_width),
                px(v.scroll_thumb_held_width),
                px(v.scroll_thumb_least),
            ),
            scroll_inset: px(v.scroll_inset),
            scroll_ink: with_alpha(color(v.text), v.scroll_ink_share),
            scroll_room: px(v.scroll_room),
            scroll_shown: ScrollShown::Always,
            scroll_linger: v.scroll_linger_ms,
            track_pages: v.track_pages,
            double_click: v.double_click_ms,
            submenu_delay: v.submenu_delay_ms,
            menu_grace: v.menu_grace_ms,
            drag_threshold: (v.drag_slack * scale) as f32,
            shift_factor: v.fast_steps,
            fine_factor: v.fine_share,
            decimal: ',',
            right_to_left: false,
            reduce_motion: false,
            tooltip_delay: v.tooltip_delay_ms,
            tooltip_offset: px(v.tooltip_offset),
            tooltip_padding: (px(v.tooltip_padding_across), px(v.tooltip_padding_down)),
            tooltip_most: px(v.tooltip_most),
            field_style: Style::Label,
            form_style: Style::Row,
            value_style: Style::Figures,
            button_style: Style::Button,
            menu_style: Style::Label,
            section_style: Style::Section,
            danger: color(v.danger),
            warning: color(v.warning),
            axes,
            furniture_shadow: (
                with_alpha(color(v.furniture_shadow), v.furniture_shadow_opacity),
                px(v.furniture_shadow_blur),
                px(v.furniture_shadow_drop),
            ),
            gutter: px(v.gutter),
            tab_margin: (px(v.tab_margin_down), px(v.tab_margin_across)),
            tab_padding: px(v.tab_padding),
            tab_close: (px(v.tab_close), px(v.tab_close_room)),
            indent: px(v.indent),
            row_padding: px(v.row_padding),
            label_share: ((v.label_share * PERMILLE_F64) as i64, px(v.label_max)),
            line_actions: v.line_actions,
            field_columns: (
                px(v.field_glyph),
                px(v.field_gap),
                v.field_tools,
                px(v.field_tool),
            ),
            field_narrow: (px(v.field_fold_row), px(v.field_yield_row)),
            label_glyph_gap: px(v.label_glyph_gap),
            readout_width: px(v.readout_width),
            swatch: (px(v.swatch_width), px(v.swatch_inset)),
            picker: (px(v.picker_width), px(v.picker_square), px(v.picker_hues)),
            progress: (px(v.progress_height), px(v.progress_width)),
            status_progress: px(v.status_progress),
            flyout_width: px(v.flyout),
            empty_glyph: (px(v.icon_empty), v.empty_glyph_opacity),
            empty_width: px(v.empty_width),
            sash_step: px(v.sash_step),
            panes: (px(v.pane_least), v.pane_split),
            curve: (
                usize::try_from(v.curve_values).unwrap_or(usize::MAX),
                px(v.curve_line),
            ),
            image_pixels_kept: v.image_pixels_kept,
            title_bar: px(v.title_bar),
            panel_head: px(v.panel_head),
            window_title_room: px(v.window_title_room),
            // None where the system draws no bar: `px` gives at least one pixel.
            window_bar: if system.title_bar > 0.0 {
                px(system.title_bar)
            } else {
                0
            },
            system_buttons: system.buttons,
            nav: (px(v.nav_width), px(v.nav_padding), px(v.nav_line_inset)),
            nav_rule: color(v.elevated),
            setting_padding: px(v.setting_padding),
            setting_share: v.setting_share,
            setting_controls: SettingControls {
                most: px(v.setting_control_most),
                field: px(v.setting_field),
                slider: (px(v.setting_slider), px(v.setting_slider_value)),
                shortcut: px(v.shortcut_button),
                swatch: px(v.setting_swatch),
            },
            setting_style: Style::Button,
            caption: (
                crate::canvas::mix(color(v.chassis), color(v.text), v.caption_share),
                Style::Row,
            ),
            round: (
                px(v.round_drop),
                v.round_dot_share,
                crate::canvas::mix(color(v.chassis), color(v.text), v.round_edge_share),
            ),
            window_button: px(v.window_button),
            picture_glyph: v.picture_glyph_share,
            field_label_gap: px(v.field_label_gap),
            folder_columns: (px(v.folder_column), px(v.folder_columns_least)),
            modified_mark: px(v.modified_mark),
            chip_padding: px(v.chip_padding),
            panel_title_least: (v.panel_title_least_share * PERMILLE_F64) as i64,
            segment_inset: px(v.segment_inset),
            segment_style: Style::Row,
            chip_style: Style::Row,
            shortcut_style: Style::Shortcut,
            quiet_hover: crate::canvas::mix(color(v.panel), rgb(0, 0, 0), v.quiet_hover_share),
            danger_content: color(v.danger_content),
            legend_width: px(v.legend_width),
            dialog_padding: px(v.dialog_padding),
            tile_row: px(v.tile_row),
            tile_mark: (px(v.tile_mark), px(v.tile_mark_glyph)),
            row_gap: px(v.row_gap),
            row_clear: px(v.row_clear),
            list_inset: (px(v.list_inset_start), px(v.list_inset_end)),
            section_foot: px(v.section_foot),
            tile: (px(v.tile), px(v.tile_least), px(v.tile_most)),
            card_glyph: px(v.preview_glyph),
            tile_tint: v.tile_share,
            ghost_hover: v.ghost_hover,
            tile_step: px(v.tile_step),
            header_search: (px(v.panel_search), px(v.panel_search_least)),
            labelled_tool: (px(v.labelled_tool_end), px(v.labelled_tool_gap)),
            bar_list: (px(v.bar_list_end), px(v.bar_list_gap)),
            list_chevron_gap: px(v.list_chevron_gap),
            category_width: px(v.category_width),
            about_mark: px(v.about_mark),
            axis_mark: AxisMarkLook {
                arm: (v.axis_mark_arm * scale) as f32,
                disc: (v.axis_mark_disc * scale) as f32,
                dot: (v.axis_mark_dot * scale) as f32,
                line: (v.axis_mark_line * scale) as f32,
                dot_opacity: v.axis_mark_dot_opacity,
                from_end: (px(v.axis_mark_from_right), px(v.axis_mark_from_bottom)),
                readout_from_end: (
                    px(v.camera_readout_from_right),
                    px(v.camera_readout_from_bottom),
                ),
                colors: axes,
                letter: color(v.accent_content),
            },
        }
    }

    /// `color` as a control that cannot be played shows it: faded over the panel.
    pub fn faded(&self, color: Pixel, disabled: bool) -> Pixel {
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
pub type Small = t3dd_base::StackText<SMALL_BYTES>;

/// Fixed (format): the bytes of a [`Small`]: a number of any size, with its sign and decimals.
const SMALL_BYTES: usize = 64;

/// Fixed (format): the most decimals of a number written with its exponent (one too long to be
/// written whole), so that it fits in a [`Small`].
const EXPONENT_DIGITS: usize = 16;

/// Writes `value` with `places` decimals into `out`, its decimal sign `sign`: the one writing of a
/// number shown, whatever holds it (a [`Small`], a `String`). Never a negative zero (`-0,00`
/// reads as a value below zero); a number too long for a [`Small`] is written with its exponent.
/// No allocation but what `out` makes.
pub fn write_number(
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
pub fn read_number(text: &str, sign: char, current: f64) -> Option<f64> {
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

#[cfg(test)]
mod chart_tests;
#[cfg(test)]
mod composed_tests;
#[cfg(test)]
mod surface_tests;
#[cfg(any(test, all(feature = "test-support", debug_assertions)))]
pub mod test_kit;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod web_tests;
