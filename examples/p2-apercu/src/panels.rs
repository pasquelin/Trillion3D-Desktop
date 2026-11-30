//! The panels of the editor, drawn after the style (`docs/references/trillion3d-interface.md`
//! §3, §4.4, §4.7): the palette of what to place (a list by category), the tree of the scene,
//! the properties of what is chosen (sections that fold), the files of the project (a tree of
//! folders and a list in columns) and the log of the commands. Each reads the session and draws
//! into the layer; what the engine has not yet is drawn as the style draws it, dim, and does
//! nothing.

use std::fmt::Write as _;

use t3dd_ecs::EntityHandle;

use crate::canvas::{Pixel, mix};
use crate::command::{Action, Log};
use crate::icons::Icon;
use crate::labels::{self, Label};
use crate::session::{PanelId, Session};
use crate::swarm::{self, EntityKind, Seen};
use crate::text::{Cut, Style};
use crate::theme;
use crate::ui::{Fold, Hit, Paint, Rect, Tool};

/// The sections folded, per panel: a bit per section, set when folded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Folds {
    folded: [u16; 5],
}

/// The sections of the properties with no entity chosen that are folded at the opening: those
/// after the scene and the background.
const DETAILS_FOLDED: u16 = 0b111_1100;

impl Folds {
    pub(crate) const OPENING: Self = Self {
        folded: [0, 0, DETAILS_FOLDED, 0, 0],
    };

    /// Whether the section `section` of `panel` is open.
    pub(crate) fn open(&self, panel: PanelId, section: u8) -> bool {
        self.folded[panel.index()] & (1 << section) == 0
    }

    /// Folds or unfolds `fold`; the button of the line of title folds every section, or
    /// unfolds them all when all are folded.
    pub(crate) fn toggle(&mut self, fold: Fold) {
        let bits = &mut self.folded[fold.panel.index()];
        if fold.section == u8::MAX {
            *bits = if *bits == u16::MAX { 0 } else { u16::MAX };
        } else {
            *bits ^= 1 << fold.section;
        }
    }
}

/// A row of the palette: its title, its line of help, its icon and tint, and whether the engine
/// can place it.
struct Placeable {
    title: Label,
    help: Label,
    icon: Icon,
    tint: Pixel,
    places: bool,
}

const fn placeable(title: Label, help: Label, icon: Icon, tint: Pixel) -> Placeable {
    Placeable {
        title,
        help,
        icon,
        tint,
        places: false,
    }
}

/// The groups of the palette and their rows: the box alone is placed by the engine now.
const PALETTE: [(Label, &[Placeable]); 2] = [
    (
        Label::GroupBasic,
        &[
            placeable(
                Label::PlaceGroup,
                Label::PlaceGroupHelp,
                Icon::Folder,
                theme::TINT_GROUP,
            ),
            placeable(
                Label::PlaceStart,
                Label::PlaceStartHelp,
                Icon::Person,
                theme::TINT_PLAYER,
            ),
            placeable(
                Label::PlaceCamera,
                Label::PlaceCameraHelp,
                Icon::Camera,
                theme::TINT_CAMERA,
            ),
            placeable(
                Label::PlaceArm,
                Label::PlaceArmHelp,
                Icon::ArrowDiagonal,
                theme::TINT_CAMERA,
            ),
            placeable(
                Label::PlaceCapsule,
                Label::PlaceCapsuleHelp,
                Icon::Capsule,
                theme::TINT_PLAYER,
            ),
            placeable(
                Label::PlaceTrigger,
                Label::PlaceTriggerHelp,
                Icon::Crosshair,
                theme::TINT_TRIGGER,
            ),
            Placeable {
                title: Label::PlaceCube,
                help: Label::PlaceCubeHelp,
                icon: Icon::Cube,
                tint: theme::TINT_SCENE,
                places: true,
            },
            placeable(
                Label::PlaceSphere,
                Label::PlaceSphereHelp,
                Icon::Sphere,
                theme::TINT_SCENE,
            ),
            placeable(
                Label::PlacePoint,
                Label::PlacePointHelp,
                Icon::Bulb,
                theme::TINT_LIGHT,
            ),
            placeable(
                Label::PlaceSun,
                Label::PlaceSunHelp,
                Icon::Sun,
                theme::TINT_LIGHT,
            ),
        ],
    ),
    (
        Label::GroupLights,
        &[
            placeable(
                Label::PlaceSun,
                Label::PlaceSunHelp,
                Icon::Sun,
                theme::TINT_LIGHT,
            ),
            placeable(
                Label::PlacePoint,
                Label::PlacePointHelp,
                Icon::Bulb,
                theme::TINT_LIGHT,
            ),
            placeable(
                Label::PlaceSpot,
                Label::PlaceSpotHelp,
                Icon::Spotlight,
                theme::TINT_LIGHT,
            ),
        ],
    ),
];

/// The bar of a side panel (§3.1, rule 2): a line under the title, the search growing, then its
/// lists to choose from; a rule under it. The body under it.
fn bar(
    paint: &mut Paint<'_>,
    (body, panel): (Rect, PanelId),
    before: Option<Icon>,
    after: &[(&str, f64)],
) -> Rect {
    let line = paint.p(theme::CONTROL) + 2 * paint.p(theme::INSET);
    let (bar, rest) = body.split_top(line);
    let inset = paint.p(theme::INSET);
    let control = paint.p(theme::CONTROL);
    let y = bar.y + inset;
    let mut x = bar.x + inset;
    if let Some(icon) = before {
        let rect = Rect::new(x, y, control, control);
        paint.tool(
            rect,
            Hit::Menu(usize::MAX),
            icon,
            theme::ICON_SMALL,
            Tool {
                inert: true,
                ..Tool::default()
            },
        );
        x += control + inset;
    }
    let mut right = bar.right() - inset;
    for (words, points) in after.iter().rev() {
        let width = paint.p(*points);
        paint.select(Rect::new(right - width, y, width, control), words, true);
        right -= width + inset;
    }
    if let Some(index) = crate::ui::search_of(panel) {
        paint.search(Rect::new(x, y, right - x, control), index);
    }
    paint.rule(body.x, bar.bottom() - theme::EDGE_PIXELS, body.width);
    rest
}

/// Paints the palette of what to place (§3.1 rule 5, `CategoryPanel`) at `rect`.
pub(crate) fn palette(paint: &mut Paint<'_>, rect: Rect, folds: &Folds, filter: &str) {
    let language = paint.language;
    let body = paint.panel(rect, (PanelId::Palette, Label::PanelPlace), true, None);
    let category = paint.word(Label::Category);
    let body = bar(
        paint,
        (body, PanelId::Palette),
        None,
        &[(category, theme::CATEGORY_WIDTH)],
    );
    let control = paint.p(theme::CONTROL);
    let row = paint.p(theme::ROW_STACKED);
    let inset = paint.p(theme::INSET);
    let mut y = body.y + paint.p(4.0);
    for (section, (title, rows)) in (0..).zip(PALETTE.iter()) {
        if y + control > body.bottom() {
            return;
        }
        if section > 0 {
            paint.rule(body.x + inset, y, body.width - 2 * inset);
        }
        let fold = Fold {
            panel: PanelId::Palette,
            section,
        };
        let open = folds.open(PanelId::Palette, section);
        paint.section(
            Rect::new(body.x, y, body.width, control),
            Hit::Fold(fold),
            *title,
            open,
            None,
        );
        y += control;
        if !open {
            continue;
        }
        for entry in rows
            .iter()
            .filter(|entry| holds(entry.title.text(language), filter))
        {
            if y + row > body.bottom() - paint.p(theme::RADIUS_LARGE) {
                return;
            }
            let line = Rect::new(body.x + inset, y, body.width - 2 * inset, row);
            placeable_row(paint, line, entry);
            y += row;
        }
    }
}

/// A row of the palette: its tile, its title, its line of help.
fn placeable_row(paint: &mut Paint<'_>, line: Rect, entry: &Placeable) {
    if entry.places {
        paint.note(line, Hit::Act(Action::CreateBox));
    }
    let tile = paint.p(theme::TILE);
    let inset = paint.p(theme::INSET);
    let tile_rect = Rect::new(
        line.x + inset,
        line.y + (line.height - tile) / 2,
        tile,
        tile,
    );
    let ground = mix(theme::PANEL, entry.tint, theme::TILE_SHARE);
    paint.round(tile_rect, theme::RADIUS_MIDDLE, ground);
    let ink = if entry.places {
        entry.tint
    } else {
        mix(ground, entry.tint, theme::DIM_SHARE * 2)
    };
    paint.icon_in(entry.icon, tile_rect, theme::ICON_BAR, ink);
    let x = tile_rect.right() + inset + paint.p(4.0);
    let room = line.right() - x;
    let half = line.height / 2;
    let title_ink = if entry.places {
        theme::TEXT
    } else {
        theme::MUTED
    };
    let title = paint.word(entry.title);
    paint.write(
        (x, line.y + paint.p(4.0), half - paint.p(2.0)),
        Style::Row,
        title_ink,
        title,
        room,
    );
    let help = paint.word(entry.help);
    let help_ink = if entry.places {
        theme::MUTED
    } else {
        paint.dim(theme::MUTED, line)
    };
    paint.write(
        (x, line.y + half, half - paint.p(6.0)),
        Style::Mini,
        help_ink,
        help,
        room,
    );
}

/// The icon and the tint of an entity of `kind`.
fn kind_icon(kind: EntityKind) -> (Icon, Pixel) {
    match kind {
        EntityKind::Plane => (Icon::Square, theme::TINT_LIGHT),
        EntityKind::Cube => (Icon::Cube, theme::TINT_SCENE),
        EntityKind::Sun => (Icon::Sun, theme::TINT_LIGHT),
        EntityKind::Ambient => (Icon::AmbientLight, theme::TINT_LIGHT),
        EntityKind::Camera => (Icon::Camera, theme::TINT_CAMERA),
    }
}

/// The rows of the tree read at most: a column taller shows this many.
pub(crate) const TREE_ROWS: usize = 256;

/// What the tree keeps between two paintings: the rows read, and a room for a name.
pub(crate) struct TreeRows {
    rows: Vec<(EntityHandle, Seen)>,
    name: String,
}

/// The room of a name, in bytes.
const NAME_BYTES: usize = 48;

impl TreeRows {
    pub(crate) fn new() -> Self {
        Self {
            rows: Vec::with_capacity(TREE_ROWS),
            name: String::with_capacity(NAME_BYTES),
        }
    }
}

/// Writes the name of `seen` into `out`.
pub(crate) fn write_name(out: &mut String, naming: swarm::Naming) {
    out.clear();
    out.push_str(naming.stem());
    if naming.number > 0 {
        let _ = write!(out, " {}", naming.number);
    }
}

/// Paints the tree of the scene (§4.7) at `rect`: its bar (filter, search, order), the root
/// « Scène », a row per entity with the icon of its kind, its name, and its eye at the end; the
/// row chosen in the soft accent.
pub(crate) fn tree(
    paint: &mut Paint<'_>,
    rect: Rect,
    session: &mut Session,
    rows: &mut TreeRows,
) -> Result<(), String> {
    let body = paint.panel(
        rect,
        (PanelId::SceneTree, Label::PanelOutline),
        true,
        Some(Icon::FolderPlus),
    );
    let order = paint.word(Label::SceneOrder);
    let body = bar(
        paint,
        (body, PanelId::SceneTree),
        Some(Icon::Filter),
        &[(order, theme::ORDER_WIDTH)],
    );
    let row = paint.p(theme::CONTROL);
    let inset = paint.p(theme::INSET);
    let indent = paint.p(theme::INDENT);
    let small = paint.p(theme::ICON_SMALL);
    let tiny = paint.p(theme::ICON_TINY);
    let list = Rect::new(
        body.x + inset,
        body.y + paint.p(4.0),
        body.width - 2 * inset,
        body.height - paint.p(theme::RADIUS_LARGE) - paint.p(4.0),
    );
    // The root of the tree.
    let root = Rect::new(list.x, list.y, list.width, row);
    paint.note(root, Hit::RootFold);
    paint.icon(
        Icon::ChevronDown,
        (root.x + paint.p(2.0), root.y + (row - tiny) / 2),
        theme::ICON_TINY,
        theme::MUTED,
    );
    let icon_x = root.x + paint.p(2.0) + tiny + paint.p(4.0);
    paint.icon(
        Icon::Scene,
        (icon_x, root.y + (row - small) / 2),
        theme::ICON_SMALL,
        theme::TEXT,
    );
    let words = paint.word(Label::SceneRoot);
    paint.write(
        (icon_x + small + inset, root.y, row),
        Style::Row,
        theme::TEXT,
        words,
        list.width,
    );
    let shown = usize::try_from(((list.bottom() - root.bottom()) / row).max(0))
        .unwrap_or(0)
        .min(TREE_ROWS);
    rows.rows.clear();
    rows.rows
        .resize(shown, (EntityHandle::DANGLING, empty_seen()));
    let first = session.editor.tree_first;
    let filter = &session.editor.filters[1];
    let count = if filter.is_empty() {
        session.swarm.rows(first, &mut rows.rows)?
    } else {
        // Only the actors whose name holds the words of the search.
        let (mut seen, mut filled) = (0_usize, 0_usize);
        let name = &mut rows.name;
        let out = &mut rows.rows;
        session.swarm.visit(|entity, look| {
            write_name(name, look.naming);
            if filled < out.len() && holds(name, filter) {
                if seen >= first {
                    out[filled] = (entity, look);
                    filled += 1;
                }
                seen += 1;
            }
        })?;
        filled
    };
    rows.rows.truncate(count);
    let chosen = session.editor.chosen;
    let eye = paint.p(theme::CONTROL_INLINE);
    for (rank, (entity, seen)) in (1..).zip(rows.rows.iter()) {
        let line = Rect::new(list.x, list.y + rank * row, list.width, row);
        if Some(*entity) == chosen {
            paint.round(line, theme::RADIUS_SMALL, theme::ACCENT_SOFT);
        }
        let eye_rect = Rect::new(
            line.right() - eye - paint.p(4.0),
            line.y + (row - eye) / 2,
            eye,
            eye,
        );
        paint.note(line, Hit::Row(*entity));
        let (icon, tint) = kind_icon(seen.kind);
        let x = icon_x + indent;
        paint.icon(
            icon,
            (x, line.y + (row - small) / 2),
            theme::ICON_SMALL,
            tint,
        );
        write_name(&mut rows.name, seen.naming);
        let ink = if seen.shown {
            theme::TEXT
        } else {
            theme::MUTED
        };
        paint.write(
            (x + small + inset, line.y, row),
            Style::Row,
            ink,
            &rows.name,
            eye_rect.x - x - small - 2 * inset,
        );
        paint.tool(
            eye_rect,
            Hit::Act(Action::Show(*entity, !seen.shown)),
            if seen.shown { Icon::Eye } else { Icon::EyeOff },
            theme::ICON_SMALL,
            Tool::default(),
        );
    }
    Ok(())
}

/// A row of no entity, to fill the room of the rows.
fn empty_seen() -> Seen {
    Seen {
        at: t3dd_math::Vec3::ZERO,
        tint: swarm::Tint::default(),
        kind: EntityKind::Cube,
        half: t3dd_math::Vec3::ZERO,
        naming: swarm::Naming::default(),
        shown: true,
        moves: false,
    }
}

/// The texts of the properties, written in their rooms when they change.
pub(crate) struct DetailTexts {
    values: [String; 12],
}

/// The room of a value, in bytes.
const VALUE_BYTES: usize = 32;

impl DetailTexts {
    pub(crate) fn new() -> Self {
        Self {
            values: std::array::from_fn(|_| String::with_capacity(VALUE_BYTES)),
        }
    }
}

/// The sections of the properties with no entity chosen, and those of an entity.
const SCENE_SECTIONS: [(Label, Option<bool>); 7] = [
    (Label::SectionScene, None),
    (Label::SectionBackground, None),
    (Label::SectionAtmosphere, Some(true)),
    (Label::SectionSun, Some(false)),
    (Label::SectionSkyLight, Some(true)),
    (Label::SectionFog, Some(false)),
    (Label::SectionClouds, Some(false)),
];

/// The value of the scene's background, as the view draws it.
const BACKGROUND_HEX: &str = "#33363B";

/// The name of the scene.
pub(crate) const SCENE_NAME: &str = "Main";

/// The file a scene of the project would be saved in, which the engine does not save yet.
const SCENE_FILE: &str = "Scenes/Main.scene.json";

/// Paints the properties (§3.3, §4.4) at `rect`: of the entity chosen, else of the scene.
pub(crate) fn details(
    paint: &mut Paint<'_>,
    rect: Rect,
    session: &mut Session,
    folds: &Folds,
    texts: &mut DetailTexts,
) {
    let body = paint.panel(rect, (PanelId::Properties, Label::PanelDetails), true, None);
    let body = bar(paint, (body, PanelId::Properties), None, &[]);
    let control = paint.p(theme::CONTROL);
    let inset = paint.p(theme::INSET);
    let gap = paint.p(theme::GAP);
    let area = Rect::new(
        body.x,
        body.y,
        body.width,
        body.height - paint.p(theme::RADIUS_LARGE),
    );
    let mut lines = Lines {
        area,
        y: area.y + paint.p(4.0),
        control,
        inset,
        gap,
        filter: &session.editor.filters[2],
        title_holds: false,
    };
    let language = paint.language;
    let chosen = session
        .editor
        .chosen
        .and_then(|entity| session.swarm.read(entity));
    let Some(values) = chosen else {
        let (mut actors, mut lights) = (0_u64, 0_u64);
        let _ = session.swarm.visit(|_, seen| {
            actors += 1;
            lights += u64::from(seen.kind.is_light());
        });
        for (text, count) in texts.values.iter_mut().zip([actors, lights]) {
            text.clear();
            let _ = write!(text, "{count}");
        }
        for (section, (title, switch)) in (0..).zip(SCENE_SECTIONS) {
            let open = folds.open(PanelId::Properties, section);
            if !lines.head(paint, section, title, open, switch) {
                return;
            }
            if !open {
                continue;
            }
            match section {
                0 => {
                    lines.text(paint, Label::FieldName, SCENE_NAME, false);
                    lines.text(paint, Label::FieldFile, SCENE_FILE, true);
                    lines.text(paint, Label::FieldActors, &texts.values[0], false);
                    lines.text(paint, Label::FieldLights, &texts.values[1], false);
                }
                1 => {
                    let sky = paint.word(Label::PhysicalSky);
                    lines.select(paint, Label::FieldBackground, sky);
                    let none = paint.word(Label::NoneChosen);
                    lines.select(paint, Label::FieldSky, none);
                    lines.colour(
                        paint,
                        Label::FieldBackgroundColour,
                        theme::VIEWPORT,
                        BACKGROUND_HEX,
                        true,
                    );
                }
                _ => {}
            }
        }
        return;
    };
    let [name, x, y, z, vx, vy, vz, sx, sy, sz, hex, _] = &mut texts.values;
    write_name(name, values.naming);
    let at = values.position.at;
    for (text, value) in [(&mut *x, at.x), (&mut *y, at.y), (&mut *z, at.z)] {
        text.clear();
        labels::decimal(text, f64::from(value), 2, language);
    }
    let step = values.velocity.per_step;
    for (text, value) in [(&mut *vx, step.x), (&mut *vy, step.y), (&mut *vz, step.z)] {
        text.clear();
        labels::decimal(text, f64::from(value), 3, language);
    }
    let half = values.extent.half;
    for (text, value) in [(&mut *sx, half.x), (&mut *sy, half.y), (&mut *sz, half.z)] {
        text.clear();
        labels::decimal(text, f64::from(value * 2.0), 2, language);
    }
    let tint = values.tint;
    hex.clear();
    let _ = write!(hex, "#{:02X}{:02X}{:02X}", tint.red, tint.green, tint.blue);
    let kind = EntityKind::of(values.kind);
    let entity = session.editor.chosen;
    let sections = [
        Label::SectionActor,
        Label::SectionTransform,
        Label::SectionLook,
        Label::SectionMotion,
    ];
    for (section, title) in (0..).zip(sections) {
        let open = folds.open(PanelId::Properties, section + 8);
        if !lines.head(paint, section + 8, title, open, None) {
            return;
        }
        if !open {
            continue;
        }
        match section {
            0 => {
                lines.text(paint, Label::FieldName, name, false);
                lines.text(paint, Label::FieldKind, paint.word(kind_label(kind)), false);
                let shown = values.visibility.shown;
                let row = lines.next(paint, Label::FieldShown);
                if let (Some(row), Some(entity)) = (row, entity) {
                    let toggle = Rect::new(
                        row.x,
                        row.y + (row.height - paint.p(theme::TOGGLE_HEIGHT)) / 2,
                        paint.p(theme::TOGGLE_WIDTH),
                        paint.p(theme::TOGGLE_HEIGHT),
                    );
                    paint.note(toggle, Hit::Act(Action::Show(entity, !shown)));
                    paint.toggle(toggle, shown, false);
                }
            }
            1 => {
                if kind.has_shape() {
                    lines.position(paint, at);
                } else {
                    lines.vector(paint, Label::FieldPosition, [x, y, z], true);
                }
                lines.vector(paint, Label::FieldRotation, ["0", "0", "0"], true);
                lines.vector(paint, Label::FieldScale, [sx, sy, sz], true);
            }
            2 => {
                let inert = !kind.has_shape();
                if let Some(row) = lines.colour(paint, Label::FieldColour, tint.pixel(), hex, inert)
                    && !inert
                {
                    paint.note(row, Hit::Act(Action::NextColour));
                }
            }
            _ => {
                lines.vector(paint, Label::FieldVelocity, [vx, vy, vz], true);
            }
        }
    }
}

/// The fields of a position: a step of one centimetre a point dragged (ten with Shift), two
/// decimals, the band of `axis`.
pub(crate) fn position_spec(axis: Pixel) -> crate::widgets::NumberSpec {
    crate::widgets::NumberSpec::new(theme::POSITION_STEP, theme::POSITION_DECIMALS).axis(axis)
}

/// Whether `words` holds `searched`, letters of any case alike; an empty search holds in all.
pub(crate) fn holds(words: &str, searched: &str) -> bool {
    if searched.is_empty() {
        return true;
    }
    let same = |a: char, b: char| a.to_lowercase().eq(b.to_lowercase());
    words.char_indices().any(|(start, _)| {
        let mut rest = words[start..].chars();
        searched
            .chars()
            .all(|wanted| rest.next().is_some_and(|got| same(got, wanted)))
    })
}

/// The words of a kind.
fn kind_label(kind: EntityKind) -> Label {
    match kind {
        EntityKind::Plane => Label::KindPlane,
        EntityKind::Cube => Label::KindCube,
        EntityKind::Sun => Label::KindSun,
        EntityKind::Ambient => Label::KindAmbient,
        EntityKind::Camera => Label::KindCamera,
    }
}

/// The lines of the properties, laid one under the other; with words searched, a line whose
/// name does not hold them is not drawn, unless the title of its section does (§3.4).
struct Lines<'f> {
    area: Rect,
    y: i64,
    control: i64,
    inset: i64,
    gap: i64,
    filter: &'f str,
    title_holds: bool,
}

impl Lines<'_> {
    /// The head of a section, a rule above it but for the first; whether there was room.
    fn head(
        &mut self,
        paint: &mut Paint<'_>,
        section: u8,
        title: Label,
        open: bool,
        switch: Option<bool>,
    ) -> bool {
        if self.y + self.control > self.area.bottom() {
            return false;
        }
        self.title_holds = holds(paint.word(title), self.filter);
        if !section.is_multiple_of(8) {
            paint.rule(self.area.x, self.y, self.area.width);
        }
        let fold = Fold {
            panel: PanelId::Properties,
            section,
        };
        paint.section(
            Rect::new(self.area.x, self.y, self.area.width, self.control),
            Hit::Fold(fold),
            title,
            open,
            switch,
        );
        self.y += self.control;
        true
    }

    /// The next line of property named `name`: the room of its control, if it fits.
    fn next(&mut self, paint: &mut Paint<'_>, name: Label) -> Option<Rect> {
        if self.y + self.control > self.area.bottom()
            || !(self.title_holds || holds(paint.word(name), self.filter))
        {
            return None;
        }
        let line = Rect::new(
            self.area.x + self.inset,
            self.y,
            self.area.width - 2 * self.inset,
            self.control,
        );
        self.y += self.control + self.gap;
        Some(paint.property(line, name))
    }

    /// A line whose value is a text; dim when not in the engine yet.
    fn text(&mut self, paint: &mut Paint<'_>, name: Label, value: &str, inert: bool) {
        let Some(row) = self.next(paint, name) else {
            return;
        };
        let ink = if inert {
            paint.dim(theme::TEXT, row)
        } else {
            theme::TEXT
        };
        // A path is cut at its start: the name of the file stays (§2.6).
        let top = paint.text.centred(Style::Label, row.y, row.height);
        let cut = if value.contains('/') {
            Cut::Start
        } else {
            Cut::End
        };
        paint.text.draw_within(
            paint.canvas,
            (row.x, top),
            Style::Label,
            ink,
            value,
            row.width,
            cut,
        );
    }

    /// A line whose value is a closed list, not in the engine yet.
    fn select(&mut self, paint: &mut Paint<'_>, name: Label, value: &str) {
        if let Some(row) = self.next(paint, name) {
            let width = (row.width * 2 / 3).max(paint.p(theme::CATEGORY_WIDTH));
            paint.select(
                Rect::new(row.x, row.y, width.min(row.width), row.height),
                value,
                true,
            );
        }
    }

    /// A line whose value is a colour: its swatch and its reading in hexadecimal; the room of
    /// the line.
    fn colour(
        &mut self,
        paint: &mut Paint<'_>,
        name: Label,
        colour: Pixel,
        hex: &str,
        inert: bool,
    ) -> Option<Rect> {
        let row = self.next(paint, name)?;
        let swatch = Rect::new(
            row.x,
            row.y + paint.p(2.0),
            paint.p(32.0),
            row.height - paint.p(4.0),
        );
        paint.edged(swatch, theme::RADIUS_SMALL, colour, theme::BORDER);
        let ink = if inert {
            paint.dim(theme::MUTED, row)
        } else {
            theme::MUTED
        };
        paint.write(
            (swatch.right() + self.gap, row.y, row.height),
            Style::Readout,
            ink,
            hex,
            row.width,
        );
        Some(row)
    }

    /// The line of the position of the actor chosen: three fields that take a drag, a click and
    /// the keys (§4.3), each with the band of its axis.
    fn position(&mut self, paint: &mut Paint<'_>, at: t3dd_math::Vec3) {
        let Some(row) = self.next(paint, Label::FieldPosition) else {
            return;
        };
        let width = (row.width - 2 * self.gap) / 3;
        for (axis, (value, colour)) in [
            (at.x, theme::AXIS_X),
            (at.y, theme::AXIS_Y),
            (at.z, theme::AXIS_Z),
        ]
        .into_iter()
        .enumerate()
        {
            let x = row.x + i64::try_from(axis).unwrap_or_default() * (width + self.gap);
            let spec = position_spec(colour);
            paint.position(
                Rect::new(x, row.y, width, row.height),
                u8::try_from(axis).unwrap_or_default(),
                f64::from(value),
                &spec,
            );
        }
    }

    /// A line of three fields, one per axis (§4.3): a band of the axis at its start, its letter,
    /// its value; dim when the engine cannot change it yet.
    fn vector(&mut self, paint: &mut Paint<'_>, name: Label, values: [&str; 3], inert: bool) {
        let Some(row) = self.next(paint, name) else {
            return;
        };
        let width = (row.width - 2 * self.gap) / 3;
        let band = paint.p(theme::AXIS_BAND);
        let pad = paint.p(4.0);
        for (axis, (value, (letter, colour))) in values
            .iter()
            .zip([
                ("X", theme::AXIS_X),
                ("Y", theme::AXIS_Y),
                ("Z", theme::AXIS_Z),
            ])
            .enumerate()
        {
            let x = row.x + i64::try_from(axis).unwrap_or_default() * (width + self.gap);
            let field = Rect::new(x, row.y, width, row.height);
            paint.edged(field, theme::RADIUS_SMALL, theme::SURFACE, theme::BORDER);
            paint.fill(Rect::new(x, row.y, band, row.height), colour);
            let ink = if inert {
                paint.dim(theme::TEXT, field)
            } else {
                theme::TEXT
            };
            let after = paint.write(
                (x + band + pad, row.y, row.height),
                Style::Label,
                theme::MUTED,
                letter,
                width,
            );
            let top = paint.text.centred(Style::Value, row.y, row.height);
            let room = x + width - after - 2 * pad;
            let fitted = paint.text.fit(Style::Value, value, room);
            paint.text.draw_right(
                paint.canvas,
                (x + width - pad, top),
                Style::Value,
                ink,
                fitted,
            );
        }
    }
}

/// The folders of the project the files show: its name and the names of its folders, read once
/// at the opening from the disk.
pub(crate) struct Project {
    pub(crate) name: String,
    pub(crate) folders: Vec<String>,
}

impl Project {
    /// The project at `path`: its folders, sorted by name; none if it cannot be read.
    pub(crate) fn read(path: &std::path::Path) -> Self {
        let name = path
            .file_name()
            .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
        let mut folders: Vec<String> = std::fs::read_dir(path)
            .map(|entries| {
                entries
                    .flatten()
                    .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
                    .map(|entry| entry.file_name().to_string_lossy().into_owned())
                    .collect()
            })
            .unwrap_or_default();
        folders.sort();
        Self { name, folders }
    }
}

/// The icon and the tint of a folder, by its name: the sorts of files the style tints.
fn folder_icon(name: &str) -> (Icon, Pixel) {
    match name {
        "Animations" => (Icon::Walk, theme::TINT_ANIMATION),
        "Audio" => (Icon::Audio, theme::TINT_AUDIO),
        "Controls" => (Icon::Controls, theme::TINT_CONTROLS),
        "Data" => (Icon::Code, theme::TINT_DATA),
        "Effects" => (Icon::Effects, theme::TINT_EFFECTS),
        "Scenes" | "Models" => (Icon::Scene, theme::TINT_SCENE),
        _ => (Icon::Folder, theme::MUTED),
    }
}

/// Paints the files of the project (§7.4) at `rect`: the bar in its line of title, the tree of
/// the folders on the left, the list of the folder in columns on the right, its count at the
/// foot.
pub(crate) fn files(
    paint: &mut Paint<'_>,
    rect: Rect,
    project: &Project,
    session: &Session,
    count: &mut String,
) {
    paint.round(rect, theme::RADIUS_LARGE, theme::PANEL);
    let (head, body) = rect.split_top(paint.p(theme::HEADER));
    let control = paint.p(theme::CONTROL);
    let inset = paint.p(theme::INSET);
    let y = head.y + (head.height - control) / 2;
    let title = paint.word(Label::PanelFiles);
    let mut x = paint.write(
        (head.x + paint.p(theme::HEADER_START), head.y, head.height),
        Style::Title,
        theme::TEXT,
        title,
        head.width / 4,
    ) + inset;
    let inert = Tool {
        inert: true,
        ..Tool::default()
    };
    for icon in [Icon::Plus, Icon::Trash] {
        paint.tool(
            Rect::new(x, y, control, control),
            Hit::Menu(usize::MAX),
            icon,
            theme::ICON_SMALL,
            inert,
        );
        x += control;
    }
    x += inset;
    for icon in [
        Icon::ArrowLeft,
        Icon::ArrowRight,
        Icon::ArrowUp,
        Icon::Filter,
    ] {
        paint.tool(
            Rect::new(x, y, control, control),
            Hit::Menu(usize::MAX),
            icon,
            theme::ICON_SMALL,
            inert,
        );
        x += control;
    }
    x += inset;
    let search = paint.p(theme::HEADER_SEARCH);
    paint.search(Rect::new(x, y, search, control), 3);
    // From the end: close, fold, the list (on), the icons, the order, the folders hidden.
    let mut right = head.right() - paint.p(6.0);
    right -= control;
    paint.tool(
        Rect::new(right, y, control, control),
        Hit::Act(Action::Panel(PanelId::Files, false)),
        Icon::Close,
        theme::ICON_SMALL,
        Tool::default(),
    );
    right -= control;
    paint.tool(
        Rect::new(right, y, control, control),
        Hit::Menu(usize::MAX),
        Icon::Collapse,
        theme::ICON_SMALL,
        inert,
    );
    right -= control + inset;
    paint.tool(
        Rect::new(right, y, control, control),
        Hit::Menu(usize::MAX),
        Icon::ListView,
        theme::ICON_SMALL,
        Tool {
            accented: true,
            inert: true,
            ..Tool::default()
        },
    );
    right -= control;
    paint.tool(
        Rect::new(right, y, control, control),
        Hit::Menu(usize::MAX),
        Icon::GridView,
        theme::ICON_SMALL,
        inert,
    );
    right -= inset;
    let descending = session.editor.descending;
    let order = paint.word(if descending {
        Label::SortDescending
    } else {
        Label::SortAscending
    });
    let width = paint.p(theme::SORT_WIDTH);
    right -= width;
    let sort = Rect::new(right, y, width, control);
    paint.note(sort, Hit::Act(Action::Sort(!descending)));
    paint.select(sort, order, false);
    right -= control + inset;
    paint.tool(
        Rect::new(right, y, control, control),
        Hit::Menu(usize::MAX),
        Icon::EyeOff,
        theme::ICON_SMALL,
        inert,
    );
    // The tree of the folders.
    let foot = paint.p(theme::STATUS_BAR);
    let area = Rect::new(body.x, body.y, body.width, body.height - foot);
    let folders = Rect::new(
        area.x + inset,
        area.y,
        paint.p(theme::FOLDER_COLUMN),
        area.height,
    );
    paint.canvas.fill(
        folders.right(),
        area.y,
        theme::EDGE_PIXELS,
        area.height,
        theme::BORDER,
    );
    let small = paint.p(theme::ICON_SMALL);
    let mut row_y = folders.y;
    let tree_rows: [(Icon, Label); 3] = [
        (Icon::Cloud, Label::MyLibrary),
        (Icon::Collections, Label::Collections),
        (Icon::Star, Label::Favourites),
    ];
    for (icon, label) in tree_rows {
        let line = Rect::new(folders.x, row_y, folders.width - inset, control);
        let ink = paint.dim(theme::TEXT, line);
        paint.icon(
            icon,
            (line.x + inset * 2, line.y + (control - small) / 2),
            theme::ICON_SMALL,
            ink,
        );
        let words = paint.word(label);
        paint.write(
            (line.x + inset * 3 + small, line.y, control),
            Style::Row,
            ink,
            words,
            line.width,
        );
        row_y += control;
    }
    let project_line = Rect::new(folders.x, row_y, folders.width - inset, control);
    paint.round(project_line, theme::RADIUS_SMALL, theme::ACCENT_SOFT);
    paint.icon(
        Icon::ChevronDown,
        (
            project_line.x + paint.p(2.0),
            project_line.y + (control - paint.p(theme::ICON_TINY)) / 2,
        ),
        theme::ICON_TINY,
        theme::TEXT,
    );
    paint.icon(
        Icon::Folder,
        (
            project_line.x + inset * 2,
            project_line.y + (control - small) / 2,
        ),
        theme::ICON_SMALL,
        theme::TEXT,
    );
    paint.write(
        (project_line.x + inset * 3 + small, project_line.y, control),
        Style::Row,
        theme::TEXT,
        &project.name,
        project_line.width - inset * 3 - small,
    );
    row_y += control;
    for name in &project.folders {
        if row_y + control > folders.bottom() {
            break;
        }
        let (icon, tint) = folder_icon(name);
        let x = folders.x + inset * 2 + paint.p(theme::INDENT);
        paint.icon(
            icon,
            (x, row_y + (control - small) / 2),
            theme::ICON_SMALL,
            tint,
        );
        paint.write(
            (x + small + inset, row_y, control),
            Style::Row,
            theme::TEXT,
            name,
            folders.right() - x - small - inset,
        );
        row_y += control;
    }
    // The list in columns.
    let list = Rect::new(
        folders.right() + inset,
        area.y,
        area.right() - folders.right() - 2 * inset,
        area.height,
    );
    let columns: [i64; 3] = theme::FILE_COLUMNS.map(|points| paint.p(points));
    let modified_x = list.right() - columns[0];
    let size_x = modified_x - columns[1];
    let type_x = (size_x - columns[2]).max(list.x + list.width / 2);
    let heads = [
        (list.x + inset * 3, Label::ColumnName),
        (type_x, Label::ColumnType),
        (size_x, Label::ColumnSize),
        (modified_x, Label::ColumnModified),
    ];
    for (x, label) in heads {
        let words = paint.word(label);
        paint.write(
            (x, list.y, control),
            Style::Label,
            theme::MUTED,
            words,
            columns[0],
        );
    }
    let name_width = paint.width(Style::Label, paint.word(Label::ColumnName));
    paint.icon(
        if descending {
            Icon::ChevronDown
        } else {
            Icon::ArrowUp
        },
        (
            list.x + inset * 3 + name_width + paint.p(4.0),
            list.y + (control - paint.p(theme::ICON_TINY)) / 2,
        ),
        theme::ICON_TINY,
        theme::MUTED,
    );
    let folder_word = paint.word(Label::Folder);
    let chosen = session.editor.folder;
    let filter = &session.editor.filters[3];
    let total = project.folders.len();
    let mut y = list.y + control;
    for rank in 0..total {
        if y + control > list.bottom() {
            break;
        }
        let place = if descending { total - 1 - rank } else { rank };
        let name = &project.folders[place];
        if !holds(name, filter) {
            continue;
        }
        let line = Rect::new(list.x, y, list.width, control);
        let row = u32::try_from(place).unwrap_or(u32::MAX);
        paint.note(line, Hit::Act(Action::Folder(row)));
        if chosen == Some(row) {
            paint.round(line, theme::RADIUS_SMALL, theme::ACCENT_SOFT);
        }
        let (icon, tint) = folder_icon(name);
        paint.icon(
            icon,
            (line.x + inset * 3, y + (control - small) / 2),
            theme::ICON_SMALL,
            tint,
        );
        paint.write(
            (line.x + inset * 4 + small, y, control),
            Style::Row,
            theme::TEXT,
            name,
            type_x - line.x - inset * 5 - small,
        );
        paint.write(
            (type_x, y, control),
            Style::Label,
            theme::MUTED,
            folder_word,
            size_x - type_x,
        );
        paint.write(
            (size_x, y, control),
            Style::Label,
            theme::MUTED,
            "—",
            columns[1],
        );
        paint.write(
            (modified_x, y, control),
            Style::Label,
            theme::MUTED,
            "—",
            columns[0],
        );
        y += control;
    }
    // The foot: where the browser is, and how many items.
    let foot_rect = Rect::new(body.x, area.bottom(), body.width, foot);
    paint.write(
        (foot_rect.x + inset * 2, foot_rect.y, foot),
        Style::Label,
        theme::TEXT,
        &project.name,
        foot_rect.width / 2,
    );
    count.clear();
    let template = paint.word(if total == 1 {
        Label::ItemOne
    } else {
        Label::Items
    });
    labels::fill(count, template, &[&total.to_string()]);
    paint.write_right(
        (foot_rect.right() - inset * 2, foot_rect.y, foot),
        Style::Label,
        theme::MUTED,
        count,
    );
}

/// Paints the log of the commands (§4.13) at `rect`: a line per command played, newest last,
/// refused in the colour of danger; an empty panel says that none played yet.
pub(crate) fn log(paint: &mut Paint<'_>, rect: Rect, log: &Log) {
    let body = paint.panel(rect, (PanelId::Log, Label::PanelLog), false, None);
    let row = paint.p(theme::CONTROL);
    let inset = paint.p(theme::INSET);
    let area = Rect::new(
        body.x + inset,
        body.y,
        body.width - 2 * inset,
        body.height - paint.p(theme::RADIUS_LARGE),
    );
    let Some(_) = log.last() else {
        empty(paint, area, Icon::Log, Label::LogEmpty);
        return;
    };
    let shown = usize::try_from((area.height / row).max(0)).unwrap_or(0);
    let count = log.lines().count();
    for (rank, line) in (0..).zip(log.lines().skip(count.saturating_sub(shown))) {
        let ink = if line.refused {
            theme::DANGER
        } else {
            theme::TEXT
        };
        paint.write(
            (area.x + inset, area.y + rank * row, row),
            Style::Value,
            ink,
            &line.text,
            area.width - inset,
        );
    }
}

/// An empty panel (§3.1 rule 6): its icon of 32 points in `muted` at 40 %, its phrase under it.
fn empty(paint: &mut Paint<'_>, area: Rect, icon: Icon, phrase: Label) {
    let side = paint.p(theme::ICON_EMPTY);
    let middle = area.middle();
    let ink = paint.dim(theme::MUTED, area);
    paint.icon(
        icon,
        (middle.0 as i64 - side / 2, middle.1 as i64 - side),
        theme::ICON_EMPTY,
        ink,
    );
    let words = paint.word(phrase);
    let width = paint.width(Style::Row, words).min(area.width);
    paint.write(
        (
            middle.0 as i64 - width / 2,
            middle.1 as i64 + paint.p(4.0),
            paint.p(theme::CONTROL),
        ),
        Style::Row,
        theme::MUTED,
        words,
        area.width,
    );
}
