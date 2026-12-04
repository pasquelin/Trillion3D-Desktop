//! The icons of the window: the glyphs of the set the web editor draws with, Material Design Icons
//! (their outlines in [`glyphs`], on a square of 24 units, in outline as the chart asks:
//! `docs/references/trillion3d-interface.md`, §2.9). Each outline is read ([`outline`]), scaled to
//! the size asked and filled by its coverage, smoothed, in the color asked.
//!
//! Sizes of the chart, in points: 12 (ticks of menus, small chevrons), 14 (rows of trees, menus,
//! buttons of a header), 16 (buttons of a toolbar), 22 (rails), 32 (an empty panel). Color: `muted`
//! at rest, `text` when hovered or active. The caller gives the size in pixels of the screen.
//!
//! Through an [`IconCache`] (the one [`crate::text::Text`] holds), an icon is filled once at each
//! size: its outline read and filled the first time (its pixels, and the pieces of its outline),
//! then only mixed (its pixels alone), with no allocation. Drawn without it ([`draw`]), it is
//! filled each time, into room kept from one time to the next.

mod glyphs;
mod outline;

use std::cell::RefCell;

use ab_glyph_rasterizer::{Rasterizer, point};

use crate::canvas::{Canvas, Pixel, mix};
use outline::Piece;

/// Fixed (format): the side of the square the outlines are drawn on, in units.
const GRID: f32 = 24.0;

/// Fixed (geometry): the pixels of room around the square while an icon is filled, so that an
/// edge on a side of the square stays inside the grid of the filling.
const MARGIN: usize = 1;

/// An icon.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Icon {
    /// Add.
    Plus,
    /// Close.
    Close,
    /// Fold all.
    Collapse,
    /// Open all.
    Expand,
    /// Search: a lens.
    Search,
    /// A closed branch.
    ChevronRight,
    /// An open branch.
    ChevronDown,
    /// Sorted up; a branch to fold up.
    ChevronUp,
    /// Shown.
    Eye,
    /// Hidden.
    EyeOff,
    /// A scene: a cube in the corners of a frame that aims at it.
    Scene,
    /// An image.
    Picture,
    /// A cube.
    Cube,
    /// A sphere.
    Sphere,
    /// A directional light: a sun.
    Sun,
    /// A camera.
    Camera,
    /// A folder.
    Folder,
    /// The folder of the home of a project: a folder with a house in it.
    FolderHome,
    /// A file.
    File,
    /// Settings: a gear.
    Settings,
    /// Select: a pointer.
    Select,
    /// Move: four arrows.
    Move,
    /// Scale: a small box and the larger one it grows to.
    Scale,
    /// A grid.
    Grid,
    /// An angle.
    Angle,
    /// Play.
    Play,
    /// Stop.
    Stop,
    /// The tree of the scene.
    Tree,
    /// Properties: sliders.
    Properties,
    /// Create: shapes and a plus.
    Create,
    /// The drawer of the files: folders stacked.
    Files,
    /// The log: lines in a sheet.
    Log,
    /// Filter: three lines, each shorter than the one above.
    Filter,
    /// A list.
    ListView,
    /// A choice in a list.
    ListChoice,
    /// Tiles.
    GridView,
    /// Back.
    ArrowLeft,
    /// Forward.
    ArrowRight,
    /// Up to the parent.
    ArrowUp,
    /// More: three dots.
    More,
    /// Delete: a bin.
    Trash,
    /// A point light: a bulb that shines.
    Bulb,
    /// The start of the player: a person.
    Person,
    /// An arm of camera: an arrow across.
    ArrowDiagonal,
    /// A capsule.
    Capsule,
    /// A trigger: a target.
    Crosshair,
    /// A spotlight: a lamp and its beam.
    Spotlight,
    /// An ambient light: bulbs together.
    AmbientLight,
    /// An empty square.
    Square,
    /// A magnet.
    Magnet,
    /// A gamepad.
    Gamepad,
    /// Statistics: a dial.
    Gauge,
    /// History: a clock and its arrow.
    History,
    /// An alert: a ring with its mark.
    Alert,
    /// A cloud.
    Cloud,
    /// A favorite: a star.
    Star,
    /// A library: books.
    Library,
    /// A spark.
    Sparkle,
    /// The speed of the camera: a person running.
    Walk,
    /// The field of view: an aperture.
    Aperture,
    /// Snapping onto a surface: an arrow down onto a line.
    Anchor,
    /// The mode of selection: a dashed box.
    SelectBox,
    /// Collections: stacked cards, a bookmark on them.
    Collections,
    /// A new folder.
    FolderPlus,
    /// A folder taken away: a folder with a cross by it.
    FolderRemove,
    /// A folder open.
    FolderOpen,
    /// Many folders.
    FolderStack,
    /// Code: braces.
    Code,
    /// Audio: a speaker.
    Audio,
    /// Effects: sparks.
    Effects,
    /// Controls: a gamepad.
    Controls,
    /// A mesh: a hexagon.
    Hexagon,
    /// Dropping onto the ground: an arrow down onto a line.
    Ground,
    /// The assistant: the head of a robot.
    Bot,
    /// A tick: a chosen line of a menu, a box checked.
    Check,
    /// A dash: a box neither checked nor clear.
    Minus,
    /// Back to the default: a turning arrow round a point.
    Reset,
    /// Proportions kept: two links of a chain joined.
    Link,
    /// Proportions free: two links of a chain, struck through.
    LinkOff,
    /// An axis held: a padlock shut.
    Padlock,
    /// An axis free: a padlock open, its shackle lifted.
    PadlockOpen,
    /// Every line swept away: a bin, and the lines it takes beside it.
    Sweep,
    /// Done: a ring and its tick.
    Done,
    /// A warning: a triangle and its mark.
    Warning,
    /// The views of the engine: layers, and a lens over their corner.
    LayersSearch,
    /// Shapes to place: a triangle, a square and a circle.
    Shapes,
    /// Objects to place: a square, a circle, a triangle and a plus.
    PlaceShapes,
    /// Navigating the 3D view: the letters 3 and D.
    ThreeD,
    /// Turning, about the axes of a transform: three arrows from one point.
    Axes,
    /// The space of the handles, its axes held: three arrows and a padlock.
    AxesLocked,
    /// A copy: a sheet over the corner of another.
    Copy,
    /// Framing: four corners.
    CropFree,
    /// Isolating: an eye, a tick at its lower right.
    EyeCheck,
    /// Renaming: a pencil over a line.
    Rename,
    /// Cutting: a pair of scissors.
    Scissors,
    /// The clipboard: a board, its clip at the top.
    Clipboard,
    /// What hangs under a row at every level: a branch going down by steps.
    Descendants,
    /// The same kind: boxes in a dashed square.
    DotGrid,
    /// Finding among the files: a folder, a lens over its corner.
    FolderSearch,
    /// Piloting: an airplane.
    Airplane,
    /// Played from the eyes of the avatar: a person, an eye at its foot.
    PersonEye,
    /// Played from behind the avatar: a person in a camera.
    CameraPerson,
    /// Played from above: a map folded in three.
    MapFolded,
    /// Played at the wheel: a car.
    Car,
    /// Played in the air: an airplane leaving its runway.
    AirplaneTakeoff,
    /// The scene opened last: a file, a clock over its corner.
    FileClock,
}

impl Icon {
    /// The chevron before a branch, down when `open`, right when folded: one choice for every
    /// tree, list of pages and section that folds.
    pub(crate) const fn fold(open: bool) -> Self {
        if open {
            Self::ChevronDown
        } else {
            Self::ChevronRight
        }
    }

    /// Every icon, in order: the tests draw each.
    #[cfg(test)]
    pub(crate) const ALL: [Self; 106] = [
        Self::Plus,
        Self::Close,
        Self::Collapse,
        Self::Expand,
        Self::Search,
        Self::ChevronRight,
        Self::ChevronDown,
        Self::ChevronUp,
        Self::Eye,
        Self::EyeOff,
        Self::Scene,
        Self::Picture,
        Self::Cube,
        Self::Sphere,
        Self::Sun,
        Self::Camera,
        Self::Folder,
        Self::FolderHome,
        Self::File,
        Self::Settings,
        Self::Select,
        Self::Move,
        Self::Scale,
        Self::Grid,
        Self::Angle,
        Self::Play,
        Self::Stop,
        Self::Tree,
        Self::Properties,
        Self::Create,
        Self::Files,
        Self::Log,
        Self::Filter,
        Self::ListView,
        Self::ListChoice,
        Self::GridView,
        Self::ArrowLeft,
        Self::ArrowRight,
        Self::ArrowUp,
        Self::More,
        Self::Trash,
        Self::Bulb,
        Self::Person,
        Self::ArrowDiagonal,
        Self::Capsule,
        Self::Crosshair,
        Self::Spotlight,
        Self::AmbientLight,
        Self::Square,
        Self::Magnet,
        Self::Gamepad,
        Self::Gauge,
        Self::History,
        Self::Alert,
        Self::Cloud,
        Self::Star,
        Self::Library,
        Self::Sparkle,
        Self::Walk,
        Self::Aperture,
        Self::Anchor,
        Self::SelectBox,
        Self::Collections,
        Self::FolderPlus,
        Self::FolderRemove,
        Self::FolderOpen,
        Self::FolderStack,
        Self::Code,
        Self::Audio,
        Self::Effects,
        Self::Controls,
        Self::Hexagon,
        Self::Ground,
        Self::Bot,
        Self::Check,
        Self::Minus,
        Self::Reset,
        Self::Link,
        Self::LinkOff,
        Self::Padlock,
        Self::PadlockOpen,
        Self::Sweep,
        Self::Done,
        Self::Warning,
        Self::LayersSearch,
        Self::Shapes,
        Self::PlaceShapes,
        Self::ThreeD,
        Self::Axes,
        Self::AxesLocked,
        Self::Copy,
        Self::CropFree,
        Self::EyeCheck,
        Self::Rename,
        Self::Scissors,
        Self::Clipboard,
        Self::Descendants,
        Self::DotGrid,
        Self::FolderSearch,
        Self::Airplane,
        Self::PersonEye,
        Self::CameraPerson,
        Self::MapFolded,
        Self::Car,
        Self::AirplaneTakeoff,
        Self::FileClock,
    ];
}

/// The outline of `icon`: the path data of its glyph, on the square of 24. Each is the glyph the
/// web editor draws for the same thing, named in [`glyphs`].
const fn outline_of(icon: Icon) -> &'static str {
    match icon {
        Icon::Plus => glyphs::PLUS,
        Icon::Close => glyphs::CLOSE,
        Icon::Collapse => glyphs::UNFOLD_LESS_HORIZONTAL,
        Icon::Expand => glyphs::UNFOLD_MORE_HORIZONTAL,
        Icon::Search => glyphs::MAGNIFY,
        Icon::ChevronRight => glyphs::CHEVRON_RIGHT,
        Icon::ChevronDown => glyphs::CHEVRON_DOWN,
        Icon::ChevronUp => glyphs::CHEVRON_UP,
        Icon::Eye => glyphs::EYE,
        Icon::EyeOff => glyphs::EYE_OFF_OUTLINE,
        Icon::Scene => glyphs::CUBE_SCAN,
        Icon::Picture => glyphs::IMAGE_OUTLINE,
        Icon::Cube => glyphs::CUBE,
        Icon::Sphere => glyphs::SPHERE,
        Icon::Sun => glyphs::WEATHER_SUNNY,
        Icon::Camera => glyphs::VIDEO_OUTLINE,
        Icon::Folder => glyphs::FOLDER_OUTLINE,
        Icon::FolderHome => glyphs::FOLDER_HOME_OUTLINE,
        Icon::File => glyphs::FILE_OUTLINE,
        Icon::Settings => glyphs::COG,
        Icon::Select => glyphs::CURSOR_DEFAULT_OUTLINE,
        Icon::Move => glyphs::ARROW_ALL,
        Icon::Scale => glyphs::RESIZE,
        Icon::Grid => glyphs::GRID,
        Icon::Angle => glyphs::ANGLE_ACUTE,
        Icon::Play => glyphs::PLAY,
        Icon::Stop => glyphs::STOP,
        Icon::Tree => glyphs::FILE_TREE_OUTLINE,
        Icon::Properties => glyphs::TUNE_VARIANT,
        Icon::Create | Icon::PlaceShapes => glyphs::SHAPE_PLUS_OUTLINE,
        Icon::Files | Icon::FolderStack => glyphs::FOLDER_MULTIPLE_OUTLINE,
        Icon::Log => glyphs::TEXT_BOX_OUTLINE,
        Icon::Filter => glyphs::FILTER_VARIANT,
        Icon::ListView => glyphs::FORMAT_LIST_BULLETED,
        Icon::ListChoice => glyphs::FORM_DROPDOWN,
        Icon::GridView => glyphs::VIEW_GRID_OUTLINE,
        Icon::ArrowLeft => glyphs::ARROW_LEFT,
        Icon::ArrowRight => glyphs::ARROW_RIGHT,
        Icon::ArrowUp => glyphs::ARROW_UP,
        Icon::More => glyphs::DOTS_HORIZONTAL,
        Icon::Trash => glyphs::TRASH_CAN_OUTLINE,
        Icon::Bulb => glyphs::LIGHTBULB_ON,
        Icon::Person => glyphs::ACCOUNT_OUTLINE,
        Icon::ArrowDiagonal => glyphs::ARROW_TOP_RIGHT_THIN,
        Icon::Capsule => glyphs::PILL,
        Icon::Crosshair => glyphs::TARGET,
        Icon::Spotlight => glyphs::SPOTLIGHT_BEAM,
        Icon::AmbientLight => glyphs::LIGHTBULB_GROUP_OUTLINE,
        Icon::Square => glyphs::SQUARE_OUTLINE,
        Icon::Magnet => glyphs::MAGNET,
        Icon::Gamepad | Icon::Controls => glyphs::GAMEPAD_VARIANT_OUTLINE,
        Icon::Gauge => glyphs::SPEEDOMETER,
        Icon::History => glyphs::HISTORY,
        Icon::Alert => glyphs::ALERT_CIRCLE_OUTLINE,
        Icon::Cloud => glyphs::CLOUD_OUTLINE,
        Icon::Star => glyphs::STAR_OUTLINE,
        Icon::Library => glyphs::BOOKSHELF,
        Icon::Sparkle => glyphs::CREATION_OUTLINE,
        Icon::Walk => glyphs::RUN,
        Icon::Aperture => glyphs::CAMERA_IRIS,
        Icon::Anchor => glyphs::FORMAT_VERTICAL_ALIGN_BOTTOM,
        Icon::SelectBox => glyphs::SELECTION_DRAG,
        Icon::Collections => glyphs::BOOKMARK_BOX_MULTIPLE_OUTLINE,
        Icon::FolderPlus => glyphs::FOLDER_PLUS_OUTLINE,
        Icon::FolderRemove => glyphs::FOLDER_REMOVE_OUTLINE,
        Icon::FolderOpen => glyphs::FOLDER_OPEN_OUTLINE,
        Icon::Code => glyphs::CODE_BRACES,
        Icon::Audio => glyphs::VOLUME_HIGH,
        Icon::Effects => glyphs::CREATION,
        Icon::Hexagon => glyphs::HEXAGON_OUTLINE,
        Icon::Ground => glyphs::ARROW_COLLAPSE_DOWN,
        Icon::Bot => glyphs::ROBOT_OUTLINE,
        Icon::Check => glyphs::CHECK,
        Icon::Minus => glyphs::MINUS,
        Icon::Reset => glyphs::BACKUP_RESTORE,
        Icon::Link => glyphs::LINK,
        Icon::LinkOff => glyphs::LINK_OFF,
        Icon::Padlock => glyphs::LOCK,
        Icon::PadlockOpen => glyphs::LOCK_OPEN_VARIANT_OUTLINE,
        Icon::Sweep => glyphs::DELETE_SWEEP_OUTLINE,
        Icon::Done => glyphs::CHECK_CIRCLE_OUTLINE,
        Icon::Warning => glyphs::ALERT_OUTLINE,
        Icon::LayersSearch => glyphs::LAYERS_SEARCH_OUTLINE,
        Icon::Shapes => glyphs::SHAPE_OUTLINE,
        Icon::ThreeD => glyphs::VIDEO_3D,
        Icon::Axes => glyphs::AXIS_ARROW,
        Icon::AxesLocked => glyphs::AXIS_ARROW_LOCK,
        Icon::Copy => glyphs::CONTENT_COPY,
        Icon::CropFree => glyphs::CROP_FREE,
        Icon::EyeCheck => glyphs::EYE_CHECK_OUTLINE,
        Icon::Rename => glyphs::RENAME_OUTLINE,
        Icon::Scissors => glyphs::CONTENT_CUT,
        Icon::Clipboard => glyphs::CLIPBOARD_OUTLINE,
        Icon::Descendants => glyphs::FILE_TREE,
        Icon::DotGrid => glyphs::SELECT_GROUP,
        Icon::FolderSearch => glyphs::FOLDER_SEARCH_OUTLINE,
        Icon::Airplane => glyphs::AIRPLANE,
        Icon::PersonEye => glyphs::ACCOUNT_EYE_OUTLINE,
        Icon::CameraPerson => glyphs::CAMERA_ACCOUNT,
        Icon::MapFolded => glyphs::MAP_LEGEND,
        Icon::Car => glyphs::CAR_OUTLINE,
        Icon::AirplaneTakeoff => glyphs::AIRPLANE_TAKEOFF,
        Icon::FileClock => glyphs::FILE_CLOCK_OUTLINE,
    }
}

/// What fills an outline, and the room it fills into, kept from one icon to the next: once it
/// filled an icon as large, filling another allocates nothing.
struct Painter {
    /// The filling of the outline, by its coverage.
    raster: Rasterizer,
    /// The coverage of an icon not kept, one byte a pixel, row after row.
    scratch: Vec<u8>,
}

impl Painter {
    /// A painter with no room yet.
    fn new() -> Self {
        Self {
            raster: Rasterizer::new(0, 0),
            scratch: Vec::new(),
        }
    }

    /// Fills `icon` `side` pixels square into `coverage` (`side` times `side` bytes, row after
    /// row): how much of each pixel its outline covers, 0 to 255. What would fall outside its
    /// square is left out.
    fn paint(&mut self, icon: Icon, side: usize, coverage: &mut [u8]) {
        let grid = side + 2 * MARGIN;
        self.raster.reset(grid, grid);
        let scale = side as f32 / GRID;
        let shift = MARGIN as f32;
        let at = |[x, y]: outline::Point| point(x * scale + shift, y * scale + shift);
        let raster = &mut self.raster;
        // The outlines are read in full (their essay checks it): its length read is not needed.
        outline::read(outline_of(icon), |piece| match piece {
            Piece::Line(a, b) => raster.draw_line(at(a), at(b)),
            Piece::Quad(a, b, c) => raster.draw_quad(at(a), at(b), at(c)),
            Piece::Cubic(a, b, c, d) => raster.draw_cubic(at(a), at(b), at(c), at(d)),
        });
        raster.for_each_pixel(|at, value| {
            let (column, row) = (at % grid, at / grid);
            let inside = |of: usize| of.checked_sub(MARGIN).filter(|place| *place < side);
            if let (Some(column), Some(row)) = (inside(column), inside(row))
                && let Some(byte) = coverage.get_mut(row * side + column)
            {
                *byte = (value.min(1.0) * f32::from(u8::MAX)).round() as u8;
            }
        });
    }

    /// Fills `icon` `side` pixels square into its own room, and gives it.
    fn scratch(&mut self, icon: Icon, side: usize) -> &[u8] {
        let mut scratch = std::mem::take(&mut self.scratch);
        scratch.clear();
        scratch.resize(side * side, 0);
        self.paint(icon, side, &mut scratch);
        self.scratch = scratch;
        &self.scratch
    }
}

thread_local! {
    /// The painter of the icons drawn without a cache, on this thread.
    static PAINTER: RefCell<Painter> = RefCell::new(Painter::new());
}

/// Whether the square of `size` pixels at `x`, `y` misses `canvas` entirely.
fn off(canvas: &Canvas, (x, y): (i64, i64), size: i64) -> bool {
    x >= i64::from(canvas.width())
        || y >= i64::from(canvas.height())
        || x + size <= 0
        || y + size <= 0
}

/// Draws `icon` in `color` on `canvas`, in the square of `size` pixels whose top left is at `x`,
/// `y`. Only the pixels inside the clip of the canvas are drawn. The alpha of `color` is not read:
/// the icon is laid as much as it covers, opaque. Filled each time, into room kept on the thread:
/// no allocation once an icon as large was drawn.
pub(crate) fn draw(canvas: &mut Canvas, icon: Icon, x: i64, y: i64, size: i64, color: Pixel) {
    let Ok(side) = usize::try_from(size) else {
        return;
    };
    if side == 0 || off(canvas, (x, y), size) {
        return;
    }
    PAINTER.with_borrow_mut(|painter| {
        let coverage = painter.scratch(icon, side);
        blend(canvas, (x, y), size, color, coverage);
    });
}

/// Mixes `color` into the square of `size` pixels at `x`, `y` of `canvas`, each pixel by its byte
/// of `coverage` (row after row); nothing outside the canvas.
fn blend(canvas: &mut Canvas, (x, y): (i64, i64), size: i64, color: Pixel, coverage: &[u8]) {
    if size <= 0 {
        return;
    }
    let rows = (y.max(0)..(y + size).min(i64::from(canvas.height()))).map(|row| row - y);
    for row in rows {
        let Some((left, pixels)) = canvas.span_mut(y + row, x, size) else {
            continue;
        };
        for (column, pixel) in (left - x..).zip(pixels) {
            let at = usize::try_from(row * size + column).unwrap_or(usize::MAX);
            let amount = coverage.get(at).copied().unwrap_or(0);
            if amount > 0 {
                *pixel = mix(*pixel, color, amount);
            }
        }
    }
}

/// Default (setting): the icons each of the two generations of a cache of icons holds (each icon
/// and side in pixels apart): some hundred icons of the window at four or five sizes.
pub(crate) const CACHE_ICONS: usize = 512;

/// Default (setting): the bytes of coverage each of the two generations of a cache of icons holds
/// (1 MiB: the icons of a screen at the density 2 fill about half of it).
pub(crate) const CACHE_ICON_BYTES: usize = 1 << 20;

/// An icon at a side in pixels: what the cache keeps apart.
type IconKey = (Icon, i64);

/// A generation of icons: where the coverage of each starts, and the coverage, one byte a pixel,
/// row after row.
#[derive(Default)]
struct IconGeneration {
    /// Where the coverage of each icon at each side starts in `coverage`.
    starts: std::collections::HashMap<IconKey, usize>,
    /// The coverage of the icons.
    coverage: Vec<u8>,
}

impl IconGeneration {
    /// Forgets its icons, keeping its room.
    fn clear(&mut self) {
        self.starts.clear();
        self.coverage.clear();
    }

    /// Makes room for `bytes` more, twice the room as a vector grows but never past `most`.
    fn reserve(&mut self, bytes: usize, most: usize) {
        let end = self.coverage.len() + bytes;
        if self.coverage.capacity() < end {
            let room = (2 * self.coverage.capacity()).max(end).min(most);
            self.coverage.reserve_exact(room - self.coverage.len());
        }
    }
}

#[cfg(test)]
thread_local! {
    /// The icons a cache rasterized on this thread.
    static RASTERIZED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// The coverage of each icon drawn at each side in pixels, filled once and then only mixed: an
/// icon seen again costs its pixels, never its outline. Two generations, each within the bounds:
/// new icons go into the current one; when it is full, it becomes the previous one and the one
/// before is forgotten; an icon found in the previous one is copied into the current one, never
/// filled again. So the icons a screen shows stay kept however many others pass, as long as they
/// fit one generation. It forgets them all when the density changes. Its room is taken as it
/// fills, never past its bounds, and kept when it forgets: once the icons of a screen were seen,
/// drawing them again allocates nothing.
pub(crate) struct IconCache {
    /// The generation new icons go into.
    current: IconGeneration,
    /// The generation before it.
    previous: IconGeneration,
    /// The icons a generation holds at most.
    most_icons: usize,
    /// The bytes a generation holds at most.
    most_bytes: usize,
    /// What fills the icons.
    painter: Painter,
}

impl IconCache {
    /// An empty cache of two generations of at most `most_icons` icons and `most_bytes` bytes
    /// each.
    pub(crate) fn new(most_icons: usize, most_bytes: usize) -> Self {
        Self {
            current: IconGeneration::default(),
            previous: IconGeneration::default(),
            most_icons,
            most_bytes,
            painter: Painter::new(),
        }
    }

    /// An empty cache of the same bounds.
    pub(crate) fn emptied(&self) -> Self {
        Self::new(self.most_icons, self.most_bytes)
    }

    /// The bytes of coverage it has room for, in its two generations.
    #[cfg(test)]
    pub(crate) fn room(&self) -> usize {
        self.current.coverage.capacity() + self.previous.coverage.capacity()
    }

    /// Forgets every icon, keeping its room.
    pub(crate) fn clear(&mut self) {
        self.current.clear();
        self.previous.clear();
    }

    /// The icons its current generation holds.
    #[cfg(test)]
    pub(crate) fn len(&self) -> usize {
        self.current.starts.len()
    }

    /// Whether the current generation has no room for one more icon of `bytes`.
    fn full(&self, bytes: usize) -> bool {
        self.current.starts.len() >= self.most_icons
            || self.current.coverage.len() + bytes > self.most_bytes
    }

    /// Copies the icon of `key`, at `start` of the previous generation, into the current one;
    /// gives where it starts there. The current generation full, the previous one becomes the
    /// current one holding that icon alone, and the current one the previous.
    fn promote(&mut self, key: IconKey, start: usize, bytes: usize) -> usize {
        if self.full(bytes) {
            let previous = &mut self.previous;
            previous.coverage.copy_within(start..start + bytes, 0);
            previous.coverage.truncate(bytes);
            previous.starts.clear();
            previous.starts.insert(key, 0);
            std::mem::swap(&mut self.current, &mut self.previous);
            return 0;
        }
        self.current.reserve(bytes, self.most_bytes);
        let at = self.current.coverage.len();
        self.current
            .coverage
            .extend_from_slice(&self.previous.coverage[start..start + bytes]);
        self.current.starts.insert(key, at);
        at
    }

    /// Fills the icon of `key`, `side` pixels square, into the current generation, making a new
    /// one first when it is full; gives where it starts.
    fn rasterize(&mut self, key: IconKey, side: usize) -> usize {
        #[cfg(test)]
        RASTERIZED.with(|made| made.set(made.get() + 1));
        let bytes = side * side;
        if self.full(bytes) {
            self.previous.clear();
            std::mem::swap(&mut self.current, &mut self.previous);
        }
        self.current.reserve(bytes, self.most_bytes);
        let at = self.current.coverage.len();
        self.current.coverage.resize(at + bytes, 0);
        self.painter
            .paint(key.0, side, &mut self.current.coverage[at..]);
        self.current.starts.insert(key, at);
        at
    }

    /// Draws `icon` as [`draw`] does, its coverage taken from the cache (filled and kept the first
    /// time). An icon larger than all the bytes of a generation is filled each time, never kept.
    pub(crate) fn draw(
        &mut self,
        canvas: &mut Canvas,
        icon: Icon,
        (x, y): (i64, i64),
        size: i64,
        color: Pixel,
    ) {
        let Ok(side) = usize::try_from(size) else {
            return;
        };
        let bytes = side * side;
        if side == 0 || off(canvas, (x, y), size) {
            return;
        }
        if bytes > self.most_bytes {
            let coverage = self.painter.scratch(icon, side);
            blend(canvas, (x, y), size, color, coverage);
            return;
        }
        let key = (icon, size);
        let start = if let Some(start) = self.current.starts.get(&key) {
            *start
        } else if let Some(start) = self.previous.starts.get(&key) {
            self.promote(key, *start, bytes)
        } else {
            self.rasterize(key, side)
        };
        let coverage = &self.current.coverage[start..start + bytes];
        blend(canvas, (x, y), size, color, coverage);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::canvas::rgb;
    use crate::theme;

    fn canvas(width: u32, height: u32, color: Pixel) -> Canvas {
        let mut canvas = Canvas::with_capacity(width as usize * height as usize);
        canvas.resize(width, height);
        canvas.fill(0, 0, i64::from(width), i64::from(height), color);
        canvas
    }

    /// Where the outline of `icon` comes from: the name of the glyph of the web editor it is, and
    /// why it is drawn otherwise, exactly one of the two written. One line per icon, none left
    /// out: the compiler refuses an icon added without its line.
    fn origin(icon: Icon) -> (&'static str, &'static str) {
        match icon {
            Icon::Plus => ("mdiPlus", ""),
            Icon::Close => ("mdiClose", ""),
            Icon::Collapse => ("mdiUnfoldLessHorizontal", ""),
            Icon::Expand => ("mdiUnfoldMoreHorizontal", ""),
            Icon::Search => ("mdiMagnify", ""),
            Icon::ChevronRight => ("mdiChevronRight", ""),
            Icon::ChevronDown => ("mdiChevronDown", ""),
            Icon::ChevronUp => ("mdiChevronUp", ""),
            Icon::Eye => ("mdiEye", ""),
            Icon::EyeOff => ("mdiEyeOffOutline", ""),
            Icon::Scene => ("mdiCubeScan", ""),
            Icon::Picture => ("mdiImageOutline", ""),
            Icon::Cube => ("mdiCube", ""),
            Icon::Sphere => ("mdiSphere", ""),
            Icon::Sun => ("mdiWeatherSunny", ""),
            Icon::Camera => ("mdiVideoOutline", ""),
            Icon::Folder => ("mdiFolderOutline", ""),
            Icon::FolderHome => ("mdiFolderHomeOutline", ""),
            Icon::File => ("mdiFileOutline", ""),
            Icon::Settings => ("mdiCog", ""),
            Icon::Select => ("mdiCursorDefaultOutline", ""),
            Icon::Move => ("mdiArrowAll", ""),
            Icon::Scale => ("mdiResize", ""),
            Icon::Grid => ("mdiGrid", ""),
            Icon::Angle => ("mdiAngleAcute", ""),
            Icon::Play => ("mdiPlay", ""),
            Icon::Stop => ("mdiStop", ""),
            Icon::Tree => ("mdiFileTreeOutline", ""),
            Icon::Properties => ("mdiTuneVariant", ""),
            Icon::Create | Icon::PlaceShapes => ("mdiShapePlusOutline", ""),
            Icon::Files | Icon::FolderStack => ("mdiFolderMultipleOutline", ""),
            Icon::Log => ("mdiTextBoxOutline", ""),
            Icon::Filter => ("mdiFilterVariant", ""),
            Icon::ListView => ("mdiFormatListBulleted", ""),
            Icon::ListChoice => ("mdiFormDropdown", ""),
            Icon::GridView => ("mdiViewGridOutline", ""),
            Icon::ArrowLeft => ("mdiArrowLeft", ""),
            Icon::ArrowRight => ("mdiArrowRight", ""),
            Icon::ArrowUp => ("mdiArrowUp", ""),
            Icon::More => ("mdiDotsHorizontal", ""),
            Icon::Trash => ("mdiTrashCanOutline", ""),
            Icon::Bulb => ("mdiLightbulbOn", ""),
            Icon::Person => ("mdiAccountOutline", ""),
            Icon::ArrowDiagonal => ("mdiArrowTopRightThin", ""),
            Icon::Capsule => ("mdiPill", ""),
            Icon::Crosshair => ("mdiTarget", ""),
            Icon::Spotlight => ("mdiSpotlightBeam", ""),
            Icon::AmbientLight => ("mdiLightbulbGroupOutline", ""),
            Icon::Square => ("mdiSquareOutline", ""),
            Icon::Magnet => ("mdiMagnet", ""),
            Icon::Gamepad | Icon::Controls => ("mdiGamepadVariantOutline", ""),
            Icon::Gauge => ("mdiSpeedometer", ""),
            Icon::History => ("mdiHistory", ""),
            Icon::Alert => ("mdiAlertCircleOutline", ""),
            Icon::Cloud => ("mdiCloudOutline", ""),
            Icon::Star => ("mdiStarOutline", ""),
            Icon::Library => ("mdiBookshelf", ""),
            Icon::Sparkle => ("mdiCreationOutline", ""),
            Icon::Walk => ("mdiRun", ""),
            Icon::Aperture => ("mdiCameraIris", ""),
            Icon::Anchor => ("mdiFormatVerticalAlignBottom", ""),
            Icon::SelectBox => ("mdiSelectionDrag", ""),
            Icon::Collections => ("mdiBookmarkBoxMultipleOutline", ""),
            Icon::FolderPlus => ("mdiFolderPlusOutline", ""),
            Icon::FolderRemove => ("mdiFolderRemoveOutline", ""),
            Icon::FolderOpen => ("mdiFolderOpenOutline", ""),
            Icon::Code => ("mdiCodeBraces", ""),
            Icon::Audio => ("mdiVolumeHigh", ""),
            Icon::Effects => ("mdiCreation", ""),
            Icon::Hexagon => ("mdiHexagonOutline", ""),
            Icon::Ground => ("mdiArrowCollapseDown", ""),
            Icon::Bot => ("mdiRobotOutline", ""),
            Icon::Check => ("mdiCheck", ""),
            Icon::Minus => ("mdiMinus", ""),
            Icon::Reset => ("mdiBackupRestore", ""),
            Icon::Link => ("mdiLink", ""),
            Icon::LinkOff => ("mdiLinkOff", ""),
            Icon::Padlock => ("mdiLock", ""),
            Icon::PadlockOpen => ("mdiLockOpenVariantOutline", ""),
            Icon::Sweep => ("mdiDeleteSweepOutline", ""),
            Icon::Done => ("mdiCheckCircleOutline", ""),
            Icon::Warning => ("mdiAlertOutline", ""),
            Icon::LayersSearch => ("mdiLayersSearchOutline", ""),
            Icon::Shapes => ("mdiShapeOutline", ""),
            Icon::ThreeD => ("mdiVideo3d", ""),
            Icon::Axes => ("mdiAxisArrow", ""),
            Icon::AxesLocked => ("mdiAxisArrowLock", ""),
            Icon::Copy => ("mdiContentCopy", ""),
            Icon::CropFree => ("mdiCropFree", ""),
            Icon::EyeCheck => ("mdiEyeCheckOutline", ""),
            Icon::Rename => ("mdiRenameOutline", ""),
            Icon::Scissors => ("mdiContentCut", ""),
            Icon::Clipboard => ("mdiClipboardOutline", ""),
            Icon::Descendants => ("mdiFileTree", ""),
            Icon::DotGrid => ("mdiSelectGroup", ""),
            Icon::FolderSearch => ("mdiFolderSearchOutline", ""),
            Icon::Airplane => ("mdiAirplane", ""),
            Icon::PersonEye => ("mdiAccountEyeOutline", ""),
            Icon::CameraPerson => ("mdiCameraAccount", ""),
            Icon::MapFolded => ("mdiMapLegend", ""),
            Icon::Car => ("mdiCarOutline", ""),
            Icon::AirplaneTakeoff => ("mdiAirplaneTakeoff", ""),
            Icon::FileClock => ("mdiFileClockOutline", ""),
        }
    }

    /// The sizes of the chart, in points.
    const CHART: [f64; 5] = [
        theme::ICON_TINY,
        theme::ICON_SMALL,
        theme::ICON_BAR,
        theme::RAIL_ICON,
        theme::ICON_EMPTY,
    ];

    #[test]
    fn every_icon_is_a_glyph_of_the_web_or_says_why_it_is_not() {
        let mut seen: Vec<(&str, &str)> = Vec::new();
        for icon in Icon::ALL {
            let (web, ours) = origin(icon);
            assert!(
                web.is_empty() != ours.is_empty(),
                "{icon:?}: a glyph of the web or a reason, one of the two"
            );
            if web.is_empty() {
                continue;
            }
            assert!(
                web.len() > 3 && web.starts_with("mdi"),
                "{icon:?}: « {web} » names no glyph of the set"
            );
            // One glyph, one outline: two icons of one glyph draw the same, two glyphs differ.
            let path = outline_of(icon);
            for (name, other) in &seen {
                assert_eq!(
                    *name == web,
                    *other == path,
                    "{icon:?} « {web} » and « {name} »"
                );
            }
            seen.push((web, path));
        }
    }

    #[test]
    fn every_outline_reads_in_full() {
        for icon in Icon::ALL {
            let path = outline_of(icon);
            let mut pieces = 0;
            let read = outline::read(path, |_| pieces += 1);
            assert_eq!(read, path.len(), "{icon:?} stops at {read}");
            assert!(pieces > 2, "{icon:?}: {pieces} pieces");
        }
    }

    #[test]
    fn every_icon_draws_inside_its_square_at_every_size_of_the_chart() {
        const WHITE: Pixel = rgb(255, 255, 255);
        const BLACK: Pixel = rgb(0, 0, 0);
        for icon in Icon::ALL {
            let mut partial = 0;
            for density in [1.0, 1.5, 2.0] {
                for points in CHART {
                    let size = (points * density).round() as i64;
                    let mut canvas = canvas(96, 96, BLACK);
                    draw(&mut canvas, icon, 8, 8, size, WHITE);
                    let mut inked = 0;
                    for y in 0..96 {
                        for x in 0..96 {
                            let pixel = canvas.pixel(x, y).unwrap_or(BLACK);
                            if pixel == BLACK {
                                continue;
                            }
                            assert!(
                                (8..8 + size).contains(&x) && (8..8 + size).contains(&y),
                                "{icon:?} at {size} drew at {x}, {y}"
                            );
                            inked += 1;
                            partial += usize::from(pixel[1] < u8::MAX);
                        }
                    }
                    assert!(inked >= size, "{icon:?} at {size}: {inked} pixels");
                }
            }
            assert!(partial > 0, "{icon:?} has smoothed edges");
        }
    }

    #[test]
    fn an_icon_drawn_again_without_the_cache_allocates_nothing() {
        const INK: Pixel = rgb(200, 120, 40);
        let mut canvas = canvas(64, 64, rgb(0, 0, 0));
        for icon in Icon::ALL {
            draw(&mut canvas, icon, 0, 0, 32, INK);
        }
        let counted = allocation_counter::measure(|| {
            for icon in Icon::ALL {
                draw(&mut canvas, icon, 4, 4, 32, INK);
                draw(&mut canvas, icon, 4, 4, 16, INK);
            }
        });
        assert_eq!(counted.count_total, 0, "{counted:?}");
    }

    #[test]
    fn an_icon_kept_draws_as_drawn_and_again_with_no_allocation_within_its_bounds() {
        const BLACK: Pixel = rgb(0, 0, 0);
        const INK: Pixel = rgb(200, 120, 40);
        // Bounds of three icons a generation.
        let mut cache = IconCache::new(3, 3 * 32 * 32);
        for icon in [Icon::Cube, Icon::Settings, Icon::Close] {
            let mut drawn = canvas(64, 64, BLACK);
            draw(&mut drawn, icon, 10, -4, 32, INK);
            let mut kept = canvas(64, 64, BLACK);
            cache.draw(&mut kept, icon, (10, -4), 32, INK);
            assert!(kept.bytes() == drawn.bytes(), "{icon:?} as drawn");
        }
        assert_eq!(cache.len(), 3);
        // Seen again: nothing filled, nothing allocated.
        let mut again = canvas(64, 64, BLACK);
        let counted = allocation_counter::measure(|| {
            for icon in [Icon::Cube, Icon::Settings, Icon::Close] {
                cache.draw(&mut again, icon, (0, 0), 32, INK);
            }
        });
        assert_eq!(counted.count_total, 0, "{counted:?}");
        // A fourth opens a new generation, the three kept in the one before.
        cache.draw(&mut again, Icon::Trash, (0, 0), 32, INK);
        assert_eq!(cache.len(), 1);
        // Larger than all the bytes of a generation: drawn, never kept.
        let mut large = canvas(64, 64, BLACK);
        cache.draw(&mut large, Icon::Trash, (0, 0), 60, INK);
        assert_eq!(cache.len(), 1);
        let mut drawn = canvas(64, 64, BLACK);
        draw(&mut drawn, Icon::Trash, 0, 0, 60, INK);
        assert!(large.bytes() == drawn.bytes(), "drawn as without the cache");
    }

    #[test]
    fn icons_drawn_at_each_image_stay_kept_while_others_pass_through_the_cache() {
        const INK: Pixel = rgb(200, 120, 40);
        let rasterized = || RASTERIZED.with(std::cell::Cell::get);
        // Two icons a generation; a screen of two icons, and a new icon at each image.
        let mut cache = IconCache::new(2, 2 * 16 * 16);
        let mut canvas = canvas(32, 32, rgb(0, 0, 0));
        let passing = [
            Icon::Trash,
            Icon::Close,
            Icon::Plus,
            Icon::Search,
            Icon::Files,
        ];
        let mut image = |cache: &mut IconCache, other: Icon| {
            for icon in [Icon::Cube, Icon::Settings, other] {
                cache.draw(&mut canvas, icon, (0, 0), 16, INK);
            }
        };
        image(&mut cache, passing[0]);
        let before = rasterized();
        for other in &passing[1..] {
            image(&mut cache, *other);
        }
        assert_eq!(
            rasterized() - before,
            passing.len() - 1,
            "only the icons passing are filled, the two of the screen never again"
        );
        // Their room taken, drawing them again allocates nothing, the generations turning.
        for other in passing {
            image(&mut cache, other);
        }
        let counted = allocation_counter::measure(|| {
            for other in passing {
                image(&mut cache, other);
            }
        });
        assert_eq!(counted.count_total, 0, "{counted:?}");
    }

    #[test]
    fn a_cache_of_icons_takes_its_room_as_it_fills_and_never_past_its_bound() {
        const INK: Pixel = rgb(200, 120, 40);
        let most = 3 * 32 * 32 + 100;
        let mut cache = IconCache::new(8, most);
        assert_eq!(cache.room(), 0);
        let mut again = canvas(64, 64, rgb(0, 0, 0));
        cache.draw(&mut again, Icon::Cube, (0, 0), 16, INK);
        assert!(cache.room() < most);
        for icon in [Icon::Settings, Icon::Close, Icon::Trash, Icon::Cube] {
            cache.draw(&mut again, icon, (0, 0), 32, INK);
            assert!(
                cache.room() <= 2 * most,
                "{} past two of {most}",
                cache.room()
            );
        }
    }

    #[test]
    fn an_icon_off_the_canvas_draws_nothing_and_does_not_fail() {
        let mut canvas = canvas(8, 8, theme::PANEL);
        for icon in Icon::ALL {
            draw(&mut canvas, icon, -100, -100, 32, theme::TEXT);
            draw(&mut canvas, icon, 100, 100, 32, theme::TEXT);
            draw(&mut canvas, icon, 0, 0, 0, theme::TEXT);
        }
        assert!(
            (0..8).all(|y| (0..8).all(|x| canvas.pixel(x, y) == Some(theme::PANEL))),
            "nothing drawn"
        );
        for icon in Icon::ALL {
            draw(&mut canvas, icon, -4, -4, 16, theme::TEXT);
        }
    }

    #[test]
    fn an_icon_draws_only_inside_the_clip() {
        let mut canvas = canvas(32, 32, theme::PANEL);
        let before = canvas.clip_to((8, 8, 8, 8));
        // The cross runs through the clip and past it on every side.
        draw(&mut canvas, Icon::Plus, 0, 0, 32, theme::TEXT);
        canvas.restore(before);
        for y in 0..32 {
            for x in 0..32 {
                let inside = (8..16).contains(&x) && (8..16).contains(&y);
                let pixel = canvas.pixel(x, y);
                assert!(inside || pixel == Some(theme::PANEL), "drew at {x}, {y}");
            }
        }
        assert!(
            (8..16).any(|y| (8..16).any(|x| canvas.pixel(x, y) != Some(theme::PANEL))),
            "drew inside"
        );
    }

    #[test]
    fn the_window_of_the_licences_names_the_set_of_the_icons() {
        assert!(
            crate::sample_data::LICENCES.contains(&[
                "Material Design Icons",
                "7.4.47",
                "Apache-2.0"
            ]),
            "the set the outlines come from, its version and its licence"
        );
    }

    #[test]
    fn the_sheet_of_the_icons() {
        // Every icon at the five sizes of the chart, at the density 1 over the density 2, muted
        // and in the color of the text, written where `P2_APERCU_ICON_SHEET` says, to be looked at.
        let columns = 6_i64;
        let (cell_width, cell_height) = (2 * 248, 128);
        let rows = (Icon::ALL.len() as i64 + columns - 1) / columns;
        let (width, height) = (columns * cell_width + 16, rows * cell_height + 16);
        let mut canvas = canvas(width as u32, height as u32, theme::PANEL);
        for (index, icon) in (0..).zip(Icon::ALL) {
            let (left, top) = (
                16 + (index % columns) * cell_width,
                16 + (index / columns) * cell_height,
            );
            for (ink, shift) in [(theme::MUTED, 0), (theme::TEXT, cell_width / 2)] {
                let mut x = left + shift;
                for points in CHART {
                    draw(&mut canvas, icon, x, top, points as i64, ink);
                    let large = (points * 2.0) as i64;
                    draw(&mut canvas, icon, x, top + 40, large, ink);
                    x += large + 8;
                }
            }
        }
        if let Some(path) = std::env::var_os("P2_APERCU_ICON_SHEET")
            && let Err(error) = crate::snapshot::write(&canvas, std::path::Path::new(&path))
        {
            panic!("{error}");
        }
    }
}
