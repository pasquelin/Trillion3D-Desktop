//! The loading of a document, a job in steps (docs/design/scene.md §3.12, steps 3 to 6): the
//! text cut into blocks, the header read, then the blocks read **one at a time**, the job giving
//! way as soon as the scheduler asks (`should_yield`, looked at after each block, never inside
//! one); then the hierarchy built, the document resolved, its projection planned. It owns its
//! inputs and its outputs, touches no world, does no input or output — the text is read before
//! it, by a task of the service family — and reads `is_cancelled` between two steps. Its end
//! goes to the track it projects into (`WorkReturn`), whose scene node reserves the handles.

use std::sync::Arc;

use t3dd_base::{HasErrorCode, TrackId};
use t3dd_command::JobStep;
use t3dd_ecs::FrozenTypes;
use t3dd_tasks::{SteppedJob, TaskContext};

use crate::compose::{ResolveContext, ResolveLimits, Resolution, Resolver};
use crate::document::{Document, DocumentLimits, DocumentRead, DocumentReading};
use crate::format::syntax::{Blocks, DocumentFormat, cut_blocks};
use crate::format::{ReadReport, RecordReader};
use crate::load::hosts::ModulesNotHosted;
use crate::load::report::LoadReport;
use crate::migrate::MigrationRegistry;
use crate::project::{
    PlanOptions, PreparedProjection, ProjectionError, ProjectionMode, ProjectionOptions,
    ProjectionPlan, ProjectionSources, TrackWork, WorkReturn,
};
use crate::settings::OnError;

/// What a loading reads, owned by its job.
pub struct LoadRequest {
    /// The track the document is projected into.
    pub track: TrackId,
    /// The text of the document, read before the job.
    pub text: String,
    /// The documents its compositions read, already open.
    pub sources: Vec<Document>,
    /// The types of the world it is projected into, frozen.
    pub types: FrozenTypes,
    /// The migration steps of the present modules.
    pub migrations: Arc<MigrationRegistry>,
    /// The bounds of the reading and of the resolution.
    pub document_limits: DocumentLimits,
    /// The bounds of the resolution.
    pub resolve_limits: ResolveLimits,
    /// How it is projected.
    pub options: ProjectionOptions,
    /// What a loading in play does with an error (`scene.load.on_error`).
    pub on_error: OnError,
    /// The most errors reported in detail (`scene.load.max_reported_errors`).
    pub max_reported_errors: u32,
    /// The modules the host does not take.
    pub not_hosted: ModulesNotHosted,
}

/// Where a loading stands.
enum Stage {
    /// The text to cut and its header to read.
    Head,
    /// The blocks of the objects, from `next`.
    Blocks { next: usize, format: DocumentFormat },
    /// Every block read: the hierarchy, the resolution, the plan.
    Prepare,
    /// Its end given.
    Done,
}

/// The loading of one document, in steps.
pub struct LoadJob {
    request: LoadRequest,
    stage: Stage,
    document: Document,
    reading: DocumentReading,
    reader: RecordReader,
    read: ReadReport,
    blocks: Blocks,
    back: Box<dyn WorkReturn>,
}

impl LoadJob {
    /// The loading of `request`, its end given by `back`.
    pub fn new(request: LoadRequest, back: Box<dyn WorkReturn>) -> Self {
        Self {
            request,
            stage: Stage::Head,
            document: Document::new(),
            reading: DocumentReading::new(),
            reader: RecordReader::new(),
            read: ReadReport::new(),
            blocks: Blocks::new(),
            back,
        }
    }

    /// One step. Whether the loading is done.
    fn advance(&mut self, ctx: &TaskContext<'_>) -> Result<bool, ProjectionError> {
        let context = DocumentRead {
            types: &self.request.types,
            migrations: &self.request.migrations,
            limits: self.request.document_limits,
        };
        let text = self.request.text.as_str();
        loop {
            match self.stage {
                Stage::Head => {
                    cut_blocks(text, &mut self.blocks);
                    let format = self.document.begin_reading(
                        (text, &self.blocks),
                        &mut self.reading,
                        &context,
                        (&mut self.reader, &mut self.read),
                    )?;
                    self.stage = Stage::Blocks { next: 0, format };
                }
                Stage::Blocks { next, format } => {
                    let Some(block) = self.blocks.objects.get(next..=next) else {
                        self.stage = Stage::Prepare;
                        continue;
                    };
                    self.document.read_blocks(
                        (text, block, format),
                        &mut self.reading,
                        &context,
                        (&mut self.reader, &mut self.read),
                    )?;
                    self.stage = Stage::Blocks {
                        next: next + 1,
                        format,
                    };
                }
                Stage::Prepare => {
                    self.document
                        .finish_reading(&mut self.reading, &context, &mut self.read);
                    self.prepare()?;
                    self.stage = Stage::Done;
                    return Ok(true);
                }
                Stage::Done => return Ok(true),
            }
            if ctx.should_yield() {
                return Ok(false);
            }
        }
    }

    /// The document read: its report judged, then resolved and planned, and given to the
    /// track.
    fn prepare(&mut self) -> Result<(), ProjectionError> {
        let request = &self.request;
        let report = LoadReport::of(&self.read, &request.not_hosted, request.max_reported_errors);
        let play = matches!(request.options.mode, ProjectionMode::Play);
        if play && matches!(request.on_error, OnError::Fail) && report.errors > 0 {
            return Err(ProjectionError::LoadFailed {
                errors: report.errors,
            });
        }
        let key = self
            .document
            .key()
            .ok_or(ProjectionError::Unidentified)?;
        let mut sources = ProjectionSources::new(core::mem::take(&mut self.document));
        for source in core::mem::take(&mut self.request.sources) {
            sources.push(source);
        }
        let request = &self.request;
        let mut resolution = Resolution::new();
        Resolver::new().resolve(
            key,
            &ResolveContext {
                sources: &sources,
                types: &request.types,
                migrations: &request.migrations,
                limits: request.resolve_limits,
                expanded: &[],
            },
            &mut resolution,
        )?;
        let mut plan = ProjectionPlan::new();
        plan.prepare(
            &resolution,
            &sources,
            &request.types,
            PlanOptions {
                identities: request.options.identities,
                roots: None,
                projected: None,
            },
        )?;
        self.back.give(
            request.track,
            TrackWork::Prepared(Box::new(PreparedProjection {
                document: key,
                sources,
                resolution,
                plan,
                types: request.types.clone(),
                options: request.options,
                roots: Vec::new(),
                report,
            })),
        );
        Ok(())
    }
}

impl SteppedJob for LoadJob {
    fn step(&mut self, ctx: &TaskContext<'_>) -> JobStep {
        if ctx.is_cancelled() {
            self.back.failed(self.request.track, None);
            return JobStep::Done;
        }
        match self.advance(ctx) {
            Ok(false) => JobStep::Continue,
            Ok(true) => JobStep::Done,
            Err(error) => {
                t3dd_journal::journal!(
                    warn,
                    "scene",
                    "{}: a loading for the track {} stopped",
                    error.code(),
                    self.request.track
                );
                let report = LoadReport::of(
                    &self.read,
                    &self.request.not_hosted,
                    self.request.max_reported_errors,
                );
                self.back
                    .failed(self.request.track, Some((error, report)));
                JobStep::Done
            }
        }
    }

    fn name(&self) -> &'static str {
        "scene.load"
    }
}
