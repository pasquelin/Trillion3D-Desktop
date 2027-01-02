//! The projection of a cell of a world
//! (docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/007-multijoueur-fusion-et-usages-a-venir.md
//! §3.22.1): a pure function of the cooked content of the cell and of its saved delta. The same
//! content and the same delta give the same batch byte for byte — the same groups, the same
//! order, the references between its rows by their places in the batch, no handle of a world —
//! wherever and however many times it runs: what the origin `BatchOrigin::Cell` asks of the
//! batch it applies, made again by the rollback. It runs off the step, in the job of who loads
//! the cells.

use t3dd_base::StableId;
use t3dd_collections::{ContentHash, ContentHasher};
use t3dd_ecs::{CreationBatch, FrozenTypes};

use crate::compose::{CompositionSources, Resolution, ResolveContext, ResolveLimits, Resolver};
use crate::document::{Document, DocumentKey, DocumentRead};
use crate::format::syntax::{CellBase, CellFingerprint};
use crate::format::{ReadReport, RecordReader, SceneError};
use crate::migrate::MigrationRegistry;
use crate::project::ProjectionError;
use crate::project::plan::{BatchFill, FillInputs, PlanOptions, ProjectionPlan};
use crate::settings::StableIds;

/// Fixed (structure): what names the delta among the sources of its cell. A delta has no
/// identity of its own: it is the one of its cell.
const DELTA: DocumentKey = DocumentKey(StableId::from_bits(0));

/// The content of authority of a cell, cooked or generated.
#[derive(Clone, Copy)]
pub struct CellSource<'a> {
    /// Its canonical document.
    pub document: &'a Document,
    /// The fingerprint of that document and of the version of its generation.
    pub fingerprint: CellFingerprint,
}

/// The saved changes of a cell, read.
pub struct CellDelta {
    document: Document,
    fingerprint: ContentHash,
}

impl CellDelta {
    /// Reads the text of a delta (`t3dd.cell_delta.v1`) with `reader`; what it met that it could
    /// not read is said in `report`, and kept.
    ///
    /// # Errors
    ///
    /// Those of `Document::read`.
    pub fn read(
        text: &str,
        context: &DocumentRead<'_>,
        reader: &mut RecordReader,
        report: &mut ReadReport,
    ) -> Result<Self, SceneError> {
        let mut document = Document::new();
        document.read(text, context, reader, report)?;
        Ok(Self {
            document,
            fingerprint: ContentHash::of(text.as_bytes()),
        })
    }

    /// The document of the delta, as it was read: what is written back, applied or not.
    pub fn document(&self) -> &Document {
        &self.document
    }
}

/// What a projection of a cell reads beside the cell: the same for every cell of a build.
#[derive(Clone, Copy)]
pub struct CellContext<'a> {
    /// The component types of the build, frozen.
    pub types: &'a FrozenTypes,
    /// The migration steps of the present modules.
    pub migrations: &'a MigrationRegistry,
    /// The bounds of the resolution.
    pub limits: ResolveLimits,
}

/// A cell projected: its batch, and what the projection left out.
pub struct ProjectedCell {
    /// The batch, for `World::apply_creation_batch` under `BatchOrigin::Cell`.
    pub batch: CreationBatch,
    /// The version of that origin: the fingerprint of the cell with the one of the delta
    /// applied, if one is.
    pub version: ContentHash,
    /// Whether its delta applies: one written against another content of the cell
    /// (`CellBase::Changed`) is left aside whole, and said. `None` without a delta.
    pub delta: Option<CellBase>,
    /// The changes of the delta without effect: their target is not in the cell any more, or
    /// they could not be read.
    pub delta_left: u32,
    /// The references to an object the cell does not hold, written dangling.
    pub dangling: u64,
    /// The components left out: of a type without a starting value, or of a type of link.
    pub excluded: u32,
}

/// The documents of a cell: the cell itself, and its delta when it applies.
struct CellDocuments<'a> {
    cell: (DocumentKey, &'a Document),
    delta: Option<&'a Document>,
}

impl CompositionSources for CellDocuments<'_> {
    fn document(&self, key: DocumentKey) -> Option<&Document> {
        if key == DELTA {
            return self.delta;
        }
        (key == self.cell.0).then_some(self.cell.1)
    }
}

/// Projects the cell `source` with its saved `delta` into a batch of the types of `context`. A
/// delta whose base is no longer the fingerprint of the cell is never applied: the cell is
/// projected without it, and `scene.cell_delta_base_changed` said.
///
/// # Errors
///
/// `Unidentified`: the document of the cell has no identity. Those of its resolution, and those
/// of the batch.
pub fn project_cell(
    source: CellSource<'_>,
    delta: Option<&CellDelta>,
    context: CellContext<'_>,
) -> Result<ProjectedCell, ProjectionError> {
    let key = source
        .document
        .key()
        .filter(|&key| key != DELTA)
        .ok_or(ProjectionError::Unidentified)?;
    let base = delta.map(|delta| delta.document.head().compare_cell_base(source.fingerprint));
    if let Some(CellBase::Changed | CellBase::Unreadable) = base {
        t3dd_journal::journal!(
            warn,
            crate::CHANNEL,
            code = crate::format::codes::CELL_DELTA_BASE_CHANGED,
            "the delta of the cell of document {} is kept, not applied: written against another content, or its base cannot be read",
            key.0
        );
    }
    let applied = delta.filter(|_| base == Some(CellBase::Matches));
    let sources = CellDocuments {
        cell: (key, source.document),
        delta: applied.map(|delta| &delta.document),
    };
    let mut resolution = Resolution::new();
    Resolver::new().resolve(
        key,
        &ResolveContext {
            sources: &sources,
            types: context.types,
            migrations: context.migrations,
            limits: context.limits,
            expanded: &[],
            delta: applied.map(|_| DELTA),
        },
        &mut resolution,
    )?;
    let mut plan = ProjectionPlan::new();
    plan.prepare(
        &resolution,
        &sources,
        context.types,
        PlanOptions {
            // The rollback finds again the objects of a cell by them.
            identities: StableIds::Keep,
            roots: None,
            projected: None,
        },
    )?;
    let mut fill = BatchFill::new();
    let mut batch = fill.begin(&plan, context.types)?;
    let handles = fill.rows_as_handles(&plan, &mut batch)?;
    // Every handle is known: one call fills every object.
    fill.fill_rows(
        &FillInputs {
            plan: &plan,
            handles: &handles,
            resolution: &resolution,
            sources: &sources,
            projected: None,
        },
        &mut batch,
        &mut || false,
    )?;
    Ok(ProjectedCell {
        batch,
        version: version_of(source.fingerprint, applied),
        delta: base,
        delta_left: resolution.delta_left(),
        dangling: fill.dangling(),
        excluded: plan.excluded(),
    })
}

/// The version of a cell with the delta applied to it.
fn version_of(cell: CellFingerprint, delta: Option<&CellDelta>) -> ContentHash {
    let Some(delta) = delta else {
        return cell.0;
    };
    let mut hasher = ContentHasher::new();
    hasher.update(&cell.0.0);
    hasher.update(&delta.fingerprint.0);
    hasher.finish()
}
