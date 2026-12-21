//! The look of the controls, in one place: the colours and the measures of the chart of the
//! interface (dark theme), each the default of its setting `controls.look.*` ([`LookValues`],
//! docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/011-editeur-surface-de-commande.md §9), so that a person changes it and the chart stays the default. The
//! window is a mid-grey frame on which darker rounded panels rest. Grey and one blue: colour shows
//! only for the accent (what is chosen, what is lit), the states, and the axes.
//!
//! A colour is written `0xRRGGBB`, as the chart writes it; measures are in points, and [`px`] gives
//! them in pixels at a density; a share is out of 255.
//!
//! [`LookValues`]: crate::settings::LookValues

/// Setting default (controls.look.chassis): the frame of the window, the gutter between the panels,
/// the ground of a floating window.
pub const CHASSIS: u32 = 0x2b_2d_30;

/// Setting default (controls.look.panel): the surface of a panel, which the controls sit on.
pub const PANEL: u32 = 0x19_1a_1c;

/// Setting default (controls.look.surface): a control on a panel: a button, a field, a bar, a menu,
/// a bubble.
pub const SURFACE: u32 = 0x20_21_24;

/// Setting default (controls.look.elevated): a button under the pointer or held, a tool that is on.
pub const ELEVATED: u32 = 0x3c_3f_44;

/// Setting default (controls.look.border): edges and rules.
pub const BORDER: u32 = 0x34_36_3a;

/// Setting default (controls.look.text): text.
pub const TEXT: u32 = 0xdf_e1_e5;

/// Setting default (controls.look.muted): text that names or helps (a label, the status bar), a
/// glyph at rest.
pub const MUTED: u32 = 0x91_95_9b;

/// Setting default (controls.look.accent): the accent: what is chosen, a lit control.
pub const ACCENT: u32 = 0x34_6e_f2;

/// Setting default (controls.look.accent_content): text and glyphs on the accent, and the letters
/// of the axes of the view.
pub const ACCENT_CONTENT: u32 = 0xff_ff_ff;

/// Setting default (controls.look.accent_hover): the accent under the pointer, as the chart gives
/// it.
pub const ACCENT_HOVER: u32 = 0x2a_58_c2;

/// Setting default (controls.look.accent_soft): a selection of text, the row chosen in a list: the
/// accent at 55 % over a panel, never a second opaque blue.
pub const ACCENT_SOFT: u32 = 0x28_48_92;

/// Setting default (controls.look.danger): a refusal, an alert (`--color-error`).
pub const DANGER: u32 = 0xff_71_5b;

/// Setting default (controls.look.danger_content): what is written on the danger's color (`--color-
/// error-content`).
pub const DANGER_CONTENT: u32 = 0x2a_0d_08;

/// Setting default (controls.look.warning): a warning: a document not saved (`--color-warning`).
pub const WARNING: u32 = 0xe0_a3_50;

/// Setting default (controls.look.axis_x): the axis x, where a field or a letter names it.
pub const AXIS_X: u32 = 0xe0_31_31;

/// Setting default (controls.look.axis_y): the axis y, where a field or a letter names it.
pub const AXIS_Y: u32 = 0x2b_8a_3e;

/// Setting default (controls.look.axis_z): the axis z, where a field or a letter names it.
pub const AXIS_Z: u32 = 0x19_71_c2;

/// Setting default (controls.look.project_hover): the button that makes a project (in the accent)
/// under the pointer.
pub const PROJECT_HOVER: u32 = 0x2e_63_dc;

/// Setting default (controls.look.create): the one button that creates (the « + » of the rail).
pub const CREATE: u32 = 0x12_b6_00;

/// Setting default (controls.look.create_hover): the button that creates, under the pointer or
/// held.
pub const CREATE_HOVER: u32 = 0x0e_92_00;

/// Setting default (controls.look.create_content): the glyph and the words on the button that
/// creates.
pub const CREATE_CONTENT: u32 = 0x12_18_0f;

/// Setting default (controls.look.field_edge_ink): the ink of the edge of a field at rest, laid
/// over the surface at its share.
pub const FIELD_EDGE_INK: u32 = 0xe1_e1_e6;

/// Setting default (controls.look.floating_shadow): the color of the shadow of what floats (a menu,
/// a list, a bubble).
pub const FLOATING_SHADOW: u32 = 0x00_00_00;

/// Setting default (controls.look.furniture_shadow): the color of the shadow of a bar of tools.
pub const FURNITURE_SHADOW: u32 = 0x00_00_00;

/// Setting default (controls.look.disabled_opacity): the opacity of a control that cannot be
/// played, out of 255 (40 %).
pub const DISABLED_OPACITY: u8 = 102;

/// Setting default (controls.look.floating_shadow_opacity): how dark the shadow of what floats
/// gets, out of 255 (55 %, as the web editor draws it).
pub const FLOATING_SHADOW_OPACITY: u8 = 140;

/// Setting default (controls.look.furniture_shadow_opacity): how dark the shadow of a bar of tools
/// gets, out of 255 (25 %, the chart's `0 1px 2px`).
pub const FURNITURE_SHADOW_OPACITY: u8 = 64;

/// Setting default (controls.look.field_edge_share): the share of its ink the edge of a field at
/// rest lays over the surface, out of 255 (20 %).
pub const FIELD_EDGE_SHARE: u8 = 51;

/// Setting default (controls.look.ghost_hover): how much of the raised surface a flat button of the
/// title bar takes under the pointer, out of 255 (60 %, §4.1).
pub const GHOST_HOVER: u8 = 153;

/// Setting default (controls.look.tile_share): the tile under the icon of a row of the palette: the
/// tint at this share over the panel, out of 255 (15 %).
pub const TILE_SHARE: u8 = 38;

/// Setting default (controls.look.scroll_ink_share): the ink of the thumb of a bar of scrolling:
/// the text at this share, out of 255 (35 %).
pub const SCROLL_INK_SHARE: u8 = 89;

/// Setting default (controls.look.rail_slot_share): the ground of the place where the icon of a
/// rail carried would land: the accent at this share, out of 255 (14 %).
pub const RAIL_SLOT_SHARE: u8 = 36;

/// Setting default (controls.look.rail_empty_share): an empty place a rail offers while an icon is
/// carried: its ground the text at this share, out of 255 (about 5 %), fainter than the place aimed
/// at.
pub const RAIL_EMPTY_SHARE: u8 = 12;

/// Setting default (controls.look.zone_veil_share): the zone of the window where the panel of the
/// icon carried would open: its veil the accent at this share, out of 255 (about 10 %).
pub const ZONE_VEIL_SHARE: u8 = 26;

/// Setting default (controls.look.rail_ghost_share): the ghost of the icon carried, holding its
/// place on its rail: its glyph at this share over the ground of the rail, out of 255 (about 35 %).
pub const RAIL_GHOST_SHARE: u8 = 90;

/// Setting default (controls.look.caption_share): the words that explain a line of a window: the
/// text at this share over the ground, out of 255 (70 %).
pub const CAPTION_SHARE: u8 = 179;

/// Setting default (controls.look.round_edge_share): the edge of a round of a list of answers at
/// rest: the text at this share over the ground, out of 255 (a fifth).
pub const ROUND_EDGE_SHARE: u8 = 51;

/// Setting default (controls.look.picture_glyph_share): the glyph in the frame of a picture that
/// has none: the muted ink at this share, out of 255 (30 %).
pub const PICTURE_GLYPH_SHARE: u8 = 77;

/// Setting default (controls.look.quiet_hover_share): a quiet button (the shortcut of a setting)
/// under the pointer: black at this share over the panel's ground, out of 255 (7 %).
pub const QUIET_HOVER_SHARE: u8 = 18;

/// Setting default (controls.look.empty_glyph_opacity): the opacity of the glyph of an empty panel,
/// out of 255 (40 %).
pub const EMPTY_GLYPH_OPACITY: u8 = 102;

/// Setting default (controls.look.axis_mark_dot_opacity): the opacity of the dot of a negative axis
/// of the mark of the axes, out of 255.
pub const AXIS_MARK_DOT_OPACITY: u8 = 128;

/// Setting default (controls.look.tooltip_delay_ms): the milliseconds the pointer rests on a
/// control before its bubble of help shows: a second, as the chart says (§4.14) and the maintainer
/// chose (DEC-287).
pub const TOOLTIP_DELAY: u64 = 1_000;

/// Setting default (controls.look.scroll_linger_ms): the milliseconds a bar of scrolling that shows
/// only while scrolling stays after the last scroll (the chart does not say it).
pub const SCROLL_LINGER: u64 = 1_000;

/// Setting default (controls.look.double_click_ms): the milliseconds within which a second press
/// makes a double click: half a second, the system's default where the computer says nothing (the
/// host reads its setting).
pub const DOUBLE_CLICK: u64 = 500;

/// Setting default (controls.look.submenu_delay_ms): the milliseconds the pointer rests on a line
/// of a list before its submenu opens, as the web editor waits: short enough to feel at once, long
/// enough that a sweep down the list opens nothing on its way.
pub const SUBMENU_DELAY: u64 = 100;

/// Setting default (controls.look.menu_grace_ms): the milliseconds a menu of a button stays once
/// the pointer has left the button and the menu, as the web editor waits: the pointer crosses from
/// the button to the menu in a few milliseconds; a menu left behind closes almost at once.
pub const MENU_GRACE: u64 = 50;

/// Setting default (controls.look.track_pages): a press on the track of a bar beside its thumb
/// moves the view a page, as a computer left at its own default does (the host reads the setting of
/// the computer).
pub const TRACK_PAGES: bool = true;

/// Setting default (controls.look.fast_steps): the steps a page key moves the box of a slider, and
/// Shift an arrow (the web editor's `FAST_MULTIPLIER`).
pub const FAST_STEPS: f64 = 10.0;

/// Setting default (controls.look.slider_keyboard_steps): the steps a key moves a slider without a
/// step across its whole length.
pub const SLIDER_KEYBOARD_STEPS: f64 = 100.0;

/// Setting default (controls.look.slider_most_steps): the most steps a bounded number of a form
/// shows a slider for; beyond, it is typed only.
pub const SLIDER_MOST_STEPS: f64 = 1_000.0;

/// Setting default (controls.look.drag_slack): how far the pointer moves, in points, before a press
/// on a number or on the box of a slider becomes a drag (the web editor's `SCRUB_SLACK`).
pub const DRAG_SLACK: f64 = 4.0;

/// Setting default (controls.look.field_tools): the tools a chooser keeps room for: take from the
/// browser, show in it, open it.
pub const FIELD_TOOLS: i64 = 3;

/// Setting default (controls.look.line_actions): the buttons the end of a line of property keeps
/// room for: the padlock and the reset.
pub const LINE_ACTIONS: i64 = 2;

/// Setting default (controls.look.label_share): the share of the width of a line of property its
/// name takes.
pub const LABEL_SHARE: f64 = 0.3;

/// Setting default (controls.look.setting_share): the share of a line of a setting its name takes,
/// in thousandths (40 %).
pub const SETTING_SHARE: i64 = 400;

/// Setting default (controls.look.menu_rule_share): the share of the width of a list its rule
/// between two groups of lines takes, centred, in thousandths: as the web editor's (`w-4/5`).
pub const MENU_RULE_SHARE: i64 = 800;

/// Setting default (controls.look.round_dot_share): the radius of the dot of a round of a list of
/// answers, as a share of its side.
pub const ROUND_DOT_SHARE: f32 = 0.25;

/// Setting default (controls.look.control): the height of a control, of a row of a list, of a line
/// of a property, of a button of a bar.
pub const CONTROL: f64 = 28.0;

/// Setting default (controls.look.control_inline): a button in a row of a list (the eye).
pub const CONTROL_INLINE: f64 = 20.0;

/// Setting default (controls.look.gutter): the gutter of the frame between two panels.
pub const GUTTER: f64 = 6.0;

/// Setting default (controls.look.title_bar): the bar at the top of the window.
pub const TITLE_BAR: f64 = 40.0;

/// Setting default (controls.look.panel_head): the head of a panel, its title, its tools and the
/// button that closes it (`--sc-header`).
pub const PANEL_HEAD: f64 = 40.0;

/// Setting default (controls.look.window_title_room): the room the title of a window other than the
/// main one keeps clear at each end of its bar: the three buttons of the window and the air after
/// them, so that the title, centred on the width, never runs under them.
pub const WINDOW_TITLE_ROOM: f64 = 84.0;

/// Setting default (controls.look.gap): the space between two controls.
pub const GAP: f64 = 8.0;

/// Setting default (controls.look.window_grip): the band along the edges of a window with no frame
/// of the system that resizes it (`docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md` §17.1 gives no figure, « une marge
/// réglable »: the space between two controls until one is chosen).
pub const WINDOW_GRIP: f64 = GAP;

/// Setting default (controls.look.button_padding): the space between the edge of a button and its
/// text.
pub const BUTTON_PADDING: f64 = 12.0;

/// Setting default (controls.look.radius_small): the rounded corners of a field or a row.
pub const RADIUS_SMALL: f64 = 4.0;

/// Setting default (controls.look.radius_middle): the rounded corners of a button or a block.
pub const RADIUS_MIDDLE: f64 = 6.0;

/// Setting default (controls.look.radius_large): the rounded corners of a panel and of the surface
/// of a menu.
pub const RADIUS_LARGE: f64 = 10.0;

/// Setting default (controls.look.floating_shadow_drop): how far the shadow of what floats drops,
/// as the web editor draws it.
pub const FLOATING_SHADOW_DROP: f64 = 8.0;

/// Setting default (controls.look.floating_shadow_blur): how wide the shadow of what floats blurs,
/// as the web editor draws it.
pub const FLOATING_SHADOW_BLUR: f64 = 24.0;

/// Setting default (controls.look.furniture_shadow_blur): how wide the shadow of a bar of tools
/// blurs (the chart's `0 1px 2px`).
pub const FURNITURE_SHADOW_BLUR: f64 = 2.0;

/// Setting default (controls.look.furniture_shadow_drop): how far the shadow of a bar of tools
/// drops (the chart's `0 1px 2px`).
pub const FURNITURE_SHADOW_DROP: f64 = 1.0;

/// Setting default (controls.look.rail_button): the side of a button of a rail of panels.
pub const RAIL_BUTTON: f64 = 36.0;

/// Setting default (controls.look.rail_icon): the side of the glyph of a button of a rail of
/// panels.
pub const RAIL_ICON: f64 = 22.0;

/// Setting default (controls.look.rail_slot_dash): where the icon of a rail carried would land: its
/// dashes and their gaps.
pub const RAIL_SLOT_DASH: f64 = 3.0;

/// Setting default (controls.look.sash_step): how far a press of an arrow moves a handle between
/// two zones.
pub const SASH_STEP: f64 = 16.0;

/// Setting default (controls.look.scroll_thumb_width): the width of the thumb of a bar of
/// scrolling, laid over the content.
pub const SCROLL_THUMB_WIDTH: f64 = 7.0;

/// Setting default (controls.look.scroll_thumb_held_width): the width of the thumb of a bar of
/// scrolling under the pointer or held.
pub const SCROLL_THUMB_HELD_WIDTH: f64 = 11.0;

/// Setting default (controls.look.scroll_thumb_least): the least length of the thumb of a bar of
/// scrolling.
pub const SCROLL_THUMB_LEAST: f64 = 24.0;

/// Setting default (controls.look.scroll_inset): the space between the thumb of a bar of scrolling
/// and the edge of the view.
pub const SCROLL_INSET: f64 = 2.0;

/// Setting default (controls.look.scroll_room): the room a list that scrolls keeps at its end, for
/// the bar drawn over it.
pub const SCROLL_ROOM: f64 = 8.0;

/// Setting default (controls.look.tab_close): the side of the button that closes a tab of a
/// document.
pub const TAB_CLOSE: f64 = 16.0;

/// Setting default (controls.look.tab_close_room): the room after the button that closes a tab,
/// before the padding of the tab.
pub const TAB_CLOSE_ROOM: f64 = 4.0;

/// Setting default (controls.look.tab_margin_down): the space around a tab of a document, down.
pub const TAB_MARGIN_DOWN: f64 = 6.0;

/// Setting default (controls.look.tab_margin_across): the space around a tab of a document, across.
pub const TAB_MARGIN_ACROSS: f64 = 2.0;

/// Setting default (controls.look.tab_padding): the space inside a tab of a document, across.
pub const TAB_PADDING: f64 = 4.0;

/// Setting default (controls.look.indent): one step of the indent of a tree.
pub const INDENT: f64 = 12.0;

/// Setting default (controls.look.icon_small): the side of a glyph in a menu or a row.
pub const ICON_SMALL: f64 = 14.0;

/// Setting default (controls.look.icon_bar): the side of a glyph on a button of a bar of tools.
pub const ICON_BAR: f64 = 16.0;

/// Setting default (controls.look.icon_tiny): the side of a small glyph: on a tile, in a field.
pub const ICON_TINY: f64 = 12.0;

/// Setting default (controls.look.icon_empty): the side of the glyph of an empty panel.
pub const ICON_EMPTY: f64 = 32.0;

/// Setting default (controls.look.tooltip_offset): the space between a bubble of help and its
/// control.
pub const TOOLTIP_OFFSET: f64 = 8.0;

/// Setting default (controls.look.tooltip_padding_across): the space inside a bubble of help,
/// across.
pub const TOOLTIP_PADDING_ACROSS: f64 = 8.0;

/// Setting default (controls.look.tooltip_padding_down): the space inside a bubble of help, down.
pub const TOOLTIP_PADDING_DOWN: f64 = 4.0;

/// Setting default (controls.look.tooltip_most): the widest a bubble of help grows, its padding and
/// its edges in.
pub const TOOLTIP_MOST: f64 = 291.0;

/// Setting default (controls.look.menu_least): the least width of a menu.
pub const MENU_LEAST: f64 = 176.0;

/// Setting default (controls.look.menu_most): the most height of a menu or a list: beyond, it
/// scrolls.
pub const MENU_MOST: f64 = 512.0;

/// Setting default (controls.look.menu_shortcut_gap): the space between the words of a line of a
/// menu and its shortcut: the space between the parts of the line (8) and the room before the
/// shortcut (12).
pub const MENU_SHORTCUT_GAP: f64 = 20.0;

/// Setting default (controls.look.menu_padding): the space inside a menu, around its rows; inside a
/// bar of tools.
pub const MENU_PADDING: f64 = 4.0;

/// Setting default (controls.look.menu_gap): the space between two lines of a menu.
pub const MENU_GAP: f64 = 2.0;

/// Setting default (controls.look.labelled_tool_end): a button of a glyph with its words: the room
/// at each end.
pub const LABELLED_TOOL_END: f64 = 6.0;

/// Setting default (controls.look.labelled_tool_gap): a button of a glyph with its words: the room
/// between the glyph and the words.
pub const LABELLED_TOOL_GAP: f64 = 6.0;

/// Setting default (controls.look.bar_list_end): a list of a bar of tools (`px-1`): the room at
/// each end.
pub const BAR_LIST_END: f64 = 4.0;

/// Setting default (controls.look.bar_list_gap): a list of a bar of tools (`gap-0.5`): the room
/// between its glyph, its value and its chevron.
pub const BAR_LIST_GAP: f64 = 2.0;

/// Setting default (controls.look.list_chevron_gap): the closed box of a list (`select select-sm`):
/// the space between the end of its words and its chevron, the words cut 28 from its end edge
/// (`padding-inline-end: 1.75rem`) where the chevron, 12 wide, stands 12 from it (`end-3`).
pub const LIST_CHEVRON_GAP: f64 = 4.0;

/// Setting default (controls.look.axis_mark_arm): the length of an arm of the mark of the axes at
/// the bottom right of the view, as the web editor draws it (measured on its image).
pub const AXIS_MARK_ARM: f64 = 21.0;

/// Setting default (controls.look.axis_mark_disc): the radius of the disc of a positive axis of the
/// mark of the axes, its letter in it.
pub const AXIS_MARK_DISC: f64 = 7.0;

/// Setting default (controls.look.axis_mark_dot): the radius of the dot of a negative axis of the
/// mark of the axes.
pub const AXIS_MARK_DOT: f64 = 3.25;

/// Setting default (controls.look.axis_mark_line): the thickness of an arm of the mark of the axes.
pub const AXIS_MARK_LINE: f64 = 2.5;

/// Setting default (controls.look.axis_mark_from_right): where the middle of the mark of the axes
/// is from the right of the view.
pub const AXIS_MARK_FROM_RIGHT: f64 = 38.0;

/// Setting default (controls.look.axis_mark_from_bottom): where the middle of the mark of the axes
/// is from the bottom of the view.
pub const AXIS_MARK_FROM_BOTTOM: f64 = 53.0;

/// Setting default (controls.look.camera_readout_from_right): where the readout of the camera under
/// the mark of the axes ends from the right of the view.
pub const CAMERA_READOUT_FROM_RIGHT: f64 = 7.0;

/// Setting default (controls.look.camera_readout_from_bottom): where the middle of the line of the
/// readout of the camera is from the bottom of the view.
pub const CAMERA_READOUT_FROM_BOTTOM: f64 = 13.5;

/// Setting default (controls.look.category_width): the lists to choose from in the bars: the least
/// width of a list of a line.
pub const CATEGORY_WIDTH: f64 = 100.0;

/// Setting default (controls.look.about_mark): the side of the mark of the program in « About ».
pub const ABOUT_MARK: f64 = 72.0;

/// Setting default (controls.look.nav_width): the width of the list of the categories of a window
/// (its pages, the kinds of a new document).
pub const NAV_WIDTH: f64 = 224.0;

/// Setting default (controls.look.nav_padding): the space inside the list of the categories of a
/// window.
pub const NAV_PADDING: f64 = 8.0;

/// Setting default (controls.look.nav_line_inset): the space a line of the pages of the settings
/// keeps before its words (those of a new document keep the space of a field).
pub const NAV_LINE_INSET: f64 = 12.0;

/// Setting default (controls.look.preview_glyph): the glyph of the kind of a template on its
/// picture.
pub const PREVIEW_GLYPH: f64 = 48.0;

/// Setting default (controls.look.toggle_width): the width of a switch.
pub const TOGGLE_WIDTH: f64 = 26.0;

/// Setting default (controls.look.tick): the side of a box to check, and the height of a switch.
pub const TICK: f64 = 16.0;

/// Setting default (controls.look.tick_mark): the side of the mark of a box to check: the box of
/// the web editor keeps a quarter of its side around its mark (`p-1` in a box of 16).
pub const TICK_MARK: f64 = 8.0;

/// Setting default (controls.look.flyout): the size of a flyout of the status bar: its width, and
/// the tallest it, or a list of models, grows before it scrolls.
pub const FLYOUT: f64 = 320.0;

/// Setting default (controls.look.edge): the width of every edge and every rule: one point, as the
/// web editor's (two pixels on a screen of two pixels to the point).
pub const EDGE: f64 = 1.0;

/// Setting default (controls.look.parting_space): the rule parting two groups of a row (the bar of
/// the view, the figures of the readout of the header): the space on each side of it, as the web
/// editor's (`mx-1`).
pub const PARTING_SPACE: f64 = 4.0;

/// Setting default (controls.look.parting_length): the rule parting two groups of a row: its length
/// across the row, as the web editor's (`h-4`).
pub const PARTING_LENGTH: f64 = 16.0;

/// Setting default (controls.look.label_max): the widest the name of a line of property takes.
pub const LABEL_MAX: f64 = 200.0;

/// Setting default (controls.look.field_glyph): the box of the glyph of what a chooser holds, a
/// column of a line of property after the web editor's (a control square).
pub const FIELD_GLYPH: f64 = CONTROL;

/// Setting default (controls.look.field_gap): the space between the columns of a chooser and
/// between its tools.
pub const FIELD_GAP: f64 = 4.0;

/// Setting default (controls.look.field_tool): the side of the slot of each tool of a chooser.
pub const FIELD_TOOL: f64 = CONTROL;

/// Setting default (controls.look.field_fold_row): the width of the lines of a section under which
/// the fields of a file of the section keep the room of one tool and fold their three into one « ⋯
/// »: the name of a file keeps 60 points of text beside its glyph and three tools (the web editor's
/// `@container` rule, worked out in `index-components.css`). At the dense density, promised to E2,
/// the web editor's rule gives 388 points.
pub const FIELD_FOLD_ROW: f64 = 419.0;

/// Setting default (controls.look.field_yield_row): the width of the lines of a section under which
/// a plain list gives way of its glyph and fills its control: its choice keeps 60 points of text
/// beside the box of the glyph (the same rule of the web editor). At the dense density, promised to
/// E2, the same rule gives 268 points.
pub const FIELD_YIELD_ROW: f64 = 282.0;

/// Setting default (controls.look.axis_band): the band of an axis at the start of a field.
pub const AXIS_BAND: f64 = 2.0;

/// Setting default (controls.look.tile_row): the height of a line with a tile: a picture, a title,
/// a sentence (`--sc-row-media`).
pub const TILE_ROW: f64 = 48.0;

/// Setting default (controls.look.tile_mark): the tile of a line with a tile (`IconTile`).
pub const TILE_MARK: f64 = 32.0;

/// Setting default (controls.look.tile_mark_glyph): the glyph on the tile of a line with a tile
/// (`IconTile`).
pub const TILE_MARK_GLYPH: f64 = 18.0;

/// Setting default (controls.look.row_gap): the space between two lines of a list under a head (the
/// list of a category).
pub const ROW_GAP: f64 = 4.0;

/// Setting default (controls.look.row_clear): the space the ground of a row of a tree keeps clear
/// above and under it.
pub const ROW_CLEAR: f64 = 1.0;

/// Setting default (controls.look.list_inset_start): the space a list under a head keeps at its
/// start, besides the room of its bar.
pub const LIST_INSET_START: f64 = 12.0;

/// Setting default (controls.look.list_inset_end): the space a list under a head keeps at its end,
/// besides the room of its bar.
pub const LIST_INSET_END: f64 = 4.0;

/// Setting default (controls.look.section_foot): the space under the last line of a section, above
/// the rule of the next.
pub const SECTION_FOOT: f64 = 8.0;

/// Setting default (controls.look.panel_head_inset_start): the space before the title of the head
/// of a panel (`--pnl-*`).
pub const PANEL_HEAD_INSET_START: f64 = 12.0;

/// Setting default (controls.look.panel_head_inset_end): the space after the last button of the
/// head of a panel (`--pnl-*`).
pub const PANEL_HEAD_INSET_END: f64 = 6.0;

/// Setting default (controls.look.panel_head_gap): the space between two buttons of the head of a
/// panel.
pub const PANEL_HEAD_GAP: f64 = 2.0;

/// Setting default (controls.look.panel_head_rule_height): the height of the rule before the button
/// that closes a panel.
pub const PANEL_HEAD_RULE_HEIGHT: f64 = 16.0;

/// Setting default (controls.look.panel_head_rule_margin): the space at each side of the rule
/// before the button that closes a panel.
pub const PANEL_HEAD_RULE_MARGIN: f64 = 4.0;

/// Setting default (controls.look.card_glyph): the glyph of a card of a template of a new document.
pub const CARD_GLYPH: f64 = 32.0;

/// Setting default (controls.look.card_gap): the space between two cards of templates, and between
/// the glyph of a card and its name.
pub const CARD_GAP: f64 = 6.0;

/// Setting default (controls.look.card_padding): the space inside a card of a template.
pub const CARD_PADDING: f64 = 8.0;

/// Setting default (controls.look.label_glyph_gap): the space between the chevron or the glyph of
/// the name of a line of property and the name.
pub const LABEL_GLYPH_GAP: f64 = 6.0;

/// Setting default (controls.look.window_button): a button of a glyph in a line of a window (the
/// reset of a setting: `btn-xs`).
pub const WINDOW_BUTTON: f64 = 24.0;

/// Setting default (controls.look.round_drop): a round of a list of answers of a window (`radio-
/// sm`): its drop under the top of the line of its words (`mt-0.5`).
pub const ROUND_DROP: f64 = 2.0;

/// Setting default (controls.look.field_label_gap): the space between the name of a field of a form
/// of a window and the field under it.
pub const FIELD_LABEL_GAP: f64 = 6.0;

/// Setting default (controls.look.input_padding): the space between the edge of a field of text or
/// of a number and its words (`input`).
pub const INPUT_PADDING: f64 = 12.0;

/// Setting default (controls.look.setting_control_most): a list of a line of a setting is as wide
/// as its widest choice up to this (`max-w-xs`).
pub const SETTING_CONTROL_MOST: f64 = 320.0;

/// Setting default (controls.look.setting_field): the width of a field of text or of a number of a
/// line of a setting (the width of the web editor's field that sets none).
pub const SETTING_FIELD: f64 = 150.0;

/// Setting default (controls.look.setting_slider): the width of a slider of a line of a setting
/// (`w-40`).
pub const SETTING_SLIDER: f64 = 160.0;

/// Setting default (controls.look.setting_slider_value): the width of the value after the slider of
/// a line of a setting (`w-10`).
pub const SETTING_SLIDER_VALUE: f64 = 40.0;

/// Setting default (controls.look.shortcut_button): the width of the button of a shortcut of a line
/// of a setting (`w-40`).
pub const SHORTCUT_BUTTON: f64 = 160.0;

/// Setting default (controls.look.setting_swatch): the width of the swatch of a colour of a line of
/// a setting (`w-16`).
pub const SETTING_SWATCH: f64 = 64.0;

/// Setting default (controls.look.search_inset): the space between the edge of a search of a panel
/// and its words, its lens before them (`SearchField`: the lens at 8, `start-2`; the words at 28,
/// `ps-7`).
pub const SEARCH_INSET: f64 = 28.0;

/// Setting default (controls.look.folder_column): the width of a column of folders (`--sc-folder-
/// column`).
pub const FOLDER_COLUMN: f64 = 160.0;

/// Setting default (controls.look.folder_columns_least): the least height of the frame of the
/// columns of folders.
pub const FOLDER_COLUMNS_LEAST: f64 = 192.0;

/// Setting default (controls.look.field_padding): the space between the edge of a field and its
/// text.
pub const FIELD_PADDING: f64 = 8.0;

/// Setting default (controls.look.slider_rail): the height of the rail of a slider.
pub const SLIDER_RAIL: f64 = 4.0;

/// Setting default (controls.look.slider_thumb): the diameter of the thumb of a slider.
pub const SLIDER_THUMB: f64 = 14.0;

/// Setting default (controls.look.row_padding): the space inside a line of a list across, and
/// around the tile of a line.
pub const ROW_PADDING: f64 = 4.0;

/// Setting default (controls.look.readout_width): the width of a readout at the end of a line.
pub const READOUT_WIDTH: f64 = 56.0;

/// Setting default (controls.look.swatch_width): the width of the swatch of a color.
pub const SWATCH_WIDTH: f64 = 32.0;

/// Setting default (controls.look.swatch_inset): the space inside the swatch of a color.
pub const SWATCH_INSET: f64 = 2.0;

/// Setting default (controls.look.picker_width): the width of the picker of a color.
pub const PICKER_WIDTH: f64 = 224.0;

/// Setting default (controls.look.picker_square): the height of the square of the picker of a
/// color.
pub const PICKER_SQUARE: f64 = 140.0;

/// Setting default (controls.look.picker_hues): the height of the band of hues of the picker of a
/// color.
pub const PICKER_HUES: f64 = 12.0;

/// Setting default (controls.look.progress_height): the height of a bar of progress.
pub const PROGRESS_HEIGHT: f64 = 4.0;

/// Setting default (controls.look.progress_width): the width of a bar of progress in an empty
/// panel.
pub const PROGRESS_WIDTH: f64 = 160.0;

/// Setting default (controls.look.status_progress): the width of the bar of a task in the status
/// bar.
pub const STATUS_PROGRESS: f64 = 48.0;

/// Setting default (controls.look.empty_width): the widest a sentence of an empty panel runs.
pub const EMPTY_WIDTH: f64 = 224.0;

/// Setting default (controls.look.setting_padding): the space above and under a line of a setting.
pub const SETTING_PADDING: f64 = 12.0;

/// Setting default (controls.look.modified_mark): the diameter of the mark of a value changed from
/// its default.
pub const MODIFIED_MARK: f64 = 6.0;

/// Setting default (controls.look.chip_padding): the space at each end of a chip.
pub const CHIP_PADDING: f64 = 8.0;

/// Setting default (controls.look.panel_title_least_share): the least share of the room of the
/// title of a head that holds a note the title keeps, the note taking the rest: half, so that in
/// a narrow head both are cut and neither is lost (`009-editeur`).
pub const PANEL_TITLE_LEAST_SHARE: f64 = 0.5;

/// Setting default (controls.look.segment_inset): the space inside the trough of a run of
/// segments, around them and between two (`p-0.5 gap-0.5` of the web editor's switch of views).
pub const SEGMENT_INSET: f64 = 2.0;

/// Setting default (controls.look.legend_width): the widest the legend of a page runs before it
/// wraps.
pub const LEGEND_WIDTH: f64 = 512.0;

/// Setting default (controls.look.dialog_padding): the space inside a dialog.
pub const DIALOG_PADDING: f64 = 16.0;

/// Setting default (controls.look.tile): the side of a tile of a grid.
pub const TILE: f64 = 96.0;

/// Setting default (controls.look.tile_least): the least side of a tile of a grid.
pub const TILE_LEAST: f64 = 64.0;

/// Setting default (controls.look.tile_most): the greatest side of a tile of a grid.
pub const TILE_MOST: f64 = 208.0;

/// Setting default (controls.look.tile_step): the step a press on smaller or larger changes the
/// side of a tile by.
pub const TILE_STEP: f64 = 24.0;

/// Setting default (controls.look.panel_search): the width of the search in the title of a panel.
pub const PANEL_SEARCH: f64 = 280.0;

/// Setting default (controls.look.panel_search_least): the least the search in the title of a panel
/// shrinks to.
pub const PANEL_SEARCH_LEAST: f64 = 140.0;

/// Setting default (controls.look.pane_least): the least side of a pane of a tab split in panes.
pub const PANE_LEAST: f64 = 140.0;

/// Setting default (controls.look.pane_split): the share of its room the first column and the
/// first row of a tab split in panes take when the split is made.
pub const PANE_SPLIT: f64 = 0.5;

/// Setting default (controls.look.curve_values): the values a curve of a count keeps.
pub const CURVE_VALUES: u32 = 2_048;

/// Setting default (controls.look.curve_line): the thickness of the line of a curve of a count.
pub const CURVE_LINE: f64 = 1.0;

/// Setting default (controls.look.image_pixels_kept): an image shown larger than it is keeps its
/// pixels square and sharp.
pub const IMAGE_PIXELS_KEPT: bool = true;

/// The pixels of `points` points at `scale` pixels to the point, at least one.
pub fn px(points: f64, scale: f64) -> i64 {
    (points * scale).round().max(1.0) as i64
}
