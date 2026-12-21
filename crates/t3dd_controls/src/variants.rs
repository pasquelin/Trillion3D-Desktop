//! The variants of the chart a host chooses (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md §2.1 to
//! §2.3, §2.7): the light theme (`controls.look_light.*`, [`LightValues`]), the compact density
//! (`controls.look_compact.*`, [`CompactValues`]), and the family of an accent a person picks
//! (the colour written on it, its fill under the pointer, the row chosen with it), derived as the
//! web editor derives it. Each value has its setting; [`LookValues::themed`] lays them over the
//! values of the look a host read, which [`crate::widgets::Look::chart`] then makes at a density.

use t3dd_reflect::Reflect;
use t3dd_settings::Settings;

use t3dd_math::color::{TransferCurve, TransferMath};

use crate::canvas::{mix, rgb_word};
use crate::settings::LookValues;

/// Fixed (standard): the contrast a word needs over what it is written on, WCAG 2.2 level AA for
/// a text of a normal size (success criterion 1.4.3).
const AA_NORMAL_TEXT: f64 = 4.5;

/// Fixed (standard): the weights of red, green and blue in the relative luminance (WCAG 2.2,
/// ITU-R BT.709).
const LUMINANCE_WEIGHTS: [f64; 3] = [0.2126, 0.7152, 0.0722];

/// Fixed (standard): the flare added to both luminances of a contrast ratio (WCAG 2.2).
const CONTRAST_FLARE: f64 = 0.05;

/// Fixed (format): the highest value of a channel of eight bits.
const CHANNEL_MOST: f64 = 255.0;

/// Fixed (structure): the steps of the search of an ink, which walks from the accent towards
/// white or black, the last one reaching it.
const INK_STEPS: u32 = 100;

/// Fixed (format): white, written `0xRRGGBB`.
const WHITE: u32 = 0xff_ff_ff;
/// Fixed (format): black, written `0xRRGGBB`.
const BLACK: u32 = 0x00_00_00;

/// The values of the light theme (`controls.look_light.*`): the colours the chart restates for it,
/// each laid over the dark one of [`LookValues`] when a host chooses the light theme. A colour the
/// chart does not restate keeps its dark value.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(
    name = "controls.look_light_values",
    version = 1,
    default,
    editor(title = "Light theme", category = "appearance")
)]
#[settings(domain = "controls.look_light", group = none)]
pub struct LightValues {
    /// The frame of the window, the gutter between the panels.
    #[reflect(range(0..=0xff_ff_ff), unit = "none", editor(title = "Frame (light)", category = "appearance"))]
    #[setting(default = 0xdc_dd_e1, machine = none, origin = "trillion3d: --color-chassis of the light theme (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md §2.1)",
              scope = user, sources = "user, session", writer = player)]
    pub chassis: u32,

    /// The surface of a panel.
    #[reflect(range(0..=0xff_ff_ff), unit = "none", editor(title = "Panel (light)", category = "appearance"))]
    #[setting(default = 0xff_ff_ff, machine = none, origin = "trillion3d: --color-panel of the light theme (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md §2.1)",
              scope = user, sources = "user, session", writer = player)]
    pub panel: u32,

    /// A control on a panel.
    #[reflect(range(0..=0xff_ff_ff), unit = "none", editor(title = "Control (light)", category = "appearance"))]
    #[setting(default = 0xf5_f6_f8, machine = none, origin = "trillion3d: --color-surface of the light theme (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md §2.1)",
              scope = user, sources = "user, session", writer = player)]
    pub surface: u32,

    /// A button under the pointer or held, a tool that is on.
    #[reflect(range(0..=0xff_ff_ff), unit = "none", editor(title = "Raised control (light)", category = "appearance"))]
    #[setting(default = 0xe4_e6_ea, machine = none, origin = "trillion3d: --color-elevated of the light theme (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md §2.1)",
              scope = user, sources = "user, session", writer = player)]
    pub elevated: u32,

    /// Edges and rules.
    #[reflect(range(0..=0xff_ff_ff), unit = "none", editor(title = "Edges (light)", category = "appearance"))]
    #[setting(default = 0xc9_cb_d1, machine = none, origin = "trillion3d: --color-border of the light theme (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md §2.1)",
              scope = user, sources = "user, session", writer = player)]
    pub border: u32,

    /// Text.
    #[reflect(range(0..=0xff_ff_ff), unit = "none", editor(title = "Text (light)", category = "appearance"))]
    #[setting(default = 0x1f_21_24, machine = none, origin = "trillion3d: --color-text of the light theme (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md §2.2)",
              scope = user, sources = "user, session", writer = player)]
    pub text: u32,

    /// Text that names or helps.
    #[reflect(range(0..=0xff_ff_ff), unit = "none", editor(title = "Muted text (light)", category = "appearance"))]
    #[setting(default = 0x5d_61_68, machine = none, origin = "trillion3d: --color-muted of the light theme (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md §2.2)",
              scope = user, sources = "user, session", writer = player)]
    pub muted: u32,

    /// The row chosen in a list: the accent at 22 % over a white panel.
    #[reflect(range(0..=0xff_ff_ff), unit = "none", editor(title = "Chosen row (light)", category = "appearance"))]
    #[setting(default = 0xd2_df_fc, machine = none, origin = "trillion3d: --color-accent-soft of the light theme, the accent at 22 % over its panel (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md §2.3)",
              scope = user, sources = "user, session", writer = player)]
    pub accent_soft: u32,

    /// The share of the accent in the row chosen, out of 255, when a person picks another accent.
    #[reflect(range(0..=255), unit = "ratio", editor(title = "Share of the chosen row (light)", category = "appearance"))]
    #[setting(default = 56, machine = none, origin = "trillion3d: the accent at 22 % of the light theme (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md §2.3)",
              scope = user, sources = "user, session", writer = player)]
    pub accent_soft_share: u8,

    /// A refusal, an alert.
    #[reflect(range(0..=0xff_ff_ff), unit = "none", editor(title = "Danger (light)", category = "appearance"))]
    #[setting(default = 0xb7_2e_27, machine = none, origin = "trillion3d: --color-danger of the light theme (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md §2.3)",
              scope = user, sources = "user, session", writer = player)]
    pub danger: u32,

    /// A warning: a document not saved.
    #[reflect(range(0..=0xff_ff_ff), unit = "none", editor(title = "Warning (light)", category = "appearance"))]
    #[setting(default = 0x88_56_06, machine = none, origin = "trillion3d: --color-warning of the light theme (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md §2.3)",
              scope = user, sources = "user, session", writer = player)]
    pub warning: u32,

    /// The one button that creates.
    #[reflect(range(0..=0xff_ff_ff), unit = "none", editor(title = "Create (light)", category = "appearance"))]
    #[setting(default = 0x0b_71_00, machine = none, origin = "trillion3d: --color-create of the light theme (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md §2.3)",
              scope = user, sources = "user, session", writer = player)]
    pub create: u32,

    /// The button that creates under the pointer.
    #[reflect(range(0..=0xff_ff_ff), unit = "none", editor(title = "Create, hovered (light)", category = "appearance"))]
    #[setting(default = 0x09_5a_00, machine = none, origin = "trillion3d: the hover of --color-create of the light theme (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md §2.3)",
              scope = user, sources = "user, session", writer = player)]
    pub create_hover: u32,

    /// What is written on the button that creates.
    #[reflect(range(0..=0xff_ff_ff), unit = "none", editor(title = "On create (light)", category = "appearance"))]
    #[setting(default = 0xff_ff_ff, machine = none, origin = "trillion3d: the text on --color-create of the light theme (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md §2.3)",
              scope = user, sources = "user, session", writer = player)]
    pub create_content: u32,
}

/// The values of the compact density (`controls.look_compact.*`): the measures the chart gives it,
/// in points, each laid over the comfortable one of [`LookValues`] when a host chooses it.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(
    name = "controls.look_compact_values",
    version = 1,
    default,
    editor(title = "Compact density", category = "appearance")
)]
#[settings(domain = "controls.look_compact", group = none)]
pub struct CompactValues {
    /// The height of a control, a line of a property, a button of a bar.
    #[reflect(range(8.0..=96.0), unit = "count(points)", editor(title = "Control (compact)", category = "appearance"))]
    #[setting(default = 24.0, machine = none, origin = "trillion3d: --sc-control of the compact density (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md §2.7)",
              scope = user, sources = "user, session", writer = player)]
    pub control: f64,

    /// A box to tick, a radio.
    #[reflect(range(4.0..=64.0), unit = "count(points)", editor(title = "Tick (compact)", category = "appearance"))]
    #[setting(default = 14.0, machine = none, origin = "trillion3d: --sc-tick of the compact density (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md §2.7)",
              scope = user, sources = "user, session", writer = player)]
    pub tick: f64,

    /// A button in a line of a list (an eye, a lock).
    #[reflect(range(4.0..=64.0), unit = "count(points)", editor(title = "Button in a line (compact)", category = "appearance"))]
    #[setting(default = 18.0, machine = none, origin = "trillion3d: --sc-control-inline of the compact density (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md §2.7)",
              scope = user, sources = "user, session", writer = player)]
    pub control_inline: f64,

    /// The gutter of the frame, the handles that resize.
    #[reflect(range(0.0..=32.0), unit = "count(points)", editor(title = "Gutter (compact)", category = "appearance"))]
    #[setting(default = 4.0, machine = none, origin = "trillion3d: --sc-gutter of the compact density (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md §2.7)",
              scope = user, sources = "user, session", writer = player)]
    pub gutter: f64,

    /// A step of the indent of a tree.
    #[reflect(range(0.0..=64.0), unit = "count(points)", editor(title = "Indent (compact)", category = "appearance"))]
    #[setting(default = 8.0, machine = none, origin = "trillion3d: --sc-indent of the compact density (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md §2.7)",
              scope = user, sources = "user, session", writer = player)]
    pub indent: f64,

    /// A button of a rail.
    #[reflect(range(8.0..=96.0), unit = "count(points)", editor(title = "Rail button (compact)", category = "appearance"))]
    #[setting(default = 32.0, machine = none, origin = "trillion3d: --sc-rail-button of the compact density (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md §2.7)",
              scope = user, sources = "user, session", writer = player)]
    pub rail_button: f64,

    /// The rail of a slider.
    #[reflect(range(1.0..=32.0), unit = "count(points)", editor(title = "Slider rail (compact)", category = "appearance"))]
    #[setting(default = 3.0, machine = none, origin = "trillion3d: --sc-slider-rail of the compact density (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md §2.7)",
              scope = user, sources = "user, session", writer = player)]
    pub slider_rail: f64,

    /// The thumb of a slider.
    #[reflect(range(4.0..=64.0), unit = "count(points)", editor(title = "Slider thumb (compact)", category = "appearance"))]
    #[setting(default = 12.0, machine = none, origin = "trillion3d: --sc-slider-thumb of the compact density (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md §2.7)",
              scope = user, sources = "user, session", writer = player)]
    pub slider_thumb: f64,

    /// The widest column of the labels of a line of a property.
    #[reflect(range(40.0..=1000.0), unit = "count(points)", editor(title = "Widest label (compact)", category = "appearance"))]
    #[setting(default = 180.0, machine = none, origin = "trillion3d: --sc-label-max of the compact density (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md §2.7)",
              scope = user, sources = "user, session", writer = player)]
    pub label_max: f64,

    /// The width of the lines of a section under which the fields of a file fold their tools.
    #[reflect(range(100.0..=2000.0), unit = "count(points)", editor(title = "Fold of the tools of a field (compact)", category = "appearance"))]
    #[setting(default = 388.0, machine = none, origin = "trillion3d: the @container rule of index-components.css at the compact density (docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/015-editeur-composants-et-aides-d-essai.md, « Ce que le lot E1 fixe dans `t3dd_controls` », point 5)",
              scope = user, sources = "user, session", writer = player)]
    pub field_fold_row: f64,

    /// The width of the lines of a section under which a plain list gives way of its glyph.
    #[reflect(range(100.0..=2000.0), unit = "count(points)", editor(title = "Yield of a list (compact)", category = "appearance"))]
    #[setting(default = 268.0, machine = none, origin = "trillion3d: the same rule at the compact density (docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/015-editeur-composants-et-aides-d-essai.md, « Ce que le lot E1 fixe dans `t3dd_controls` », point 5)",
              scope = user, sources = "user, session", writer = player)]
    pub field_yield_row: f64,

    /// The height of a line with a tile (a shelf of assets, a list of models, a category).
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Line with a tile (compact)", category = "appearance"))]
    #[setting(default = 42.0, machine = none, origin = "trillion3d: --sc-row-media of the compact density (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md §2.7)",
              scope = user, sources = "user, session", writer = player)]
    pub tile_row: f64,

    /// The head of a panel: its title, its tools and the button that closes it.
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Head of a panel (compact)", category = "appearance"))]
    #[setting(default = 28.0, machine = none, origin = "trillion3d: --sc-header of the compact density (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md §2.7)",
              scope = user, sources = "user, session", writer = player)]
    pub panel_head: f64,
}

impl LookValues {
    /// These values with the variants a host chose laid over them: the light theme's colours
    /// (`light`), the compact density's measures (`compact`); then, an accent picked that is not
    /// the one of the theme, its family derived as the web editor derives it (`content_for`,
    /// `hover_for`, the row chosen at the share of the theme). Off the images.
    pub fn themed(&self, light: Option<&LightValues>, compact: Option<&CompactValues>) -> Self {
        let mut values = self.clone();
        let mut soft_share = self.accent_soft_share;
        // The row chosen as the person left it, and its default, in the theme laid.
        let mut soft_default = Self::ACCENT_SOFT_DEFAULT;
        if let Some(light) = light {
            values.chassis = light.chassis;
            values.panel = light.panel;
            values.surface = light.surface;
            values.elevated = light.elevated;
            values.border = light.border;
            values.text = light.text;
            values.muted = light.muted;
            values.danger = light.danger;
            values.warning = light.warning;
            values.create = light.create;
            values.create_hover = light.create_hover;
            values.create_content = light.create_content;
            values.accent_soft = light.accent_soft;
            soft_share = light.accent_soft_share;
            soft_default = LightValues::ACCENT_SOFT_DEFAULT;
        }
        if let Some(compact) = compact {
            values.control = compact.control;
            values.tick = compact.tick;
            values.control_inline = compact.control_inline;
            values.gutter = compact.gutter;
            values.indent = compact.indent;
            values.rail_button = compact.rail_button;
            values.slider_rail = compact.slider_rail;
            values.slider_thumb = compact.slider_thumb;
            values.label_max = compact.label_max;
            values.field_fold_row = compact.field_fold_row;
            values.field_yield_row = compact.field_yield_row;
            values.tile_row = compact.tile_row;
            values.panel_head = compact.panel_head;
        }
        // An accent picked derives the members of its family a person left at their default; one
        // they set is kept.
        if self.accent != Self::ACCENT_DEFAULT {
            let rules = (self.accent_hover_step, self.hover_seen_ratio);
            if self.accent_content == Self::ACCENT_CONTENT_DEFAULT {
                values.accent_content = content_for(self.accent);
            }
            if self.accent_hover == Self::ACCENT_HOVER_DEFAULT {
                values.accent_hover = hover_for(self.accent, values.accent_content, rules);
            }
            if values.accent_soft == soft_default {
                values.accent_soft = blend(self.accent, values.panel, soft_share);
            }
        }
        values
    }
}

/// `over` laid on `under` at `share` out of 255.
fn blend(over: u32, under: u32, share: u8) -> u32 {
    let [blue, green, red, _] = mix(rgb_word(under), rgb_word(over), share);
    u32::from_be_bytes([0, red, green, blue])
}

/// The relative luminance of `color`, `0xRRGGBB` (WCAG 2.2).
fn luminance(color: u32) -> f64 {
    let [_, red, green, blue] = color.to_be_bytes();
    [red, green, blue]
        .iter()
        .zip(LUMINANCE_WEIGHTS)
        .map(|(channel, weight)| {
            let value = (f64::from(*channel) / CHANNEL_MOST) as f32;
            f64::from(TransferCurve::Srgb.decode(value)) * weight
        })
        .sum()
}

/// The contrast ratio of `a` and `b`, from 1 to 21 (WCAG 2.2).
fn contrast(a: u32, b: u32) -> f64 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + CONTRAST_FLARE) / (a.min(b) + CONTRAST_FLARE)
}

/// What is written on a fill `fill`: white while it reads at [`AA_NORMAL_TEXT`], else the better
/// of white and black.
fn content_for(fill: u32) -> u32 {
    let on_white = contrast(WHITE, fill);
    if on_white >= AA_NORMAL_TEXT || contrast(BLACK, fill) <= on_white {
        WHITE
    } else {
        BLACK
    }
}

/// The fill of `fill` under the pointer: moved by `step` towards black, or towards white when
/// darker would not be read, as long as the words on it still read and the move is seen (a
/// contrast of `seen` at least between the two fills); else `fill` itself. `ink` is what is
/// written on `fill`, its [`content_for`].
fn hover_for(fill: u32, ink: u32, (step, seen): (f64, f64)) -> u32 {
    let share = (step.clamp(0.0, 1.0) * CHANNEL_MOST).round() as u8;
    [BLACK, WHITE]
        .into_iter()
        .map(|target| blend(target, fill, share))
        .find(|moved| contrast(ink, *moved) >= AA_NORMAL_TEXT && contrast(fill, *moved) >= seen)
        .unwrap_or(fill)
}

/// The accent `accent` written as text on `backdrop` (the ink of the accent, `--color-accent-ink`
/// of the style): moved towards white or black, whichever contrasts most with the backdrop (a
/// grey of middle luminance reads only in black), the first step that reads at the contrast of a
/// normal text, 4.5 (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md §2.3).
pub fn ink_for(accent: u32, backdrop: u32) -> u32 {
    let target = if contrast(WHITE, backdrop) >= contrast(BLACK, backdrop) {
        WHITE
    } else {
        BLACK
    };
    (0..=INK_STEPS)
        .map(|step| {
            let share = (f64::from(step) / f64::from(INK_STEPS) * CHANNEL_MOST).round() as u8;
            blend(target, accent, share)
        })
        .find(|moved| contrast(*moved, backdrop) >= AA_NORMAL_TEXT)
        .unwrap_or(target)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The chart's own accent keeps its family; a picked one gets its words, its hover and its row
    /// chosen derived; the light theme and the compact density lay their values over the look.
    #[test]
    fn the_variants_lay_their_values_and_a_picked_accent_derives_its_family() {
        let dark = LookValues::default();
        assert_eq!(dark.themed(None, None), dark, "the chart unchanged");
        let light = LightValues::default();
        let lit = dark.themed(Some(&light), None);
        assert_eq!((lit.panel, lit.text), (0xff_ff_ff, 0x1f_21_24));
        assert_eq!(lit.accent_soft, light.accent_soft);
        let compact = dark.themed(None, Some(&CompactValues::default()));
        assert_eq!((compact.control, compact.field_fold_row), (24.0, 388.0));
        // A line with a tile narrows with the density (§2.7, M3).
        assert_eq!((dark.tile_row, compact.tile_row), (48.0, 42.0));
        // The head of a panel too (`--sc-header`, §2.7); the bar at the top of the window keeps
        // its height (`--sc-title-bar`).
        assert_eq!((dark.panel_head, compact.panel_head), (40.0, 28.0));
        assert_eq!(compact.title_bar, dark.title_bar);
        let picked = LookValues {
            accent: 0xff_d7_00,
            ..LookValues::default()
        };
        let family = picked.themed(None, None);
        assert_eq!(family.accent_content, BLACK, "black on a yellow");
        assert_ne!(family.accent_hover, picked.accent);
        assert!(contrast(family.accent_content, family.accent_hover) >= AA_NORMAL_TEXT);
        // The chart's blue keeps white on it, as the web editor's.
        assert_eq!(content_for(LookValues::ACCENT_DEFAULT), WHITE);
        // A member of the family a person set is kept.
        let set = LookValues {
            accent: 0xff_d7_00,
            accent_hover: 0x12_34_56,
            ..LookValues::default()
        };
        assert_eq!(set.themed(None, None).accent_hover, 0x12_34_56);
        // The ink of a picked accent reads on a dark frame and on a light one.
        for backdrop in [dark.chassis, light.chassis] {
            let ink = ink_for(0x00_00_ff, backdrop);
            assert!(contrast(ink, backdrop) >= AA_NORMAL_TEXT, "{backdrop:06x}");
        }
        // The thresholds hold with the curve of the foundation: white on the chart's blue reads at
        // 4,508:1, as the style says, just over the bar of 4.5.
        let white = contrast(WHITE, LookValues::ACCENT_DEFAULT);
        assert!((AA_NORMAL_TEXT..4.52).contains(&white), "{white}");
    }

    /// In the light theme, a row chosen the person set for it is kept, a picked accent or not;
    /// left at the light default, it is derived (finding A3).
    #[test]
    fn a_row_chosen_set_in_the_light_theme_is_kept() {
        let picked = LookValues {
            accent: 0x00_00_ff,
            ..LookValues::default()
        };
        let set = LightValues {
            accent_soft: 0x12_34_56,
            ..LightValues::default()
        };
        assert_eq!(picked.themed(Some(&set), None).accent_soft, 0x12_34_56);
        let derived = picked
            .themed(Some(&LightValues::default()), None)
            .accent_soft;
        assert_ne!(
            derived,
            LightValues::ACCENT_SOFT_DEFAULT,
            "derived from the accent"
        );
    }

    /// The ink of an accent on a grey of middle luminance reads: the end, white or black, that
    /// contrasts most with the ground is the one moved towards (finding A4).
    #[test]
    fn the_ink_of_an_accent_reads_on_a_middle_grey() {
        for backdrop in [0x80_80_80, 0x76_76_76, 0x90_90_90, 0x5a_5a_5a] {
            let ink = ink_for(0x00_00_ff, backdrop);
            assert!(
                contrast(ink, backdrop) >= AA_NORMAL_TEXT,
                "{backdrop:06x}: {:.2}",
                contrast(ink, backdrop)
            );
        }
    }
}
