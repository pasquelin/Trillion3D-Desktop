//! The icons of the window, drawn as smoothed strokes: each icon is a few shapes (lines, open
//! paths, rings, arcs, outlined boxes, and a few filled ones) on a square of 24 units, scaled to
//! the size asked and rasterized by the distance of each pixel to its shapes. No image and no font
//! of icons: the drawings are ours, generic shapes of the trade, in outline as the chart asks
//! (`docs/references/trillion3d-interface.md`, §2.9).
//!
//! Sizes of the chart, in points: 12 (ticks of menus, small chevrons), 14 (rows of trees, menus,
//! buttons of a header), 16 (buttons of a toolbar), 22 (rails), 32 (an empty panel). Color: `muted`
//! at rest, `text` when hovered or active. The caller gives the size in pixels of the screen.
//!
//! Drawing an icon allocates nothing. Through an [`IconCache`] (the one [`crate::text::Text`]
//! holds), an icon seen again costs its pixels alone; drawn without it, its pixels times its
//! shapes.

use crate::canvas::{Canvas, Pixel, mix};

/// Fixed (format): the side of the square the icons are drawn on, in units.
const GRID: f32 = 24.0;

/// Fixed (style): the width of a stroke, in units (1.33 pixels at 16 pixels, 2.67 at 32).
const STROKE: f32 = 2.0;

/// Fixed (geometry): half a pixel, the reach of the smoothing on each side of an edge.
const HALF: f32 = 0.5;

/// An icon.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Icon {
    /// Add.
    Plus,
    /// Close.
    Close,
    /// Fold all: two chevrons toward the middle.
    Collapse,
    /// Open all: two chevrons away from the middle.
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
    /// An image: a landscape in a frame.
    Picture,
    /// A cube.
    Cube,
    /// A sphere, with its equator and a meridian.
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
    /// Scale: a small box, the larger one it grows to, and an arrow between them.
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
    /// Create: a plus in a box.
    Create,
    /// The drawer of the files: two folders stacked.
    Files,
    /// The log: lines in a sheet.
    Log,
    /// Filter: three lines, each shorter than the one above.
    Filter,
    /// A list.
    ListView,
    /// A choice in a list: a rounded box with the point of its list at its end.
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
    /// A trigger: a crosshair.
    Crosshair,
    /// A spotlight: a lamp and its cone.
    Spotlight,
    /// An ambient light: a veiled sun.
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
    /// The speed of the camera: a person walking.
    Walk,
    /// The field of view: an aperture.
    Aperture,
    /// An anchor.
    Anchor,
    /// The mode of selection: a dashed box.
    SelectBox,
    /// Collections: stacked cards.
    Collections,
    /// A new folder.
    FolderPlus,
    /// A folder taken away: a folder with a cross in it.
    FolderRemove,
    /// A folder open: its back, and its front tipped forward.
    FolderOpen,
    /// Many folders: a folder over the edges of two behind it.
    FolderStack,
    /// Code: braces.
    Code,
    /// Audio: a speaker.
    Audio,
    /// Effects: sparks.
    Effects,
    /// Controls: a round gamepad.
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
    /// The views of the engine: two layers, and a lens over their corner.
    LayersSearch,
    /// Shapes to place: a triangle over a square and a circle.
    Shapes,
    /// Objects to place: a square, a circle, a triangle and a plus.
    PlaceShapes,
    /// Navigating the 3D view: the letters 3 and D drawn in strokes.
    ThreeD,
    /// Turning, about the axes of a transform: three arrows from one point.
    Axes,
    /// The space of the handles, its axes held: three arrows and a padlock.
    AxesLocked,
    /// A copy: a sheet over the corner of another.
    Copy,
    /// Framing: four corners, rounded outside.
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
    /// The same kind: dots in a square.
    DotGrid,
    /// Finding among the files: a folder, a lens over its corner.
    FolderSearch,
    /// Piloting: an airplane seen from above.
    Airplane,
    /// Played from the eyes of the avatar: a person, an eye at its foot.
    PersonEye,
    /// Played from behind the avatar: a camera over a person.
    CameraPerson,
    /// Played from above: a map folded in three.
    MapFolded,
    /// Played at the wheel: a car seen from its side.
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

/// A shape of an icon, in units of the square of 24.
#[derive(Clone, Copy, Debug)]
enum Shape {
    /// A stroke through the points, in order (a closed outline repeats its first point).
    Path(&'static [[f32; 2]]),
    /// A ring: center and radius.
    Ring([f32; 2], f32),
    /// An arc: center, radius, and the angles it runs between, in degrees, the second larger
    /// (0 to the right, 90 down).
    Arc([f32; 2], f32, f32, f32),
    /// An outlined box: left, top, right, bottom, and the radius of its corners.
    Frame([f32; 4], f32),
    /// A filled box: left, top, right, bottom, and the radius of its corners.
    Block([f32; 4], f32),
    /// A filled disc: center and radius.
    Dot([f32; 2], f32),
    /// A filled convex polygon, its points in order, the first not repeated: it closes by itself
    /// (an edge of no length would leave its inside half covered).
    Fill(&'static [[f32; 2]]),
    /// The outline of the union of solid parts.
    Union(&'static [Part]),
}

/// A solid part of a [`Shape::Union`].
#[derive(Clone, Copy, Debug)]
enum Part {
    /// A disc: center and radius.
    Disc([f32; 2], f32),
    /// A bar with round ends: its two ends and its radius.
    Bar([f32; 2], [f32; 2], f32),
    /// A box: left, top, right, bottom, and the radius of its corners.
    Slab([f32; 4], f32),
}

use Part::{Bar, Disc, Slab};
use Shape::{Arc, Block, Dot, Fill, Frame, Path, Ring, Union};

/// A folder, drawn alone or under a mark.
const FOLDER: Shape = Path(&[
    [3.0, 5.0],
    [9.0, 5.0],
    [11.0, 7.5],
    [21.0, 7.5],
    [21.0, 19.0],
    [3.0, 19.0],
    [3.0, 5.0],
]);

/// The shapes of `icon`.
fn shapes(icon: Icon) -> &'static [Shape] {
    match icon {
        Icon::Plus => &[
            Path(&[[12.0, 5.0], [12.0, 19.0]]),
            Path(&[[5.0, 12.0], [19.0, 12.0]]),
        ],
        Icon::Close => &[
            Path(&[[6.0, 6.0], [18.0, 18.0]]),
            Path(&[[18.0, 6.0], [6.0, 18.0]]),
        ],
        Icon::Collapse => &[
            Path(&[[7.0, 4.0], [12.0, 9.0], [17.0, 4.0]]),
            Path(&[[7.0, 20.0], [12.0, 15.0], [17.0, 20.0]]),
        ],
        Icon::Expand => &[
            Path(&[[7.0, 9.0], [12.0, 4.0], [17.0, 9.0]]),
            Path(&[[7.0, 15.0], [12.0, 20.0], [17.0, 15.0]]),
        ],
        Icon::Search => &[Ring([10.5, 10.5], 6.0), Path(&[[15.0, 15.0], [20.0, 20.0]])],
        // The upper layer a lozenge, the lower one its edge under it, stopped short of the lens.
        Icon::LayersSearch => &[
            Path(&[
                [2.5, 9.0],
                [10.5, 4.0],
                [18.5, 9.0],
                [10.5, 14.0],
                [2.5, 9.0],
            ]),
            Path(&[[2.5, 13.0], [10.5, 18.0], [12.0, 17.1]]),
            Ring([17.0, 17.0], 3.25),
            Path(&[[19.4, 19.4], [21.5, 21.5]]),
        ],
        Icon::ChevronRight => &[Path(&[[9.5, 6.0], [15.5, 12.0], [9.5, 18.0]])],
        Icon::ChevronDown => &[Path(&[[6.0, 9.5], [12.0, 15.5], [18.0, 9.5]])],
        Icon::ChevronUp => &[Path(&[[6.0, 14.5], [12.0, 8.5], [18.0, 14.5]])],
        Icon::Eye => &[
            Arc([12.0, 15.75], 9.75, 202.6, 337.4),
            Arc([12.0, 8.25], 9.75, 22.6, 157.4),
            Ring([12.0, 12.0], 3.0),
        ],
        Icon::EyeOff => &[
            Arc([12.0, 15.75], 9.75, 202.6, 337.4),
            Arc([12.0, 8.25], 9.75, 22.6, 157.4),
            Ring([12.0, 12.0], 3.0),
            Path(&[[4.0, 4.0], [20.0, 20.0]]),
        ],
        Icon::Scene => &[
            Path(&[[3.0, 8.0], [3.0, 3.0], [8.0, 3.0]]),
            Path(&[[16.0, 3.0], [21.0, 3.0], [21.0, 8.0]]),
            Path(&[[21.0, 16.0], [21.0, 21.0], [16.0, 21.0]]),
            Path(&[[8.0, 21.0], [3.0, 21.0], [3.0, 16.0]]),
            Path(&[
                [12.0, 6.5],
                [17.0, 9.25],
                [17.0, 14.75],
                [12.0, 17.5],
                [7.0, 14.75],
                [7.0, 9.25],
                [12.0, 6.5],
            ]),
            Path(&[[7.0, 9.25], [12.0, 12.0], [17.0, 9.25]]),
            Path(&[[12.0, 12.0], [12.0, 17.5]]),
        ],
        Icon::Picture => &[
            Frame([3.0, 4.0, 21.0, 20.0], 2.0),
            Path(&[
                [3.5, 17.0],
                [9.0, 11.5],
                [13.0, 15.5],
                [15.5, 13.0],
                [20.5, 18.0],
            ]),
            Ring([16.0, 8.5], 1.5),
        ],
        Icon::Cube => &[
            Path(&[
                [12.0, 3.0],
                [20.0, 7.5],
                [20.0, 16.5],
                [12.0, 21.0],
                [4.0, 16.5],
                [4.0, 7.5],
                [12.0, 3.0],
            ]),
            Path(&[[4.0, 7.5], [12.0, 12.0], [20.0, 7.5]]),
            Path(&[[12.0, 12.0], [12.0, 21.0]]),
        ],
        Icon::Sphere => &[
            Ring([12.0, 12.0], 9.0),
            Arc([12.0, 0.0], 15.0, 53.13, 126.87),
            Arc([0.0, 12.0], 15.0, -36.87, 36.87),
        ],
        Icon::Sun => &[
            Ring([12.0, 12.0], 4.0),
            Path(&[[12.0, 2.5], [12.0, 5.0]]),
            Path(&[[12.0, 19.0], [12.0, 21.5]]),
            Path(&[[2.5, 12.0], [5.0, 12.0]]),
            Path(&[[19.0, 12.0], [21.5, 12.0]]),
            Path(&[[5.3, 5.3], [7.05, 7.05]]),
            Path(&[[16.95, 16.95], [18.7, 18.7]]),
            Path(&[[18.7, 5.3], [16.95, 7.05]]),
            Path(&[[7.05, 16.95], [5.3, 18.7]]),
        ],
        Icon::Camera => &[
            Frame([3.0, 7.0, 15.0, 17.0], 2.0),
            Path(&[[15.0, 10.5], [21.0, 7.5], [21.0, 16.5], [15.0, 13.5]]),
        ],
        Icon::Folder => &[FOLDER],
        // The folder, and in it a house: its roof, its walls.
        Icon::FolderHome => &[
            FOLDER,
            Path(&[[8.5, 13.5], [12.0, 10.5], [15.5, 13.5]]),
            Path(&[[9.75, 12.5], [9.75, 16.5], [14.25, 16.5], [14.25, 12.5]]),
        ],
        Icon::File => &[
            Path(&[
                [6.0, 3.0],
                [14.0, 3.0],
                [19.0, 8.0],
                [19.0, 21.0],
                [6.0, 21.0],
                [6.0, 3.0],
            ]),
            Path(&[[14.0, 3.0], [14.0, 8.0], [19.0, 8.0]]),
        ],
        Icon::Settings => &[
            Ring([12.0, 12.0], 3.0),
            Ring([12.0, 12.0], 7.0),
            Path(&[[12.0, 2.5], [12.0, 5.0]]),
            Path(&[[12.0, 19.0], [12.0, 21.5]]),
            Path(&[[2.5, 12.0], [5.0, 12.0]]),
            Path(&[[19.0, 12.0], [21.5, 12.0]]),
            Path(&[[5.3, 5.3], [7.05, 7.05]]),
            Path(&[[16.95, 16.95], [18.7, 18.7]]),
            Path(&[[18.7, 5.3], [16.95, 7.05]]),
            Path(&[[7.05, 16.95], [5.3, 18.7]]),
        ],
        Icon::Select => &[Path(&[
            [6.0, 3.5],
            [6.0, 19.0],
            [10.0, 15.0],
            [13.0, 21.0],
            [15.5, 19.8],
            [12.6, 14.0],
            [18.0, 14.0],
            [6.0, 3.5],
        ])],
        Icon::Move => &[
            Path(&[[12.0, 3.0], [12.0, 21.0]]),
            Path(&[[3.0, 12.0], [21.0, 12.0]]),
            Path(&[[9.5, 5.5], [12.0, 3.0], [14.5, 5.5]]),
            Path(&[[9.5, 18.5], [12.0, 21.0], [14.5, 18.5]]),
            Path(&[[5.5, 9.5], [3.0, 12.0], [5.5, 14.5]]),
            Path(&[[18.5, 9.5], [21.0, 12.0], [18.5, 14.5]]),
        ],
        Icon::Axes => &[
            Path(&[[12.0, 13.0], [12.0, 4.0]]),
            Path(&[[9.8, 6.2], [12.0, 4.0], [14.2, 6.2]]),
            Path(&[[12.0, 13.0], [4.5, 18.0]]),
            Path(&[[5.8, 14.5], [4.5, 18.0], [8.2, 18.2]]),
            Path(&[[12.0, 13.0], [19.5, 18.0]]),
            Path(&[[18.2, 14.5], [19.5, 18.0], [15.8, 18.2]]),
        ],
        Icon::AxesLocked => &[
            Path(&[[10.0, 14.0], [10.0, 5.0]]),
            Path(&[[7.8, 7.2], [10.0, 5.0], [12.2, 7.2]]),
            Path(&[[10.0, 14.0], [3.5, 18.5]]),
            Path(&[[4.7, 15.1], [3.5, 18.5], [7.1, 18.8]]),
            Path(&[[10.0, 14.0], [16.5, 18.5]]),
            Path(&[[15.3, 15.1], [16.5, 18.5], [12.9, 18.8]]),
            Block([14.5, 7.0, 21.0, 12.0], 1.0),
            Arc([17.75, 7.0], 2.0, 180.0, 360.0),
        ],
        Icon::Shapes => &[
            Path(&[[12.0, 3.0], [16.0, 9.5], [8.0, 9.5], [12.0, 3.0]]),
            Frame([3.5, 13.5, 10.5, 20.5], 1.0),
            Ring([17.0, 17.0], 3.5),
        ],
        Icon::PlaceShapes => &[
            Frame([3.5, 3.5, 10.5, 10.5], 1.0),
            Ring([17.0, 7.0], 3.5),
            Path(&[[7.0, 13.5], [10.5, 20.0], [3.5, 20.0], [7.0, 13.5]]),
            Path(&[[17.0, 13.5], [17.0, 20.5]]),
            Path(&[[13.5, 17.0], [20.5, 17.0]]),
        ],
        Icon::ThreeD => &[
            Path(&[
                [3.5, 7.0],
                [5.0, 5.5],
                [8.5, 5.5],
                [10.0, 7.0],
                [10.0, 10.0],
                [8.5, 11.5],
                [6.5, 11.5],
            ]),
            Path(&[
                [8.5, 11.5],
                [10.0, 13.0],
                [10.0, 16.5],
                [8.5, 18.0],
                [5.0, 18.0],
                [3.5, 16.5],
            ]),
            Path(&[
                [13.5, 5.5],
                [17.0, 5.5],
                [20.0, 8.5],
                [20.0, 15.0],
                [17.0, 18.0],
                [13.5, 18.0],
                [13.5, 5.5],
            ]),
        ],
        Icon::Scale => &[
            Frame([3.5, 12.5, 11.5, 20.5], 1.5),
            Path(&[
                [3.5, 8.5],
                [3.5, 3.5],
                [20.5, 3.5],
                [20.5, 20.5],
                [15.5, 20.5],
            ]),
            Path(&[[9.5, 14.5], [16.0, 8.0]]),
            Path(&[[11.5, 8.0], [16.0, 8.0], [16.0, 12.5]]),
        ],
        Icon::Grid => &[
            Frame([4.0, 4.0, 20.0, 20.0], 1.5),
            Path(&[[9.33, 4.0], [9.33, 20.0]]),
            Path(&[[14.67, 4.0], [14.67, 20.0]]),
            Path(&[[4.0, 9.33], [20.0, 9.33]]),
            Path(&[[4.0, 14.67], [20.0, 14.67]]),
        ],
        Icon::Angle => &[
            Path(&[[16.0, 4.0], [4.0, 19.0], [20.0, 19.0]]),
            Arc([4.0, 19.0], 9.0, -51.3, 0.0),
        ],
        Icon::Play => &[Fill(&[[7.0, 4.5], [19.5, 12.0], [7.0, 19.5]])],
        Icon::Stop => &[Block([6.0, 6.0, 18.0, 18.0], 1.5)],
        Icon::Tree => &[
            Frame([3.0, 3.0, 10.0, 8.0], 1.0),
            Path(&[[6.5, 8.0], [6.5, 18.0], [13.0, 18.0]]),
            Path(&[[6.5, 12.0], [13.0, 12.0]]),
            Frame([13.0, 10.0, 21.0, 14.0], 1.0),
            Frame([13.0, 16.0, 21.0, 20.0], 1.0),
        ],
        Icon::Properties => &[
            Path(&[[3.0, 7.0], [7.0, 7.0]]),
            Ring([9.5, 7.0], 2.5),
            Path(&[[12.0, 7.0], [21.0, 7.0]]),
            Path(&[[3.0, 17.0], [12.0, 17.0]]),
            Ring([14.5, 17.0], 2.5),
            Path(&[[17.0, 17.0], [21.0, 17.0]]),
        ],
        Icon::Create => &[
            Frame([4.0, 4.0, 20.0, 20.0], 3.0),
            Path(&[[12.0, 8.0], [12.0, 16.0]]),
            Path(&[[8.0, 12.0], [16.0, 12.0]]),
        ],
        Icon::Files => &[
            Path(&[
                [7.0, 4.0],
                [11.0, 4.0],
                [12.5, 6.0],
                [21.0, 6.0],
                [21.0, 16.0],
                [7.0, 16.0],
                [7.0, 4.0],
            ]),
            Path(&[[3.5, 8.0], [3.5, 20.0], [17.0, 20.0]]),
        ],
        Icon::Log => &[
            Frame([4.0, 3.0, 20.0, 21.0], 1.5),
            Path(&[[8.0, 8.0], [16.0, 8.0]]),
            Path(&[[8.0, 12.0], [16.0, 12.0]]),
            Path(&[[8.0, 16.0], [13.0, 16.0]]),
        ],
        Icon::Filter => &[
            Path(&[[3.5, 7.0], [20.5, 7.0]]),
            Path(&[[6.5, 12.0], [17.5, 12.0]]),
            Path(&[[10.5, 17.0], [13.5, 17.0]]),
        ],
        Icon::ListView => &[
            Path(&[[9.0, 6.0], [20.0, 6.0]]),
            Path(&[[9.0, 12.0], [20.0, 12.0]]),
            Path(&[[9.0, 18.0], [20.0, 18.0]]),
            Dot([5.0, 6.0], 1.5),
            Dot([5.0, 12.0], 1.5),
            Dot([5.0, 18.0], 1.5),
        ],
        Icon::ListChoice => &[
            Frame([2.5, 7.0, 21.5, 17.0], 5.0),
            Fill(&[[14.0, 10.75], [19.0, 10.75], [16.5, 13.75]]),
        ],
        Icon::GridView => &[
            Frame([4.0, 4.0, 10.5, 10.5], 1.0),
            Frame([13.5, 4.0, 20.0, 10.5], 1.0),
            Frame([4.0, 13.5, 10.5, 20.0], 1.0),
            Frame([13.5, 13.5, 20.0, 20.0], 1.0),
        ],
        Icon::ArrowLeft => &[
            Path(&[[5.0, 12.0], [19.0, 12.0]]),
            Path(&[[11.0, 6.0], [5.0, 12.0], [11.0, 18.0]]),
        ],
        Icon::ArrowRight => &[
            Path(&[[5.0, 12.0], [19.0, 12.0]]),
            Path(&[[13.0, 6.0], [19.0, 12.0], [13.0, 18.0]]),
        ],
        Icon::ArrowUp => &[
            Path(&[[12.0, 5.0], [12.0, 19.0]]),
            Path(&[[6.0, 11.0], [12.0, 5.0], [18.0, 11.0]]),
        ],
        Icon::More => &[
            Dot([5.5, 12.0], 1.75),
            Dot([12.0, 12.0], 1.75),
            Dot([18.5, 12.0], 1.75),
        ],
        Icon::Bulb => &[
            Arc([12.0, 11.0], 5.5, 140.0, 400.0),
            Path(&[[7.79, 14.54], [9.5, 17.5], [14.5, 17.5], [16.21, 14.54]]),
            Path(&[[10.0, 20.5], [14.0, 20.5]]),
            Path(&[[12.0, 1.5], [12.0, 3.0]]),
            Path(&[[4.6, 4.1], [5.7, 5.2]]),
            Path(&[[19.4, 4.1], [18.3, 5.2]]),
            Path(&[[1.8, 11.0], [3.3, 11.0]]),
            Path(&[[22.2, 11.0], [20.7, 11.0]]),
        ],
        Icon::Person => &[Ring([12.0, 7.5], 3.5), Arc([12.0, 21.0], 7.5, 195.0, 345.0)],
        Icon::ArrowDiagonal => &[
            Path(&[[5.0, 19.0], [18.0, 6.0]]),
            Path(&[[10.0, 6.0], [18.0, 6.0], [18.0, 14.0]]),
        ],
        Icon::Capsule => &[
            Union(&[Bar([7.5, 16.5], [16.5, 7.5], 4.5)]),
            Path(&[[8.8, 8.8], [15.2, 15.2]]),
        ],
        Icon::Crosshair => &[
            Ring([12.0, 12.0], 7.0),
            Path(&[[12.0, 2.0], [12.0, 7.5]]),
            Path(&[[12.0, 16.5], [12.0, 22.0]]),
            Path(&[[2.0, 12.0], [7.5, 12.0]]),
            Path(&[[16.5, 12.0], [22.0, 12.0]]),
        ],
        Icon::Spotlight => &[
            Frame([9.0, 2.5, 15.0, 7.5], 1.0),
            Path(&[[9.5, 7.5], [5.0, 18.5], [19.0, 18.5], [14.5, 7.5]]),
            Path(&[[8.0, 21.5], [16.0, 21.5]]),
        ],
        Icon::AmbientLight => &[
            Arc([12.0, 14.0], 4.0, 180.0, 360.0),
            Path(&[[3.0, 14.0], [21.0, 14.0]]),
            Path(&[[5.5, 17.5], [18.5, 17.5]]),
            Path(&[[8.5, 21.0], [15.5, 21.0]]),
            Path(&[[6.36, 11.95], [4.01, 11.09]]),
            Path(&[[8.56, 9.09], [7.12, 7.04]]),
            Path(&[[12.0, 8.0], [12.0, 5.5]]),
            Path(&[[15.44, 9.09], [16.88, 7.04]]),
            Path(&[[17.64, 11.95], [19.99, 11.09]]),
        ],
        Icon::Square => &[Frame([5.0, 5.0, 19.0, 19.0], 1.5)],
        Icon::Magnet => &[
            Arc([12.0, 11.0], 8.0, 0.0, 180.0),
            Arc([12.0, 11.0], 3.0, 0.0, 180.0),
            Path(&[[4.0, 11.0], [4.0, 4.0], [9.0, 4.0], [9.0, 11.0]]),
            Path(&[[15.0, 11.0], [15.0, 4.0], [20.0, 4.0], [20.0, 11.0]]),
            Path(&[[4.0, 7.5], [9.0, 7.5]]),
            Path(&[[15.0, 7.5], [20.0, 7.5]]),
        ],
        Icon::Gamepad => &[
            Frame([2.5, 7.0, 21.5, 18.0], 4.5),
            Path(&[[7.5, 10.5], [7.5, 14.5]]),
            Path(&[[5.5, 12.5], [9.5, 12.5]]),
            Dot([15.5, 11.2], 1.2),
            Dot([18.0, 13.8], 1.2),
        ],
        Icon::Gauge => &[
            Arc([12.0, 13.0], 9.0, 150.0, 390.0),
            Path(&[[12.0, 13.0], [16.0, 8.5]]),
            Dot([12.0, 13.0], 1.8),
        ],
        Icon::History => &[
            Arc([12.5, 12.0], 8.5, 200.0, 520.0),
            Path(&[[2.3, 6.6], [4.51, 9.09], [7.4, 7.9]]),
            Path(&[[12.5, 7.5], [12.5, 12.0], [15.5, 14.0]]),
        ],
        Icon::Alert => &[
            Ring([12.0, 12.0], 9.0),
            Path(&[[12.0, 7.0], [12.0, 13.0]]),
            Dot([12.0, 16.5], 1.4),
        ],
        Icon::Cloud => &[Union(&[
            Disc([8.0, 14.5], 4.0),
            Disc([12.5, 11.0], 5.0),
            Disc([17.0, 15.0], 3.5),
            Slab([8.5, 12.0, 16.5, 18.5], 0.0),
        ])],
        Icon::Star => &[Path(&[
            [12.00, 3.30],
            [14.29, 9.64],
            [21.04, 9.86],
            [15.71, 14.01],
            [17.58, 20.49],
            [12.00, 16.70],
            [6.42, 20.49],
            [8.29, 14.01],
            [2.96, 9.86],
            [9.71, 9.64],
            [12.00, 3.30],
        ])],
        Icon::Library => &[
            Frame([3.5, 4.0, 8.0, 20.0], 1.0),
            Frame([8.0, 4.0, 12.5, 20.0], 1.0),
            Path(&[
                [14.0, 5.2],
                [18.2, 4.1],
                [21.2, 19.2],
                [17.0, 20.3],
                [14.0, 5.2],
            ]),
        ],
        Icon::Sparkle => &[Path(&[
            [12.00, 2.50],
            [14.02, 9.98],
            [21.50, 12.00],
            [14.02, 14.02],
            [12.00, 21.50],
            [9.98, 14.02],
            [2.50, 12.00],
            [9.98, 9.98],
            [12.00, 2.50],
        ])],
        Icon::Walk => &[
            Ring([14.0, 4.5], 2.0),
            Path(&[[13.0, 8.0], [11.0, 14.0], [8.0, 20.5]]),
            Path(&[[11.0, 14.0], [14.5, 17.0], [15.0, 21.0]]),
            Path(&[
                [7.5, 11.5],
                [10.0, 8.5],
                [13.0, 8.0],
                [15.5, 11.0],
                [18.0, 12.0],
            ]),
        ],
        Icon::Aperture => &[
            Ring([12.0, 12.0], 9.0),
            Path(&[[14.10, 8.36], [19.27, 17.31]]),
            Path(&[[16.20, 12.00], [11.03, 20.95]]),
            Path(&[[14.10, 15.64], [3.77, 15.64]]),
            Path(&[[9.90, 15.64], [4.73, 6.69]]),
            Path(&[[7.80, 12.00], [12.97, 3.05]]),
            Path(&[[9.90, 8.36], [20.23, 8.36]]),
        ],
        Icon::Anchor => &[
            Ring([12.0, 5.0], 2.0),
            Path(&[[12.0, 7.0], [12.0, 21.0]]),
            Path(&[[8.0, 10.5], [16.0, 10.5]]),
            Arc([12.0, 13.0], 8.0, 30.0, 150.0),
            Path(&[[16.5, 16.2], [18.93, 17.0], [19.8, 14.6]]),
            Path(&[[7.5, 16.2], [5.07, 17.0], [4.2, 14.6]]),
        ],
        Icon::SelectBox => &[
            Path(&[[4.0, 7.0], [4.0, 4.0], [7.0, 4.0]]),
            Path(&[[17.0, 4.0], [20.0, 4.0], [20.0, 7.0]]),
            Path(&[[20.0, 17.0], [20.0, 20.0], [17.0, 20.0]]),
            Path(&[[7.0, 20.0], [4.0, 20.0], [4.0, 17.0]]),
            Path(&[[10.5, 4.0], [13.5, 4.0]]),
            Path(&[[10.5, 20.0], [13.5, 20.0]]),
            Path(&[[4.0, 10.5], [4.0, 13.5]]),
            Path(&[[20.0, 10.5], [20.0, 13.5]]),
        ],
        Icon::Collections => &[
            Frame([3.0, 9.0, 16.0, 21.0], 1.5),
            Path(&[
                [5.5, 9.0],
                [5.5, 6.5],
                [18.5, 6.5],
                [18.5, 18.5],
                [16.0, 18.5],
            ]),
            Path(&[
                [8.0, 6.5],
                [8.0, 4.0],
                [21.0, 4.0],
                [21.0, 16.0],
                [18.5, 16.0],
            ]),
        ],
        Icon::FolderPlus => &[
            FOLDER,
            Path(&[[12.0, 10.5], [12.0, 16.5]]),
            Path(&[[9.0, 13.5], [15.0, 13.5]]),
        ],
        Icon::FolderRemove => &[
            FOLDER,
            Path(&[[9.75, 11.25], [14.25, 15.75]]),
            Path(&[[14.25, 11.25], [9.75, 15.75]]),
        ],
        Icon::FolderOpen => &[
            Path(&[
                [3.0, 19.0],
                [3.0, 5.0],
                [9.0, 5.0],
                [11.0, 7.5],
                [18.0, 7.5],
                [18.0, 10.0],
            ]),
            Path(&[
                [3.0, 19.0],
                [6.0, 10.0],
                [22.0, 10.0],
                [19.0, 19.0],
                [3.0, 19.0],
            ]),
        ],
        Icon::FolderStack => &[
            Path(&[
                [5.0, 8.0],
                [5.0, 3.0],
                [10.0, 3.0],
                [11.5, 5.0],
                [22.0, 5.0],
                [22.0, 17.0],
                [19.0, 17.0],
            ]),
            Path(&[
                [2.0, 8.0],
                [7.0, 8.0],
                [8.5, 10.0],
                [19.0, 10.0],
                [19.0, 20.0],
                [2.0, 20.0],
                [2.0, 8.0],
            ]),
        ],
        Icon::Code => &[
            Path(&[
                [9.0, 4.0],
                [7.5, 4.0],
                [6.5, 5.0],
                [6.5, 10.0],
                [5.0, 12.0],
                [6.5, 14.0],
                [6.5, 19.0],
                [7.5, 20.0],
                [9.0, 20.0],
            ]),
            Path(&[
                [15.0, 4.0],
                [16.5, 4.0],
                [17.5, 5.0],
                [17.5, 10.0],
                [19.0, 12.0],
                [17.5, 14.0],
                [17.5, 19.0],
                [16.5, 20.0],
                [15.0, 20.0],
            ]),
        ],
        Icon::Audio => &[
            Path(&[
                [3.5, 9.5],
                [7.5, 9.5],
                [12.5, 5.0],
                [12.5, 19.0],
                [7.5, 14.5],
                [3.5, 14.5],
                [3.5, 9.5],
            ]),
            Arc([12.5, 12.0], 4.0, -45.0, 45.0),
            Arc([12.5, 12.0], 8.0, -45.0, 45.0),
        ],
        Icon::Effects => &[
            Path(&[
                [9.50, 6.50],
                [11.09, 12.41],
                [17.00, 14.00],
                [11.09, 15.59],
                [9.50, 21.50],
                [7.91, 15.59],
                [2.00, 14.00],
                [7.91, 12.41],
                [9.50, 6.50],
            ]),
            Path(&[
                [18.00, 2.20],
                [18.81, 5.19],
                [21.80, 6.00],
                [18.81, 6.81],
                [18.00, 9.80],
                [17.19, 6.81],
                [14.20, 6.00],
                [17.19, 5.19],
                [18.00, 2.20],
            ]),
        ],
        Icon::Controls => &[
            Union(&[
                Disc([7.0, 13.5], 5.0),
                Disc([17.0, 13.5], 5.0),
                Slab([7.0, 8.5, 17.0, 15.0], 0.0),
            ]),
            Path(&[[7.0, 11.5], [7.0, 15.5]]),
            Path(&[[5.0, 13.5], [9.0, 13.5]]),
            Dot([16.0, 12.5], 1.1),
            Dot([18.0, 14.8], 1.1),
        ],
        Icon::Check => &[Path(&[[5.0, 12.5], [10.0, 17.5], [19.5, 7.0]])],
        Icon::Minus => &[Path(&[[6.0, 12.0], [18.0, 12.0]])],
        Icon::Reset => &[
            Arc([12.0, 12.0], 8.0, 200.0, 520.0),
            Path(&[[1.9, 6.8], [4.48, 9.26], [7.3, 7.6]]),
            Dot([12.0, 12.0], 1.8),
        ],
        Icon::Hexagon => &[Path(&[
            [12.0, 3.5],
            [19.4, 7.75],
            [19.4, 16.25],
            [12.0, 20.5],
            [4.6, 16.25],
            [4.6, 7.75],
            [12.0, 3.5],
        ])],
        Icon::Ground => &[
            Path(&[[12.0, 4.0], [12.0, 15.0]]),
            Path(&[[8.5, 11.5], [12.0, 15.0], [15.5, 11.5]]),
            Path(&[[5.0, 19.5], [19.0, 19.5]]),
        ],
        Icon::Bot => &[
            Frame([4.5, 9.0, 19.5, 19.5], 4.0),
            Path(&[[12.0, 9.0], [12.0, 6.0]]),
            Dot([12.0, 4.8], 1.4),
            Path(&[[8.5, 14.25], [10.0, 14.25]]),
            Path(&[[14.0, 14.25], [15.5, 14.25]]),
        ],
        Icon::Link => &[
            Frame([2.5, 8.0, 11.5, 16.0], 4.0),
            Frame([12.5, 8.0, 21.5, 16.0], 4.0),
            Path(&[[8.0, 12.0], [16.0, 12.0]]),
        ],
        Icon::LinkOff => &[
            Frame([2.5, 8.0, 11.5, 16.0], 4.0),
            Frame([12.5, 8.0, 21.5, 16.0], 4.0),
            Path(&[[3.0, 3.0], [21.0, 21.0]]),
        ],
        Icon::Padlock => &[
            Block([5.0, 10.5, 19.0, 21.0], 2.0),
            Path(&[[8.0, 10.5], [8.0, 7.0]]),
            Path(&[[16.0, 10.5], [16.0, 7.0]]),
            Arc([12.0, 7.0], 4.0, 180.0, 360.0),
        ],
        Icon::PadlockOpen => &[
            Frame([5.0, 10.5, 19.0, 21.0], 2.0),
            Dot([12.0, 15.75], 1.5),
            Path(&[[16.0, 10.5], [16.0, 5.5]]),
            Path(&[[8.0, 5.5], [8.0, 6.5]]),
            Arc([12.0, 5.5], 4.0, 180.0, 360.0),
        ],
        Icon::Sweep => &[
            Path(&[[2.5, 6.0], [13.5, 6.0]]),
            Path(&[[6.0, 6.0], [6.0, 4.0], [10.0, 4.0], [10.0, 6.0]]),
            Path(&[[4.0, 6.0], [4.5, 19.0], [11.5, 19.0], [12.0, 6.0]]),
            Path(&[[16.0, 9.0], [22.0, 9.0]]),
            Path(&[[16.0, 13.0], [21.0, 13.0]]),
            Path(&[[16.0, 17.0], [19.0, 17.0]]),
        ],
        Icon::Done => &[
            Ring([12.0, 12.0], 9.0),
            Path(&[[8.0, 12.5], [11.0, 15.5], [16.5, 9.5]]),
        ],
        Icon::Warning => &[
            Path(&[[12.0, 3.5], [21.5, 20.0], [2.5, 20.0], [12.0, 3.5]]),
            Path(&[[12.0, 9.5], [12.0, 14.0]]),
            Dot([12.0, 17.0], 1.3),
        ],
        Icon::Trash => &[
            Path(&[[4.0, 6.5], [20.0, 6.5]]),
            Path(&[[9.5, 6.5], [9.5, 3.5], [14.5, 3.5], [14.5, 6.5]]),
            Path(&[[6.0, 6.5], [7.0, 21.0], [17.0, 21.0], [18.0, 6.5]]),
            Path(&[[10.0, 10.5], [10.0, 17.0]]),
            Path(&[[14.0, 10.5], [14.0, 17.0]]),
        ],
        // The sheet behind shows its left and top edges only, its corner rounded.
        Icon::Copy => &[
            Frame([8.0, 6.0, 20.0, 22.0], 2.0),
            Path(&[[3.0, 17.0], [3.0, 4.0]]),
            Arc([5.0, 4.0], 2.0, 180.0, 270.0),
            Path(&[[5.0, 2.0], [16.0, 2.0]]),
        ],
        // Each corner a short arm on each side and a rounded elbow, on the edge of the square.
        Icon::CropFree => &[
            Path(&[[4.0, 9.0], [4.0, 6.0]]),
            Arc([6.0, 6.0], 2.0, 180.0, 270.0),
            Path(&[[6.0, 4.0], [9.0, 4.0]]),
            Path(&[[15.0, 4.0], [18.0, 4.0]]),
            Arc([18.0, 6.0], 2.0, 270.0, 360.0),
            Path(&[[20.0, 6.0], [20.0, 9.0]]),
            Path(&[[20.0, 15.0], [20.0, 18.0]]),
            Arc([18.0, 18.0], 2.0, 0.0, 90.0),
            Path(&[[18.0, 20.0], [15.0, 20.0]]),
            Path(&[[9.0, 20.0], [6.0, 20.0]]),
            Arc([6.0, 18.0], 2.0, 90.0, 180.0),
            Path(&[[4.0, 18.0], [4.0, 15.0]]),
        ],
        // The eye of `Eye`, its lower lid stopped short of the tick.
        Icon::EyeCheck => &[
            Arc([12.0, 15.75], 9.75, 202.6, 337.4),
            Arc([12.0, 8.25], 9.75, 80.0, 157.4),
            Ring([12.0, 12.0], 3.0),
            Path(&[[15.0, 18.0], [17.5, 20.5], [22.0, 16.0]]),
        ],
        // The pencil leaning to the right, its point at the lower left; the line under it.
        Icon::Rename => &[
            Path(&[
                [5.0, 16.0],
                [15.5, 5.5],
                [18.5, 8.5],
                [8.0, 19.0],
                [4.0, 20.0],
                [5.0, 16.0],
            ]),
            Path(&[[13.0, 8.0], [16.0, 11.0]]),
            Path(&[[12.0, 20.0], [21.0, 20.0]]),
        ],
        // Two rings for the fingers, the blades crossing above them.
        Icon::Scissors => &[
            Ring([6.0, 18.0], 3.0),
            Ring([18.0, 18.0], 3.0),
            Path(&[[8.0, 15.8], [18.0, 4.0]]),
            Path(&[[16.0, 15.8], [6.0, 4.0]]),
        ],
        Icon::Clipboard => &[
            Frame([5.0, 5.0, 19.0, 21.0], 2.0),
            Frame([9.0, 3.0, 15.0, 7.0], 1.0),
        ],
        // A box at the top, a line down from it, a step to a box, a further step to another.
        Icon::Descendants => &[
            Frame([3.0, 3.0, 9.0, 8.0], 1.0),
            Path(&[[6.0, 8.0], [6.0, 13.0], [10.0, 13.0]]),
            Path(&[[13.0, 13.0], [13.0, 18.5], [16.0, 18.5]]),
            Frame([10.0, 11.0, 16.0, 15.0], 1.0),
            Frame([16.0, 16.5, 21.0, 20.5], 1.0),
        ],
        Icon::DotGrid => &[
            Dot([6.0, 6.0], 1.3),
            Dot([10.0, 6.0], 1.3),
            Dot([14.0, 6.0], 1.3),
            Dot([18.0, 6.0], 1.3),
            Dot([6.0, 10.0], 1.3),
            Dot([10.0, 10.0], 1.3),
            Dot([14.0, 10.0], 1.3),
            Dot([18.0, 10.0], 1.3),
            Dot([6.0, 14.0], 1.3),
            Dot([10.0, 14.0], 1.3),
            Dot([14.0, 14.0], 1.3),
            Dot([18.0, 14.0], 1.3),
            Dot([6.0, 18.0], 1.3),
            Dot([10.0, 18.0], 1.3),
            Dot([14.0, 18.0], 1.3),
            Dot([18.0, 18.0], 1.3),
        ],
        // The folder stops short of the lens at its lower right.
        Icon::FolderSearch => &[
            Path(&[
                [11.0, 19.0],
                [3.0, 19.0],
                [3.0, 5.0],
                [9.0, 5.0],
                [11.0, 7.5],
                [21.0, 7.5],
                [21.0, 11.0],
            ]),
            Ring([16.0, 16.0], 3.0),
            Path(&[[18.2, 18.2], [21.0, 21.0]]),
        ],
        // The body from the nose to the tail, the wings across, the tail plane at its end.
        Icon::Airplane => &[
            Path(&[[12.0, 2.5], [12.0, 19.0]]),
            Path(&[[3.0, 13.5], [12.0, 9.0], [21.0, 13.5]]),
            Path(&[[8.5, 21.0], [12.0, 19.0], [15.5, 21.0]]),
        ],
        // The head and the shoulders, an eye of two lids and its pupil at the foot.
        Icon::PersonEye => &[
            Ring([9.0, 6.5], 3.5),
            Arc([9.0, 19.0], 6.5, 195.0, 290.0),
            Arc([17.0, 21.5], 5.0, 220.0, 320.0),
            Arc([17.0, 13.5], 5.0, 40.0, 140.0),
            Dot([17.0, 17.5], 1.4),
        ],
        // The camera and its lens on top, the head and the shoulders under it.
        Icon::CameraPerson => &[
            Frame([3.0, 3.0, 14.0, 10.0], 1.5),
            Path(&[[14.0, 5.5], [19.0, 3.5], [19.0, 9.5], [14.0, 7.5]]),
            Ring([12.0, 15.0], 2.5),
            Arc([12.0, 23.5], 5.5, 200.0, 340.0),
        ],
        // Three panels, each folded down the next.
        Icon::MapFolded => &[
            Path(&[
                [3.0, 6.0],
                [9.0, 4.0],
                [15.0, 6.0],
                [21.0, 4.0],
                [21.0, 18.0],
                [15.0, 20.0],
                [9.0, 18.0],
                [3.0, 20.0],
                [3.0, 6.0],
            ]),
            Path(&[[9.0, 4.0], [9.0, 18.0]]),
            Path(&[[15.0, 6.0], [15.0, 20.0]]),
        ],
        // The body with its roof, the two wheels under it.
        Icon::Car => &[
            Path(&[
                [5.0, 16.0],
                [3.0, 16.0],
                [3.0, 12.0],
                [6.0, 11.0],
                [8.0, 7.0],
                [16.0, 7.0],
                [18.0, 11.0],
                [21.0, 12.0],
                [21.0, 16.0],
                [19.0, 16.0],
            ]),
            Path(&[[10.0, 16.0], [14.0, 16.0]]),
            Ring([7.5, 16.5], 2.0),
            Ring([16.5, 16.5], 2.0),
        ],
        // The runway, the airplane climbing over it: its body, its wing, its tail.
        Icon::AirplaneTakeoff => &[
            Path(&[[3.0, 21.0], [21.0, 21.0]]),
            Path(&[[4.0, 16.0], [20.0, 8.0]]),
            Path(&[[9.5, 8.5], [13.5, 11.5], [11.0, 16.5]]),
            Path(&[[5.0, 12.0], [6.5, 15.5]]),
        ],
        // The page and its folded corner, a clock over its foot.
        Icon::FileClock => &[
            Path(&[
                [10.0, 21.0],
                [5.0, 21.0],
                [5.0, 3.0],
                [13.0, 3.0],
                [18.0, 8.0],
                [18.0, 10.0],
            ]),
            Path(&[[13.0, 3.0], [13.0, 8.0], [18.0, 8.0]]),
            Ring([16.5, 16.5], 4.5),
            Path(&[[16.5, 14.5], [16.5, 16.5], [18.0, 17.5]]),
        ],
    }
}

/// Draws `icon` in `color` on `canvas`, in the square of `size` pixels whose top left is at `x`,
/// `y`. Only the pixels inside the clip of the canvas are measured and drawn. The alpha of
/// `color` is not read: the icon is laid as much as it covers, opaque. No allocation.
pub(crate) fn draw(canvas: &mut Canvas, icon: Icon, x: i64, y: i64, size: i64, color: Pixel) {
    let raster = Raster::new(icon, size);
    blend(canvas, (x, y), size, color, |column, row| {
        raster.covered(column, row)
    });
}

/// An icon at a side in pixels, ready to say how much of each of its pixels it covers.
struct Raster {
    /// Its shapes.
    shapes: &'static [Shape],
    /// Pixels per unit.
    scale: f32,
    /// Half the stroke, in pixels.
    half_stroke: f32,
}

impl Raster {
    /// `icon` at `size` pixels.
    fn new(icon: Icon, size: i64) -> Self {
        let scale = size as f32 / GRID;
        Self {
            shapes: shapes(icon),
            scale,
            half_stroke: STROKE * scale / 2.0,
        }
    }

    /// How much of the pixel at `column`, `row` of its square it covers, 0 to 255.
    fn covered(&self, column: i64, row: i64) -> u8 {
        let point = [
            (column as f32 + HALF) / self.scale,
            (row as f32 + HALF) / self.scale,
        ];
        let coverage = self
            .shapes
            .iter()
            .map(|shape| coverage(*shape, point, self.scale, self.half_stroke))
            .fold(0.0, f32::max);
        (coverage * f32::from(u8::MAX)).round() as u8
    }
}

/// Mixes `color` into the square of `size` pixels at `x`, `y` of `canvas`, each pixel by what
/// `covered` gives for its column and row in the square; nothing outside the canvas.
fn blend(
    canvas: &mut Canvas,
    (x, y): (i64, i64),
    size: i64,
    color: Pixel,
    covered: impl Fn(i64, i64) -> u8,
) {
    if size <= 0 {
        return;
    }
    let rows = (y.max(0)..(y + size).min(i64::from(canvas.height()))).map(|row| row - y);
    for row in rows {
        let Some((left, pixels)) = canvas.span_mut(y + row, x, size) else {
            continue;
        };
        for (column, pixel) in (left - x..).zip(pixels) {
            let amount = covered(column, row);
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

/// The coverage of each icon drawn at each side in pixels, rasterized once and then only mixed:
/// an icon seen again costs its pixels, never its shapes. Two generations, each within the bounds:
/// new icons go into the current one; when it is full, it becomes the previous one and the one
/// before is forgotten; an icon found in the previous one is copied into the current one, never
/// rasterized again. So the icons a screen shows stay kept however many others pass, as long as
/// they fit one generation. It forgets them all when the density changes. Its room is taken as it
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

    /// Rasterizes the icon of `key` into the current generation, making a new one first when it
    /// is full; gives where it starts.
    fn rasterize(&mut self, (icon, size): IconKey, bytes: usize) -> usize {
        #[cfg(test)]
        RASTERIZED.with(|made| made.set(made.get() + 1));
        if self.full(bytes) {
            self.previous.clear();
            std::mem::swap(&mut self.current, &mut self.previous);
        }
        self.current.reserve(bytes, self.most_bytes);
        let at = self.current.coverage.len();
        let raster = Raster::new(icon, size);
        let rows = (0..size).flat_map(|row| (0..size).map(move |column| (column, row)));
        self.current
            .coverage
            .extend(rows.map(|(column, row)| raster.covered(column, row)));
        self.current.starts.insert((icon, size), at);
        at
    }

    /// Draws `icon` as [`draw`] does, its coverage taken from the cache (rasterized and kept the
    /// first time). An icon larger than all the bytes of a generation is drawn without being
    /// kept.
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
        if size == 0 || bytes > self.most_bytes {
            draw(canvas, icon, x, y, size, color);
            return;
        }
        let key = (icon, size);
        let start = if let Some(start) = self.current.starts.get(&key) {
            *start
        } else if let Some(start) = self.previous.starts.get(&key) {
            self.promote(key, *start, bytes)
        } else {
            self.rasterize(key, bytes)
        };
        let coverage = &self.current.coverage[start..start + bytes];
        blend(canvas, (x, y), size, color, |column, row| {
            let at = usize::try_from(row * size + column).unwrap_or(usize::MAX);
            coverage.get(at).copied().unwrap_or(0)
        });
    }
}

/// How much of the pixel at `point` (in units) `shape` covers, 0 to 1, at `scale` pixels per
/// unit, a stroke being `half_stroke` pixels on each side of its line.
fn coverage(shape: Shape, point: [f32; 2], scale: f32, half_stroke: f32) -> f32 {
    let stroke = |distance: f32| (half_stroke + HALF - distance * scale).clamp(0.0, 1.0);
    let fill = |signed: f32| (HALF - signed * scale).clamp(0.0, 1.0);
    match shape {
        Path(points) => stroke(
            points
                .windows(2)
                .map(|pair| segment_distance(point, pair[0], pair[1]))
                .fold(f32::INFINITY, f32::min),
        ),
        Ring(center, radius) => stroke((length(sub(point, center)) - radius).abs()),
        Arc(center, radius, from, to) => stroke(arc_distance(point, center, radius, from, to)),
        Frame(bounds, radius) => stroke(box_distance(point, bounds, radius).abs()),
        Block(bounds, radius) => fill(box_distance(point, bounds, radius)),
        Dot(center, radius) => fill(length(sub(point, center)) - radius),
        Fill(points) => fill(polygon_distance(point, points)),
        Union(parts) => stroke(
            parts
                .iter()
                .map(|part| part_distance(point, *part))
                .fold(f32::INFINITY, f32::min)
                .abs(),
        ),
    }
}

/// The signed distance from `p` to `part` (negative inside).
fn part_distance(p: [f32; 2], part: Part) -> f32 {
    match part {
        Disc(center, radius) => length(sub(p, center)) - radius,
        Bar(a, b, radius) => segment_distance(p, a, b) - radius,
        Slab(bounds, radius) => box_distance(p, bounds, radius),
    }
}

/// `a` minus `b`.
fn sub(a: [f32; 2], b: [f32; 2]) -> [f32; 2] {
    [a[0] - b[0], a[1] - b[1]]
}

/// The length of `v`.
fn length(v: [f32; 2]) -> f32 {
    v[0].hypot(v[1])
}

/// The distance from `p` to the segment from `a` to `b`.
fn segment_distance(p: [f32; 2], a: [f32; 2], b: [f32; 2]) -> f32 {
    let (along, side) = (sub(b, a), sub(p, a));
    let squared = along[0] * along[0] + along[1] * along[1];
    let t = if squared > 0.0 {
        ((side[0] * along[0] + side[1] * along[1]) / squared).clamp(0.0, 1.0)
    } else {
        0.0
    };
    length([side[0] - along[0] * t, side[1] - along[1] * t])
}

/// The distance from `p` to the arc of `center` and `radius` between the angles `from` and `to`.
fn arc_distance(p: [f32; 2], center: [f32; 2], radius: f32, from: f32, to: f32) -> f32 {
    let offset = sub(p, center);
    let angle = offset[1].atan2(offset[0]).to_degrees();
    let swept = from + (angle - from).rem_euclid(360.0);
    if swept <= to {
        return (length(offset) - radius).abs();
    }
    let end = |degrees: f32| {
        let radians = degrees.to_radians();
        [
            center[0] + radius * radians.cos(),
            center[1] + radius * radians.sin(),
        ]
    };
    length(sub(p, end(from))).min(length(sub(p, end(to))))
}

/// The signed distance from `p` to the box `bounds` with corners of `radius` (negative inside).
fn box_distance(p: [f32; 2], bounds: [f32; 4], radius: f32) -> f32 {
    let center = [(bounds[0] + bounds[2]) / 2.0, (bounds[1] + bounds[3]) / 2.0];
    let half = [(bounds[2] - bounds[0]) / 2.0, (bounds[3] - bounds[1]) / 2.0];
    let q = [
        (p[0] - center[0]).abs() - half[0] + radius,
        (p[1] - center[1]).abs() - half[1] + radius,
    ];
    let outside = length([q[0].max(0.0), q[1].max(0.0)]);
    outside + q[0].max(q[1]).min(0.0) - radius
}

/// The signed distance from `p` to the convex polygon `points` (negative inside), exact along its
/// edges, close enough at its corners for a smoothed edge.
fn polygon_distance(p: [f32; 2], points: &[[f32; 2]]) -> f32 {
    // The winding of the polygon: the sign that turns an edge's normal outward.
    let area: f32 = points
        .iter()
        .zip(points.iter().cycle().skip(1))
        .map(|(a, b)| a[0] * b[1] - b[0] * a[1])
        .sum();
    let outward = if area >= 0.0 { 1.0 } else { -1.0 };
    points
        .iter()
        .zip(points.iter().cycle().skip(1))
        .map(|(a, b)| {
            let edge = sub(*b, *a);
            let normal = [edge[1] * outward, -edge[0] * outward];
            let side = sub(p, *a);
            (side[0] * normal[0] + side[1] * normal[1]) / length(normal).max(f32::EPSILON)
        })
        .fold(f32::NEG_INFINITY, f32::max)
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

    #[test]
    fn every_icon_draws_inside_its_square_and_smoothed() {
        const WHITE: Pixel = rgb(255, 255, 255);
        const BLACK: Pixel = rgb(0, 0, 0);
        for icon in Icon::ALL {
            let mut canvas = canvas(64, 64, BLACK);
            draw(&mut canvas, icon, 16, 16, 32, WHITE);
            let mut inked = 0;
            let mut partial = 0;
            for y in 0..64 {
                for x in 0..64 {
                    let Some(pixel) = canvas.pixel(x, y) else {
                        continue;
                    };
                    if pixel != BLACK {
                        assert!(
                            (16..48).contains(&x) && (16..48).contains(&y),
                            "{icon:?} drew at {x}, {y}"
                        );
                        inked += 1;
                        partial += usize::from(pixel[1] < u8::MAX);
                    }
                }
            }
            assert!(inked > 20, "{icon:?}: {inked} pixels");
            assert!(partial > 0, "{icon:?} has smoothed edges");
        }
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
        // Seen again: no shape rasterized, nothing allocated.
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
        cache.draw(&mut again, Icon::Trash, (0, 0), 60, INK);
        assert_eq!(cache.len(), 1);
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
            "only the icons passing are rasterized, the two of the screen never again"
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
    fn the_sheet_of_the_icons() {
        // Every icon at 16 and 32 pixels, muted at rest and in the color of the text, written
        // where `P2_APERCU_ICON_SHEET` says, to be looked at.
        let columns = 12;
        let rows = Icon::ALL.len().div_ceil(columns) as i64;
        let (width, height) = (columns as i64 * 48 + 16, rows * 88 + 16);
        let mut canvas = canvas(width as u32, height as u32, theme::PANEL);
        for (index, icon) in (0..).zip(Icon::ALL) {
            let (column, row) = (index % columns as i64, index / columns as i64);
            let (left, top) = (16 + column * 48, 16 + row * 88);
            draw(&mut canvas, icon, left, top, 16, theme::MUTED);
            draw(&mut canvas, icon, left + 18, top, 16, theme::TEXT);
            draw(&mut canvas, icon, left, top + 28, 32, theme::TEXT);
        }
        if let Some(path) = std::env::var_os("P2_APERCU_ICON_SHEET")
            && let Err(error) = crate::snapshot::write(&canvas, std::path::Path::new(&path))
        {
            panic!("{error}");
        }
    }
}
