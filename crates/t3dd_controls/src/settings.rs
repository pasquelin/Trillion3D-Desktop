//! The settings of the controls, each declared once with its default and its bounds by the
//! derivation of `t3dd_settings` (docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/011-editeur-surface-de-commande.md §9, « Réglages »): the look of the
//! controls (`controls.look.*`, [`LookValues`]) and their text (`controls.text.*`,
//! [`TextValues`]). A host inscribes [`SETTING_SETS`] in its registry, reads the values, and makes
//! the look and the text of the controls from them ([`crate::widgets::Look::chart`],
//! [`crate::text::Text::load`]); a value changed is applied to the text made
//! ([`crate::text::Text::apply`]), with no restart.

use t3dd_reflect::Reflect;
use t3dd_settings::{SettingList, SettingSetDecl, Settings};

use crate::{text, theme};

/// Every set of settings the controls declare, in the order a host inscribes them.
pub const SETTING_SETS: &[&SettingSetDecl] = &[
    LookValues::DECL,
    crate::variants::LightValues::DECL,
    crate::variants::CompactValues::DECL,
    TextValues::DECL,
];

/// The values of the look of the controls, the settings `controls.look.*` read: the colours, the
/// measures, the shares, the delays of the chart of the interface. [`Look::chart`] makes the look
/// at a density from them; their defaults are the chart, kept to the value
/// (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/028-etudes-trillion3d-interface.md), so a host that changes none draws the chart.
///
/// [`Look::chart`]: crate::widgets::Look::chart
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(
    name = "controls.look_values",
    version = 1,
    default,
    editor(title = "Look of the controls", category = "appearance")
)]
#[settings(domain = "controls.look", group = none)]
pub struct LookValues {
    /// The frame of the window, the gutter between the panels, the ground of a floating window.
    #[reflect(range(0..=0xff_ff_ff), unit = "none", editor(title = "Frame", category = "appearance"))]
    #[setting(default = theme::CHASSIS, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub chassis: u32,

    /// The surface of a panel, which the controls sit on.
    #[reflect(range(0..=0xff_ff_ff), unit = "none", editor(title = "Panel", category = "appearance"))]
    #[setting(default = theme::PANEL, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub panel: u32,

    /// A control on a panel: a button, a field, a bar, a menu, a bubble.
    #[reflect(range(0..=0xff_ff_ff), unit = "none", editor(title = "Control", category = "appearance"))]
    #[setting(default = theme::SURFACE, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub surface: u32,

    /// A button under the pointer or held, a tool that is on.
    #[reflect(range(0..=0xff_ff_ff), unit = "none", editor(title = "Raised control", category = "appearance"))]
    #[setting(default = theme::ELEVATED, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub elevated: u32,

    /// Edges and rules.
    #[reflect(range(0..=0xff_ff_ff), unit = "none", editor(title = "Edges", category = "appearance"))]
    #[setting(default = theme::BORDER, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub border: u32,

    /// Text.
    #[reflect(range(0..=0xff_ff_ff), unit = "none", editor(title = "Text", category = "appearance"))]
    #[setting(default = theme::TEXT, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub text: u32,

    /// Text that names or helps (a label, the status bar), a glyph at rest.
    #[reflect(range(0..=0xff_ff_ff), unit = "none", editor(title = "Muted text", category = "appearance"))]
    #[setting(default = theme::MUTED, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub muted: u32,

    /// The accent: what is chosen, a lit control.
    #[reflect(range(0..=0xff_ff_ff), unit = "none", editor(title = "Accent", category = "appearance"))]
    #[setting(default = theme::ACCENT, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub accent: u32,

    /// Text and glyphs on the accent, and the letters of the axes of the view.
    #[reflect(range(0..=0xff_ff_ff), unit = "none", editor(title = "Text on the accent", category = "appearance"))]
    #[setting(default = theme::ACCENT_CONTENT, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub accent_content: u32,

    /// The accent under the pointer, as the chart gives it.
    #[reflect(range(0..=0xff_ff_ff), unit = "none", editor(title = "Accent under the pointer", category = "appearance"))]
    #[setting(default = theme::ACCENT_HOVER, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub accent_hover: u32,

    /// A selection of text, the row chosen in a list: the accent at 55 % over a panel, never a
    /// second opaque blue.
    #[reflect(range(0..=0xff_ff_ff), unit = "none", editor(title = "Chosen row", category = "appearance"))]
    #[setting(default = theme::ACCENT_SOFT, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub accent_soft: u32,

    /// The share of the accent in the row chosen, out of 255, when a person picks another accent:
    /// the accent at 55 % over a panel.
    #[reflect(range(0..=255), unit = "ratio", editor(title = "Share of the chosen row", category = "appearance"))]
    #[setting(default = 140, machine = none, origin = "trillion3d: --color-accent-soft, the accent at 55 % (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md §2.3)",
              scope = user, sources = "user, session", writer = player)]
    pub accent_soft_share: u8,

    /// How far the fill of a picked accent moves under the pointer, towards black or white.
    #[reflect(range(0.0..=1.0), unit = "ratio", editor(title = "Step of a hover", category = "appearance"))]
    #[setting(default = 0.2, machine = none, origin = "trillion3d: HOVER_STEP of the web editor, the step its create pair was drawn at (src/shared/domain/color.ts, commit 7a9fe9d0)",
              scope = user, sources = "user, session", writer = player)]
    pub accent_hover_step: f64,

    /// The least contrast between a fill and its hover for the hover to be seen.
    #[reflect(range(1.0..=21.0), unit = "ratio", editor(title = "Contrast of a hover seen", category = "appearance"))]
    #[setting(default = 1.1, machine = none, origin = "trillion3d: HOVER_IS_SEEN of the web editor (src/shared/domain/color.ts, commit 7a9fe9d0)",
              scope = user, sources = "user, session", writer = player)]
    pub hover_seen_ratio: f64,

    /// A refusal, an alert (`--color-error`).
    #[reflect(range(0..=0xff_ff_ff), unit = "none", editor(title = "Danger", category = "appearance"))]
    #[setting(default = theme::DANGER, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub danger: u32,

    /// What is written on the danger's color (`--color-error-content`).
    #[reflect(range(0..=0xff_ff_ff), unit = "none", editor(title = "Text on danger", category = "appearance"))]
    #[setting(default = theme::DANGER_CONTENT, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub danger_content: u32,

    /// A warning: a document not saved (`--color-warning`).
    #[reflect(range(0..=0xff_ff_ff), unit = "none", editor(title = "Warning", category = "appearance"))]
    #[setting(default = theme::WARNING, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub warning: u32,

    /// The axis x, where a field or a letter names it.
    #[reflect(range(0..=0xff_ff_ff), unit = "none", editor(title = "Axis X", category = "appearance"))]
    #[setting(default = theme::AXIS_X, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub axis_x: u32,

    /// The axis y, where a field or a letter names it.
    #[reflect(range(0..=0xff_ff_ff), unit = "none", editor(title = "Axis Y", category = "appearance"))]
    #[setting(default = theme::AXIS_Y, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub axis_y: u32,

    /// The axis z, where a field or a letter names it.
    #[reflect(range(0..=0xff_ff_ff), unit = "none", editor(title = "Axis Z", category = "appearance"))]
    #[setting(default = theme::AXIS_Z, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub axis_z: u32,

    /// The button that makes a project (in the accent) under the pointer.
    #[reflect(range(0..=0xff_ff_ff), unit = "none", editor(title = "Project button under the pointer", category = "appearance"))]
    #[setting(default = theme::PROJECT_HOVER, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub project_hover: u32,

    /// The one button that creates (the « + » of the rail).
    #[reflect(range(0..=0xff_ff_ff), unit = "none", editor(title = "Create button", category = "appearance"))]
    #[setting(default = theme::CREATE, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub create: u32,

    /// The button that creates, under the pointer or held.
    #[reflect(range(0..=0xff_ff_ff), unit = "none", editor(title = "Create button under the pointer", category = "appearance"))]
    #[setting(default = theme::CREATE_HOVER, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub create_hover: u32,

    /// The glyph and the words on the button that creates.
    #[reflect(range(0..=0xff_ff_ff), unit = "none", editor(title = "Glyph of the create button", category = "appearance"))]
    #[setting(default = theme::CREATE_CONTENT, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub create_content: u32,

    /// The ink of the edge of a field at rest, laid over the surface at its share.
    #[reflect(range(0..=0xff_ff_ff), unit = "none", editor(title = "Edge of a field", category = "appearance"))]
    #[setting(default = theme::FIELD_EDGE_INK, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub field_edge_ink: u32,

    /// The color of the shadow of what floats (a menu, a list, a bubble).
    #[reflect(range(0..=0xff_ff_ff), unit = "none", editor(title = "Shadow of what floats", category = "appearance"))]
    #[setting(default = theme::FLOATING_SHADOW, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub floating_shadow: u32,

    /// The color of the shadow of a bar of tools.
    #[reflect(range(0..=0xff_ff_ff), unit = "none", editor(title = "Shadow of a bar", category = "appearance"))]
    #[setting(default = theme::FURNITURE_SHADOW, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub furniture_shadow: u32,

    /// The opacity of a control that cannot be played, out of 255 (40 %).
    #[reflect(range(0..=255), unit = "none", editor(title = "Opacity of what cannot be played", category = "appearance"))]
    #[setting(default = theme::DISABLED_OPACITY, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub disabled_opacity: u8,

    /// How dark the shadow of what floats gets, out of 255 (55 %, as the web editor draws it).
    #[reflect(range(0..=255), unit = "none", editor(title = "Darkness of the shadow of what floats", category = "appearance"))]
    #[setting(default = theme::FLOATING_SHADOW_OPACITY, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub floating_shadow_opacity: u8,

    /// How dark the shadow of a bar of tools gets, out of 255 (25 %, the chart's `0 1px 2px`).
    #[reflect(range(0..=255), unit = "none", editor(title = "Darkness of the shadow of a bar", category = "appearance"))]
    #[setting(default = theme::FURNITURE_SHADOW_OPACITY, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub furniture_shadow_opacity: u8,

    /// The share of its ink the edge of a field at rest lays over the surface, out of 255 (20 %).
    #[reflect(range(0..=255), unit = "none", editor(title = "Share of the edge of a field", category = "appearance"))]
    #[setting(default = theme::FIELD_EDGE_SHARE, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub field_edge_share: u8,

    /// How much of the raised surface a flat button of the title bar takes under the pointer, out
    /// of 255 (60 %, §4.1).
    #[reflect(range(0..=255), unit = "none", editor(title = "Flat button under the pointer", category = "appearance"))]
    #[setting(default = theme::GHOST_HOVER, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub ghost_hover: u8,

    /// The tile under the icon of a row of the palette: the tint at this share over the panel, out
    /// of 255 (15 %).
    #[reflect(range(0..=255), unit = "none", editor(title = "Tile under an icon", category = "appearance"))]
    #[setting(default = theme::TILE_SHARE, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub tile_share: u8,

    /// The ink of the thumb of a bar of scrolling: the text at this share, out of 255 (35 %).
    #[reflect(range(0..=255), unit = "none", editor(title = "Ink of a bar of scrolling", category = "appearance"))]
    #[setting(default = theme::SCROLL_INK_SHARE, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub scroll_ink_share: u8,

    /// The ground of the place where the icon of a rail carried would land: the accent at this
    /// share, out of 255 (14 %).
    #[reflect(range(0..=255), unit = "none", editor(title = "Ground of a place on a rail", category = "appearance"))]
    #[setting(default = theme::RAIL_SLOT_SHARE, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub rail_slot_share: u8,

    /// An empty place a rail offers while an icon is carried: its ground the text at this share,
    /// out of 255 (about 5 %), fainter than the place aimed at.
    #[reflect(range(0..=255), unit = "none", editor(title = "Ground of an empty place on a rail", category = "appearance"))]
    #[setting(default = theme::RAIL_EMPTY_SHARE, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub rail_empty_share: u8,

    /// The zone of the window where the panel of the icon carried would open: its veil the accent
    /// at this share, out of 255 (about 10 %).
    #[reflect(range(0..=255), unit = "none", editor(title = "Veil of the zone aimed at", category = "appearance"))]
    #[setting(default = theme::ZONE_VEIL_SHARE, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub zone_veil_share: u8,

    /// The ghost of the icon carried, holding its place on its rail: its glyph at this share over
    /// the ground of the rail, out of 255 (about 35 %).
    #[reflect(range(0..=255), unit = "none", editor(title = "Ghost of the icon carried", category = "appearance"))]
    #[setting(default = theme::RAIL_GHOST_SHARE, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub rail_ghost_share: u8,

    /// The words that explain a line of a window: the text at this share over the ground, out of
    /// 255 (70 %).
    #[reflect(range(0..=255), unit = "none", editor(title = "Words that explain a line", category = "appearance"))]
    #[setting(default = theme::CAPTION_SHARE, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub caption_share: u8,

    /// The edge of a round of a list of answers at rest: the text at this share over the ground,
    /// out of 255 (a fifth).
    #[reflect(range(0..=255), unit = "none", editor(title = "Edge of a round at rest", category = "appearance"))]
    #[setting(default = theme::ROUND_EDGE_SHARE, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub round_edge_share: u8,

    /// The glyph in the frame of a picture that has none: the muted ink at this share, out of 255
    /// (30 %).
    #[reflect(range(0..=255), unit = "none", editor(title = "Glyph of a picture that has none", category = "appearance"))]
    #[setting(default = theme::PICTURE_GLYPH_SHARE, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub picture_glyph_share: u8,

    /// A quiet button (the shortcut of a setting) under the pointer: black at this share over the
    /// panel's ground, out of 255 (7 %).
    #[reflect(range(0..=255), unit = "none", editor(title = "Quiet button under the pointer", category = "appearance"))]
    #[setting(default = theme::QUIET_HOVER_SHARE, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub quiet_hover_share: u8,

    /// The opacity of the glyph of an empty panel, out of 255 (40 %).
    #[reflect(range(0..=255), unit = "none", editor(title = "Glyph of an empty panel", category = "appearance"))]
    #[setting(default = theme::EMPTY_GLYPH_OPACITY, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub empty_glyph_opacity: u8,

    /// The opacity of the dot of a negative axis of the mark of the axes, out of 255.
    #[reflect(range(0..=255), unit = "none", editor(title = "Dot of a negative axis", category = "appearance"))]
    #[setting(default = theme::AXIS_MARK_DOT_OPACITY, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub axis_mark_dot_opacity: u8,

    /// The milliseconds the pointer rests on a control before its bubble of help shows: a second,
    /// as the chart says (§4.14) and the maintainer chose (DEC-287).
    #[reflect(range(0..=10_000), unit = "ms", editor(title = "Delay of a bubble of help", category = "appearance"))]
    #[setting(default = theme::TOOLTIP_DELAY, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub tooltip_delay_ms: u64,

    /// The milliseconds a bar of scrolling that shows only while scrolling stays after the last
    /// scroll (the chart does not say it).
    #[reflect(range(0..=10_000), unit = "ms", editor(title = "Linger of a bar of scrolling", category = "appearance"))]
    #[setting(default = theme::SCROLL_LINGER, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub scroll_linger_ms: u64,

    /// The milliseconds within which a second press makes a double click: half a second, the
    /// system's default where the computer says nothing (the host reads its setting).
    #[reflect(range(0..=10_000), unit = "ms", editor(title = "Double click", category = "appearance"))]
    #[setting(default = theme::DOUBLE_CLICK, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub double_click_ms: u64,

    /// The milliseconds the pointer rests on a line of a list before its submenu opens, as the web
    /// editor waits: short enough to feel at once, long enough that a sweep down the list opens
    /// nothing on its way.
    #[reflect(range(0..=10_000), unit = "ms", editor(title = "Delay of a submenu", category = "appearance"))]
    #[setting(default = theme::SUBMENU_DELAY, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub submenu_delay_ms: u64,

    /// The milliseconds a menu of a button stays once the pointer has left the button and the menu,
    /// as the web editor waits: the pointer crosses from the button to the menu in a few
    /// milliseconds; a menu left behind closes almost at once.
    #[reflect(range(0..=10_000), unit = "ms", editor(title = "Grace of a menu", category = "appearance"))]
    #[setting(default = theme::MENU_GRACE, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub menu_grace_ms: u64,

    /// A press on the track of a bar beside its thumb moves the view a page, as a computer left at
    /// its own default does (the host reads the setting of the computer).
    #[reflect(editor(title = "A press on the track moves a page", category = "appearance"))]
    #[setting(default = theme::TRACK_PAGES, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub track_pages: bool,

    /// The steps a page key moves the box of a slider, and Shift an arrow (the web editor's
    /// `FAST_MULTIPLIER`).
    #[reflect(range(1.0..=100_000.0), unit = "count(steps)", editor(title = "Steps of a fast move", category = "appearance"))]
    #[setting(default = theme::FAST_STEPS, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub fast_steps: f64,

    /// The steps a key moves a slider without a step across its whole length.
    #[reflect(range(1.0..=100_000.0), unit = "count(steps)", editor(title = "Steps of a slider by the keys", category = "appearance"))]
    #[setting(default = theme::SLIDER_KEYBOARD_STEPS, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub slider_keyboard_steps: f64,

    /// The most steps a bounded number of a form shows a slider for; beyond, it is typed only.
    #[reflect(range(1.0..=100_000.0), unit = "count(steps)", editor(title = "Most steps of a slider", category = "appearance"))]
    #[setting(default = theme::SLIDER_MOST_STEPS, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub slider_most_steps: f64,

    /// How far the pointer moves, in points, before a press on a number or on the box of a slider
    /// becomes a drag (the web editor's `SCRUB_SLACK`).
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Slack before a drag", category = "appearance"))]
    #[setting(default = theme::DRAG_SLACK, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub drag_slack: f64,

    /// The tools a chooser keeps room for: take from the browser, show in it, open it.
    #[reflect(range(0..=16), unit = "count(buttons)", editor(title = "Tools of a chooser", category = "appearance"))]
    #[setting(default = theme::FIELD_TOOLS, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub field_tools: i64,

    /// The buttons the end of a line of property keeps room for: the padlock and the reset.
    #[reflect(range(0..=16), unit = "count(buttons)", editor(title = "Buttons at the end of a line", category = "appearance"))]
    #[setting(default = theme::LINE_ACTIONS, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub line_actions: i64,

    /// The share of the width of a line of property its name takes.
    #[reflect(range(0.0..=1.0), unit = "ratio", editor(title = "Share of the name of a line", category = "appearance"))]
    #[setting(default = theme::LABEL_SHARE, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub label_share: f64,

    /// The share of a line of a setting its name takes, in thousandths (40 %).
    #[reflect(range(0..=1_000), unit = "none", editor(title = "Share of the name of a setting", category = "appearance"))]
    #[setting(default = theme::SETTING_SHARE, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub setting_share: i64,

    /// The share of the width of a list its rule between two groups of lines takes, centred, in
    /// thousandths: as the web editor's (`w-4/5`).
    #[reflect(range(0..=1_000), unit = "none", editor(title = "Width of a rule of a list", category = "appearance"))]
    #[setting(default = theme::MENU_RULE_SHARE, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub menu_rule_share: i64,

    /// The radius of the dot of a round of a list of answers, as a share of its side.
    #[reflect(range(0.0..=1.0), unit = "ratio", editor(title = "Dot of a round", category = "appearance"))]
    #[setting(default = theme::ROUND_DOT_SHARE, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub round_dot_share: f32,

    /// The height of a control, of a row of a list, of a line of a property, of a button of a bar.
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Height of a control", category = "appearance"))]
    #[setting(default = theme::CONTROL, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub control: f64,

    /// A button in a row of a list (the eye).
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Button in a row", category = "appearance"))]
    #[setting(default = theme::CONTROL_INLINE, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub control_inline: f64,

    /// The gutter of the frame between two panels.
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Gutter", category = "appearance"))]
    #[setting(default = theme::GUTTER, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub gutter: f64,

    /// The bar at the top of the window.
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Bar at the top", category = "appearance"))]
    #[setting(default = theme::TITLE_BAR, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub title_bar: f64,

    /// The head of a panel: its title, its tools and the button that closes it.
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Head of a panel", category = "appearance"))]
    #[setting(default = theme::PANEL_HEAD, machine = none, origin = "trillion3d: --sc-header of the comfortable density (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md §2.7)",
              scope = user, sources = "user, session", writer = player)]
    pub panel_head: f64,

    /// The room the title of a window other than the main one keeps clear at each end of its bar:
    /// the three buttons of the window and the air after them, so that the title, centred on the
    /// width, never runs under them.
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Room beside the title of a window", category = "appearance"))]
    #[setting(default = theme::WINDOW_TITLE_ROOM, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub window_title_room: f64,

    /// The space between two controls.
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Gap", category = "appearance"))]
    #[setting(default = theme::GAP, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub gap: f64,

    /// The band along the edges of a window with no frame of the system that resizes it
    /// (`docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md` §17.1 gives no figure, « une marge réglable »: the space between
    /// two controls until one is chosen).
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Band that resizes a window", category = "appearance"))]
    #[setting(default = theme::WINDOW_GRIP, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub window_grip: f64,

    /// The space between the edge of a button and its text.
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Padding of a button", category = "appearance"))]
    #[setting(default = theme::BUTTON_PADDING, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub button_padding: f64,

    /// The rounded corners of a field or a row.
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Small corners", category = "appearance"))]
    #[setting(default = theme::RADIUS_SMALL, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub radius_small: f64,

    /// The rounded corners of a button or a block.
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Middle corners", category = "appearance"))]
    #[setting(default = theme::RADIUS_MIDDLE, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub radius_middle: f64,

    /// The rounded corners of a panel and of the surface of a menu.
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Large corners", category = "appearance"))]
    #[setting(default = theme::RADIUS_LARGE, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub radius_large: f64,

    /// How far the shadow of what floats drops, as the web editor draws it.
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Drop of the shadow of what floats", category = "appearance"))]
    #[setting(default = theme::FLOATING_SHADOW_DROP, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub floating_shadow_drop: f64,

    /// How wide the shadow of what floats blurs, as the web editor draws it.
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Blur of the shadow of what floats", category = "appearance"))]
    #[setting(default = theme::FLOATING_SHADOW_BLUR, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub floating_shadow_blur: f64,

    /// How wide the shadow of a bar of tools blurs (the chart's `0 1px 2px`).
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Blur of the shadow of a bar", category = "appearance"))]
    #[setting(default = theme::FURNITURE_SHADOW_BLUR, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub furniture_shadow_blur: f64,

    /// How far the shadow of a bar of tools drops (the chart's `0 1px 2px`).
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Drop of the shadow of a bar", category = "appearance"))]
    #[setting(default = theme::FURNITURE_SHADOW_DROP, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub furniture_shadow_drop: f64,

    /// The side of a button of a rail of panels.
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Button of a rail", category = "appearance"))]
    #[setting(default = theme::RAIL_BUTTON, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub rail_button: f64,

    /// The side of the glyph of a button of a rail of panels.
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Glyph of a rail", category = "appearance"))]
    #[setting(default = theme::RAIL_ICON, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub rail_icon: f64,

    /// Where the icon of a rail carried would land: its dashes and their gaps.
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Dashes of a place on a rail", category = "appearance"))]
    #[setting(default = theme::RAIL_SLOT_DASH, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub rail_slot_dash: f64,

    /// How far a press of an arrow moves a handle between two zones.
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Step of a handle", category = "appearance"))]
    #[setting(default = theme::SASH_STEP, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub sash_step: f64,

    /// The width of the thumb of a bar of scrolling, laid over the content.
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Thumb of a bar of scrolling", category = "appearance"))]
    #[setting(default = theme::SCROLL_THUMB_WIDTH, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub scroll_thumb_width: f64,

    /// The width of the thumb of a bar of scrolling under the pointer or held.
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Thumb under the pointer", category = "appearance"))]
    #[setting(default = theme::SCROLL_THUMB_HELD_WIDTH, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub scroll_thumb_held_width: f64,

    /// The least length of the thumb of a bar of scrolling.
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Shortest thumb", category = "appearance"))]
    #[setting(default = theme::SCROLL_THUMB_LEAST, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub scroll_thumb_least: f64,

    /// The space between the thumb of a bar of scrolling and the edge of the view.
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Room of a bar of scrolling", category = "appearance"))]
    #[setting(default = theme::SCROLL_INSET, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub scroll_inset: f64,

    /// The room a list that scrolls keeps at its end, for the bar drawn over it.
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Room kept for a bar of scrolling", category = "appearance"))]
    #[setting(default = theme::SCROLL_ROOM, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub scroll_room: f64,

    /// The side of the button that closes a tab of a document.
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Button that closes a tab", category = "appearance"))]
    #[setting(default = theme::TAB_CLOSE, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub tab_close: f64,

    /// The room after the button that closes a tab, before the padding of the tab.
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Room after the button of a tab", category = "appearance"))]
    #[setting(default = theme::TAB_CLOSE_ROOM, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub tab_close_room: f64,

    /// The space around a tab of a document, down.
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Space around a tab, down", category = "appearance"))]
    #[setting(default = theme::TAB_MARGIN_DOWN, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub tab_margin_down: f64,

    /// The space around a tab of a document, across.
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Space around a tab, across", category = "appearance"))]
    #[setting(default = theme::TAB_MARGIN_ACROSS, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub tab_margin_across: f64,

    /// The space inside a tab of a document, across.
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Space inside a tab", category = "appearance"))]
    #[setting(default = theme::TAB_PADDING, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub tab_padding: f64,

    /// One step of the indent of a tree.
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Indent of a tree", category = "appearance"))]
    #[setting(default = theme::INDENT, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub indent: f64,

    /// The side of a glyph in a menu or a row.
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Glyph of a row", category = "appearance"))]
    #[setting(default = theme::ICON_SMALL, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub icon_small: f64,

    /// The side of a glyph on a button of a bar of tools.
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Glyph of a bar", category = "appearance"))]
    #[setting(default = theme::ICON_BAR, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub icon_bar: f64,

    /// The side of a small glyph: on a tile, in a field.
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Small glyph", category = "appearance"))]
    #[setting(default = theme::ICON_TINY, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub icon_tiny: f64,

    /// The side of the glyph of an empty panel.
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Glyph of an empty panel", category = "appearance"))]
    #[setting(default = theme::ICON_EMPTY, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub icon_empty: f64,

    /// The space between a bubble of help and its control.
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Space before a bubble", category = "appearance"))]
    #[setting(default = theme::TOOLTIP_OFFSET, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub tooltip_offset: f64,

    /// The space inside a bubble of help, across.
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Space inside a bubble, across", category = "appearance"))]
    #[setting(default = theme::TOOLTIP_PADDING_ACROSS, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub tooltip_padding_across: f64,

    /// The space inside a bubble of help, down.
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Space inside a bubble, down", category = "appearance"))]
    #[setting(default = theme::TOOLTIP_PADDING_DOWN, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub tooltip_padding_down: f64,

    /// The widest a bubble of help grows, its padding and its edges in.
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Widest bubble", category = "appearance"))]
    #[setting(default = theme::TOOLTIP_MOST, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub tooltip_most: f64,

    /// The least width of a menu.
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Narrowest menu", category = "appearance"))]
    #[setting(default = theme::MENU_LEAST, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub menu_least: f64,

    /// The most height of a menu or a list: beyond, it scrolls.
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Tallest menu", category = "appearance"))]
    #[setting(default = theme::MENU_MOST, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub menu_most: f64,

    /// The space between the words of a line of a menu and its shortcut: the space between the
    /// parts of the line (8) and the room before the shortcut (12).
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Space before a shortcut", category = "appearance"))]
    #[setting(default = theme::MENU_SHORTCUT_GAP, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub menu_shortcut_gap: f64,

    /// The space inside a menu, around its rows; inside a bar of tools.
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Space inside a menu", category = "appearance"))]
    #[setting(default = theme::MENU_PADDING, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub menu_padding: f64,

    /// The space between two lines of a menu.
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Space between the lines of a menu", category = "appearance"))]
    #[setting(default = theme::MENU_GAP, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub menu_gap: f64,

    /// A button of a glyph with its words: the room at each end.
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Room at the ends of a labelled button", category = "appearance"))]
    #[setting(default = theme::LABELLED_TOOL_END, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub labelled_tool_end: f64,

    /// A button of a glyph with its words: the room between the glyph and the words.
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Space in a labelled button", category = "appearance"))]
    #[setting(default = theme::LABELLED_TOOL_GAP, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub labelled_tool_gap: f64,

    /// A list of a bar of tools (`px-1`): the room at each end.
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Room at the ends of a list of a bar", category = "appearance"))]
    #[setting(default = theme::BAR_LIST_END, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub bar_list_end: f64,

    /// A list of a bar of tools (`gap-0.5`): the room between its glyph, its value and its chevron.
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Space in a list of a bar", category = "appearance"))]
    #[setting(default = theme::BAR_LIST_GAP, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub bar_list_gap: f64,

    /// The closed box of a list (`select select-sm`): the space between the end of its words and
    /// its chevron, the words cut 28 from its end edge (`padding-inline-end: 1.75rem`) where the
    /// chevron, 12 wide, stands 12 from it (`end-3`).
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Space before the chevron of a list", category = "appearance"))]
    #[setting(default = theme::LIST_CHEVRON_GAP, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub list_chevron_gap: f64,

    /// The length of an arm of the mark of the axes at the bottom right of the view, as the web
    /// editor draws it (measured on its image).
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Arm of the mark of the axes", category = "appearance"))]
    #[setting(default = theme::AXIS_MARK_ARM, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub axis_mark_arm: f64,

    /// The radius of the disc of a positive axis of the mark of the axes, its letter in it.
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Disc of a positive axis", category = "appearance"))]
    #[setting(default = theme::AXIS_MARK_DISC, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub axis_mark_disc: f64,

    /// The radius of the dot of a negative axis of the mark of the axes.
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Dot of a negative axis", category = "appearance"))]
    #[setting(default = theme::AXIS_MARK_DOT, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub axis_mark_dot: f64,

    /// The thickness of an arm of the mark of the axes.
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Thickness of an arm", category = "appearance"))]
    #[setting(default = theme::AXIS_MARK_LINE, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub axis_mark_line: f64,

    /// Where the middle of the mark of the axes is from the right of the view.
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Mark of the axes from the right", category = "appearance"))]
    #[setting(default = theme::AXIS_MARK_FROM_RIGHT, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub axis_mark_from_right: f64,

    /// Where the middle of the mark of the axes is from the bottom of the view.
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Mark of the axes from the bottom", category = "appearance"))]
    #[setting(default = theme::AXIS_MARK_FROM_BOTTOM, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub axis_mark_from_bottom: f64,

    /// Where the readout of the camera under the mark of the axes ends from the right of the view.
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Readout of the camera from the right", category = "appearance"))]
    #[setting(default = theme::CAMERA_READOUT_FROM_RIGHT, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub camera_readout_from_right: f64,

    /// Where the middle of the line of the readout of the camera is from the bottom of the view.
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Readout of the camera from the bottom", category = "appearance"))]
    #[setting(default = theme::CAMERA_READOUT_FROM_BOTTOM, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub camera_readout_from_bottom: f64,

    /// The lists to choose from in the bars: the least width of a list of a line.
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Narrowest list of a bar", category = "appearance"))]
    #[setting(default = theme::CATEGORY_WIDTH, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub category_width: f64,

    /// The side of the mark of the program in « About ».
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Mark of the program", category = "appearance"))]
    #[setting(default = theme::ABOUT_MARK, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub about_mark: f64,

    /// The width of the list of the categories of a window (its pages, the kinds of a new
    /// document).
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Width of a list of categories", category = "appearance"))]
    #[setting(default = theme::NAV_WIDTH, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub nav_width: f64,

    /// The space inside the list of the categories of a window.
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Space inside a list of categories", category = "appearance"))]
    #[setting(default = theme::NAV_PADDING, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub nav_padding: f64,

    /// The space a line of the pages of the settings keeps before its words (those of a new
    /// document keep the space of a field).
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Space before a page of the settings", category = "appearance"))]
    #[setting(default = theme::NAV_LINE_INSET, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub nav_line_inset: f64,

    /// The glyph of the kind of a template on its picture.
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Glyph of a template", category = "appearance"))]
    #[setting(default = theme::PREVIEW_GLYPH, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub preview_glyph: f64,

    /// The width of a switch.
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Width of a switch", category = "appearance"))]
    #[setting(default = theme::TOGGLE_WIDTH, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub toggle_width: f64,

    /// The side of a box to check, and the height of a switch.
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Box to check", category = "appearance"))]
    #[setting(default = theme::TICK, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub tick: f64,

    /// The side of the mark of a box to check: the box of the web editor keeps a quarter of its
    /// side around its mark (`p-1` in a box of 16).
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Mark of a box to check", category = "appearance"))]
    #[setting(default = theme::TICK_MARK, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub tick_mark: f64,

    /// The size of a flyout of the status bar: its width, and the tallest it, or a list of models,
    /// grows before it scrolls.
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Flyout of the status bar", category = "appearance"))]
    #[setting(default = theme::FLYOUT, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub flyout: f64,

    /// The width of every edge and every rule: one point, as the web editor's (two pixels on a
    /// screen of two pixels to the point).
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Edge", category = "appearance"))]
    #[setting(default = theme::EDGE, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub edge: f64,

    /// The rule parting two groups of a row (the bar of the view, the figures of the readout of the
    /// header): the space on each side of it, as the web editor's (`mx-1`).
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Space around a parting rule", category = "appearance"))]
    #[setting(default = theme::PARTING_SPACE, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub parting_space: f64,

    /// The rule parting two groups of a row: its length across the row, as the web editor's
    /// (`h-4`).
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Length of a parting rule", category = "appearance"))]
    #[setting(default = theme::PARTING_LENGTH, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub parting_length: f64,

    /// The widest the name of a line of property takes.
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Widest name of a line", category = "appearance"))]
    #[setting(default = theme::LABEL_MAX, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub label_max: f64,

    /// The box of the glyph of what a chooser holds, a column of a line of property after the web
    /// editor's (a control square).
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Box of the glyph of a chooser", category = "appearance"))]
    #[setting(default = theme::FIELD_GLYPH, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub field_glyph: f64,

    /// The space between the columns of a chooser and between its tools.
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Space in a chooser", category = "appearance"))]
    #[setting(default = theme::FIELD_GAP, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub field_gap: f64,

    /// The side of the slot of each tool of a chooser.
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Slot of a tool of a chooser", category = "appearance"))]
    #[setting(default = theme::FIELD_TOOL, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub field_tool: f64,

    /// The width of the lines of a section under which the fields of a file of the section keep the
    /// room of one tool and fold their three into one « ⋯ »: the name of a file keeps 60 points of
    /// text beside its glyph and three tools (the web editor's `@container` rule, worked out in
    /// `index-components.css`).
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Width under which a chooser folds", category = "appearance"))]
    #[setting(default = theme::FIELD_FOLD_ROW, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub field_fold_row: f64,

    /// The width of the lines of a section under which a plain list gives way of its glyph and
    /// fills its control: its choice keeps 60 points of text beside the box of the glyph (the same
    /// rule of the web editor).
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Width under which a list gives way of its glyph", category = "appearance"))]
    #[setting(default = theme::FIELD_YIELD_ROW, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub field_yield_row: f64,

    /// The band of an axis at the start of a field.
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Band of an axis", category = "appearance"))]
    #[setting(default = theme::AXIS_BAND, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub axis_band: f64,

    /// The height of a line with a tile: a picture, a title, a sentence (`--sc-row-media`).
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Line with a tile", category = "appearance"))]
    #[setting(default = theme::TILE_ROW, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub tile_row: f64,

    /// The tile of a line with a tile (`IconTile`).
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Tile of a line", category = "appearance"))]
    #[setting(default = theme::TILE_MARK, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub tile_mark: f64,

    /// The glyph on the tile of a line with a tile (`IconTile`).
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Glyph of the tile of a line", category = "appearance"))]
    #[setting(default = theme::TILE_MARK_GLYPH, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub tile_mark_glyph: f64,

    /// The space between two lines of a list under a head (the list of a category).
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Space between the lines of a list", category = "appearance"))]
    #[setting(default = theme::ROW_GAP, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub row_gap: f64,

    /// The space the ground of a row of a tree keeps clear above and under it.
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Space around the ground of a row", category = "appearance"))]
    #[setting(default = theme::ROW_CLEAR, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub row_clear: f64,

    /// The space a list under a head keeps at its start, besides the room of its bar.
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Space at the start of a list", category = "appearance"))]
    #[setting(default = theme::LIST_INSET_START, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub list_inset_start: f64,

    /// The space a list under a head keeps at its end, besides the room of its bar.
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Space at the end of a list", category = "appearance"))]
    #[setting(default = theme::LIST_INSET_END, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub list_inset_end: f64,

    /// The space under the last line of a section, above the rule of the next.
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Space under a section", category = "appearance"))]
    #[setting(default = theme::SECTION_FOOT, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub section_foot: f64,

    /// The space before the title of the head of a panel (`--pnl-*`).
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Space before the title of a panel", category = "appearance"))]
    #[setting(default = theme::PANEL_HEAD_INSET_START, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub panel_head_inset_start: f64,

    /// The space after the last button of the head of a panel (`--pnl-*`).
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Space after the buttons of a panel", category = "appearance"))]
    #[setting(default = theme::PANEL_HEAD_INSET_END, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub panel_head_inset_end: f64,

    /// The space between two buttons of the head of a panel.
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Space between the buttons of a panel", category = "appearance"))]
    #[setting(default = theme::PANEL_HEAD_GAP, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub panel_head_gap: f64,

    /// The height of the rule before the button that closes a panel.
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Rule before the button that closes", category = "appearance"))]
    #[setting(default = theme::PANEL_HEAD_RULE_HEIGHT, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub panel_head_rule_height: f64,

    /// The space at each side of the rule before the button that closes a panel.
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Space around that rule", category = "appearance"))]
    #[setting(default = theme::PANEL_HEAD_RULE_MARGIN, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub panel_head_rule_margin: f64,

    /// The glyph of a card of a template of a new document.
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Glyph of a card", category = "appearance"))]
    #[setting(default = theme::CARD_GLYPH, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub card_glyph: f64,

    /// The space between two cards of templates, and between the glyph of a card and its name.
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Space between cards", category = "appearance"))]
    #[setting(default = theme::CARD_GAP, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub card_gap: f64,

    /// The space inside a card of a template.
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Space inside a card", category = "appearance"))]
    #[setting(default = theme::CARD_PADDING, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub card_padding: f64,

    /// The space between the chevron or the glyph of the name of a line of property and the name.
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Space before the name of a line", category = "appearance"))]
    #[setting(default = theme::LABEL_GLYPH_GAP, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub label_glyph_gap: f64,

    /// A button of a glyph in a line of a window (the reset of a setting: `btn-xs`).
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Button of a line of a window", category = "appearance"))]
    #[setting(default = theme::WINDOW_BUTTON, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub window_button: f64,

    /// A round of a list of answers of a window (`radio-sm`): its drop under the top of the line of
    /// its words (`mt-0.5`).
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Drop of a round", category = "appearance"))]
    #[setting(default = theme::ROUND_DROP, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub round_drop: f64,

    /// The space between the name of a field of a form of a window and the field under it.
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Space under the name of a field", category = "appearance"))]
    #[setting(default = theme::FIELD_LABEL_GAP, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub field_label_gap: f64,

    /// The space between the edge of a field of text or of a number and its words (`input`).
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Space inside a field", category = "appearance"))]
    #[setting(default = theme::INPUT_PADDING, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub input_padding: f64,

    /// A list of a line of a setting is as wide as its widest choice up to this (`max-w-xs`).
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Widest list of a setting", category = "appearance"))]
    #[setting(default = theme::SETTING_CONTROL_MOST, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub setting_control_most: f64,

    /// The width of a field of text or of a number of a line of a setting (the width of the web
    /// editor's field that sets none).
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Field of a setting", category = "appearance"))]
    #[setting(default = theme::SETTING_FIELD, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub setting_field: f64,

    /// The width of a slider of a line of a setting (`w-40`).
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Slider of a setting", category = "appearance"))]
    #[setting(default = theme::SETTING_SLIDER, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub setting_slider: f64,

    /// The width of the value after the slider of a line of a setting (`w-10`).
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Value after a slider", category = "appearance"))]
    #[setting(default = theme::SETTING_SLIDER_VALUE, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub setting_slider_value: f64,

    /// The width of the button of a shortcut of a line of a setting (`w-40`).
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Button of a shortcut", category = "appearance"))]
    #[setting(default = theme::SHORTCUT_BUTTON, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub shortcut_button: f64,

    /// The width of the swatch of a colour of a line of a setting (`w-16`).
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Swatch of a setting", category = "appearance"))]
    #[setting(default = theme::SETTING_SWATCH, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub setting_swatch: f64,

    /// The space between the edge of a search of a panel and its words, its lens before them
    /// (`SearchField`: the lens at 8, `start-2`; the words at 28, `ps-7`).
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Space before the words of a search", category = "appearance"))]
    #[setting(default = theme::SEARCH_INSET, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub search_inset: f64,

    /// The width of a column of folders (`--sc-folder-column`).
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Column of folders", category = "appearance"))]
    #[setting(default = theme::FOLDER_COLUMN, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub folder_column: f64,

    /// The least height of the frame of the columns of folders.
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Lowest frame of folders", category = "appearance"))]
    #[setting(default = theme::FOLDER_COLUMNS_LEAST, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub folder_columns_least: f64,

    /// The space between the edge of a field and its text.
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Space before the text of a field", category = "appearance"))]
    #[setting(default = theme::FIELD_PADDING, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub field_padding: f64,

    /// The height of the rail of a slider.
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Rail of a slider", category = "appearance"))]
    #[setting(default = theme::SLIDER_RAIL, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub slider_rail: f64,

    /// The diameter of the thumb of a slider.
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Thumb of a slider", category = "appearance"))]
    #[setting(default = theme::SLIDER_THUMB, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub slider_thumb: f64,

    /// The space inside a line of a list across, and around the tile of a line.
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Space inside a line of a list", category = "appearance"))]
    #[setting(default = theme::ROW_PADDING, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub row_padding: f64,

    /// The width of a readout at the end of a line.
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Readout at the end of a line", category = "appearance"))]
    #[setting(default = theme::READOUT_WIDTH, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub readout_width: f64,

    /// The width of the swatch of a color.
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Swatch of a color", category = "appearance"))]
    #[setting(default = theme::SWATCH_WIDTH, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub swatch_width: f64,

    /// The space inside the swatch of a color.
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Space inside a swatch", category = "appearance"))]
    #[setting(default = theme::SWATCH_INSET, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub swatch_inset: f64,

    /// The width of the picker of a color.
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Width of the picker of a color", category = "appearance"))]
    #[setting(default = theme::PICKER_WIDTH, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub picker_width: f64,

    /// The height of the square of the picker of a color.
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Square of the picker", category = "appearance"))]
    #[setting(default = theme::PICKER_SQUARE, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub picker_square: f64,

    /// The height of the band of hues of the picker of a color.
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Band of hues of the picker", category = "appearance"))]
    #[setting(default = theme::PICKER_HUES, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub picker_hues: f64,

    /// The height of a bar of progress.
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Bar of progress", category = "appearance"))]
    #[setting(default = theme::PROGRESS_HEIGHT, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub progress_height: f64,

    /// The width of a bar of progress in an empty panel.
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Bar of progress of an empty panel", category = "appearance"))]
    #[setting(default = theme::PROGRESS_WIDTH, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub progress_width: f64,

    /// The width of the bar of a task in the status bar.
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Bar of a task", category = "appearance"))]
    #[setting(default = theme::STATUS_PROGRESS, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub status_progress: f64,

    /// The widest a sentence of an empty panel runs.
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Sentence of an empty panel", category = "appearance"))]
    #[setting(default = theme::EMPTY_WIDTH, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub empty_width: f64,

    /// The space above and under a line of a setting.
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Space around a line of a setting", category = "appearance"))]
    #[setting(default = theme::SETTING_PADDING, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub setting_padding: f64,

    /// The diameter of the mark of a value changed from its default.
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Mark of a value changed", category = "appearance"))]
    #[setting(default = theme::MODIFIED_MARK, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub modified_mark: f64,

    /// The space at each end of a chip.
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Space at the ends of a chip", category = "appearance"))]
    #[setting(default = theme::CHIP_PADDING, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub chip_padding: f64,

    /// The least share of the room of the title of a head that holds a note the title keeps.
    #[reflect(range(0.0..=1.0), unit = "ratio", editor(title = "Least share of a title before its note", category = "appearance"))]
    #[setting(default = theme::PANEL_TITLE_LEAST_SHARE, machine = none, origin = "reasoning: half, so that a title and its note are both seen in a narrow head (docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/010-editeur-architecture.md)",
              scope = user, sources = "user, session", writer = player)]
    pub panel_title_least_share: f64,

    /// The space inside the trough of a run of segments, around them and between two.
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Space inside a run of segments", category = "appearance"))]
    #[setting(default = theme::SEGMENT_INSET, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub segment_inset: f64,

    /// The widest the legend of a page runs before it wraps.
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Legend of a page", category = "appearance"))]
    #[setting(default = theme::LEGEND_WIDTH, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub legend_width: f64,

    /// The space inside a dialog.
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Space inside a dialog", category = "appearance"))]
    #[setting(default = theme::DIALOG_PADDING, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub dialog_padding: f64,

    /// The side of a tile of a grid.
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Tile of a grid", category = "appearance"))]
    #[setting(default = theme::TILE, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub tile: f64,

    /// The least side of a tile of a grid.
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Smallest tile", category = "appearance"))]
    #[setting(default = theme::TILE_LEAST, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub tile_least: f64,

    /// The greatest side of a tile of a grid.
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Largest tile", category = "appearance"))]
    #[setting(default = theme::TILE_MOST, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub tile_most: f64,

    /// The step a press on smaller or larger changes the side of a tile by.
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Step of a tile", category = "appearance"))]
    #[setting(default = theme::TILE_STEP, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub tile_step: f64,

    /// The width of the search in the title of a panel.
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Search of a panel", category = "appearance"))]
    #[setting(default = theme::PANEL_SEARCH, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub panel_search: f64,

    /// The least the search in the title of a panel shrinks to.
    #[reflect(range(0.0..=1_024.0), unit = "count(points)", editor(title = "Narrowest search of a panel", category = "appearance"))]
    #[setting(default = theme::PANEL_SEARCH_LEAST, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md)",
              scope = user, sources = "user, session", writer = player)]
    pub panel_search_least: f64,

    /// The least side of a pane of a tab split in panes: a handle between two panes never leaves
    /// either narrower.
    #[reflect(range(1.0..=4_096.0), unit = "count(points)", editor(title = "Least side of a pane", category = "appearance"))]
    #[setting(default = theme::PANE_LEAST, machine = none, origin = "reasoning: as narrow as the least column of the editor (editor.layout.column_least, 140 points), so that a pane is never narrower than a panel may be",
              scope = user, sources = "user, session", writer = player)]
    pub pane_least: f64,

    /// The share of its room the first column, and the first row, of a tab split in panes take
    /// when the split is made, before a handle moves them.
    #[reflect(range(0.0..=1.0), unit = "ratio", editor(title = "First share of a split in panes", category = "appearance"))]
    #[setting(default = theme::PANE_SPLIT, machine = none, origin = "reasoning: equal parts, so that no pane of a split just made is favoured over another",
              scope = user, sources = "user, session", writer = player,
              takes_effect = reload(resource("split_in_panes"), reason = "a split reads it when it is made; a split made keeps its shares"))]
    pub pane_split: f64,

    /// The places a curve of a count keeps its values in, over the whole life of its pane: when
    /// all are taken, they are joined two by two, each keeping the first, least, greatest and
    /// last of its values.
    #[reflect(range(2..=65_536), unit = "count(places)", editor(title = "Places of a curve", category = "appearance"))]
    #[setting(default = theme::CURVE_VALUES, machine = none, origin = "reasoning: a few thousand places, as many as the columns of a wide pane, in a memory of a few tens of kibibytes; past them, places are joined two by two, so that the whole life of the pane stays in that memory whatever the rate of the reads",
              scope = user, sources = "user, session", writer = player,
              takes_effect = reload(resource("curve_of_a_count"), reason = "a curve takes its places when it is made"))]
    pub curve_values: u32,

    /// The thickness of the line of a curve of a count.
    #[reflect(range(1.0..=64.0), unit = "count(points)", editor(title = "Line of a curve", category = "appearance"))]
    #[setting(default = theme::CURVE_LINE, machine = none, origin = "reasoning: the thickness of a rule of the chart (one pixel at one pixel a point, docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/032-etudes-trillion3d-interface-composants-partages.md §4.10)",
              scope = user, sources = "user, session", writer = player)]
    pub curve_line: f64,

    /// Whether an image shown larger than it is keeps its pixels square and sharp (on), or is
    /// smoothed between them (off). An image shown smaller is always averaged.
    #[reflect(editor(title = "Pixels of an enlarged image kept", category = "appearance"))]
    #[setting(default = theme::IMAGE_PIXELS_KEPT, machine = none, origin = "reasoning: a pane shows an image of the engine to be judged, and the viewers of images of the graphics tools show each pixel as a square when they enlarge it",
              scope = user, sources = "user, session", writer = player)]
    pub image_pixels_kept: bool,
}

/// The values of the text of the controls, the settings `controls.text.*` read: the size of each
/// style of the chart, the scale of the text, its spacing and weight, the bounds of its caches,
/// the families asked first for the ideographs and the monospaces. [`crate::text::Text`] is made
/// with them and takes them again when they change ([`crate::text::Text::apply`]); their defaults
/// are those the editor drew with.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(
    name = "controls.text_values",
    version = 1,
    default,
    editor(title = "Text of the controls", category = "appearance")
)]
#[settings(domain = "controls.text", group = none)]
pub struct TextValues {
    /// The size of the style mini, in points: readings over the view, the letters of the axes.
    #[reflect(range(4.0..=96.0), unit = "count(points)", editor(title = "Mini text size", category = "appearance"))]
    #[setting(default = text::SIZE_MINI, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md §2.6)",
              scope = user, sources = "user, session", writer = player)]
    pub size_mini: f32,

    /// The size of the style label, in points: the name of a field, the status bar, a line of help.
    #[reflect(range(4.0..=96.0), unit = "count(points)", editor(title = "Label text size", category = "appearance"))]
    #[setting(default = text::SIZE_LABEL, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md §2.6)",
              scope = user, sources = "user, session", writer = player)]
    pub size_label: f32,

    /// The size of the style section, in points: the title of a section, in capitals.
    #[reflect(range(4.0..=96.0), unit = "count(points)", editor(title = "Section text size", category = "appearance"))]
    #[setting(default = text::SIZE_SECTION, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md §2.6)",
              scope = user, sources = "user, session", writer = player)]
    pub size_section: f32,

    /// The size of the style row, in points: a row of a list, the value of a field.
    #[reflect(range(4.0..=96.0), unit = "count(points)", editor(title = "Row text size", category = "appearance"))]
    #[setting(default = text::SIZE_ROW, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md §2.6)",
              scope = user, sources = "user, session", writer = player)]
    pub size_row: f32,

    /// The size of the style button, in points: a button.
    #[reflect(range(4.0..=96.0), unit = "count(points)", editor(title = "Button text size", category = "appearance"))]
    #[setting(default = text::SIZE_BUTTON, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md §2.6)",
              scope = user, sources = "user, session", writer = player)]
    pub size_button: f32,

    /// The size of the style body, in points: the body.
    #[reflect(range(4.0..=96.0), unit = "count(points)", editor(title = "Body text size", category = "appearance"))]
    #[setting(default = text::SIZE_BODY, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md §2.6)",
              scope = user, sources = "user, session", writer = player)]
    pub size_body: f32,

    /// The size of the style title, in points: the title of a panel.
    #[reflect(range(4.0..=96.0), unit = "count(points)", editor(title = "Title text size", category = "appearance"))]
    #[setting(default = text::SIZE_TITLE, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md §2.6)",
              scope = user, sources = "user, session", writer = player)]
    pub size_title: f32,

    /// The size of the style value, in points: the value of a field, in the monospace.
    #[reflect(range(4.0..=96.0), unit = "count(points)", editor(title = "Value text size", category = "appearance"))]
    #[setting(default = text::SIZE_VALUE, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md §2.6)",
              scope = user, sources = "user, session", writer = player)]
    pub size_value: f32,

    /// The size of the style readout, in points: a readout of the view or of a corner, a
    /// hexadecimal color, in the monospace.
    #[reflect(range(4.0..=96.0), unit = "count(points)", editor(title = "Readout text size", category = "appearance"))]
    #[setting(default = text::SIZE_READOUT, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md §2.6)",
              scope = user, sources = "user, session", writer = player)]
    pub size_readout: f32,

    /// The size of the style figures, in points: a count that changes: in the status bar, a
    /// progress, a table, the value of a property.
    #[reflect(range(4.0..=96.0), unit = "count(points)", editor(title = "Figures text size", category = "appearance"))]
    #[setting(default = text::SIZE_FIGURES, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md §2.6)",
              scope = user, sources = "user, session", writer = player)]
    pub size_figures: f32,

    /// The size of the style group, in points: the label of a group of panels, in capitals spaced
    /// wide.
    #[reflect(range(4.0..=96.0), unit = "count(points)", editor(title = "Group text size", category = "appearance"))]
    #[setting(default = text::SIZE_GROUP, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md §2.6)",
              scope = user, sources = "user, session", writer = player)]
    pub size_group: f32,

    /// The size of the style caption, in points: the sentence under the title of a line.
    #[reflect(range(4.0..=96.0), unit = "count(points)", editor(title = "Caption text size", category = "appearance"))]
    #[setting(default = text::SIZE_CAPTION, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md §2.6)",
              scope = user, sources = "user, session", writer = player)]
    pub size_caption: f32,

    /// The size of the style shortcut, in points: the keys on the button of a shortcut, in the
    /// monospace.
    #[reflect(range(4.0..=96.0), unit = "count(points)", editor(title = "Shortcut text size", category = "appearance"))]
    #[setting(default = text::SIZE_SHORTCUT, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md §2.6)",
              scope = user, sources = "user, session", writer = player)]
    pub size_shortcut: f32,

    /// The size of the style gauge, in points: the readout of the engine in the header, which
    /// changes at every image.
    #[reflect(range(4.0..=96.0), unit = "count(points)", editor(title = "Gauge text size", category = "appearance"))]
    #[setting(default = text::SIZE_GAUGE, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md §2.6)",
              scope = user, sources = "user, session", writer = player)]
    pub size_gauge: f32,

    /// The size of the style page title, in points: the title of a page of a window.
    #[reflect(range(4.0..=96.0), unit = "count(points)", editor(title = "Page title text size", category = "appearance"))]
    #[setting(default = text::SIZE_PAGE_TITLE, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md §2.6)",
              scope = user, sources = "user, session", writer = player)]
    pub size_page_title: f32,

    /// The size of the style strong, in points: the button that makes a project.
    #[reflect(range(4.0..=96.0), unit = "count(points)", editor(title = "Strong text size", category = "appearance"))]
    #[setting(default = text::SIZE_STRONG, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md §2.6)",
              scope = user, sources = "user, session", writer = player)]
    pub size_strong: f32,

    /// The size of the style strong label, in points: the title of the column a list is ordered by.
    #[reflect(range(4.0..=96.0), unit = "count(points)", editor(title = "Strong label text size", category = "appearance"))]
    #[setting(default = text::SIZE_LABEL_STRONG, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md §2.6)",
              scope = user, sources = "user, session", writer = player)]
    pub size_label_strong: f32,

    /// The scale of the text; the sizes of the controls do not follow it.
    #[reflect(range(text::TEXT_SCALE_MIN..=text::TEXT_SCALE_MAX), unit = "ratio", editor(title = "Scale of the text", category = "appearance"))]
    #[setting(default = text::DEFAULT_TEXT_SCALE, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md §2.6)",
              scope = user, sources = "user, session", writer = player)]
    pub scale: f32,

    /// The step the scale of the text moves by.
    #[reflect(range(text::TEXT_SCALE_STEP_LEAST..=text::TEXT_SCALE_STEP_MOST), unit = "ratio", editor(title = "Step of the scale of the text", category = "appearance"))]
    #[setting(default = text::TEXT_SCALE_STEP, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md §2.6)",
              scope = user, sources = "user, session", writer = player)]
    pub scale_step: f32,

    /// The space between two letters in capitals spaced wide (a title of a section, the label of a
    /// group), as a share of the size of the text.
    #[reflect(range(0.0..=0.5), unit = "ratio", editor(title = "Wide spacing of capitals", category = "appearance"))]
    #[setting(default = text::TRACKING_WIDE, machine = none, origin = "trillion3d: the chart of the web editor, kept to the value (docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/030-etudes-trillion3d-interface-charte-visuelle.md §2.6)",
              scope = user, sources = "user, session", writer = player)]
    pub wide_tracking: f32,

    /// The gamma that thickens a text lighter than what is under it. Mixed by its coverage alone, a
    /// light text on a dark ground reads thinner than the same text dark on light; the coverage of
    /// its edges is raised by this power (1 leaves it as it is).
    #[reflect(range(1.0..=4.0), unit = "none", editor(title = "Weight of a light text", category = "appearance"))]
    #[setting(default = text::LIGHT_TEXT_GAMMA, machine = none, origin = "reasoning: the thickness of a light text on a dark ground matched to the web editor's, by eye on its screenshots",
              scope = user, sources = "user, session", writer = player)]
    pub light_gamma: f32,

    /// The positions within a pixel a glyph is rasterized at, across: four steps of a quarter of a
    /// pixel keep the spacing laid out to a quarter of a pixel.
    #[reflect(range(1..=16), unit = "count(positions)", editor(title = "Positions within a pixel", category = "appearance"))]
    #[setting(default = text::SUBPIXEL_STEPS, machine = none, origin = "reasoning: a quarter of a pixel, where the eye no longer sees the spacing move",
              scope = user, sources = "user, session", writer = player)]
    pub subpixel_steps: u32,

    /// The lines laid out the cache holds, every style counted apart.
    #[reflect(range(16..=1_048_576), unit = "count(lines)", editor(title = "Lines kept", category = "text_memory"))]
    #[setting(default = text::CACHE_LAYOUTS, machine = none, origin = "reasoning: a bound of the caches of the text, as the editor drew with it; read again when a measure of the memory of the text asks",
              scope = global, sources = "user, session", writer = player)]
    pub cache_layouts: u32,

    /// The characters of the direct styles kept (every style counted apart).
    #[reflect(range(16..=1_048_576), unit = "count(characters)", editor(title = "Characters kept", category = "text_memory"))]
    #[setting(default = text::CACHE_DIRECT, machine = none, origin = "reasoning: a bound of the caches of the text, as the editor drew with it; read again when a measure of the memory of the text asks",
              scope = global, sources = "user, session", writer = player)]
    pub cache_direct: u32,

    /// The hinting instances kept: a font at a size and a weight each.
    #[reflect(range(1..=65_536), unit = "count(instances)", editor(title = "Hinting instances kept", category = "text_memory"))]
    #[setting(default = text::CACHE_HINTERS, machine = none, origin = "reasoning: a bound of the caches of the text, as the editor drew with it; read again when a measure of the memory of the text asks",
              scope = global, sources = "user, session", writer = player)]
    pub cache_hinters: u32,

    /// The glyphs each of the two generations of the cache holds (each font, size and quarter of a
    /// pixel apart).
    #[reflect(range(16..=1_048_576), unit = "count(glyphs)", editor(title = "Glyphs kept", category = "text_memory"))]
    #[setting(default = text::CACHE_GLYPHS, machine = none, origin = "reasoning: a bound of the caches of the text, as the editor drew with it; read again when a measure of the memory of the text asks",
              scope = global, sources = "user, session", writer = player)]
    pub cache_glyphs: u32,

    /// The bytes of coverage each of the two generations of the cache of glyphs holds (4 MiB, 8 for
    /// the two).
    #[reflect(range(65_536..=1_073_741_824), unit = "bytes", editor(title = "Coverage kept", category = "text_memory"))]
    #[setting(default = text::CACHE_COVERAGE_BYTES, machine = none, origin = "reasoning: a bound of the caches of the text, as the editor drew with it; read again when a measure of the memory of the text asks",
              scope = global, sources = "user, session", writer = player)]
    pub cache_coverage_bytes: u32,

    /// How many times its first bounds a generation of glyphs grows to at most, when what a screen
    /// draws does not fit one (an interface in ideographs at a large scale of the text on a dense
    /// screen).
    #[reflect(range(1..=64), unit = "ratio", editor(title = "Growth of the cache of glyphs", category = "text_memory"))]
    #[setting(default = text::CACHE_GLYPHS_GROWTH, machine = none, origin = "reasoning: a bound of the caches of the text, as the editor drew with it; read again when a measure of the memory of the text asks",
              scope = global, sources = "user, session", writer = player)]
    pub cache_growth: u32,

    /// A generation where more than one glyph in this many was forgotten just before it began does
    /// not hold what is drawn: the cache grows. Scrolling through new text forgets nothing it draws
    /// again; drawing more than a generation holds, again and again, forgets what it draws next.
    #[reflect(range(1..=1_024), unit = "ratio", editor(title = "Glyphs forgotten before the cache grows", category = "text_memory"))]
    #[setting(default = text::REGRETS_SHARE, machine = none, origin = "reasoning: a bound of the caches of the text, as the editor drew with it; read again when a measure of the memory of the text asks",
              scope = global, sources = "user, session", writer = player)]
    pub cache_regrets_share: u32,

    /// The icons each of the two generations of a cache of icons holds (each icon and side in
    /// pixels apart): some hundred icons of the window at four or five sizes.
    #[reflect(range(16..=1_048_576), unit = "count(icons)", editor(title = "Icons kept", category = "text_memory"))]
    #[setting(default = crate::icons::CACHE_ICONS, machine = none, origin = "reasoning: a bound of the caches of the text, as the editor drew with it; read again when a measure of the memory of the text asks",
              scope = global, sources = "user, session", writer = player)]
    pub cache_icons: u32,

    /// The bytes of coverage each of the two generations of a cache of icons holds.
    #[reflect(range(65_536..=1_073_741_824), unit = "bytes", editor(title = "Coverage of the icons kept", category = "text_memory"))]
    #[setting(default = crate::icons::CACHE_ICON_BYTES, machine = none, origin = "reasoning: a bound of the caches of the text, as the editor drew with it; read again when a measure of the memory of the text asks",
              scope = global, sources = "user, session", writer = player)]
    pub cache_icon_bytes: u32,

    /// The families asked first, in this order, for the ideographs and the kana, before the
    /// fallbacks of the system; one a system lacks is passed. The first fallback a system gives can
    /// be a heavier face that calls itself regular: these hold a regular face and a bold one apart.
    #[reflect(length(0..=text::HAN_FALLBACKS_MOST), editor(title = "Families for the ideographs", category = "appearance"))]
    #[setting(default = SettingList::of(&text::HAN_FALLBACKS.map(String::from)), machine = none,
              origin = "reasoning: the families of the four systems that hold a regular face and a bold one apart",
              scope = user, sources = "user, session", writer = player)]
    pub han_fallbacks: SettingList<String>,

    /// The family of the monospace the values, the readouts and the shortcuts are written in;
    /// empty, the monospace of the system, asked of the fonts of the system (no path of a font is
    /// written, docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/011-editeur-surface-de-commande.md §9).
    #[reflect(editor(title = "Monospace family", category = "appearance"))]
    #[setting(default = String::new(), machine = none,
              origin = "reasoning: the monospace of the interface of the system, as the editor drew with it",
              scope = user, sources = "user, session", writer = player)]
    pub mono_family: String,

    /// The monospace families tried, in this order, where the fonts of the system name none for
    /// the monospace of their interface; one a system lacks is passed. Names of families, never
    /// paths.
    #[reflect(length(0..=text::MONO_FALLBACKS_MOST), editor(title = "Monospace families tried", category = "appearance"))]
    #[setting(default = SettingList::of(&text::MONO_FALLBACKS.map(String::from)), machine = none,
              origin = "reasoning: the monospace families of the interfaces of the four systems, the system's own first",
              scope = user, sources = "user, session", writer = player)]
    pub mono_fallbacks: SettingList<String>,
}

impl TextValues {
    /// The families asked first for the ideographs, in their order.
    pub fn han_families(&self) -> Vec<&str> {
        self.han_fallbacks.texts()
    }

    /// The monospace families tried where the system names none, in their order.
    pub fn mono_families(&self) -> Vec<&str> {
        self.mono_fallbacks.texts()
    }
}

#[cfg(test)]
#[path = "settings_tests.rs"]
mod tests;
