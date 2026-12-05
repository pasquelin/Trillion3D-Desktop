//! The look of the window, in one place: the colours and the measures of the style of the editor
//! (dark theme). The window is a mid-grey frame on which darker rounded panels rest; the view is
//! lighter than the panels, a place of work rather than a panel. Grey and one blue: colour shows
//! only for the accent (what is chosen, what is lit), the states, and the axes.
//!
//! Measures are in points; [`px`] gives them in pixels at a density.

use t3dd_controls::canvas::{Pixel, rgb, rgb_word};
use t3dd_controls::theme as chart;
pub(crate) use t3dd_controls::theme::{
    CONTROL, EDGE, GAP, GUTTER, ICON_SMALL, ICON_TINY, RADIUS_LARGE, RAIL_BUTTON, TITLE_BAR, px,
};

// The colours of the chart the editor draws with besides the controls, in its pixels: their one
// value is the controls' default (`t3dd_controls::theme`).
pub(crate) const TEXT: Pixel = rgb_word(chart::TEXT);
pub(crate) const MUTED: Pixel = rgb_word(chart::MUTED);
pub(crate) const ELEVATED: Pixel = rgb_word(chart::ELEVATED);
pub(crate) const ACCENT: Pixel = rgb_word(chart::ACCENT);
pub(crate) const DANGER: Pixel = rgb_word(chart::DANGER);
pub(crate) const WARNING: Pixel = rgb_word(chart::WARNING);
pub(crate) const AXIS_X: Pixel = rgb_word(chart::AXIS_X);
pub(crate) const AXIS_Z: Pixel = rgb_word(chart::AXIS_Z);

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

/// The accent written as text, a link: lighter than the accent, to be read on the panel
/// (`--color-accent-ink`).
pub(crate) const ACCENT_INK: Pixel = rgb(0x61, 0x93, 0xf3);

pub(crate) const SUCCESS: Pixel = rgb(0x57, 0xa7, 0x73);

/// The handles that move the entity chosen in the view, as the web editor's: each axis in its pure
/// color, the handle under the pointer or dragged in yellow.
pub(crate) const HANDLE_X: Pixel = rgb(0xff, 0x00, 0x00);
pub(crate) const HANDLE_Y: Pixel = rgb(0x00, 0xff, 0x00);
pub(crate) const HANDLE_Z: Pixel = rgb(0x00, 0x00, 0xff);
pub(crate) const HANDLE_LIT: Pixel = rgb(0xff, 0xff, 0x00);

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

/// The space inside a panel, and at the sides of a bar.
pub(crate) const INSET: f64 = 8.0;
/// The space above the first line of the properties of a panel, under its head.
pub(crate) const LINES_TOP: f64 = 4.0;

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
/// The share of the right column its top half takes.
pub(crate) const RIGHT_SPLIT: f64 = 0.5;
/// The share of the left column its top half takes when its bottom half holds a panel too.
pub(crate) const LEFT_SPLIT: f64 = 0.5;
/// How far the pointer goes, in points, with the icon of a rail held, before the icon follows it:
/// short of that, the press is a click that opens or closes the panel.
pub(crate) const RAIL_DRAG_START: f64 = 4.0;
/// How near, in points, the pointer carrying an icon must be to a place of a rail for the icon to
/// aim at it: two steps of an icon (a button and the space after it). Farther, nothing is aimed
/// at and the icon let go goes back.
pub(crate) const RAIL_AIM_REACH: f64 = 2.0 * (RAIL_BUTTON + RAIL_SPACES.1);
/// The share of the low band its start (the files) takes when its end (the log) is open too.
pub(crate) const LOW_SPLIT: f64 = 0.5;
/// The share of each end of the low band its first (left) half takes when its second holds a
/// panel too.
pub(crate) const LOW_HALF_SPLIT: f64 = 0.5;
/// The band of the tabs of documents: the tab and its air above and below.
pub(crate) const TAB: f64 = 40.0;
/// Fixed (format): the side of the picture of a row of a menu of the system, in points: the
/// most the menus of macOS show of one (a larger one is shrunk to it); its glyph is
/// [`ICON_SMALL`], at its middle.
pub(crate) const SYSTEM_MENU_PICTURE: f64 = 18.0;
/// The column of the folders of the files.
pub(crate) const FOLDER_COLUMN: f64 = 200.0;
/// The foot of the file browser under its rule: its trail of folders and its count, as high
/// as a control (a line of small text, 6 above and under it).
pub(crate) const BROWSER_FOOT: f64 = CONTROL;
/// The columns of the list of the files, from the right: modified, size, type.
pub(crate) const FILE_COLUMNS: [f64; 3] = [100.0, 60.0, 300.0];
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
/// The lines of the lists of the bar of the view: the speeds of the camera (metres a second, the
/// twelve of the web editor, each inside `CAMERA_SPEED_BOUNDS`, rising), the fields of view and the
/// steps of an angle (degrees), the steps of the grid (metres) and of a scale (times).
pub(crate) const CAMERA_SPEEDS: [f64; 12] = [
    0.5, 1.0, 2.0, 4.0, 8.0, 12.0, 16.0, 20.0, 50.0, 75.0, 100.0, 200.0,
];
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
/// The columns of the table of the licences after the name: the version, the licence.
pub(crate) const LICENCE_COLUMNS: [f64; 2] = [90.0, 200.0];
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

// The lines of the lists, the head of a panel, the cards, the fields and the lines of a window,
// as measured in the web editor (its stylesheets, its components), in points.

// The other measures of the controls, the lists, the tabs and the windows, in points.

#[cfg(test)]
mod tests {
    use super::*;

    /// The accent's ink and the warning are the web editor's tokens (`--color-accent-ink`,
    /// `--color-warning`), one each: the player and the light of the tree wear them, the warning
    /// as the controls draw it (lot E1b, editeur.md amendment 2, point 3.4).
    #[test]
    fn the_ink_of_the_accent_and_the_warning_are_the_web_s_tokens_worn_by_the_player_and_the_light()
    {
        let look = crate::test_kit::look(1.0);
        assert_eq!(look.warning, rgb(0xe0, 0xa3, 0x50));
        assert_eq!(ACCENT_INK, rgb(0x61, 0x93, 0xf3));
        assert_eq!(TINT_PLAYER, ACCENT_INK);
        assert_eq!(TINT_LIGHT, look.warning);
    }

    /// The band of the tabs of documents is the one the controls' tests lay the tabs in (their
    /// `TAB_BAND`, 40 points): the tab and its air above and below.
    #[test]
    fn the_band_of_the_tabs_of_documents_is_the_one_the_tabs_are_tried_in() {
        assert_eq!(px(TAB, 1.0), 40);
    }
}
