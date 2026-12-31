//! The settings `render.*` of the scene and of the building of its meshes
//! (`docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/008-surface-de-commande.md`
//! §9): each declared once with its default, its bounds, its sources and when it takes effect. A
//! later part of the render adds its own file here, by a line `mod`.

use t3dd_geometry::{BuildParams, MAX_MESHLET_TRIANGLES, MAX_MESHLET_VERTICES, MeshletLimits};
use t3dd_reflect::Reflect;
use t3dd_settings::{SettingList, SettingSetDecl, Settings};

use crate::cull::CullTests;
use crate::helpers::GridLines;
use crate::helpers::batch::{ENDS, HelperStyle, INK_CHANNELS};
use crate::helpers::given::HelperRules;

/// The settings `render.scene.*`.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "render.scene_settings", version = 1, default)]
#[settings(domain = "render.scene", group = none)]
pub struct RenderSceneSettings {
    /// The slots of a block of the scene.
    #[reflect(range(256..=65_536), unit = "count(slots)")]
    #[setting(default = 4_096, machine = none,
              origin = "reasoning: a block is sent and grown whole, a few hundred kibibytes; to measure by bench/rendu-1m-instances",
              sources = "project, platform", writer = author,
              takes_effect = reload(module, reason = "the scene is made again with its blocks"))]
    pub block_slots: u32,

    /// The free slots kept over the instances alive, at least one block.
    #[reflect(range(0..=4_000), unit = "count(permille)")]
    #[setting(default = 250, machine = none,
              origin = "reasoning: a burst of a quarter of the scene enters without waiting; to measure by the bursts of bench/rendu-1m-instances",
              sources = "project", writer = author)]
    pub headroom_permille: u32,

    /// The records a unit of the upload copies at most.
    #[reflect(range(256..=65_536), unit = "count(slots)")]
    #[setting(default = 4_096, machine = none,
              origin = "reasoning: a block of slots; to measure, the size from which several workers gain",
              sources = "project, platform, user, session", writer = author)]
    pub upload_unit_slots: u32,

    /// The part of a region of the upload ring an image fills at most with the scene: its new objects,
    /// what moved, its geometry. The rest is for the views of the image. A larger load leaves over
    /// several images, none of which is lost for it.
    #[reflect(range(50..=950), unit = "count(permille)")]
    #[setting(default = 750, machine = none,
              origin = "reasoning: a quarter of a region holds the values of many views; to measure by the bursts of bench/rendu-1m-instances",
              sources = "project, platform, user, session", writer = author)]
    pub upload_share_permille: u32,

    /// The instances that may wait for a slot.
    #[reflect(range(0..=1_000_000), unit = "count(slots)")]
    #[setting(default = 4_096, machine = none,
              origin = "reasoning: as many as a block; to measure by the bursts of bench/rendu-1m-instances",
              sources = "project", writer = author)]
    pub waiting_capacity: u32,

    /// The first wait before what the memory of the card refused is asked again, and before an image
    /// that is late is looked at again: each one lasts twice the one before.
    #[reflect(range(1..=60_000), unit = "ms")]
    #[setting(default = 100, machine = none,
              origin = "reasoning: a few images, so that a passing refusal is not seen",
              sources = "project, platform, user, session", writer = author)]
    pub retry_least_ms: u32,

    /// The longest of these waits; the first one when it is under it.
    #[reflect(range(1..=600_000), unit = "ms")]
    #[setting(default = 4_000, machine = none,
              origin = "reasoning: what another module gives back is seen within a few seconds, arrays made for nothing stay rare",
              sources = "project, platform, user, session", writer = author)]
    pub retry_most_ms: u32,

    /// How soon the module comes back for what the card or a thread has not finished. The host never
    /// serves it more than once per nominal step (`module.service_min_gap_us`).
    #[reflect(range(100..=16_000), unit = "us")]
    #[setting(default = 1_000, machine = none,
              origin = "reasoning: a millisecond, a part of an image at any rate of images; it is asked only while something is under way",
              sources = "project, platform, user, session", writer = author)]
    pub come_back_us: u32,
}

/// The settings `render.cull.*`.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "render.cull_settings", version = 1, default)]
#[settings(domain = "render.cull", group = none)]
pub struct RenderCullSettings {
    /// The room of the list of the visible meshlets of a view: those past it are counted, not
    /// drawn. A view may have its own: `visible_capacity` in its rules. Empty (`{}` in a file, `null`
    /// in JSON): the rule, the meshlets of every instance of the scene, within what a pixel can name,
    /// which grows alone.
    #[reflect(range(1_024..=33_554_432), unit = "count(meshlets)")]
    #[setting(default = None, machine = none,
              origin = "reasoning: empty is the rule, every meshlet of the scene has its place",
              sources = "project, platform, user, session", writer = author)]
    pub visible_capacity: Option<u32>,

    /// The visible meshlets the views of a world of one output share. Past it the views that ask the
    /// most have less (`render.cull_room_reduced`), and all of it again as soon as it holds. Empty
    /// (`{}` in a file, `null` in JSON): the rule, as many as the largest buffer of the graphics card
    /// holds.
    #[reflect(range(262_144..=2_147_483_648), unit = "count(meshlets)")]
    #[setting(default = None, machine = none,
              origin = "reasoning: empty is the rule, nothing is taken from a view while the card has room; the least one leaves the most views there may be the least list each",
              sources = "project, platform, user, session", writer = author)]
    pub visible_capacity_total: Option<u32>,

    /// Whether a meshlet whose every triangle faces away from the view is left out before it is drawn.
    #[setting(default = true, machine = none,
              origin = "reasoning: a closed object shows half of its meshlets at most; a card that rejects triangles fast may gain without it, to measure by bench/rendu-1m-instances",
              sources = "project, platform, user, session", writer = author)]
    pub backface_cone: bool,

    /// Whether a meshlet that covers no centre of a pixel is left out before it is drawn.
    #[setting(default = true, machine = none,
              origin = "reasoning: it would draw nothing, and a far scene is made of them; to measure by bench/rendu-1m-instances",
              sources = "project, platform, user, session", writer = author)]
    pub small_meshlets: bool,
}

impl RenderCullSettings {
    /// The tests the card makes of a meshlet.
    pub(crate) const fn tests(&self) -> CullTests {
        CullTests {
            backface_cone: self.backface_cone,
            small_meshlets: self.small_meshlets,
        }
    }
}

/// The settings `render.stats.*`.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "render.stats_settings", version = 1, default)]
#[settings(domain = "render.stats", group = none)]
pub struct RenderStatsSettings {
    /// How long the counts of the images of a view are kept; those of its last image always are.
    #[reflect(range(0..=60_000), unit = "ms")]
    #[setting(default = 2_000, machine = none,
              origin = "reasoning: several points of service and the late readings of the card, at any rate of images",
              sources = "project, platform, user, session", writer = author)]
    pub history_ms: u32,
}

/// The settings `render.meshlet.*`.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "render.meshlet_settings", version = 1, default)]
#[settings(domain = "render.meshlet", group = none)]
pub struct RenderMeshletSettings {
    /// The most triangles of a meshlet.
    #[reflect(range(32..=128), unit = "count(triangles)")]
    #[setting(default = 124, machine = none,
              origin = "reasoning: a published starting point for the hardware that has mesh shaders; to measure among 64, 96, 124 and 128 by bench/rendu-chemins",
              sources = "project", writer = author,
              takes_effect = reload(module, reason = "the meshes are built again in the background"))]
    pub max_triangles: u32,

    /// The most vertices of a meshlet.
    #[reflect(range(32..=256), unit = "count(vertices)")]
    #[setting(default = 64, machine = none,
              origin = "reasoning: half as many vertices as triangles, what a closed surface asks; to measure, 64 or 128",
              sources = "project", writer = author,
              takes_effect = reload(module, reason = "the meshes are built again in the background"))]
    pub max_vertices: u32,

    /// How much a meshlet prefers triangles that face the same way to triangles that are near.
    #[reflect(range(0.0..=1.0), unit = "ratio")]
    #[setting(default = 0.5, machine = none,
              origin = "reasoning: both alike, a starting point; to measure by bench/geometrie-paquets",
              sources = "project", writer = author,
              takes_effect = reload(module, reason = "the meshes are built again in the background"))]
    pub cone_weight: f32,
}

/// The settings `render.mesh.*`.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "render.mesh_settings", version = 1, default)]
#[settings(domain = "render.mesh", group = none)]
pub struct RenderMeshSettings {
    /// The most triangles of a basic shape.
    #[reflect(range(12..=4_294_967_295), unit = "count(triangles)")]
    #[setting(default = 16_777_216, machine = none,
              origin = "reasoning: two screens of 4K at one triangle a pixel",
              sources = "project", writer = author)]
    pub max_shape_triangles: u32,

    /// The largest step of the grid of the positions of a mesh.
    #[reflect(range(0.000_001..=0.01), unit = "m")]
    #[setting(default = 0.000_1, machine = none,
              origin = "reasoning: a tenth of a millimetre, under what an eye sees at arm's length; to measure",
              sources = "project", writer = author,
              takes_effect = reload(module, reason = "the meshes are built again in the background"))]
    pub position_precision_m: f32,
}

/// The settings `render.view.*`.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "render.view_settings", version = 1, default)]
#[settings(domain = "render.view", group = none)]
pub struct RenderViewSettings {
    /// The near plane of a view that does not say its own.
    #[reflect(range(0.000_1..=10.0), unit = "m")]
    #[setting(default = 0.05, machine = none,
              origin = "reasoning: the hands of a view in the first person; to confirm by the test pattern fine-detail-flicker",
              sources = "project, platform, user, session", writer = author)]
    pub near_m: f32,
}

/// The settings `render.views.*`.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "render.views_settings", version = 1, default)]
#[settings(domain = "render.views", group = none)]
pub struct RenderViewsSettings {
    /// The most views open at once. Empty (`{}` in a file, `null` in JSON): the rule, as many as
    /// their lists hold under a hundredth of the memory of the card, at least one.
    #[reflect(range(1..=256), unit = "count(views)")]
    #[setting(default = None, machine = none,
              origin = "reasoning: empty is the rule, the state of the views under a hundredth of the budget of the card",
              sources = "project, platform, user, session", writer = author)]
    pub max_per_image: Option<u32>,
}

/// The settings `render.plain_light.*`.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "render.plain_light_settings", version = 1, default)]
#[settings(domain = "render.plain_light", group = none)]
pub struct RenderPlainLightSettings {
    /// Towards the sun, along x, y and z; its length does not count.
    #[reflect(range(-1.0..=1.0), unit = "ratio", length(3..=3))]
    #[setting(default = SettingList::of(&[0.35, 1.0, 0.55]), machine = none,
              origin = "reasoning: the direction of the light of the first view of the editor",
              sources = "project, platform, user, session", writer = author)]
    pub sun_direction: SettingList<f64>,

    /// The linear colour of the sun, its intensity in it.
    #[reflect(range(0.0..=10_000.0), unit = "none", length(3..=3), color_space = "linear_srgb", editor(display = "color"))]
    #[setting(default = SettingList::of(&[3.0, 3.0, 3.0]), machine = none,
              origin = "reasoning: a white face towards the sun is then near 0.95, under the compression of the neutral tone curve",
              sources = "project, platform, user, session", writer = author)]
    pub sun_color: SettingList<f64>,

    /// The linear colour of the sky.
    #[reflect(range(0.0..=10_000.0), unit = "none", length(3..=3), color_space = "linear_srgb", editor(display = "color"))]
    #[setting(default = SettingList::of(&[0.22, 0.3, 0.5]), machine = none,
              origin = "reasoning: a light blue whose luminance is a tenth of the sun, an ordinary ratio of the two; to see again on captures",
              sources = "project, platform, user, session", writer = author)]
    pub sky_color: SettingList<f64>,

    /// The linear colour of the ground.
    #[reflect(range(0.0..=10_000.0), unit = "none", length(3..=3), color_space = "linear_srgb", editor(display = "color"))]
    #[setting(default = SettingList::of(&[0.14, 0.09, 0.06]), machine = none,
              origin = "reasoning: a brown whose luminance is a third of the sky; to see again on captures",
              sources = "project, platform, user, session", writer = author)]
    pub ground_color: SettingList<f64>,

    /// The exposure.
    #[reflect(range(-20.0..=20.0), unit = "count(stops)")]
    #[setting(default = 0.0, machine = none,
              origin = "reasoning: the values of the light are chosen for no exposure",
              sources = "project, platform, user, session", writer = author)]
    pub exposure_ev: f32,
}

/// Fixed (standard): the inks of the axis x, red, and of the axis z, blue, as 3D tools show them.
const AXIS_INKS: [[u8; INK_CHANNELS]; ENDS] = [[u8::MAX, 0, 0, u8::MAX], [0, 0, u8::MAX, u8::MAX]];

/// The settings `render.helpers.*`.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "render.helper_settings", version = 1, default)]
#[settings(domain = "render.helpers", group = none)]
pub struct RenderHelperSettings {
    /// The thickness of a line of an aid that does not say its own.
    #[reflect(range(0.5..=16.0), unit = "px")]
    #[setting(default = 1.5, machine = none,
              origin = "reasoning: a little more than a pixel, seen without hiding what is behind; to measure, how well it reads at a scale of 100 and of 200 %",
              scope = user, sources = "user, session", writer = player)]
    pub line_width_px: f32,

    /// The segments of a circle of an aid, a sphere being three circles: more, a rounder one.
    #[reflect(range(8..=256), unit = "count(segments)")]
    #[setting(default = 32, machine = none,
              origin = "reasoning: a circle of 300 pixels strays under a pixel from a round one; to measure",
              scope = user, sources = "user, session", writer = player)]
    pub circle_segments: u32,

    /// The share of an arrow of an aid its shaft takes; its head takes the rest.
    #[reflect(range(0.1..=0.95), unit = "ratio")]
    #[setting(default = 0.8, machine = none,
              origin = "reasoning: a head of a fifth of the arrow reads as one at any length",
              scope = user, sources = "user, session", writer = player)]
    pub arrow_shaft: f32,

    /// How many times wider than its shaft the head of an arrow of an aid begins.
    #[reflect(range(1.0..=16.0), unit = "none")]
    #[setting(default = 4.0, machine = none,
              origin = "reasoning: a head seen apart from its shaft at the thickness of a line",
              scope = user, sources = "user, session", writer = player)]
    pub arrow_head: f32,

    /// How many pixels the edge of a line of an aid is spread over: less, a sharper line with steps;
    /// more, a softer one.
    #[reflect(range(0.25..=8.0), unit = "px")]
    #[setting(default = 1.0, machine = none,
              origin = "reasoning: one pixel, a line without steps that stays sharp",
              scope = user, sources = "user, session", writer = player)]
    pub softness_px: f32,

    /// How much nearer than it is an aid is taken to be, in shares of its distance: more, an aid laid
    /// on a face is never cut by it; less, one just behind an object stays hidden.
    #[reflect(range(0.0..=0.01), unit = "ratio")]
    #[setting(default = 0.000_5, machine = none,
              origin = "reasoning: half a millimetre at a metre, an aid laid on a face of an object is seen whole; to measure",
              sources = "project, platform, user, session", writer = author)]
    pub depth_slack: f32,

    /// The room a view has for its aids, in records of 32 bytes: one per aid and one per batch, four
    /// for a grid. Batches past it are refused.
    #[reflect(range(64..=16_384), unit = "count(records)")]
    #[setting(default = 4_096, machine = none,
              origin = "reasoning: 128 kibibytes on the card for a view that has aids, far past what an editor shows; to measure",
              sources = "project, platform, user, session", writer = author)]
    pub capacity: u32,

    /// The sizes of cells a grid shown by a command has.
    #[reflect(range(1..=8), unit = "count(sizes)")]
    #[setting(default = 5, machine = none,
              origin = "reasoning: cells of a metre up to ten kilometres, ten of a size in the next",
              sources = "project, platform, user, session", writer = author)]
    pub grid_sizes: u32,

    /// How many of its cells span one of the next size, for a grid shown by a command.
    #[reflect(range(2..=100), unit = "count(cells)")]
    #[setting(default = 10, machine = none,
              origin = "reasoning: the decimal metre",
              sources = "project, platform, user, session", writer = author)]
    pub grid_major: u32,

    /// How far apart two lines of a grid shown by a command are when they show whole.
    #[reflect(range(8.0..=256.0), unit = "px")]
    #[setting(default = 16.0, machine = none,
              origin = "reasoning: lines that near still read one by one; to measure",
              sources = "project, platform, user, session", writer = author)]
    pub grid_fade_whole_px: f32,

    /// How far apart two lines of a grid shown by a command are when they are gone.
    #[reflect(range(2.0..=7.5), unit = "px")]
    #[setting(default = 4.0, machine = none,
              origin = "reasoning: nearer, two lines meet and shimmer; to measure",
              sources = "project, platform, user, session", writer = author)]
    pub grid_fade_gone_px: f32,

    /// How far a grid shown by a command begins to fade, in heights of the eye over it.
    #[reflect(range(1.0..=50.0), unit = "none")]
    #[setting(default = 20.0, machine = none,
              origin = "reasoning: the floor under a low angle, before its lines meet; to measure",
              sources = "project, platform, user, session", writer = author)]
    pub grid_haze_start: f32,

    /// How far a grid shown by a command is gone, in heights of the eye over it.
    #[reflect(range(51.0..=10_000.0), unit = "none")]
    #[setting(default = 60.0, machine = none,
              origin = "reasoning: three times where it begins to fade, a soft end; to measure",
              sources = "project, platform, user, session", writer = author)]
    pub grid_haze_end: f32,
}

impl RenderHelperSettings {
    /// What the aids of every view follow.
    pub(crate) fn rules(&self) -> HelperRules {
        HelperRules {
            capacity: self.capacity,
            line_width_px: self.line_width_px,
            grid: GridLines {
                step: 1.0,
                sizes: self.grid_sizes,
                major: self.grid_major,
                shares: [1.0; ENDS],
                widths_px: [self.line_width_px; ENDS],
                softness: 1.0,
                fade_px: [self.grid_fade_whole_px, self.grid_fade_gone_px],
                haze: [self.grid_haze_start, self.grid_haze_end],
                haze_least_m: 1.0,
                axes: AXIS_INKS,
                ..GridLines::default()
            },
            style: HelperStyle {
                circle_segments: self.circle_segments,
                arrow_shaft: self.arrow_shaft,
                arrow_head: self.arrow_head,
                softness_px: self.softness_px,
                depth_slack: self.depth_slack,
            },
        }
    }
}

/// The sets of settings of the module.
pub static SETTING_SETS: &[&SettingSetDecl] = &[
    RenderSceneSettings::DECL,
    RenderCullSettings::DECL,
    RenderStatsSettings::DECL,
    RenderMeshletSettings::DECL,
    RenderMeshSettings::DECL,
    RenderViewSettings::DECL,
    RenderViewsSettings::DECL,
    RenderPlainLightSettings::DECL,
    RenderHelperSettings::DECL,
];

/// What a mesh is built with, under these settings.
pub fn build_params(meshlet: &RenderMeshletSettings, mesh: &RenderMeshSettings) -> BuildParams {
    // The bounds of the settings are within those of the format.
    let within = |value: u32, most: u16| u16::try_from(value).unwrap_or(most);
    BuildParams {
        limits: MeshletLimits {
            max_vertices: within(meshlet.max_vertices, MAX_MESHLET_VERTICES),
            max_triangles: within(meshlet.max_triangles, MAX_MESHLET_TRIANGLES),
        },
        position_precision_m: mesh.position_precision_m,
        cone_weight: meshlet.cone_weight,
        max_shape_triangles: mesh.max_shape_triangles,
    }
}

#[cfg(test)]
mod tests {
    use t3dd_geometry::build_shape;

    use super::*;
    use crate::component::MeshShape;
    use crate::cull::{LEAST_VISIBLE, MOST_VISIBLE};

    /// The bounds declared for the list of the visible meshlets are those of its format. Fault to
    /// see failing: a bound past what a pixel can name.
    #[test]
    fn the_bounds_of_the_visible_list_are_those_of_its_format() {
        assert_eq!((LEAST_VISIBLE, MOST_VISIBLE), (1_024, 33_554_432));
        assert_eq!(RenderCullSettings::default().visible_capacity, None);
    }

    /// The settings as declared build a shape. Fault to see failing: the triangles given for the
    /// vertices.
    #[test]
    fn the_defaults_build_a_shape() {
        let params = build_params(
            &RenderMeshletSettings::default(),
            &RenderMeshSettings::default(),
        );
        assert_eq!(params.limits.max_triangles, 124);
        assert_eq!(params.limits.max_vertices, 64);
        assert!(build_shape(&MeshShape::sphere(1.0).desc(), &params).is_ok());
    }
}
