//! The look of the window, in one place: the colours and the measures of the style of the editor
//! (dark theme). The window is a mid-grey frame on which darker rounded panels rest; the view is
//! lighter than the panels, a place of work rather than a panel. Grey and one blue: colour shows
//! only for the accent (what is chosen, what is lit), the states, and the axes.
//!
//! Measures are in points; [`px`] gives them in pixels at a density.

use crate::canvas::{Pixel, rgb};

/// The frame of the window, the gutter between the panels, the bar of tools.
pub(crate) const CHASSIS: Pixel = rgb(0x2b, 0x2d, 0x30);
/// The surface of a panel.
pub(crate) const PANEL: Pixel = rgb(0x19, 0x1a, 0x1c);
/// A control on a panel: a button, a field, a bar.
pub(crate) const SURFACE: Pixel = rgb(0x20, 0x21, 0x24);
/// A button under the mouse or held, a tool that is on.
pub(crate) const ELEVATED: Pixel = rgb(0x3c, 0x3f, 0x44);
/// Edges and rules.
pub(crate) const BORDER: Pixel = rgb(0x34, 0x36, 0x3a);
/// The background of the view, and its grid.
pub(crate) const VIEWPORT: Pixel = rgb(0x33, 0x36, 0x3b);
pub(crate) const VIEWPORT_LINE: Pixel = rgb(0x45, 0x48, 0x4e);
/// Every tenth line of the grid, a step lighter.
pub(crate) const VIEWPORT_LINE_MAJOR: Pixel = rgb(0x5c, 0x60, 0x68);

/// The floor of the view: its lines in several sizes of cells at once, the smallest the step of the
/// grid chosen in the bar of the view ([`GRID_STEP`] at the start; never finer), each size so many
/// times the one before (every so many lines of a size, one of the next, brighter while the smaller
/// lines around it show), this many sizes; the lines and the axes x and z this thick, in points, as
/// the web editor's.
pub(crate) const FLOOR_MAJOR: i32 = 10;
pub(crate) const FLOOR_SIZES: u32 = 5;
pub(crate) const FLOOR_LINE_POINTS: f64 = 1.0;
pub(crate) const FLOOR_AXIS_POINTS: f64 = 1.5;
/// How a size of cells of the floor fades, by the space on the screen between two of its lines, in
/// points, read at each pixel by the larger way of the floor a pixel spans there (both ways of
/// lines at once, never one way alone): whole while that space is at least the first, faded
/// smoothly towards the ground under it as the space shrinks, and gone at the second, eight of its
/// thicknesses apart, well before the lines touch: past it, the larger cells (ten times as wide)
/// are never wider than some ninety points, and the view is not drawn over by faint lines.
pub(crate) const FLOOR_FADE: (f64, f64) = (16.0, 8.0);
/// The lines of the floor on a pixel fainter than this opacity, all of them, are not laid: they
/// would change no pixel to the eye (less than one step of a channel).
pub(crate) const FLOOR_FAINTEST: f64 = 0.03;
/// How the floor fades towards the horizon, by the distance ahead of the camera, in heights of the
/// camera above the floor (never less than the last, in metres): whole up to the first, gone at the
/// second, wherever the camera stands.
pub(crate) const FLOOR_FAR: (f64, f64) = (20.0, 50.0);
pub(crate) const FLOOR_FAR_LEAST: f64 = 5.0;
/// The share of their ink the lines of the floor lay over what is under them, at most: discreet,
/// they never take the eye from the objects. The axes are laid whole.
pub(crate) const FLOOR_INK_SHARE: f64 = 0.7;

/// The view in space is drawn on as many threads as the machine has cores, at most this many (the
/// thread that composes the image among them), each given this many bands of its rows, dealt in
/// turn so that the sky and the floor are shared alike.
pub(crate) const VIEW_THREADS_AT_MOST: usize = 8;
pub(crate) const VIEW_BANDS_PER_THREAD: usize = 4;
/// The longest the thread that composes sleeps at once while it waits for a band, in
/// milliseconds: a thread that hands one back wakes it before.
pub(crate) const VIEW_BAND_WAIT_MS: u64 = 2;

/// The size the handles that move the entity chosen prefer, the web editor's default: they stand
/// that share of what a size of 1 stands, unless the entity is small enough to cap them.
pub(crate) const HANDLE_SIZE: f64 = 0.75;

/// Text, and text that names or helps (a label, the status bar, what is at rest).
pub(crate) const TEXT: Pixel = rgb(0xdf, 0xe1, 0xe5);
pub(crate) const MUTED: Pixel = rgb(0x91, 0x95, 0x9b);

/// The accent: what is chosen in the view, a lit control; text on it.
pub(crate) const ACCENT: Pixel = rgb(0x34, 0x6e, 0xf2);
pub(crate) const ACCENT_CONTENT: Pixel = rgb(0xff, 0xff, 0xff);
/// The row chosen in a list: the accent at 55 % over a panel, never a second opaque blue.
pub(crate) const ACCENT_SOFT: Pixel = rgb(0x28, 0x48, 0x92);

/// The accent written as text, a link: lighter than the accent, to be read on the panel
/// (`--color-accent-ink`).
pub(crate) const ACCENT_INK: Pixel = rgb(0x61, 0x93, 0xf3);

/// States: a refusal, a warning (a document not saved, `--color-warning`), a success.
pub(crate) const DANGER: Pixel = rgb(0xff, 0x71, 0x5b);
pub(crate) const WARNING: Pixel = rgb(0xe0, 0xa3, 0x50);
pub(crate) const SUCCESS: Pixel = rgb(0x57, 0xa7, 0x73);
/// What is written on the danger's color (`--color-error-content`).
pub(crate) const DANGER_CONTENT: Pixel = rgb(0x2a, 0x0d, 0x08);

/// The axes x, y and z, where a field or a letter names them.
pub(crate) const AXIS_X: Pixel = rgb(0xe0, 0x31, 0x31);
pub(crate) const AXIS_Y: Pixel = rgb(0x2b, 0x8a, 0x3e);
pub(crate) const AXIS_Z: Pixel = rgb(0x19, 0x71, 0xc2);

/// The handles that move the entity chosen in the view, as the web editor's: each axis in its pure
/// color, the handle under the pointer or dragged in yellow.
pub(crate) const HANDLE_X: Pixel = rgb(0xff, 0x00, 0x00);
pub(crate) const HANDLE_Y: Pixel = rgb(0x00, 0xff, 0x00);
pub(crate) const HANDLE_Z: Pixel = rgb(0x00, 0x00, 0xff);
pub(crate) const HANDLE_LIT: Pixel = rgb(0xff, 0xff, 0x00);

/// The height of a control, of a row of a list, of a line of a property, of a button of a bar.
pub(crate) const CONTROL: f64 = 28.0;
/// The gutter of the frame between two panels.
pub(crate) const GUTTER: f64 = 6.0;
/// The bar at the top of the window.
pub(crate) const TITLE_BAR: f64 = 40.0;
/// The status bar at the bottom: the line of its small text (11 on 16.5) and the gutter under it
/// (6); no height of its own, no gutter over it.
pub(crate) const STATUS_BAR: f64 = 22.5;
/// The status bar: its sides (the inset of the rail), the gutter under its line, the space between
/// two of its parts, and between the glyph of a part and its words. Its buttons are a control high,
/// centred on its line, over the gutters above and under it.
pub(crate) const STATUS_SPACES: (f64, f64, f64, f64) = (14.0, 6.0, 12.0, 6.0);
/// The right of the header: the space between the readout, the chooser of the project and the
/// scene, and between a glyph and its words (the glyph of the scene, the mark of a scene not
/// saved).
pub(crate) const HEADER_SPACES: (f64, f64) = (12.0, 4.0);
/// The readout of the header: the share of the budget of an image shown (the screen's period
/// times the periods an image is held on it) the work of an image takes from which its images a
/// second and its time are written in the colour of a warning, and past which (the screen waits
/// for the image) in the colour of a refusal.
pub(crate) const READOUT_NEAR_BUDGET: f64 = 0.8;
pub(crate) const READOUT_OVER_BUDGET: f64 = 1.0;
/// An image presented more than this many periods of the screen after the one before is late
/// (the screen showed the one before again), in the status bar.
pub(crate) const READOUT_LATE_PERIODS: f64 = 1.5;
/// The usual readings of the figures of the readout, in whole digits (digits of one width), each
/// figure taking the room of the wider of its usual reading and of itself, set at its end: the
/// images a second, three (more if the screen shows more); the time of an image, two and a tenth
/// (99,9 ms); the memory, three (999 Mio).
pub(crate) const READOUT_RATE_DIGITS: u32 = 3;
pub(crate) const READOUT_WORK_DIGITS: u32 = 2;
pub(crate) const READOUT_MEMORY_DIGITS: u32 = 3;
/// The longest time of an image the readout writes, in tenths of a millisecond (999,9 ms; a
/// longer one is written so, in the colour of a refusal).
pub(crate) const READOUT_MOST_TENTHS: u32 = 9_999;
/// An image the screen did not take (the GPU still read the place it goes through, or the surface
/// gave no image) is presented again, its pixels kept, this many periods of the screen later: soon
/// enough to lose no period, late enough not to keep a core turning while the GPU is busy.
pub(crate) const PRESENT_AGAIN_PERIODS: f64 = 0.25;

/// The space inside a panel, and at the sides of a bar.
pub(crate) const INSET: f64 = 8.0;
/// The room the title of a window other than the main one keeps clear at each end of its bar, in
/// points: the three buttons of the window and the air after them, so that the title, centred on
/// the width, never runs under them.
pub(crate) const WINDOW_TITLE_ROOM: f64 = 84.0;
/// The space between two controls.
pub(crate) const GAP: f64 = 8.0;
/// The space above the first line of the properties of a panel, under its head.
pub(crate) const LINES_TOP: f64 = 4.0;
/// The band along the edges of a window with no frame of the system that resizes it, in points
/// (`docs/specs/editeur.md` §17.1 gives no figure, « une marge réglable »: the space between two
/// controls until one is chosen).
pub(crate) const WINDOW_GRIP: f64 = GAP;
/// How much of the raised surface a flat button of the title bar takes under the pointer, out of
/// 255: 60 % (§4.1).
pub(crate) const GHOST_HOVER: u8 = 153;
/// The space between the edge of a button and its text.
pub(crate) const BUTTON_PADDING: f64 = 12.0;

/// Rounded corners: a field or a row (small), a button or a block (middle), a panel and the
/// surface of a menu (large).
pub(crate) const RADIUS_LARGE: f64 = 10.0;
pub(crate) const RADIUS_SMALL: f64 = 4.0;
pub(crate) const RADIUS_MIDDLE: f64 = 6.0;

/// The shadow of what floats (a menu, a list, a bubble), as the web editor draws it: dropped by 8
/// points, blurred over 24, black at 55 % (0.55 of 255 is 140).
pub(crate) const FLOATING_SHADOW_DROP: f64 = 8.0;
pub(crate) const FLOATING_SHADOW_BLUR: f64 = 24.0;
pub(crate) const FLOATING_SHADOW: Pixel = [0, 0, 0, 140];

/// The button that makes a project (in the accent) under the pointer.
pub(crate) const PROJECT_HOVER: Pixel = rgb(0x2e, 0x63, 0xdc);
/// The colour of the one button that creates (the « + » of the rail), under the pointer or held,
/// and of the text on it.
pub(crate) const CREATE: Pixel = rgb(0x12, 0xb6, 0x00);
pub(crate) const CREATE_HOVER: Pixel = rgb(0x0e, 0x92, 0x00);
pub(crate) const CREATE_CONTENT: Pixel = rgb(0x12, 0x18, 0x0f);

/// The tints of the kinds, carried by their icons alone (§2.4): 3D and scenes, the files of
/// code and data, audio, effects, controls, animation; the light, the camera, the player.
pub(crate) const TINT_SCENE: Pixel = rgb(0xca, 0x9f, 0x47);
pub(crate) const TINT_DATA: Pixel = rgb(0xa2, 0xbc, 0xd5);
pub(crate) const TINT_AUDIO: Pixel = rgb(0x37, 0xbe, 0x37);
pub(crate) const TINT_EFFECTS: Pixel = rgb(0xff, 0xbe, 0xd5);
pub(crate) const TINT_CONTROLS: Pixel = rgb(0x65, 0xa7, 0xfd);
pub(crate) const TINT_ANIMATION: Pixel = rgb(0x91, 0xf6, 0xa1);
/// The light wears the warning's ink (`--color-warning`), as the web editor inks its lights.
pub(crate) const TINT_LIGHT: Pixel = WARNING;
pub(crate) const TINT_CAMERA: Pixel = rgb(0xde, 0x92, 0x8a);
/// The player wears the accent's ink (`--color-accent-ink`).
pub(crate) const TINT_PLAYER: Pixel = ACCENT_INK;
pub(crate) const TINT_TRIGGER: Pixel = rgb(0x36, 0xb9, 0x98);
pub(crate) const TINT_GROUP: Pixel = MUTED;
/// The parts of an avatar: the arm its camera hangs from (the danger's ink), the capsule its body
/// is (the accent).
pub(crate) const TINT_ARM: Pixel = DANGER;
pub(crate) const TINT_BODY: Pixel = ACCENT;
/// The tints of the kinds of document beside those above, as the editor of the style inks their
/// icons: an interface, a sequence, a type of foliage, a sky, an image, a material, a layer of
/// distant scenery, a script.
pub(crate) const TINT_INTERFACE: Pixel = rgb(111, 236, 250);
pub(crate) const TINT_SEQUENCE: Pixel = rgb(212, 180, 253);
pub(crate) const TINT_FOLIAGE: Pixel = rgb(66, 219, 177);
pub(crate) const TINT_SKY: Pixel = rgb(54, 185, 152);
pub(crate) const TINT_IMAGE: Pixel = rgb(222, 140, 187);
pub(crate) const TINT_MATERIAL: Pixel = rgb(203, 143, 222);
pub(crate) const TINT_DISTANT: Pixel = rgb(255, 183, 118);
pub(crate) const TINT_CODE: Pixel = rgb(136, 179, 52);
/// The tile under the icon of a row of the palette: the tint at this share over the panel (15 %).
pub(crate) const TILE_SHARE: u8 = 38;

/// The sky of the view, at its top and at its horizon.
pub(crate) const SKY_TOP: Pixel = rgb(0x3d, 0x55, 0x75);
pub(crate) const SKY_HORIZON: Pixel = rgb(0x8c, 0x9c, 0xb0);
/// The light of everywhere, and of the sun, on a face of a box.
pub(crate) const AMBIENT: f32 = 0.38;
pub(crate) const DIFFUSE: f32 = 0.62;

/// The line of the content of the header at `scale` pixels to the point, in pixels: the air over
/// it from the top of the window, and its height. The line is a control high, centred in the bar
/// of the title of the window, where the buttons of the window are.
pub(crate) fn header_line(scale: f64) -> (i64, i64) {
    let (bar, line) = (px(TITLE_BAR, scale), px(CONTROL, scale));
    ((bar - line) / 2, line)
}

/// The band of the header at `scale`, in pixels: its line, with as much air under it as over it.
pub(crate) fn header_band(scale: f64) -> i64 {
    let (air, line) = header_line(scale);
    air + line + air
}

/// A rail of icons, its button, and the size of its icons (the editor of the style, comfortable).
pub(crate) const RAIL: f64 = 48.0;
pub(crate) const RAIL_BUTTON: f64 = 36.0;
pub(crate) const RAIL_ICON: f64 = 22.0;
/// The three buttons of the system of the main window, on the line of the content of the header:
/// how far a place read may be from its target and still be at it, half a point, under a pixel at
/// one pixel a point (`docs/design/presentation.md` 15.7).
pub(crate) const SYSTEM_BUTTONS_TOLERANCE: f64 = 0.5;
/// How much further the three buttons AppKit makes for the full screen (they alone, never the real
/// buttons of the window) sit from the top and from the starting side than the line of the header,
/// in points: the maintainer's choice of 2026-12-03, « c'est uniquement les faux qui doivent avoir
/// -4 quand tu quitte le fullscreen ».
pub(crate) const SYSTEM_BUTTONS_INSET: f64 = -4.0;
/// The band of the menu bar kept free at the top in the full screen of the system, painted black:
/// as the band the system leaves on a screen with a housing of a camera
/// (`docs/design/presentation.md` 16.7).
pub(crate) const MENU_BAND: Pixel = rgb(0, 0, 0);
/// A rail: the room at its bottom (none at its top: its first button level with the top of the
/// panels beside it), the space between two of its buttons, the room
/// at each side of the rule after the first button of its top group besides that space, and the
/// share of a button the rule spans.
pub(crate) const RAIL_SPACES: (f64, f64, f64, f64) = (6.0, 8.0, 4.0, 0.8);
/// The columns: the left one, the right one; the height of the low zone.
pub(crate) const LEFT_COLUMN: f64 = 320.0;
pub(crate) const RIGHT_COLUMN: f64 = 460.0;
pub(crate) const LOW_ZONE: f64 = 240.0;
/// The room under the panels, over the status bar. Over them there is none: they start right
/// under the band of the header, whose line has as much air under it as over it.
pub(crate) const COLUMNS_PADDING: f64 = 6.0;
/// The least a column or the low zone takes once resized.
pub(crate) const COLUMN_LEAST: f64 = 140.0;
/// The points a press of an arrow moves a handle between two zones by.
pub(crate) const SASH_STEP: f64 = 16.0;
/// The thumb of a bar of scrolling, laid over the content: its width, and under the pointer or
/// held; its least length; its space from the edge of the view; its ink, the text at this share
/// (35 %).
pub(crate) const SCROLL_THUMB: (f64, f64, f64, f64, u8) = (7.0, 11.0, 24.0, 2.0, 89);
/// The share of the right column its top half takes.
pub(crate) const RIGHT_SPLIT: f64 = 0.5;
/// The share of the left column its top half takes when its bottom half holds a panel too.
pub(crate) const LEFT_SPLIT: f64 = 0.5;
/// How far the pointer goes, in points, with the icon of a rail held, before the icon follows it:
/// short of that, the press is a click that opens or closes the panel.
pub(crate) const RAIL_DRAG_START: f64 = 4.0;
/// Where the icon of a rail carried would land: its dashes and their gaps, in points, and its
/// ground, the accent at this share (14 %).
pub(crate) const RAIL_SLOT: (f64, u8) = (3.0, 36);
/// How near, in points, the pointer carrying an icon must be to a place of a rail for the icon to
/// aim at it: two steps of an icon (a button and the space after it). Farther, nothing is aimed
/// at and the icon let go goes back.
pub(crate) const RAIL_AIM_REACH: f64 = 2.0 * (RAIL_BUTTON + RAIL_SPACES.1);
/// An empty place a rail offers while an icon is carried: its dashes the colour of the borders,
/// its ground the text at this share (about 5 %), fainter than the place aimed at.
pub(crate) const RAIL_EMPTY_SHARE: u8 = 12;
/// The zone of the window where the panel of the icon carried would open: its edge dashed in the
/// accent, its veil the accent at this share (about 10 %).
pub(crate) const ZONE_VEIL_SHARE: u8 = 26;
/// The ghost of the icon carried, holding its place on its rail while it is carried: its glyph
/// at this share over the ground of the rail (about 35 %), so the icons around it never move.
pub(crate) const RAIL_GHOST_SHARE: u8 = 90;
/// The share of the low band its start (the files) takes when its end (the log) is open too.
pub(crate) const LOW_SPLIT: f64 = 0.5;
/// The share of each end of the low band its first (left) half takes when its second holds a
/// panel too.
pub(crate) const LOW_HALF_SPLIT: f64 = 0.5;
/// The band of the tabs of documents: the tab and its air above and below.
pub(crate) const TAB: f64 = 40.0;
/// The button that closes a tab of a document: its side, and the room after it before the
/// padding of the tab.
pub(crate) const TAB_CLOSE: (f64, f64) = (16.0, 4.0);
/// One step of the indent of a tree.
pub(crate) const INDENT: f64 = 12.0;
/// A button in a row of a list (the eye).
pub(crate) const CONTROL_INLINE: f64 = 20.0;
/// Icons: in a menu or a row, on a button of a toolbar, on a tile.
pub(crate) const ICON_SMALL: f64 = 14.0;
pub(crate) const ICON_BAR: f64 = 16.0;
pub(crate) const ICON_TINY: f64 = 12.0;
/// An empty panel: its icon.
pub(crate) const ICON_EMPTY: f64 = 32.0;
/// A bubble of help: the space between it and its control, the space inside it across and down,
/// the widest it grows (its padding and its edges in).
pub(crate) const TOOLTIP: (f64, f64, f64, f64) = (8.0, 8.0, 4.0, 291.0);
/// The milliseconds the pointer rests on a control before its bubble of help shows (about half a
/// second, as measured on the web editor).
pub(crate) const TOOLTIP_DELAY: u64 = 500;
/// A menu: its least width, and its most height (beyond, it scrolls).
pub(crate) const MENU_LEAST: f64 = 176.0;
pub(crate) const MENU_MOST: f64 = 512.0;
/// The space between the words of a line of a menu and its shortcut: the space between the parts
/// of the line (8) and the room before the shortcut (12).
pub(crate) const MENU_SHORTCUT_GAP: f64 = 20.0;
/// The space inside a menu, around its rows; inside a toolbar.
pub(crate) const MENU_PADDING: f64 = 4.0;
/// Fixed (format): the side of the picture of a row of a menu of the system, in points: the
/// most the menus of macOS show of one (a larger one is shrunk to it); its glyph is
/// [`ICON_SMALL`], at its middle.
pub(crate) const SYSTEM_MENU_PICTURE: f64 = 18.0;
/// A search in a line of title, at most.
pub(crate) const HEADER_SEARCH: f64 = 260.0;
/// A button of a glyph with its words: the room at each end, and between the glyph and the words.
pub(crate) const LABELLED_TOOL: (f64, f64) = (6.0, 6.0);
/// A list of a bar of tools (`px-1`, `gap-0.5`): the room at each end, and between its glyph, its
/// value and its chevron.
pub(crate) const BAR_LIST: (f64, f64) = (4.0, 2.0);
/// The closed box of a list (`select select-sm`): the space between the end of its words and its
/// chevron, the words cut 28 from its end edge (`padding-inline-end: 1.75rem`) where the chevron,
/// 12 wide, stands 12 from it (`end-3`).
pub(crate) const LIST_CHEVRON_GAP: f64 = 4.0;
/// The column of the folders of the files.
pub(crate) const FOLDER_COLUMN: f64 = 200.0;
/// The foot of the content browser under its rule: its trail of folders and its count, as high
/// as a control (a line of small text, 6 above and under it).
pub(crate) const BROWSER_FOOT: f64 = CONTROL;
/// The columns of the list of the files, from the right: modified, size, type.
pub(crate) const FILE_COLUMNS: [f64; 3] = [100.0, 60.0, 300.0];
/// The mark of the axes at the bottom right of the view, as the web editor draws it (measured on
/// its image): the length of an arm, the radius of the disc of a positive axis (its letter in it)
/// and of the dot of a negative one, the thickness of an arm, in points; the opacity of a dot, out
/// of 255; where its middle is from the right and the bottom of the view, and where the readout of
/// the camera ends from them (its right, the middle of its line), in points.
pub(crate) const AXIS_MARK_ARM: f64 = 21.0;
pub(crate) const AXIS_MARK_DISC: f64 = 7.0;
pub(crate) const AXIS_MARK_DOT: f64 = 3.25;
pub(crate) const AXIS_MARK_LINE: f64 = 2.5;
pub(crate) const AXIS_MARK_DOT_OPACITY: u8 = 128;
pub(crate) const AXIS_MARK_FROM_END: (f64, f64) = (38.0, 53.0);
pub(crate) const CAMERA_READOUT_FROM_END: (f64, f64) = (7.0, 13.5);
/// The colors of the axes x, y and z.
pub(crate) const AXIS_COLORS: [Pixel; 3] = [AXIS_X, AXIS_Y, AXIS_Z];
/// The lists to choose from in the bars: the least width of a list of a line.
pub(crate) const CATEGORY_WIDTH: f64 = 100.0;
/// The bar of a collection on a line of its own under the title of a side panel (`px-2 py-1.5`):
/// the room at its sides, and above and under its controls.
pub(crate) const BAR_INLINE: (f64, f64) = (8.0, 6.0);
/// The step of a field of a position, in metres per point dragged, and its decimals.
pub(crate) const POSITION_STEP: f64 = 0.01;
pub(crate) const POSITION_DECIMALS: usize = 2;
/// The values the bar of the view starts on: the speed of the camera that flies and walks, in
/// metres a second (the web editor's), and the steps of an angle and of a scale, which the engine
/// does not use yet: the defaults of their settings.
pub(crate) const CAMERA_SPEED: f64 = 4.0;
pub(crate) const ANGLE_STEP: f64 = 15.0;
pub(crate) const SCALE_STEP: f64 = 0.1;
/// The step of the grid the bar of the view starts on, in metres, and the field of view, in
/// degrees (that of the view, `space::FIELD_OF_VIEW`).
pub(crate) const GRID_STEP: f64 = 0.5;
pub(crate) const FIELD_OF_VIEW_DEGREES: f64 = 50.0;
/// The camera of the view: the distance of its near plane (what is nearer is cut), in metres; the
/// point it turns around at the start, in metres; its turn around the vertical axis and its height
/// as an angle above the floor at the start, in radians, and its distance then, in metres; the
/// highest and lowest it goes, in radians (never straight above nor below); the nearest and
/// farthest it goes from its target, in metres; the factor of its distance at a step closer (a
/// key, a line of the wheel); the half side of the box an entity with no shape is framed in, in
/// metres.
pub(crate) const VIEW_NEAR: f64 = 0.1;
pub(crate) const CAMERA_TARGET: (f64, f64, f64) = (0.0, 0.5, 0.0);
pub(crate) const CAMERA_START: (f64, f64, f64) = (0.65, 0.38, 12.0);
pub(crate) const CAMERA_PITCH_MOST: f64 = 1.45;
pub(crate) const CAMERA_DISTANCES: (f64, f64) = (0.5, 150.0);
pub(crate) const CAMERA_ZOOM_FACTOR: f64 = 1.12;
pub(crate) const FRAME_SHAPELESS_HALF: f64 = 0.25;
/// How the mouse and the keys drive the camera, as the web editor's navigation does: the turn
/// around a drag of the whole height of the view (a full turn), in radians; the turn of the head
/// at a point dragged, in radians; the seconds of flight a point dragged walks (a hundred points
/// go as far as a second); the points dragged that bring the camera one step closer; how many
/// times faster Shift flies; the longest a step of a flight counts, in seconds (an image late
/// does not throw the camera away); the least and the most speed, in metres a second.
pub(crate) const ORBIT_TURN_PER_HEIGHT: f64 = std::f64::consts::TAU;
pub(crate) const LOOK_TURN_PER_POINT: f64 = 0.005;
pub(crate) const WALK_SECONDS_PER_POINT: f64 = 0.01;
pub(crate) const DOLLY_POINTS_PER_STEP: f64 = 60.0;
pub(crate) const FLY_BOOST: f64 = 3.0;
pub(crate) const FLY_STEP_MOST: f64 = 0.1;
pub(crate) const CAMERA_SPEED_BOUNDS: (f64, f64) = (0.5, 200.0);
/// The farthest the camera travels at a call of a command, each way, in metres: farther than any
/// world of the preview is wide (its floor ends long before).
pub(crate) const CAMERA_TRAVEL_MOST: f64 = 1.0e6;
/// The view in space: the height of the lines of the floor above the ground, in metres; where the
/// fixed light comes from (towards it) when the scene has no sun; past how many entities each is
/// drawn as a dot rather than a box (the boxes of millions, filled by the processor, would take
/// seconds an image); the side of such a dot and the thickness of the outline of the entity chosen,
/// in points; how near a handle of the entity chosen the mouse takes it, in points, as the web
/// editor's.
pub(crate) const FLOOR_LIFT: f64 = 0.01;
pub(crate) const LIGHT_TOWARDS: (f64, f64, f64) = (0.35, 1.0, 0.55);
pub(crate) const VIEW_BOXES_AT_MOST: u64 = 40_000;
pub(crate) const VIEW_DOT_POINTS: f64 = 1.0;
pub(crate) const VIEW_CHOSEN_POINTS: f64 = 2.0;
pub(crate) const HANDLE_GRAB_POINTS: f64 = 5.0;
/// The lines of the lists of the bar of the view: the speeds of the camera (metres a second), the
/// fields of view and the steps of an angle (degrees), the steps of the grid (metres) and of a
/// scale (times).
pub(crate) const CAMERA_SPEEDS: [f64; 5] = [1.0, 2.0, 4.0, 8.0, 16.0];
/// The decimals a speed of the camera is written with at least, as the web editor's bar writes it
/// (« 4,0 m/s »).
pub(crate) const CAMERA_SPEED_DECIMALS: usize = 1;
pub(crate) const FIELDS_OF_VIEW: [f64; 4] = [30.0, 50.0, 70.0, 90.0];
pub(crate) const GRID_STEPS: [f64; 6] = [0.1, 0.25, 0.5, 1.0, 2.0, 5.0];
pub(crate) const ANGLE_STEPS: [f64; 6] = [5.0, 10.0, 15.0, 30.0, 45.0, 90.0];
pub(crate) const SCALE_STEPS: [f64; 5] = [0.05, 0.1, 0.25, 0.5, 1.0];
/// Two numbers of the bars closer than this are the same.
pub(crate) const NUMBER_EPSILON: f64 = 1e-9;
/// The least size of the window, in points (§1.3): the self-test, which tries smaller sizes, goes
/// under it.
pub(crate) const WINDOW_LEAST: (f64, f64) = (1280.0, 720.0);
/// The window of settings (§4.12, `WindowSize` of the editor of the style): the size it opens at,
/// and the least the system lets it be resized to, in points.
pub(crate) const SETTINGS_WINDOW: (f64, f64) = (760.0, 540.0);
pub(crate) const SETTINGS_WINDOW_LEAST: (f64, f64) = (560.0, 420.0);
/// A panel in a window of its own: the least the system lets the window be resized to, in
/// points; the least of it, in points across and down, that must show on some screen plugged
/// in, else it is brought onto the first; and how far from the left and the top of the main
/// window one opens whose panel was in no zone shown, and its size then (one whose panel was
/// shown opens where the panel stood, at its size).
pub(crate) const PANEL_WINDOW_LEAST: (f64, f64) = (240.0, 160.0);
pub(crate) const PANEL_WINDOW_SHOWN: f64 = 40.0;
pub(crate) const PANEL_WINDOW_OFFSET: (f64, f64) = (80.0, 80.0);
pub(crate) const PANEL_WINDOW: (f64, f64) = (360.0, 520.0);
/// The other windows of the editor (`WindowSize` of the editor of the style), each the size it
/// opens at and the least it is resized to, in points: the modules, a new document, the licences.
pub(crate) const MODULES_WINDOW: ((f64, f64), (f64, f64)) = ((640.0, 560.0), (420.0, 320.0));
pub(crate) const NEW_DOCUMENT_WINDOW: ((f64, f64), (f64, f64)) = ((860.0, 680.0), (720.0, 520.0));
pub(crate) const LICENCES_WINDOW: ((f64, f64), (f64, f64)) = ((720.0, 600.0), (480.0, 360.0));
/// The window « About », and the least it is resized to (points).
pub(crate) const ABOUT_WINDOW: ((f64, f64), (f64, f64)) = ((420.0, 360.0), (360.0, 320.0));
/// The side of the mark of the program in « About » (points).
pub(crate) const ABOUT_MARK: f64 = 72.0;
/// The mark of the program, provisional: the share of its side its corners are rounded by, and
/// the share the cube at its middle takes.
pub(crate) const APP_MARK: (f64, f64) = (0.225, 0.6);
/// The columns of the table of the licences after the name: the version, the licence.
pub(crate) const LICENCE_COLUMNS: [f64; 2] = [90.0, 200.0];
/// The list of the categories of a window (its pages, the kinds of a new document): its width,
/// the space inside it, and the space a line of the pages of the settings keeps before its words
/// (those of a new document keep the space of a field).
pub(crate) const NAV: (f64, f64, f64) = (224.0, 8.0, 12.0);
/// The side of a tile of a template of a new document.
pub(crate) const TEMPLATE_TILE: f64 = 96.0;
/// The window of a new document: the space above the button that makes a project and the margin
/// under it, the space under the title of a page, between a caption and its field, and between
/// two fields (the browser of folders takes what is left over the foot).
pub(crate) const NEW_DOCUMENT_GAPS: (f64, f64, f64, f64, f64) = (16.0, 20.0, 16.0, 6.0, 12.0);
/// The library: the column of its kinds (its share of the panel, at least and at most, in
/// points), the side of a tile of a template, the column of what is chosen, in points.
pub(crate) const LIBRARY_KINDS: (f64, f64, f64) = (0.22, 144.0, 224.0);
pub(crate) const LIBRARY_TILE: f64 = 80.0;
pub(crate) const LIBRARY_PREVIEW: f64 = 240.0;
/// The glyph of the kind of a template on its picture, in points.
pub(crate) const PREVIEW_GLYPH: f64 = 48.0;
/// A switch: its width.
pub(crate) const TOGGLE_WIDTH: f64 = 26.0;

/// The width of every edge and every rule, in points: one point, as the web editor's (two pixels
/// on a screen of two pixels to the point).
pub(crate) const EDGE: f64 = 1.0;
/// The rule parting two groups of a row (the bar of the view, the figures of the readout of the
/// header), in points: the space on each side of it, and its length across the row; an edge wide,
/// as the web editor's (`mx-1 h-4 w-px`).
pub(crate) const PARTING: (f64, f64) = (4.0, 16.0);

/// The share of the width of a line of property its name takes, and at most, in points.
pub(crate) const LABEL_SHARE: f64 = 0.3;
pub(crate) const LABEL_MAX: f64 = 200.0;

/// The five columns of a line of property, after the web editor's: the name (above), the box of
/// the glyph of what a chooser holds (a control square), the control, the room of the tools of a
/// chooser, and the end that keeps room for so many buttons a control square each. The glyph and
/// the tools are open only in a panel where a line holds a file; each width is a value here, so
/// that a change of the web is a change of a value.
pub(crate) const FIELD_GLYPH: f64 = CONTROL;
/// The space between the columns of a chooser and between its tools, in points.
pub(crate) const FIELD_GAP: f64 = 4.0;
/// The tools a chooser keeps room for (take from the browser, show in it, open it), and the side
/// of the slot of each, in points.
pub(crate) const FIELD_TOOLS: i64 = 3;
pub(crate) const FIELD_TOOL: f64 = CONTROL;
/// The buttons the end of a line keeps room for (padlock and reset).
pub(crate) const LINE_ACTIONS: i64 = 2;
/// The width of the lines of a section, in points, at the normal and at the dense density, under
/// which the fields of a file of the section keep the room of one tool and fold their three into
/// one « ⋯ »: the name of a file keeps 60 points of text beside its glyph and three tools (the
/// web editor's `@container` rule, worked out in `index-components.css`).
pub(crate) const FIELD_FOLD_ROW: (f64, f64) = (419.0, 388.0);
/// The width of the lines of a section, in points, at the normal and at the dense density, under
/// which a plain list gives way of its glyph and fills its control: its choice keeps 60 points of
/// text beside the box of the glyph (the same rule of the web editor's).
pub(crate) const FIELD_YIELD_ROW: (f64, f64) = (282.0, 268.0);

/// How far the pointer moves, in points, before a press on a number or on the box of a slider
/// becomes a drag (the web editor's `SCRUB_SLACK`).
pub(crate) const DRAG_SLACK: f64 = 4.0;
/// The steps a page key moves the box of a slider, and Shift an arrow (the web editor's
/// `FAST_MULTIPLIER`).
pub(crate) const FAST_STEPS: f64 = 10.0;

/// The band of an axis at the start of a field, in points.
pub(crate) const AXIS_BAND: f64 = 2.0;

/// The pixels of `points` points at `scale` pixels to the point, at least one.
pub(crate) fn px(points: f64, scale: f64) -> i64 {
    (points * scale).round().max(1.0) as i64
}

// The lines of the lists, the head of a panel, the cards, the fields and the lines of a window,
// as measured in the web editor (its stylesheets, its components), in points.

/// A line with a tile (a picture, a title, a sentence): its height (`--sc-row-media`).
pub(crate) const TILE_ROW: f64 = 48.0;
/// The tile of such a line and its glyph (`IconTile`).
pub(crate) const TILE_MARK: (f64, f64) = (32.0, 18.0);
/// The space between two lines of a list under a head (the list of a category).
pub(crate) const ROW_GAP: f64 = 4.0;
/// The space the ground of a row of a tree keeps clear above and under it (the item of a tree).
pub(crate) const ROW_CLEAR: f64 = 1.0;
/// The space a list under a head keeps at its start and at its end, besides the room of its bar.
pub(crate) const LIST_INSET: (f64, f64) = (12.0, 4.0);
/// The space under the last line of a section, above the rule of the next.
pub(crate) const SECTION_FOOT: f64 = 8.0;
/// The head of a panel: the space before its title and after its last button (`--pnl-*`).
pub(crate) const PANEL_HEAD_INSET: (f64, f64) = (12.0, 6.0);
/// The space between two buttons of the head of a panel.
pub(crate) const PANEL_HEAD_GAP: f64 = 2.0;
/// The rule before the button that closes a panel: its height and the space at each side.
pub(crate) const PANEL_HEAD_RULE: (f64, f64) = (16.0, 4.0);
/// A card of a template of a new document: its glyph, the space between two cards and between its
/// glyph and its name, the space inside it.
pub(crate) const CARD: (f64, f64, f64) = (32.0, 6.0, 8.0);
/// The space between the chevron or the glyph of the name of a line of property and the name.
pub(crate) const LABEL_GLYPH_GAP: f64 = 6.0;
/// A button of a glyph in a line of a window (the reset of a setting: `btn-xs`).
pub(crate) const WINDOW_BUTTON: f64 = 24.0;
/// The words that explain a line of a window: the text at this share over the ground (70 %).
pub(crate) const CAPTION_SHARE: u8 = 179;
/// A round of a list of answers of a window (`radio-sm`, the side of a box to check): its drop
/// under the top of the line of its words (`mt-0.5`), the radius of its dot as a share of its side,
/// and the share of the text over the ground in its edge at rest (a fifth).
pub(crate) const ROUND: (f64, f32, u8) = (2.0, 0.25, 51);
/// The glyph in the frame of a picture that has none: the muted ink at this share (30 %).
pub(crate) const PICTURE_GLYPH_SHARE: u8 = 77;
/// The space between the name of a field of a form of a window and the field under it.
pub(crate) const FIELD_LABEL_GAP: f64 = 6.0;
/// The space between the edge of a field of text or of a number and its words (`input`).
pub(crate) const INPUT_PADDING: f64 = 12.0;
/// The controls of a line of a setting, each at the end of its line at a width of its own: a list
/// as wide as its widest choice up to the most (`max-w-xs`), a field of text or of a number
/// (the width of the web editor's field that sets none, measured on `10-reglages-03-projet.png`),
/// a slider and its value after it (`w-40`, `w-10`), a button of a shortcut (`w-40`), the swatch
/// of a colour (`w-16`).
pub(crate) const SETTING_CONTROL_MOST: f64 = 320.0;
pub(crate) const SETTING_FIELD: f64 = 150.0;
pub(crate) const SETTING_SLIDER: (f64, f64) = (160.0, 40.0);
pub(crate) const SHORTCUT_BUTTON: f64 = 160.0;
pub(crate) const SETTING_SWATCH: f64 = 64.0;
/// A quiet button (`btn`, the shortcut of a setting): its ground the panel's; under the pointer,
/// black at this share over it (7 %).
pub(crate) const QUIET_HOVER_SHARE: u8 = 18;
/// The space between the edge of a search of a panel and its words, its lens before them
/// (`SearchField`: the lens at 8, `start-2`; the words at 28, `ps-7`).
pub(crate) const SEARCH_INSET: f64 = 28.0;
/// The edge of a field at rest: this ink at this share over the surface (20 %).
pub(crate) const FIELD_EDGE: (Pixel, u8) = (rgb(0xe1, 0xe1, 0xe6), 51);
/// A column of folders (`--sc-folder-column`), and the least height of their frame.
pub(crate) const FOLDER_COLUMNS: (f64, f64) = (160.0, 192.0);

// The other measures of the controls, the lists, the tabs and the windows, in points.

/// The space between the edge of a field and its text.
pub(crate) const FIELD_PADDING: f64 = 8.0;
/// The space between two lines of a menu.
pub(crate) const MENU_GAP: f64 = 2.0;
/// A slider: the height of its rail, the diameter of its thumb.
pub(crate) const SLIDER: (f64, f64) = (4.0, 14.0);
/// The room a list that scrolls keeps at its end, for the bar drawn over it.
pub(crate) const SCROLL_ROOM: f64 = 8.0;
/// The shadow of a bar of tools: its blur and its drop (the chart's `0 1px 2px`).
pub(crate) const FURNITURE_SHADOW_BLUR: f64 = 2.0;
pub(crate) const FURNITURE_SHADOW_DROP: f64 = 1.0;
/// A tab of a document: the space around it, down and across, and inside it, across.
pub(crate) const TAB_MARGIN: (f64, f64) = (6.0, 2.0);
pub(crate) const TAB_PADDING: f64 = 4.0;
/// The space inside a line of a list across, and around the tile of a line.
pub(crate) const ROW_PADDING: f64 = 4.0;
/// The width of a readout at the end of a line.
pub(crate) const READOUT_WIDTH: f64 = 56.0;
/// The swatch of a color: its width, and the space inside it.
pub(crate) const SWATCH: (f64, f64) = (32.0, 2.0);
/// The picker of a color: its width, the height of its square, the height of its band of hues.
pub(crate) const PICKER: (f64, f64, f64) = (224.0, 140.0, 12.0);
/// A bar of progress: its height, and its width in an empty panel; the width of the bar of a task
/// in the status bar.
pub(crate) const PROGRESS: (f64, f64) = (4.0, 160.0);
pub(crate) const STATUS_PROGRESS: f64 = 48.0;
/// The widest a sentence of an empty panel runs.
pub(crate) const EMPTY_WIDTH: f64 = 224.0;
/// The space above and under a line of a setting.
pub(crate) const SETTING_PADDING: f64 = 12.0;
/// The diameter of the mark of a value changed from its default.
pub(crate) const MODIFIED_MARK: f64 = 6.0;
/// The space at each end of a chip; across and down inside a tag.
pub(crate) const CHIP_PADDING: f64 = 8.0;
pub(crate) const TAG_PADDING: (f64, f64) = (8.0, 4.0);
/// The widest the legend of a page runs before it wraps.
pub(crate) const LEGEND_WIDTH: f64 = 512.0;
/// A dialog: its width, and the space inside it.
pub(crate) const DIALOG: (f64, f64) = (420.0, 16.0);
/// The side of a swatch of a palette.
pub(crate) const PALETTE_SWATCH: f64 = 20.0;
/// A tile of a grid: its side, its least and its greatest, and the step a press on smaller or
/// larger changes it by.
pub(crate) const TILE: (f64, f64, f64) = (96.0, 64.0, 208.0);
pub(crate) const TILE_STEP: f64 = 24.0;
/// The search in the title of a panel: its width, and the least it shrinks to.
pub(crate) const PANEL_SEARCH: (f64, f64) = (280.0, 140.0);
/// The outline of a zone of a list a drag is over (also the rule of insertion), besides the edge of
/// a place.
pub(crate) const DROP_EDGE: f64 = 2.0;
