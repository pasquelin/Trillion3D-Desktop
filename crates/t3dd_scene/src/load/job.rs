//! The loading of a document, a job in steps (docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/005-projection-chargement-et-enregistrement.md §3.12, steps 3 to 6): the
//! text cut into blocks, the header read, then the blocks read by slices of the file, each by a
//! job that helps this one (`load::slices`) or by this one, **one at a time**, giving way as soon
//! as the scheduler asks (`should_yield`, looked at after each block, never inside one); then
//! the documents its compositions read, the same way one after the other; then the hierarchy
//! built, the document resolved, its projection planned, each a step of its own. It owns its
//! inputs and its outputs, touches no world, does no input or output — the texts are read before
//! it, by a task of the service family, or copied by the node for a partial projection — and
//! reads `is_cancelled` between two steps. Its end goes to the track it projects into
//! (`WorkReturn`), whose scene node reserves the handles.

use std::sync::Arc;

use t3dd_base::{HasErrorCode, TrackId};
use t3dd_command::JobStep;
use t3dd_ecs::FrozenTypes;
use t3dd_tasks::{SteppedJob, TaskContext};

use crate::compose::{Resolution, ResolveContext, ResolveLimits, Resolver};
use crate::document::{Document, DocumentKey, DocumentLimits, DocumentRead, DocumentReading};
use crate::format::syntax::{Blocks, SceneText, cut_scene_text};
use crate::format::{ReadReport, RecordReader, SceneError};
use crate::load::estimate::{LoadAdmission, admit_loading};
use crate::load::hosts::ModulesNotHosted;
use crate::load::report::{IssueDocument, LoadReport};
use crate::load::slices::{DecodeSlices, Decoded, ReadingTo, SliceInputs, Slices};
use crate::migrate::MigrationRegistry;
use crate::project::{
    PartialLoad, PlanOptions, PreparedProjection, ProjectionError, ProjectionMode,
    ProjectionOptions, ProjectionPlan, ProjectionSources, TrackWork, WorkReturn,
};
use crate::settings::OnError;

/// What a loading reads, owned by its job.
pub struct LoadRequest {
    /// The track the document is projected into.
    pub track: TrackId,
    /// The text of the document, read before the job.
    pub text: SceneText,
    /// The texts of the documents its compositions read.
    pub source_texts: Vec<SceneText>,
    /// The types of the world it is projected into, frozen, shared with the world's scene.
    pub types: Arc<FrozenTypes>,
    /// The migration steps of the present modules.
    pub migrations: Arc<MigrationRegistry>,
    /// The bounds of the reading.
    pub document_limits: DocumentLimits,
    /// The bounds of the resolution.
    pub resolve_limits: ResolveLimits,
    /// How it is projected.
    pub options: ProjectionOptions,
    /// What a loading in play does with an error (`scene.load.on_error`).
    pub on_error: OnError,
    /// The most errors reported in detail (`scene.load.max_reported_errors`).
    pub max_reported_errors: u32,
    /// How the reading of its texts is shared between workers; `None`: the job reads them alone.
    pub slices: Option<DecodeSlices>,
    /// The modules the host does not take, shared.
    pub not_hosted: Arc<ModulesNotHosted>,
    /// For a document read from its files, what it is admitted against before anything is
    /// decoded (`admit_loading`); `None` for objects of a document already open, which reads no
    /// text.
    pub admission: Option<LoadAdmission>,
    /// For objects of a document already projected (`scene.projection.add`): which, and what
    /// is projected already. `None` for a whole document.
    pub partial: Option<PartialLoad>,
}

/// Where a loading stands. The texts are read one after the other, by their rank: 0 is the
/// document, the others those its compositions read.
#[derive(Clone, Copy)]
enum Stage {
    /// The text `rank` to cut and its header to read.
    Head { rank: usize },
    /// The slice `at` of its blocks to read, then to take.
    Slice { rank: usize, at: usize },
    /// The slice `at`, which the blocks before it change, to read again in its place, from its
    /// block `next`.
    InPlace { rank: usize, at: usize, next: usize },
    /// Every block of the text `rank` read: its hierarchy.
    Ended { rank: usize },
    /// Every text read: the report.
    Finish,
    /// The document read: its resolution.
    Resolve,
    /// The document resolved: its plan, then its end given.
    Plan,
    /// Its end given, or its refusal.
    Done,
}

/// The loading of one document, in steps.
pub struct LoadJob {
    request: LoadRequest,
    stage: Stage,
    /// The texts, by their rank, shared with the jobs that read their slices.
    texts: Vec<Arc<SceneText>>,
    /// The document being read.
    document: Document,
    reading: DocumentReading,
    reader: RecordReader,
    /// What the reading of the document met.
    read: ReadReport,
    /// What the reading of the source under way met.
    source_read: ReadReport,
    /// The slices of the text being read.
    slices: Option<Arc<Slices>>,
    /// Whether the slice due is read by another job now: the step ends.
    waits: bool,
    /// Whether the step under way leaves the large blocks to their jobs
    /// (`TaskContext::leaves_long_steps`).
    leaves_large: bool,
    /// What the steps after the reading carry.
    key: Option<DocumentKey>,
    /// The documents read, while their sources are read.
    building: Option<ProjectionSources>,
    /// The documents the resolution reads, frozen.
    sources: Option<Arc<ProjectionSources>>,
    report: LoadReport,
    /// Whether `report` holds all that was read, so that a refusal gives it as it is: once
    /// `Stage::Finish` let the readings go, or once `judge` refused the loading.
    tallied: bool,
    /// What the sources read met, each with its document — a source that could not be read
    /// too, with what it met before.
    sources_read: Vec<(IssueDocument, ReadReport)>,
    /// For objects of a document already open, the document: its track waits for the end of
    /// the job, whatever it is. Kept from the start of the job.
    partial_of: Option<DocumentKey>,
    resolution: Resolution,
    back: Box<dyn WorkReturn>,
}

impl LoadJob {
    /// The loading of `request`, its end given by `back`.
    pub fn new(mut request: LoadRequest, back: Box<dyn WorkReturn>) -> Self {
        // Objects of a document already open: its frozen version is read as it is, no text.
        let partial_of = request.partial.as_ref().map(|partial| partial.document);
        let (stage, key, sources) = match request.partial.as_ref() {
            Some(partial) => (
                Stage::Resolve,
                partial.sources.main().and_then(Document::key),
                Some(Arc::clone(&partial.sources)),
            ),
            None => (Stage::Head { rank: 0 }, None, None),
        };
        let texts = core::iter::once(core::mem::take(&mut request.text))
            .chain(core::mem::take(&mut request.source_texts))
            .map(Arc::new)
            .collect();
        Self {
            request,
            stage,
            texts,
            document: Document::new(),
            reading: DocumentReading::new(),
            reader: RecordReader::new(),
            read: ReadReport::new(),
            source_read: ReadReport::new(),
            slices: None,
            waits: false,
            leaves_large: false,
            key,
            building: None,
            sources,
            report: LoadReport::default(),
            tallied: false,
            sources_read: Vec::new(),
            partial_of,
            resolution: Resolution::new(),
            back,
        }
    }

    /// Moves the loading on one stage at a time, giving way between two stages and between
    /// two blocks. Whether it is done.
    fn advance(&mut self, ctx: &TaskContext<'_>) -> Result<bool, ProjectionError> {
        self.leaves_large = ctx.leaves_long_steps();
        let mut yields = || ctx.should_yield() || ctx.is_cancelled();
        loop {
            self.waits = false;
            let next = self.stage_once(&mut yields)?;
            self.stage = next;
            if matches!(next, Stage::Done) {
                return Ok(true);
            }
            // A cancellation stops it at the next stage, not at the end of the step.
            if self.waits || yields() {
                return Ok(false);
            }
        }
    }

    /// One stage, or the blocks of one slice until `yields`: the stage after it.
    fn stage_once(&mut self, yields: &mut dyn FnMut() -> bool) -> Result<Stage, ProjectionError> {
        if let Stage::Head { rank }
        | Stage::Slice { rank, .. }
        | Stage::InPlace { rank, .. }
        | Stage::Ended { rank } = self.stage
        {
            let read = self.read_once(rank, yields);
            if read.is_err() && rank > 0 {
                // What it met is kept before the fault goes up: the refusal reports it.
                self.keep_source_report(rank);
            }
            return read;
        }
        let request = &self.request;
        Ok(match self.stage {
            Stage::Finish => {
                self.judge()?;
                self.sources = self.building.take().map(Arc::new);
                // The reading is over: its memory goes back before the resolution and the plan.
                self.texts = Vec::new();
                self.reading = DocumentReading::new();
                self.reader = RecordReader::new();
                // What they met is in the report now.
                self.read = ReadReport::new();
                self.sources_read = Vec::new();
                self.tallied = true;
                Stage::Resolve
            }
            Stage::Resolve => {
                let (Some(key), Some(sources)) = (self.key, self.sources.as_ref()) else {
                    return Err(ProjectionError::Unidentified);
                };
                let mut expanded = Vec::new();
                if let Some(partial) = request.partial.as_ref() {
                    expanded.extend_from_slice(&partial.expanded);
                    expanded.extend_from_slice(&partial.roots);
                }
                Resolver::new().resolve(
                    key,
                    &ResolveContext {
                        sources: &**sources,
                        types: &request.types,
                        migrations: &request.migrations,
                        limits: request.resolve_limits,
                        expanded: &expanded,
                        delta: None,
                    },
                    &mut self.resolution,
                )?;
                Stage::Plan
            }
            Stage::Plan => {
                self.give_prepared()?;
                Stage::Done
            }
            _ => Stage::Done,
        })
    }

    /// One step of the reading of the text `rank`: the stage after it.
    fn read_once(
        &mut self,
        rank: usize,
        yields: &mut dyn FnMut() -> bool,
    ) -> Result<Stage, ProjectionError> {
        let request = &self.request;
        let context = DocumentRead {
            types: &request.types,
            migrations: &request.migrations,
            limits: request.document_limits,
        };
        let report = if rank == 0 {
            &mut self.read
        } else {
            &mut self.source_read
        };
        if matches!(self.stage, Stage::Head { .. }) {
            let Some(text) = self.texts.get(rank) else {
                return Ok(Stage::Finish);
            };
            // A text past 4 GiB is refused before it is cut, as the reading would.
            if u32::try_from(text.text.len()).is_err() {
                return Err(SceneError::FileTooLarge.into());
            }
            // The peak of the loading, estimated from all its texts, holds in its margin before
            // anything is decoded (`scene.memory_insufficient` otherwise).
            if let (0, Some(admission)) = (rank, request.admission.as_ref()) {
                let bytes = self
                    .texts
                    .iter()
                    .fold(0_usize, |sum, text| sum.saturating_add(text.text.len()));
                admit_loading(
                    u64::try_from(bytes).unwrap_or(u64::MAX),
                    admission.memory_left,
                    &admission.settings,
                )?;
            }
            let mut blocks = Blocks::new();
            cut_scene_text(text, &mut blocks);
            let format = self.document.begin_reading(
                (text, &blocks),
                &mut self.reading,
                &context,
                (&mut self.reader, report),
            )?;
            let inputs = SliceInputs {
                text: Arc::clone(text),
                blocks,
                format,
                types: Arc::clone(&request.types),
                migrations: Arc::clone(&request.migrations),
                limits: request.document_limits,
            };
            self.slices = Some(Slices::start(inputs, request.slices.as_ref()));
            return Ok(Stage::Slice { rank, at: 0 });
        }
        let Some(slices) = self.slices.as_ref() else {
            return Ok(Stage::Finish);
        };
        let mut to = ReadingTo {
            document: &mut self.document,
            reading: &mut self.reading,
            reader: &mut self.reader,
            report,
        };
        match self.stage {
            Stage::Slice { at, .. } => match slices.carry_on(at, self.leaves_large, yields) {
                Decoded::Past => Ok(Stage::Ended { rank }),
                Decoded::Yielded => Ok(self.stage),
                Decoded::Elsewhere => {
                    self.waits = true;
                    Ok(self.stage)
                }
                Decoded::Done if slices.take_into(at, &mut to)? => {
                    Ok(Stage::Slice { rank, at: at + 1 })
                }
                Decoded::Done => Ok(Stage::InPlace { rank, at, next: 0 }),
            },
            Stage::InPlace { at, next, .. } => Ok(if slices.read_in_place(at, next, &mut to)? {
                Stage::InPlace {
                    rank,
                    at,
                    next: next + 1,
                }
            } else {
                Stage::Slice { rank, at: at + 1 }
            }),
            _ => {
                to.document
                    .finish_reading(to.reading, &context, to.report)?;
                // Nobody needs its helpers any more: those still queued end at once, and the text
                // goes with the last of them.
                if let Some(slices) = self.slices.take() {
                    slices.stop();
                }
                if rank == 0 {
                    self.key = Some(self.document.key().ok_or(ProjectionError::Unidentified)?);
                    // A document played that fails is refused before its sources are read.
                    self.judge()?;
                    self.building =
                        Some(ProjectionSources::new(core::mem::take(&mut self.document)));
                } else {
                    // Its remarks go to the report of the loading: they are said, and count for
                    // `scene.load.on_error`.
                    self.keep_source_report(rank);
                    let document = core::mem::take(&mut self.document);
                    if let Some(building) = self.building.as_mut() {
                        building.push(document);
                    }
                }
                Ok(Stage::Head { rank: rank + 1 })
            }
        }
    }

    /// Keeps what the reading of the source of the text `rank` met, for the report.
    fn keep_source_report(&mut self, rank: usize) {
        self.sources_read.push((
            IssueDocument::Source {
                // The sources follow the document among the texts.
                rank: t3dd_base::saturated_u32(rank.saturating_sub(1)),
                key: self.document.key(),
            },
            core::mem::take(&mut self.source_read),
        ));
    }

    /// The plan made and given to the track, with what the reading reported.
    fn give_prepared(&mut self) -> Result<(), ProjectionError> {
        let (Some(key), Some(sources)) = (self.key, self.sources.take()) else {
            return Err(ProjectionError::Unidentified);
        };
        let request = &mut self.request;
        let mut plan = ProjectionPlan::new();
        let partial = request.partial.as_ref();
        plan.prepare(
            &self.resolution,
            &*sources,
            &request.types,
            PlanOptions {
                identities: request.options.identities,
                roots: partial.map(|partial| &*partial.roots),
                projected: partial.map(|partial| &*partial.projected),
            },
        )?;
        let (roots, projected, revision) = match request.partial.take() {
            Some(partial) => {
                // Sorted here, off the frame: the node merges them as they are.
                let mut roots = partial.roots.to_vec();
                roots.sort_unstable();
                roots.dedup();
                (roots, Some(partial.projected), Some(partial.revision))
            }
            None => (Vec::new(), None, None),
        };
        self.back.give(
            request.track,
            TrackWork::Prepared(Box::new(PreparedProjection {
                document: key,
                sources,
                resolution: core::mem::take(&mut self.resolution),
                plan,
                types: Arc::clone(&request.types),
                options: request.options,
                roots,
                projected,
                revision,
                report: core::mem::take(&mut self.report),
            })),
        );
        Ok(())
    }

    /// The report of what was read so far — the document loaded, then each source read, a
    /// source that could not be read included — each remark with the document it lies in.
    fn tally(&mut self) {
        let request = &self.request;
        self.report = LoadReport::of(&self.read, &request.not_hosted, request.max_reported_errors);
        for (document, read) in &self.sources_read {
            self.report.add(
                (*document, read),
                &request.not_hosted,
                request.max_reported_errors,
            );
        }
    }

    /// The report of what was read so far (`tally`); refused for a document played with errors
    /// when `scene.load.on_error` is `fail`.
    fn judge(&mut self) -> Result<(), ProjectionError> {
        self.tally();
        let request = &self.request;
        let play = matches!(request.options.mode, ProjectionMode::Play);
        if play && matches!(request.on_error, OnError::Fail) && self.report.errors > 0 {
            // The report is whole: the refusal gives it as it is.
            self.tallied = true;
            return Err(ProjectionError::LoadFailed {
                errors: self.report.errors,
            });
        }
        Ok(())
    }

    /// Says that the loading ended before reaching its track, once: for objects of a document
    /// already open, to the track itself, whose node waits for it (`PrepareFailed`); for a
    /// whole document, to the command that asked it.
    fn refuse(&mut self, refusal: Option<ProjectionError>) {
        if matches!(self.stage, Stage::Done) {
            return;
        }
        self.stage = Stage::Done;
        // The jobs that help it end at their next block.
        if let Some(slices) = self.slices.take() {
            slices.stop();
        }
        if let Some(document) = self.partial_of {
            // What it held goes before its word: nothing of it outlives its end.
            self.request.partial = None;
            self.sources = None;
            self.back.give(
                self.request.track,
                TrackWork::PrepareFailed {
                    document,
                    error: refusal,
                },
            );
            return;
        }
        // The report says all that was read, the sources with the document loaded.
        let refusal = refusal.map(|error| {
            if !self.tallied {
                self.tally();
            }
            (error, core::mem::take(&mut self.report))
        });
        self.back.failed(self.request.track, refusal);
    }
}

impl SteppedJob for LoadJob {
    fn step(&mut self, ctx: &TaskContext<'_>) -> JobStep {
        if ctx.is_cancelled() {
            self.refuse(None);
            return JobStep::Done;
        }
        match self.advance(ctx) {
            Ok(false) => JobStep::Continue,
            Ok(true) => JobStep::Done,
            Err(error) => {
                t3dd_journal::journal!(
                    warn,
                    crate::CHANNEL,
                    "{}: a loading for the track {} stopped",
                    error.code(),
                    self.request.track
                );
                self.refuse(Some(error));
                JobStep::Done
            }
        }
    }

    fn name(&self) -> &'static str {
        "scene.load"
    }
}

impl Drop for LoadJob {
    /// A job dropped before its end (the scheduler stopped) still says it ended.
    fn drop(&mut self) {
        self.refuse(None);
    }
}
