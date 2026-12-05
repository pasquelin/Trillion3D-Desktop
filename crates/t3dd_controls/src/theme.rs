//! The look of the window, in one place: the colours and the measures of the style of the editor
//! (dark theme). The window is a mid-grey frame on which darker rounded panels rest; the view is
//! lighter than the panels, a place of work rather than a panel. Grey and one blue: colour shows
//! only for the accent (what is chosen, what is lit), the states, and the axes.
//!
//! Measures are in points; [`px`] gives them in pixels at a density.

use crate::canvas::{Pixel, rgb};

/// The frame of the window, the gutter between the panels, the bar of tools.
pub const CHASSIS: Pixel = rgb(0x2b, 0x2d, 0x30);
/// The surface of a panel.
pub const PANEL: Pixel = rgb(0x19, 0x1a, 0x1c);
/// A control on a panel: a button, a field, a bar.
pub const SURFACE: Pixel = rgb(0x20, 0x21, 0x24);
/// A button under the mouse or held, a tool that is on.
pub const ELEVATED: Pixel = rgb(0x3c, 0x3f, 0x44);
/// Edges and rules.
pub const BORDER: Pixel = rgb(0x34, 0x36, 0x3a);
/// Text, and text that names or helps (a label, the status bar, what is at rest).
pub const TEXT: Pixel = rgb(0xdf, 0xe1, 0xe5);
pub const MUTED: Pixel = rgb(0x91, 0x95, 0x9b);

/// The accent: what is chosen in the view, a lit control; text on it.
pub const ACCENT: Pixel = rgb(0x34, 0x6e, 0xf2);
pub const ACCENT_CONTENT: Pixel = rgb(0xff, 0xff, 0xff);
/// The row chosen in a list: the accent at 55 % over a panel, never a second opaque blue.
pub const ACCENT_SOFT: Pixel = rgb(0x28, 0x48, 0x92);

/// The accent written as text, a link: lighter than the accent, to be read on the panel
/// (`--color-accent-ink`).
pub const ACCENT_INK: Pixel = rgb(0x61, 0x93, 0xf3);

/// States: a refusal, a warning (a document not saved, `--color-warning`), a success.
pub const DANGER: Pixel = rgb(0xff, 0x71, 0x5b);
pub const WARNING: Pixel = rgb(0xe0, 0xa3, 0x50);
/// What is written on the danger's color (`--color-error-content`).
pub const DANGER_CONTENT: Pixel = rgb(0x2a, 0x0d, 0x08);

/// The axes x, y and z, where a field or a letter names them.
pub const AXIS_X: Pixel = rgb(0xe0, 0x31, 0x31);
pub const AXIS_Y: Pixel = rgb(0x2b, 0x8a, 0x3e);
pub const AXIS_Z: Pixel = rgb(0x19, 0x71, 0xc2);

/// The height of a control, of a row of a list, of a line of a property, of a button of a bar.
pub const CONTROL: f64 = 28.0;
/// The gutter of the frame between two panels.
pub const GUTTER: f64 = 6.0;
/// The bar at the top of the window.
pub const TITLE_BAR: f64 = 40.0;
/// The room the title of a window other than the main one keeps clear at each end of its bar, in
/// points: the three buttons of the window and the air after them, so that the title, centred on
/// the width, never runs under them.
pub const WINDOW_TITLE_ROOM: f64 = 84.0;
/// The space between two controls.
pub const GAP: f64 = 8.0;
/// The band along the edges of a window with no frame of the system that resizes it, in points
/// (`docs/specs/editeur.md` §17.1 gives no figure, « une marge réglable »: the space between two
/// controls until one is chosen).
pub const WINDOW_GRIP: f64 = GAP;
/// How much of the raised surface a flat button of the title bar takes under the pointer, out of
/// 255: 60 % (§4.1).
pub const GHOST_HOVER: u8 = 153;
/// The space between the edge of a button and its text.
pub const BUTTON_PADDING: f64 = 12.0;

/// Rounded corners: a field or a row (small), a button or a block (middle), a panel and the
/// surface of a menu (large).
pub const RADIUS_LARGE: f64 = 10.0;
pub const RADIUS_SMALL: f64 = 4.0;
pub const RADIUS_MIDDLE: f64 = 6.0;

/// The shadow of what floats (a menu, a list, a bubble), as the web editor draws it: dropped by 8
/// points, blurred over 24, black at 55 % (0.55 of 255 is 140).
pub const FLOATING_SHADOW_DROP: f64 = 8.0;
pub const FLOATING_SHADOW_BLUR: f64 = 24.0;
pub const FLOATING_SHADOW: Pixel = [0, 0, 0, 140];

/// The button that makes a project (in the accent) under the pointer.
pub const PROJECT_HOVER: Pixel = rgb(0x2e, 0x63, 0xdc);
/// The colour of the one button that creates (the « + » of the rail), under the pointer or held,
/// and of the text on it.
pub const CREATE: Pixel = rgb(0x12, 0xb6, 0x00);
pub const CREATE_HOVER: Pixel = rgb(0x0e, 0x92, 0x00);
pub const CREATE_CONTENT: Pixel = rgb(0x12, 0x18, 0x0f);

/// The light wears the warning's ink (`--color-warning`), as the web editor inks its lights.
pub const TINT_LIGHT: Pixel = WARNING;
/// The player wears the accent's ink (`--color-accent-ink`).
pub const TINT_PLAYER: Pixel = ACCENT_INK;
/// The tile under the icon of a row of the palette: the tint at this share over the panel (15 %).
pub const TILE_SHARE: u8 = 38;

pub const RAIL_BUTTON: f64 = 36.0;
pub const RAIL_ICON: f64 = 22.0;
/// The points a press of an arrow moves a handle between two zones by.
pub const SASH_STEP: f64 = 16.0;
/// The thumb of a bar of scrolling, laid over the content: its width, and under the pointer or
/// held; its least length; its space from the edge of the view; its ink, the text at this share
/// (35 %).
pub const SCROLL_THUMB: (f64, f64, f64, f64, u8) = (7.0, 11.0, 24.0, 2.0, 89);
/// Where the icon of a rail carried would land: its dashes and their gaps, in points, and its
/// ground, the accent at this share (14 %).
pub const RAIL_SLOT: (f64, u8) = (3.0, 36);
/// An empty place a rail offers while an icon is carried: its dashes the colour of the borders,
/// its ground the text at this share (about 5 %), fainter than the place aimed at.
pub const RAIL_EMPTY_SHARE: u8 = 12;
/// The zone of the window where the panel of the icon carried would open: its edge dashed in the
/// accent, its veil the accent at this share (about 10 %).
pub const ZONE_VEIL_SHARE: u8 = 26;
/// The ghost of the icon carried, holding its place on its rail while it is carried: its glyph
/// at this share over the ground of the rail (about 35 %), so the icons around it never move.
pub const RAIL_GHOST_SHARE: u8 = 90;
/// The band of the tabs of documents: the tab and its air above and below.
pub const TAB: f64 = 40.0;
/// The button that closes a tab of a document: its side, and the room after it before the
/// padding of the tab.
pub const TAB_CLOSE: (f64, f64) = (16.0, 4.0);
/// One step of the indent of a tree.
pub const INDENT: f64 = 12.0;
/// A button in a row of a list (the eye).
pub const CONTROL_INLINE: f64 = 20.0;
/// Icons: in a menu or a row, on a button of a toolbar, on a tile.
pub const ICON_SMALL: f64 = 14.0;
pub const ICON_BAR: f64 = 16.0;
pub const ICON_TINY: f64 = 12.0;
/// An empty panel: its icon.
pub const ICON_EMPTY: f64 = 32.0;
/// A bubble of help: the space between it and its control, the space inside it across and down,
/// the widest it grows (its padding and its edges in).
pub const TOOLTIP: (f64, f64, f64, f64) = (8.0, 8.0, 4.0, 291.0);
/// The milliseconds the pointer rests on a control before its bubble of help shows: a second, as
/// the chart says (§4.14) and the maintainer chose (DEC-287).
pub const TOOLTIP_DELAY: u64 = 1_000;
/// A menu: its least width, and its most height (beyond, it scrolls).
pub const MENU_LEAST: f64 = 176.0;
pub const MENU_MOST: f64 = 512.0;
/// The space between the words of a line of a menu and its shortcut: the space between the parts
/// of the line (8) and the room before the shortcut (12).
pub const MENU_SHORTCUT_GAP: f64 = 20.0;
/// The space inside a menu, around its rows; inside a toolbar.
pub const MENU_PADDING: f64 = 4.0;
/// A button of a glyph with its words: the room at each end, and between the glyph and the words.
pub const LABELLED_TOOL: (f64, f64) = (6.0, 6.0);
/// A list of a bar of tools (`px-1`, `gap-0.5`): the room at each end, and between its glyph, its
/// value and its chevron.
pub const BAR_LIST: (f64, f64) = (4.0, 2.0);
/// The closed box of a list (`select select-sm`): the space between the end of its words and its
/// chevron, the words cut 28 from its end edge (`padding-inline-end: 1.75rem`) where the chevron,
/// 12 wide, stands 12 from it (`end-3`).
pub const LIST_CHEVRON_GAP: f64 = 4.0;
/// The mark of the axes at the bottom right of the view, as the web editor draws it (measured on
/// its image): the length of an arm, the radius of the disc of a positive axis (its letter in it)
/// and of the dot of a negative one, the thickness of an arm, in points; the opacity of a dot, out
/// of 255; where its middle is from the right and the bottom of the view, and where the readout of
/// the camera ends from them (its right, the middle of its line), in points.
pub const AXIS_MARK_ARM: f64 = 21.0;
pub const AXIS_MARK_DISC: f64 = 7.0;
pub const AXIS_MARK_DOT: f64 = 3.25;
pub const AXIS_MARK_LINE: f64 = 2.5;
pub const AXIS_MARK_DOT_OPACITY: u8 = 128;
pub const AXIS_MARK_FROM_END: (f64, f64) = (38.0, 53.0);
pub const CAMERA_READOUT_FROM_END: (f64, f64) = (7.0, 13.5);
/// The colors of the axes x, y and z.
pub const AXIS_COLORS: [Pixel; 3] = [AXIS_X, AXIS_Y, AXIS_Z];
/// The lists to choose from in the bars: the least width of a list of a line.
pub const CATEGORY_WIDTH: f64 = 100.0;
/// The side of the mark of the program in « About » (points).
pub const ABOUT_MARK: f64 = 72.0;
/// The mark of the program, provisional: the share of its side its corners are rounded by, and
/// the share the cube at its middle takes.
pub const APP_MARK: (f64, f64) = (0.225, 0.6);
/// The list of the categories of a window (its pages, the kinds of a new document): its width,
/// the space inside it, and the space a line of the pages of the settings keeps before its words
/// (those of a new document keep the space of a field).
pub const NAV: (f64, f64, f64) = (224.0, 8.0, 12.0);
/// The glyph of the kind of a template on its picture, in points.
pub const PREVIEW_GLYPH: f64 = 48.0;
/// A switch: its width.
pub const TOGGLE_WIDTH: f64 = 26.0;

/// The width of every edge and every rule, in points: one point, as the web editor's (two pixels
/// on a screen of two pixels to the point).
pub const EDGE: f64 = 1.0;
/// The rule parting two groups of a row (the bar of the view, the figures of the readout of the
/// header), in points: the space on each side of it, and its length across the row; an edge wide,
/// as the web editor's (`mx-1 h-4 w-px`).
pub const PARTING: (f64, f64) = (4.0, 16.0);

/// The share of the width of a list its rule between two groups of lines takes, centred, as a
/// fraction: as the web editor's (`w-4/5`).
pub const MENU_RULE_SHARE: (i64, i64) = (4, 5);

/// The share of the width of a line of property its name takes, and at most, in points.
pub const LABEL_SHARE: f64 = 0.3;
pub const LABEL_MAX: f64 = 200.0;

/// The five columns of a line of property, after the web editor's: the name (above), the box of
/// the glyph of what a chooser holds (a control square), the control, the room of the tools of a
/// chooser, and the end that keeps room for so many buttons a control square each. The glyph and
/// the tools are open only in a panel where a line holds a file; each width is a value here, so
/// that a change of the web is a change of a value.
pub const FIELD_GLYPH: f64 = CONTROL;
/// The space between the columns of a chooser and between its tools, in points.
pub const FIELD_GAP: f64 = 4.0;
/// The tools a chooser keeps room for (take from the browser, show in it, open it), and the side
/// of the slot of each, in points.
pub const FIELD_TOOLS: i64 = 3;
pub const FIELD_TOOL: f64 = CONTROL;
/// The buttons the end of a line keeps room for (padlock and reset).
pub const LINE_ACTIONS: i64 = 2;
/// The width of the lines of a section, in points, at the normal and at the dense density, under
/// which the fields of a file of the section keep the room of one tool and fold their three into
/// one « ⋯ »: the name of a file keeps 60 points of text beside its glyph and three tools (the
/// web editor's `@container` rule, worked out in `index-components.css`).
pub const FIELD_FOLD_ROW: (f64, f64) = (419.0, 388.0);
/// The width of the lines of a section, in points, at the normal and at the dense density, under
/// which a plain list gives way of its glyph and fills its control: its choice keeps 60 points of
/// text beside the box of the glyph (the same rule of the web editor's).
pub const FIELD_YIELD_ROW: (f64, f64) = (282.0, 268.0);

/// How far the pointer moves, in points, before a press on a number or on the box of a slider
/// becomes a drag (the web editor's `SCRUB_SLACK`).
pub const DRAG_SLACK: f64 = 4.0;
/// The steps a page key moves the box of a slider, and Shift an arrow (the web editor's
/// `FAST_MULTIPLIER`).
pub const FAST_STEPS: f64 = 10.0;

/// The band of an axis at the start of a field, in points.
pub const AXIS_BAND: f64 = 2.0;

/// The pixels of `points` points at `scale` pixels to the point, at least one.
pub fn px(points: f64, scale: f64) -> i64 {
    (points * scale).round().max(1.0) as i64
}

// The lines of the lists, the head of a panel, the cards, the fields and the lines of a window,
// as measured in the web editor (its stylesheets, its components), in points.

/// A line with a tile (a picture, a title, a sentence): its height (`--sc-row-media`).
pub const TILE_ROW: f64 = 48.0;
/// The tile of such a line and its glyph (`IconTile`).
pub const TILE_MARK: (f64, f64) = (32.0, 18.0);
/// The space between two lines of a list under a head (the list of a category).
pub const ROW_GAP: f64 = 4.0;
/// The space the ground of a row of a tree keeps clear above and under it (the item of a tree).
pub const ROW_CLEAR: f64 = 1.0;
/// The space a list under a head keeps at its start and at its end, besides the room of its bar.
pub const LIST_INSET: (f64, f64) = (12.0, 4.0);
/// The space under the last line of a section, above the rule of the next.
pub const SECTION_FOOT: f64 = 8.0;
/// The head of a panel: the space before its title and after its last button (`--pnl-*`).
pub const PANEL_HEAD_INSET: (f64, f64) = (12.0, 6.0);
/// The space between two buttons of the head of a panel.
pub const PANEL_HEAD_GAP: f64 = 2.0;
/// The rule before the button that closes a panel: its height and the space at each side.
pub const PANEL_HEAD_RULE: (f64, f64) = (16.0, 4.0);
/// A card of a template of a new document: its glyph, the space between two cards and between its
/// glyph and its name, the space inside it.
pub const CARD: (f64, f64, f64) = (32.0, 6.0, 8.0);
/// The space between the chevron or the glyph of the name of a line of property and the name.
pub const LABEL_GLYPH_GAP: f64 = 6.0;
/// A button of a glyph in a line of a window (the reset of a setting: `btn-xs`).
pub const WINDOW_BUTTON: f64 = 24.0;
/// The words that explain a line of a window: the text at this share over the ground (70 %).
pub const CAPTION_SHARE: u8 = 179;
/// A round of a list of answers of a window (`radio-sm`, the side of a box to check): its drop
/// under the top of the line of its words (`mt-0.5`), the radius of its dot as a share of its side,
/// and the share of the text over the ground in its edge at rest (a fifth).
pub const ROUND: (f64, f32, u8) = (2.0, 0.25, 51);
/// The glyph in the frame of a picture that has none: the muted ink at this share (30 %).
pub const PICTURE_GLYPH_SHARE: u8 = 77;
/// The space between the name of a field of a form of a window and the field under it.
pub const FIELD_LABEL_GAP: f64 = 6.0;
/// The space between the edge of a field of text or of a number and its words (`input`).
pub const INPUT_PADDING: f64 = 12.0;
/// The controls of a line of a setting, each at the end of its line at a width of its own: a list
/// as wide as its widest choice up to the most (`max-w-xs`), a field of text or of a number
/// (the width of the web editor's field that sets none, measured on `10-reglages-03-projet.png`),
/// a slider and its value after it (`w-40`, `w-10`), a button of a shortcut (`w-40`), the swatch
/// of a colour (`w-16`).
pub const SETTING_CONTROL_MOST: f64 = 320.0;
pub const SETTING_FIELD: f64 = 150.0;
pub const SETTING_SLIDER: (f64, f64) = (160.0, 40.0);
pub const SHORTCUT_BUTTON: f64 = 160.0;
pub const SETTING_SWATCH: f64 = 64.0;
/// A quiet button (`btn`, the shortcut of a setting): its ground the panel's; under the pointer,
/// black at this share over it (7 %).
pub const QUIET_HOVER_SHARE: u8 = 18;
/// The space between the edge of a search of a panel and its words, its lens before them
/// (`SearchField`: the lens at 8, `start-2`; the words at 28, `ps-7`).
pub const SEARCH_INSET: f64 = 28.0;
/// The edge of a field at rest: this ink at this share over the surface (20 %).
pub const FIELD_EDGE: (Pixel, u8) = (rgb(0xe1, 0xe1, 0xe6), 51);
/// A column of folders (`--sc-folder-column`), and the least height of their frame.
pub const FOLDER_COLUMNS: (f64, f64) = (160.0, 192.0);

// The other measures of the controls, the lists, the tabs and the windows, in points.

/// The space between the edge of a field and its text.
pub const FIELD_PADDING: f64 = 8.0;
/// The space between two lines of a menu.
pub const MENU_GAP: f64 = 2.0;
/// A slider: the height of its rail, the diameter of its thumb.
pub const SLIDER: (f64, f64) = (4.0, 14.0);
/// The room a list that scrolls keeps at its end, for the bar drawn over it.
pub const SCROLL_ROOM: f64 = 8.0;
/// The shadow of a bar of tools: its blur and its drop (the chart's `0 1px 2px`).
pub const FURNITURE_SHADOW_BLUR: f64 = 2.0;
pub const FURNITURE_SHADOW_DROP: f64 = 1.0;
/// A tab of a document: the space around it, down and across, and inside it, across.
pub const TAB_MARGIN: (f64, f64) = (6.0, 2.0);
pub const TAB_PADDING: f64 = 4.0;
/// The space inside a line of a list across, and around the tile of a line.
pub const ROW_PADDING: f64 = 4.0;
/// The width of a readout at the end of a line.
pub const READOUT_WIDTH: f64 = 56.0;
/// The swatch of a color: its width, and the space inside it.
pub const SWATCH: (f64, f64) = (32.0, 2.0);
/// The picker of a color: its width, the height of its square, the height of its band of hues.
pub const PICKER: (f64, f64, f64) = (224.0, 140.0, 12.0);
/// A bar of progress: its height, and its width in an empty panel; the width of the bar of a task
/// in the status bar.
pub const PROGRESS: (f64, f64) = (4.0, 160.0);
pub const STATUS_PROGRESS: f64 = 48.0;
/// The widest a sentence of an empty panel runs.
pub const EMPTY_WIDTH: f64 = 224.0;
/// The space above and under a line of a setting.
pub const SETTING_PADDING: f64 = 12.0;
/// The diameter of the mark of a value changed from its default.
pub const MODIFIED_MARK: f64 = 6.0;
/// The space at each end of a chip.
pub const CHIP_PADDING: f64 = 8.0;
/// The widest the legend of a page runs before it wraps.
pub const LEGEND_WIDTH: f64 = 512.0;
/// The space inside a dialog.
pub const DIALOG_PADDING: f64 = 16.0;
/// A tile of a grid: its side, its least and its greatest, and the step a press on smaller or
/// larger changes it by.
pub const TILE: (f64, f64, f64) = (96.0, 64.0, 208.0);
pub const TILE_STEP: f64 = 24.0;
/// The search in the title of a panel: its width, and the least it shrinks to.
pub const PANEL_SEARCH: (f64, f64) = (280.0, 140.0);
