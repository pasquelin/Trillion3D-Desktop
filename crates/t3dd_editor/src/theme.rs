//! The look of the window, in one place: the chart of the editor (dark and light themes), its
//! colours and its measures beside those of the controls. Its values are the settings
//! `editor.chart.*` and `editor.chart_light.*` (`crate::settings::ChartValues`), made into the
//! charts of the two themes and put in place outside the images ([`replace`]) at the opening, at
//! each change of their settings or of the theme of the window; every reader takes the chart of
//! the theme shown ([`chart`]).
//! The window is a mid-grey frame on which darker rounded panels rest; the view is lighter than
//! the panels, a place of work rather than a panel.
//!
//! Measures are in points; [`px`] gives them in pixels at a density.

use std::sync::{Arc, LazyLock};

use arc_swap::{ArcSwap, Guard};

use t3dd_controls::canvas::{Pixel, rgb_word};
use t3dd_controls::settings::LookValues;
pub(crate) use t3dd_controls::theme::px;

use crate::settings::{ChartCompactValues, ChartLightValues, ChartValues};

/// Fixed (format): the usual digits of the images a second of the readout (999), each figure
/// taking the room of the wider of its usual reading and of itself.
pub(crate) const READOUT_RATE_DIGITS: u32 = 3;
/// Fixed (format): the usual whole digits of the time of an image of the readout (99,9 ms).
pub(crate) const READOUT_WORK_DIGITS: u32 = 2;
/// Fixed (format): the usual digits of the memory of the readout (999 Mio).
pub(crate) const READOUT_MEMORY_DIGITS: u32 = 3;
/// Fixed (format): the longest time of an image the readout writes, in tenths of a millisecond
/// (999,9 ms; a longer one is written so, in the colour of a refusal).
pub(crate) const READOUT_MOST_TENTHS: u32 = 9_999;

/// Fixed (format): the side of the picture of a row of a menu of the system, in points: the
/// most the menus of macOS show of one (a larger one is shrunk to it); its glyph is
/// [`t3dd_controls::theme::ICON_SMALL`], at its middle.
pub(crate) const SYSTEM_MENU_PICTURE: f64 = 18.0;

/// Fixed (format): the decimals of a field of a position, or of an angle.
pub(crate) const POSITION_DECIMALS: usize = 2;

/// Fixed (format): the most decimals of a field of a scale, whose least value is a thousandth.
pub(crate) const SCALE_DECIMALS: usize = 4;

/// Fixed (format): the decimals a speed of the camera is written with at least, as the web
/// editor's bar writes it (« 4,0 m/s »).
pub(crate) const CAMERA_SPEED_DECIMALS: usize = 1;

/// Fixed (math): two numbers of the bars closer than this are the same.
pub(crate) const NUMBER_EPSILON: f64 = 1e-9;

/// The band of the header at `scale`, in pixels: the bar of the title of the window, the height of
/// the head of the main window (`WindowHead::MAIN`, whose height is the same `title_bar` of the
/// look at the same scale).
pub(crate) fn header_band(scale: f64) -> i64 {
    band_of(&chart(), scale)
}

/// [`header_band`] in `chart`, for a caller that reads the chart once.
fn band_of(chart: &Chart, scale: f64) -> i64 {
    px(chart.title_bar, scale)
}

/// The line of the content of the header at `scale` pixels to the point, in pixels: the air over
/// it from the top of the window, and its height. The line is a control high, centred in the band
/// of the header ([`header_band`]), where the buttons of the window are, with as much air under it
/// as over it: an odd pixel of room goes to the line, which is then a pixel higher than a control.
pub(crate) fn header_line(scale: f64) -> (i64, i64) {
    let chart = chart();
    let bar = band_of(&chart, scale);
    let air = t3dd_controls::numbers::centred_in(0, bar, px(chart.control, scale));
    (air, bar - crate::numbers::TWICE * air)
}

/// Fixed (math): the least gap kept between the two ends of a fade of the floor, in their unit:
/// a division by their difference is never one by zero.
const LEAST_GAP: f64 = 1e-3;

/// The pair (`a`, `b`), the least first: a bound set past the other one is taken as its own.
fn ordered(a: f64, b: f64) -> (f64, f64) {
    (a.min(b), a.max(b))
}

/// Where the fixed light comes from (`editor.chart.light_towards_*`), the default direction when
/// the values give none (all naught, or not numbers).
fn towards(v: &ChartValues) -> (f64, f64, f64) {
    let (x, y, z) = (v.light_towards_x, v.light_towards_y, v.light_towards_z);
    if (x * x + y * y + z * z).is_normal() {
        (x, y, z)
    } else {
        (
            ChartValues::LIGHT_TOWARDS_X_DEFAULT,
            ChartValues::LIGHT_TOWARDS_Y_DEFAULT,
            ChartValues::LIGHT_TOWARDS_Z_DEFAULT,
        )
    }
}

/// Where the camera starts (`editor.chart.camera_start_*`), within the bounds of its pitch and of
/// its distance.
fn start(v: &ChartValues) -> (f64, f64, f64) {
    let pitch = v.camera_pitch_most;
    let (least, most) = ordered(v.camera_distance_least, v.camera_distance_most);
    (
        v.camera_start_yaw,
        v.camera_start_pitch.clamp(-pitch, pitch),
        v.camera_start_distance.clamp(least, most),
    )
}

/// The chart of the editor in one theme: its colours, as pixels, and its measures and shares, as
/// its settings hold them (`editor.chart.*`); the colours and the measures the controls share with
/// it as the look of the controls holds them in that theme and density.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Chart {
    pub(crate) viewport: Pixel,
    pub(crate) viewport_line: Pixel,
    pub(crate) viewport_line_major: Pixel,
    pub(crate) accent_ink: Pixel,
    pub(crate) success: Pixel,
    pub(crate) handle_x: Pixel,
    pub(crate) handle_y: Pixel,
    pub(crate) handle_z: Pixel,
    pub(crate) handle_lit: Pixel,
    pub(crate) sky_top: Pixel,
    pub(crate) sky_horizon: Pixel,
    pub(crate) menu_band: Pixel,
    pub(crate) tint_scene: Pixel,
    pub(crate) tint_data: Pixel,
    pub(crate) tint_audio: Pixel,
    pub(crate) tint_effects: Pixel,
    pub(crate) tint_controls: Pixel,
    pub(crate) tint_animation: Pixel,
    pub(crate) tint_camera: Pixel,
    pub(crate) tint_trigger: Pixel,
    pub(crate) tint_interface: Pixel,
    pub(crate) tint_sequence: Pixel,
    pub(crate) tint_foliage: Pixel,
    pub(crate) tint_sky: Pixel,
    pub(crate) tint_image: Pixel,
    pub(crate) tint_material: Pixel,
    pub(crate) tint_distant: Pixel,
    pub(crate) tint_code: Pixel,
    pub(crate) floor_major: i32,
    pub(crate) floor_sizes: u32,
    pub(crate) floor_line_points: f64,
    pub(crate) floor_axis_points: f64,
    pub(crate) floor_fade: (f64, f64),
    pub(crate) floor_faintest: f64,
    pub(crate) floor_line_softness: f64,
    pub(crate) floor_average_tint: bool,
    pub(crate) floor_shown: bool,
    pub(crate) chosen_shown: bool,
    pub(crate) chosen_over_scene: bool,
    pub(crate) corner_axes_shown: bool,
    pub(crate) floor_far: (f64, f64),
    pub(crate) floor_far_least: f64,
    pub(crate) floor_ink_share: f64,
    pub(crate) view_band_wait_ms: u64,
    pub(crate) handle_size: f64,
    pub(crate) handle_reach: f64,
    pub(crate) handle_shaft_radius: f64,
    pub(crate) file_tiles_most: usize,
    /// The share of the view, per side, in percent, of the modes of the resolution that lower it:
    /// Quality, Balanced, Performance, Ultra performance.
    pub(crate) mode_shares: [u32; LOWERED_MODES],
    pub(crate) status_bar: f64,
    pub(crate) status_spaces: (f64, f64, f64, f64),
    pub(crate) header_spaces: (f64, f64),
    pub(crate) readout_near_budget: f64,
    pub(crate) readout_over_budget: f64,
    pub(crate) readout_late_periods: f64,
    pub(crate) inset: f64,
    pub(crate) lines_top: f64,
    pub(crate) ambient: f32,
    pub(crate) diffuse: f32,
    pub(crate) rail: f64,
    pub(crate) system_buttons_inset: f64,
    pub(crate) rail_spaces: (f64, f64, f64, f64),
    pub(crate) left_column: f64,
    pub(crate) right_column: f64,
    pub(crate) low_zone: f64,
    pub(crate) columns_padding: f64,
    pub(crate) column_least: f64,
    pub(crate) column_most: f64,
    pub(crate) right_split: f64,
    pub(crate) left_split: f64,
    pub(crate) rail_drag_start: f64,
    pub(crate) low_split: f64,
    pub(crate) low_half_split: f64,
    pub(crate) tab: f64,
    pub(crate) folder_column: f64,
    pub(crate) file_columns: [f64; crate::panels::FILE_WIDTHS],
    pub(crate) bar_inline: (f64, f64),
    pub(crate) position_step: f64,
    pub(crate) rotation_drag_step: f64,
    pub(crate) scale_drag_step: f64,
    pub(crate) angle_step: f64,
    pub(crate) scale_step: f64,
    pub(crate) grid_step: f64,
    pub(crate) field_of_view_degrees: f64,
    pub(crate) view_near: f64,
    pub(crate) camera_target: (f64, f64, f64),
    pub(crate) camera_start: (f64, f64, f64),
    pub(crate) camera_pitch_most: f64,
    pub(crate) camera_distances: (f64, f64),
    pub(crate) camera_zoom_factor: f64,
    pub(crate) frame_shapeless_half: f64,
    pub(crate) floor_lift: f64,
    pub(crate) light_towards: (f64, f64, f64),
    pub(crate) view_boxes_at_most: u64,
    pub(crate) view_dot_points: f64,
    pub(crate) view_chosen_points: f64,
    pub(crate) handle_grab_points: f64,
    pub(crate) window_least: (f64, f64),
    pub(crate) settings_window: (f64, f64),
    pub(crate) settings_window_least: (f64, f64),
    pub(crate) panel_window_least: (f64, f64),
    pub(crate) panel_window_shown: f64,
    pub(crate) panel_window_offset: (f64, f64),
    pub(crate) panel_window: (f64, f64),
    pub(crate) licence_columns: [f64; LICENCE_WIDTHS],
    pub(crate) project_columns: [f64; PROJECT_WIDTHS],
    pub(crate) template_tile: f64,
    pub(crate) new_document_gaps: (f64, f64),
    pub(crate) library_kinds: (f64, f64, f64),
    pub(crate) library_tile: f64,
    pub(crate) library_chosen: f64,
    pub(crate) min_document_points: f64,
    pub(crate) split_range: (f64, f64),
    pub(crate) modules_window: ((f64, f64), (f64, f64)),
    pub(crate) new_document_window: ((f64, f64), (f64, f64)),
    pub(crate) licences_window: ((f64, f64), (f64, f64)),
    pub(crate) about_window: ((f64, f64), (f64, f64)),
    pub(crate) projects_window: ((f64, f64), (f64, f64)),
    pub(crate) fields_of_view: Vec<f64>,
    pub(crate) grid_steps: Vec<f64>,
    pub(crate) angle_steps: Vec<f64>,
    pub(crate) scale_steps: Vec<f64>,
    /// How near, in points, the pointer carrying an icon must be to a place of a rail for the icon
    /// to aim at it: two steps of an icon (a button and the space after it).
    pub(crate) rail_aim_reach: f64,
    /// The measures of the controls the frame of the editor takes, in points, as the look of the
    /// controls holds them (`controls.look.*`, the compact density's when it is chosen).
    pub(crate) control: f64,
    pub(crate) gap: f64,
    pub(crate) gutter: f64,
    pub(crate) edge: f64,
    pub(crate) icon_small: f64,
    pub(crate) icon_tiny: f64,
    pub(crate) radius_large: f64,
    pub(crate) rail_button: f64,
    pub(crate) title_bar: f64,
    pub(crate) text: Pixel,
    pub(crate) muted: Pixel,
    pub(crate) elevated: Pixel,
    pub(crate) accent: Pixel,
    pub(crate) danger: Pixel,
    pub(crate) warning: Pixel,
    pub(crate) axis_x: Pixel,
    pub(crate) axis_z: Pixel,
    /// The light wears the warning's ink (`--color-warning`), as the web editor inks its lights.
    pub(crate) tint_light: Pixel,
    /// The player wears the accent's ink (`--color-accent-ink`).
    pub(crate) tint_player: Pixel,
    pub(crate) tint_group: Pixel,
    /// The parts of an avatar: the arm its camera hangs from (the danger's ink), the capsule its
    /// body is (the accent).
    pub(crate) tint_arm: Pixel,
    pub(crate) tint_body: Pixel,
}

impl Chart {
    /// The chart of the values `v`, the light theme's colours `light` laid over them if it is
    /// light, the colours and measures of the controls of `look` (in that theme and density), the
    /// compact measures of the frame if `compact`. Each pair of bounds is ordered, the fades keep a
    /// gap, the light a direction and the camera starts within its bounds, here and nowhere else.
    /// Off the images: it allocates its lists.
    pub(crate) fn of(
        v: &ChartValues,
        light: Option<&ChartLightValues>,
        look: &LookValues,
        compact: Option<&ChartCompactValues>,
    ) -> Self {
        let (warning, muted, danger, accent) = (
            rgb_word(look.warning),
            rgb_word(look.muted),
            rgb_word(look.danger),
            rgb_word(look.accent),
        );
        // The ink of the accent: the theme's, or, an accent picked, that accent written readably on
        // the frame of the theme (§2.3).
        // An ink the person set is kept: derived only while it is at its default.
        let (set_ink, ink_default) = light
            .map_or((v.accent_ink, ChartValues::ACCENT_INK_DEFAULT), |light| {
                (light.accent_ink, ChartLightValues::ACCENT_INK_DEFAULT)
            });
        let accent_ink = rgb_word(
            if look.accent == LookValues::ACCENT_DEFAULT || set_ink != ink_default {
                set_ink
            } else {
                t3dd_controls::variants::ink_for(look.accent, look.chassis)
            },
        );
        Self {
            viewport: rgb_word(light.map_or(v.viewport, |light| light.viewport)),
            viewport_line: rgb_word(light.map_or(v.viewport_line, |light| light.viewport_line)),
            viewport_line_major: rgb_word(v.viewport_line_major),
            accent_ink,
            success: rgb_word(light.map_or(v.success, |light| light.success)),
            handle_x: rgb_word(v.handle_x),
            handle_y: rgb_word(v.handle_y),
            handle_z: rgb_word(v.handle_z),
            handle_lit: rgb_word(v.handle_lit),
            sky_top: rgb_word(v.sky_top),
            sky_horizon: rgb_word(v.sky_horizon),
            menu_band: rgb_word(v.menu_band),
            tint_scene: rgb_word(light.map_or(v.tint_scene, |light| light.tint_scene)),
            tint_data: rgb_word(light.map_or(v.tint_data, |light| light.tint_data)),
            tint_audio: rgb_word(light.map_or(v.tint_audio, |light| light.tint_audio)),
            tint_effects: rgb_word(light.map_or(v.tint_effects, |light| light.tint_effects)),
            tint_controls: rgb_word(light.map_or(v.tint_controls, |light| light.tint_controls)),
            tint_animation: rgb_word(light.map_or(v.tint_animation, |light| light.tint_animation)),
            tint_camera: rgb_word(light.map_or(v.tint_camera, |light| light.tint_camera)),
            tint_trigger: rgb_word(light.map_or(v.tint_trigger, |light| light.tint_trigger)),
            tint_interface: rgb_word(light.map_or(v.tint_interface, |light| light.tint_interface)),
            tint_sequence: rgb_word(light.map_or(v.tint_sequence, |light| light.tint_sequence)),
            tint_foliage: rgb_word(light.map_or(v.tint_foliage, |light| light.tint_foliage)),
            tint_sky: rgb_word(light.map_or(v.tint_sky, |light| light.tint_sky)),
            tint_image: rgb_word(light.map_or(v.tint_image, |light| light.tint_image)),
            tint_material: rgb_word(light.map_or(v.tint_material, |light| light.tint_material)),
            tint_distant: rgb_word(light.map_or(v.tint_distant, |light| light.tint_distant)),
            tint_code: rgb_word(light.map_or(v.tint_code, |light| light.tint_code)),
            floor_major: v.floor_major as i32,
            floor_sizes: v.floor_sizes,
            floor_line_points: v.floor_line_points,
            floor_axis_points: v.floor_axis_points,
            floor_fade: (
                v.floor_fade_whole.max(v.floor_fade_gone + LEAST_GAP),
                v.floor_fade_gone,
            ),
            floor_faintest: v.floor_faintest,
            floor_line_softness: v.floor_line_softness,
            floor_average_tint: v.floor_average_tint,
            floor_shown: v.floor_shown,
            chosen_shown: v.chosen_shown,
            chosen_over_scene: v.chosen_over_scene,
            corner_axes_shown: v.corner_axes_shown,
            floor_far: (
                v.floor_far_whole,
                v.floor_far_gone.max(v.floor_far_whole + LEAST_GAP),
            ),
            floor_far_least: v.floor_far_least,
            floor_ink_share: v.floor_ink_share,
            view_band_wait_ms: v.view_band_wait_ms,
            handle_size: v.handle_size,
            handle_reach: v.handle_reach,
            handle_shaft_radius: v.handle_shaft_radius,
            file_tiles_most: usize::try_from(v.file_tiles_most).unwrap_or(usize::MAX),
            mode_shares: [
                v.mode_share_quality,
                v.mode_share_balanced,
                v.mode_share_performance,
                v.mode_share_ultra,
            ],
            status_bar: v.status_bar,
            status_spaces: (
                v.status_sides,
                v.status_under,
                v.status_between,
                v.status_glyph_gap,
            ),
            header_spaces: (v.header_between, v.header_glyph_gap),
            readout_near_budget: v.readout_near_budget,
            readout_over_budget: v.readout_over_budget,
            readout_late_periods: v.readout_late_periods,
            inset: v.inset,
            lines_top: v.lines_top,
            ambient: v.ambient,
            diffuse: v.diffuse,
            rail: compact.map_or(v.rail, |compact| compact.rail),
            system_buttons_inset: v.system_buttons_inset,
            rail_spaces: (
                v.rail_bottom,
                v.rail_between,
                v.rail_rule_room,
                v.rail_rule_share,
            ),
            left_column: v.left_column,
            right_column: v.right_column,
            low_zone: v.low_zone,
            columns_padding: v.columns_padding,
            column_least: v.column_least,
            // Never under the least: a handle always has a width to set.
            column_most: v.column_most.max(v.column_least),
            right_split: v.right_split,
            left_split: v.left_split,
            rail_drag_start: v.rail_drag_start,
            low_split: v.low_split,
            low_half_split: v.low_half_split,
            tab: compact.map_or(v.tab, |compact| compact.tab),
            folder_column: v.folder_column,
            file_columns: [
                v.file_column_modified,
                v.file_column_size,
                v.file_column_type,
            ],
            bar_inline: (v.bar_inline_sides, v.bar_inline_round),
            position_step: v.position_step,
            rotation_drag_step: v.rotation_drag_step,
            scale_drag_step: v.scale_drag_step,
            angle_step: v.angle_step,
            scale_step: v.scale_step,
            grid_step: v.grid_step,
            field_of_view_degrees: v.field_of_view_degrees,
            view_near: v.view_near,
            camera_target: (v.camera_target_x, v.camera_target_y, v.camera_target_z),
            camera_start: start(v),
            camera_pitch_most: v.camera_pitch_most,
            camera_distances: ordered(v.camera_distance_least, v.camera_distance_most),
            camera_zoom_factor: v.camera_zoom_factor,
            frame_shapeless_half: v.frame_shapeless_half,
            floor_lift: v.floor_lift,
            light_towards: towards(v),
            view_boxes_at_most: v.view_boxes_at_most,
            view_dot_points: v.view_dot_points,
            view_chosen_points: v.view_chosen_points,
            handle_grab_points: v.handle_grab_points,
            window_least: (v.window_least_width, v.window_least_height),
            settings_window: (v.settings_window_width, v.settings_window_height),
            settings_window_least: (
                v.settings_window_least_width,
                v.settings_window_least_height,
            ),
            panel_window_least: (v.panel_window_least_width, v.panel_window_least_height),
            panel_window_shown: v.panel_window_shown,
            panel_window_offset: (v.panel_window_offset_across, v.panel_window_offset_down),
            panel_window: (v.panel_window_width, v.panel_window_height),
            licence_columns: [v.licence_column_version, v.licence_column_licence],
            project_columns: [v.project_column_folder, v.project_column_state],
            template_tile: v.template_tile,
            new_document_gaps: (v.new_document_caption, v.new_document_fields),
            library_kinds: {
                let (least, most) = ordered(v.library_kinds_least, v.library_kinds_most);
                (v.library_kinds_share, least, most)
            },
            library_tile: v.library_tile,
            library_chosen: v.library_chosen,
            min_document_points: v.document_least,
            split_range: ordered(v.split_least, v.split_most),
            modules_window: (
                (v.modules_window_width, v.modules_window_height),
                (v.modules_window_least_width, v.modules_window_least_height),
            ),
            new_document_window: (
                (v.new_document_window_width, v.new_document_window_height),
                (
                    v.new_document_window_least_width,
                    v.new_document_window_least_height,
                ),
            ),
            licences_window: (
                (v.licences_window_width, v.licences_window_height),
                (
                    v.licences_window_least_width,
                    v.licences_window_least_height,
                ),
            ),
            about_window: (
                (v.about_window_width, v.about_window_height),
                (v.about_window_least_width, v.about_window_least_height),
            ),
            projects_window: (
                (v.projects_window_width, v.projects_window_height),
                (
                    v.projects_window_least_width,
                    v.projects_window_least_height,
                ),
            ),
            fields_of_view: v.fields_of_view.iter().collect(),
            grid_steps: v.grid_steps.iter().collect(),
            angle_steps: v.angle_steps.iter().collect(),
            scale_steps: v.scale_steps.iter().collect(),
            rail_aim_reach: crate::numbers::TWICE_F64 * (look.rail_button + v.rail_between),
            control: look.control,
            gap: look.gap,
            gutter: look.gutter,
            edge: look.edge,
            icon_small: look.icon_small,
            icon_tiny: look.icon_tiny,
            radius_large: look.radius_large,
            rail_button: look.rail_button,
            title_bar: look.title_bar,
            text: rgb_word(look.text),
            muted,
            elevated: rgb_word(look.elevated),
            accent,
            danger,
            warning,
            axis_x: rgb_word(look.axis_x),
            axis_z: rgb_word(look.axis_z),
            tint_light: warning,
            tint_player: accent_ink,
            tint_group: muted,
            tint_arm: danger,
            tint_body: accent,
        }
    }
}

/// A colour of the chart named by what it inks: a table of the panels holds it, the painting asks
/// its pixel in the theme of the window ([`Ink::pixel`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Ink {
    Scene,
    Data,
    Audio,
    Effects,
    Controls,
    Animation,
    Light,
    Camera,
    Player,
    Trigger,
    Group,
    Arm,
    Body,
    Interface,
    Sequence,
    Foliage,
    Sky,
    Image,
    Material,
    Distant,
    Code,
    Viewport,
}

impl Ink {
    /// Its pixel in the chart of the theme of the window.
    pub(crate) fn pixel(self) -> Pixel {
        let chart = chart();
        match self {
            Self::Scene => chart.tint_scene,
            Self::Data => chart.tint_data,
            Self::Audio => chart.tint_audio,
            Self::Effects => chart.tint_effects,
            Self::Controls => chart.tint_controls,
            Self::Animation => chart.tint_animation,
            Self::Light => chart.tint_light,
            Self::Camera => chart.tint_camera,
            Self::Player => chart.tint_player,
            Self::Trigger => chart.tint_trigger,
            Self::Group => chart.tint_group,
            Self::Arm => chart.tint_arm,
            Self::Body => chart.tint_body,
            Self::Interface => chart.tint_interface,
            Self::Sequence => chart.tint_sequence,
            Self::Foliage => chart.tint_foliage,
            Self::Sky => chart.tint_sky,
            Self::Image => chart.tint_image,
            Self::Material => chart.tint_material,
            Self::Distant => chart.tint_distant,
            Self::Code => chart.tint_code,
            Self::Viewport => chart.viewport,
        }
    }
}

/// Fixed (structure): the widths of the columns of the licences after the name: the version, the
/// licence.
pub(crate) const LICENCE_WIDTHS: usize = 2;

/// Fixed (structure): the widths of the columns of the projects after the name: the folder, what is
/// wrong with it.
pub(crate) const PROJECT_WIDTHS: usize = 2;

/// Fixed (structure): the modes of the resolution that lower it, each with its share of the view.
const LOWERED_MODES: usize = 4;

/// Fixed (structure): the themes of the chart, dark and light.
const THEMES: usize = 2;

/// The two charts, dark then light, and the theme the window is in.
#[derive(Debug)]
pub(crate) struct Charts {
    both: [Chart; THEMES],
    light: bool,
}

/// The charts of the editor, replaced outside the images when one of their settings changes
/// ([`replace`]); read without a lock ([`chart`]). The defaults until the opening reads the
/// settings (and in the tests).
static CHARTS: LazyLock<ArcSwap<Charts>> = LazyLock::new(|| {
    ArcSwap::from_pointee(Charts {
        both: [
            Chart::of(&ChartValues::default(), None, &LookValues::default(), None),
            Chart::of(
                &ChartValues::default(),
                Some(&ChartLightValues::default()),
                &LookValues::default()
                    .themed(Some(&t3dd_controls::variants::LightValues::default()), None),
                None,
            ),
        ],
        light: false,
    })
});

/// Replaces the charts of the editor: `dark` and `light`, the window in the light theme or not.
/// Outside the images; a read after it takes them.
pub(crate) fn replace(dark: Chart, light: Chart, in_light: bool) {
    CHARTS.store(Arc::new(Charts {
        both: [dark, light],
        light: in_light,
    }));
}

/// The chart of the editor in the theme of the window: no lock, no count the threads share
/// raised (a slot of the reading thread holds it while it is read).
pub(crate) fn chart() -> ChartRef {
    ChartRef(CHARTS.load())
}

/// The chart of the theme of the window, held while it is read.
#[derive(Debug)]
pub(crate) struct ChartRef(Guard<Arc<Charts>>);

impl std::ops::Deref for ChartRef {
    type Target = Chart;

    fn deref(&self) -> &Chart {
        &self.0.both[usize::from(self.0.light)]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The accent's ink and the warning are the web editor's tokens (`--color-accent-ink`,
    /// `--color-warning`), one each: the player and the light of the tree wear them, the warning
    /// as the controls draw it (lot E1b, `009-editeur`.4).
    #[test]
    fn the_ink_of_the_accent_and_the_warning_are_the_web_s_tokens_worn_by_the_player_and_the_light()
    {
        let look = crate::test_kit::look(1.0);
        assert_eq!(look.warning, t3dd_controls::canvas::rgb(0xe0, 0xa3, 0x50));
        assert_eq!(
            chart().accent_ink,
            t3dd_controls::canvas::rgb(0x61, 0x93, 0xf3)
        );
        assert_eq!(chart().tint_player, chart().accent_ink);
        assert_eq!(chart().tint_light, look.warning);
    }

    /// The band of the tabs of documents is the one the controls' tests lay the tabs in (their
    /// `TAB_BAND`, 40 points): the tab and its air above and below.
    #[test]
    fn the_band_of_the_tabs_of_documents_is_the_one_the_tabs_are_tried_in() {
        assert_eq!(px(chart().tab, 1.0), 40);
    }

    /// The chart of the light theme lays the light colours the style restates over the dark ones
    /// (the ground of the view, the ink of the accent, the tints of all the kinds, §2.4), keeps the
    /// others and the measures, and takes the colours of the controls of the light theme.
    #[test]
    fn the_light_chart_lays_the_light_colours_and_keeps_the_measures() {
        let values = ChartValues::default();
        let light = ChartLightValues::default();
        let look = LookValues::default();
        let look_light = look.themed(Some(&t3dd_controls::variants::LightValues::default()), None);
        let dark = Chart::of(&values, None, &look, None);
        let lit = Chart::of(&values, Some(&light), &look_light, None);
        assert_eq!(dark.viewport, rgb_word(values.viewport));
        assert_eq!(lit.viewport, rgb_word(light.viewport));
        assert_eq!(lit.tint_player, rgb_word(light.accent_ink));
        for (shown, set) in [
            (lit.tint_data, light.tint_data),
            (lit.tint_effects, light.tint_effects),
            (lit.tint_controls, light.tint_controls),
            (lit.tint_animation, light.tint_animation),
            (lit.tint_foliage, light.tint_foliage),
            (lit.tint_sequence, light.tint_sequence),
        ] {
            assert_eq!(shown, rgb_word(set), "every kind has its light tint");
        }
        assert_eq!(lit.handle_x, dark.handle_x, "not restated: the dark one");
        assert_eq!((lit.inset, lit.rail_spaces), (dark.inset, dark.rail_spaces));
        assert_ne!(
            lit.text, dark.text,
            "the text of the controls of the light theme"
        );
        assert_eq!(*chart(), dark, "dark until the window is light");
    }

    /// Bounds set across are ordered, a fade keeps a gap, the light keeps a direction and the
    /// camera starts within its bounds, in the chart and nowhere else (findings 1, 2, 13, 34).
    #[test]
    fn the_chart_orders_its_bounds_and_keeps_every_division_a_number() {
        let values = ChartValues {
            split_least: 0.9,
            split_most: 0.1,
            library_kinds_least: 300.0,
            library_kinds_most: 100.0,
            camera_distance_least: 50.0,
            camera_distance_most: 5.0,
            floor_fade_whole: 8.0,
            floor_fade_gone: 8.0,
            floor_far_whole: 30.0,
            floor_far_gone: 30.0,
            light_towards_x: 0.0,
            light_towards_y: 0.0,
            light_towards_z: 0.0,
            camera_start_pitch: 3.0,
            camera_start_distance: 1000.0,
            ..ChartValues::default()
        };
        let chart = Chart::of(&values, None, &LookValues::default(), None);
        assert_eq!(chart.split_range, (0.1, 0.9));
        assert_eq!(
            (chart.library_kinds.1, chart.library_kinds.2),
            (100.0, 300.0)
        );
        assert_eq!(chart.camera_distances, (5.0, 50.0));
        assert!(
            chart.floor_fade.0 > chart.floor_fade.1,
            "a gap to divide by"
        );
        assert!(chart.floor_far.1 > chart.floor_far.0, "a gap to divide by");
        let (x, y, z) = chart.light_towards;
        assert!((x * x + y * y + z * z).is_normal(), "a direction");
        assert!(chart.camera_start.1 <= values.camera_pitch_most);
        assert!(chart.camera_start.2 <= 50.0, "{:?}", chart.camera_start);
    }

    /// A picked accent is written readably as text (its ink, §2.3), in both themes; the compact
    /// density narrows the tabs and the rails of the frame, and its controls (findings 6, 7).
    #[test]
    fn a_picked_accent_has_its_ink_and_the_compact_density_reaches_the_frame() {
        let values = ChartValues::default();
        let look = LookValues {
            accent: 0x00_00_ff,
            ..LookValues::default()
        };
        let chart = Chart::of(&values, None, &look, None);
        assert_ne!(
            chart.accent_ink,
            rgb_word(values.accent_ink),
            "the picked accent's ink"
        );
        assert_eq!(chart.tint_player, chart.accent_ink);
        // An ink the person set is kept, the accent picked or not, in each theme (finding A2).
        let set = ChartValues {
            accent_ink: 0x12_34_56,
            ..ChartValues::default()
        };
        assert_eq!(
            Chart::of(&set, None, &look, None).accent_ink,
            rgb_word(0x12_34_56)
        );
        let light_set = ChartLightValues {
            accent_ink: 0x65_43_21,
            ..ChartLightValues::default()
        };
        assert_eq!(
            Chart::of(&values, Some(&light_set), &look, None).accent_ink,
            rgb_word(0x65_43_21)
        );
        let compact = LookValues::default().themed(
            None,
            Some(&t3dd_controls::variants::CompactValues::default()),
        );
        let compact_chart = ChartCompactValues::default();
        let narrow = Chart::of(&values, None, &compact, Some(&compact_chart));
        assert_eq!(
            (narrow.tab, narrow.rail),
            (compact_chart.tab, compact_chart.rail)
        );
        assert!(narrow.control < Chart::of(&values, None, &LookValues::default(), None).control);
    }

    /// A read of the chart takes no lock and allocates nothing, on a thread that read it before a
    /// replacement as on one that never read it (finding A6: no lock, no allocation on the path of
    /// an image).
    #[test]
    fn a_read_of_the_chart_after_a_replacement_allocates_nothing() {
        let read = std::thread::spawn(|| {
            let before = chart().view_near;
            let defaults =
                || Chart::of(&ChartValues::default(), None, &LookValues::default(), None);
            replace(defaults(), defaults(), false);
            let mut after = 0.0;
            let counted = allocation_counter::measure(|| after = chart().view_near);
            (before, after, counted.count_total)
        })
        .join();
        let Ok((before, after, allocations)) = read else {
            panic!("the thread that reads");
        };
        assert_eq!(before, after);
        assert_eq!(allocations, 0, "a read after a replacement allocated");
    }
}
