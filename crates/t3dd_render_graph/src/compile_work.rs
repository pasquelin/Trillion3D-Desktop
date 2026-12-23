//! The compilation of a form in a work of the background (`docs/specs/P3-rendu-3d-editeur-et-personnages/012-graphe-de-rendu/002-architecture.md` §3.7,
//! amendment 3): the module posts it at its point of service with a copy of the declarations of
//! the output and what the compilation reads (`CompileInput`, the source of the footprints on the device of the output),
//! the scheduler plays it off every image and off the service lot, and its end comes back at node
//! S3, where the module makes the objects of the form, binds it and makes the graph of its image.
//! The work touches neither the world nor an object of the card: it asks the device the size of
//! each resource, its gate held for the time of a question only, never of the compilation.

use std::sync::Arc;

use t3dd_base::{EngineError, MonotonicClock};
use t3dd_module::{
    BackgroundContext, BackgroundEnd, BackgroundStep, BackgroundTicket, BackgroundWork,
    JobPriority, JobTraits,
};

use crate::compile::{CompileInput, CompiledRenderGraph, FootprintSource, compile};
use crate::declare::PassSet;
use crate::error::RenderGraphError;
use crate::graphs::SHAPE_WORDS;
use crate::policy::ArenaScope;

/// Fixed (format): the name of the work, as `module.background.list` shows it.
const WORK_NAME: &str = "render_graph.compile";

/// The compilation of the form of one output, posted by the module: what it reads, and, once it
/// ran, the form or the refusal and how long it took.
pub struct CompileWork {
    /// The contributions of the output, shared with it until its next deposit (amendment 4);
    /// let go as soon as it ran, so that a deposit before its end is taken copies nothing.
    sets: Option<Arc<Vec<PassSet>>>,
    order: CompileOrder,
    form: Option<Result<CompiledRenderGraph, RenderGraphError>>,
    took_ns: u64,
}

impl core::fmt::Debug for CompileWork {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("CompileWork")
            .field("sets", &self.sets.as_ref().map_or(0, |sets| sets.len()))
            .field("priority", &self.order.priority)
            .field("ran", &self.form.is_some())
            .finish_non_exhaustive()
    }
}

/// What the module gives a compilation at its post, read at its point of service.
pub(crate) struct CompileOrder {
    pub(crate) input: CompileInput,
    /// Its own source, on the device of its output.
    pub(crate) footprints: Box<dyn FootprintSource + Send + Sync>,
    pub(crate) words: [u64; SHAPE_WORDS],
    pub(crate) capacity: [u32; t3dd_gpu::EXTENT_AXES],
    pub(crate) scope: ArenaScope,
    pub(crate) priority: JobPriority,
    pub(crate) clock: MonotonicClock,
}

/// What a compilation gave back, taken out of its work at its end.
pub(crate) struct CompileResult {
    pub(crate) form: Option<Result<CompiledRenderGraph, RenderGraphError>>,
    pub(crate) took_ns: u64,
    pub(crate) words: [u64; SHAPE_WORDS],
    pub(crate) capacity: [u32; t3dd_gpu::EXTENT_AXES],
    pub(crate) scope: ArenaScope,
}

impl CompileWork {
    /// The work of the contributions `sets` and of `order`, not run yet.
    pub(crate) const fn new(sets: Arc<Vec<PassSet>>, order: CompileOrder) -> Self {
        Self {
            sets: Some(sets),
            order,
            form: None,
            took_ns: 0,
        }
    }

    /// The traits it is posted with (amendment 3 point 7): one indivisible calculation, which
    /// never blocks, and is not the creation of a pipeline.
    pub(crate) const fn traits(&self) -> JobTraits {
        JobTraits {
            priority: self.order.priority,
            blocking: false,
            indivisible: true,
            preparation: false,
        }
    }

    /// What it gave back, the work dropped: its source of the footprints let go here — its
    /// contributions went when it ran (`run`).
    pub(crate) fn into_result(self) -> CompileResult {
        CompileResult {
            form: self.form,
            took_ns: self.took_ns,
            words: self.order.words,
            capacity: self.order.capacity,
            scope: self.order.scope,
        }
    }

    /// The work itself, as its step runs it and the fake poster of the tests: cancelled, nothing
    /// is compiled; otherwise the form, or its refusal, and how long it took on the clock of the
    /// engine.
    ///
    /// The contributions are let go here, run or not — after the time is read, off the time it
    /// counts —: the output that deposits again before the end is taken writes its own in place.
    pub(crate) fn run(&mut self, cancelled: bool) {
        let Some(sets) = self.sets.take() else {
            return;
        };
        if cancelled {
            return;
        }
        let _zone = t3dd_profiling::cpu_zone!("render_graph.compile");
        let order = &self.order;
        let began = order.clock.now();
        self.form = Some(compile(&sets, &order.input, order.footprints.as_ref()));
        self.took_ns = order.clock.now().saturating_since(began).0;
    }
}

impl BackgroundWork for CompileWork {
    fn step(&mut self, ctx: &BackgroundContext<'_>) -> BackgroundStep {
        self.run(ctx.is_cancelled());
        BackgroundStep::Done
    }

    fn name(&self) -> &'static str {
        WORK_NAME
    }
}

/// What posts a compilation and cancels it while it rests: the opener of the module, a fake of
/// the tests.
pub trait CompilePoster {
    /// Posts `work` with `traits`: its ticket.
    ///
    /// # Errors
    ///
    /// What the host refused: `module.background_busy`, `task.job_table_full`, `task.stopping`,
    /// `task.owner_revoked`.
    fn post(
        &mut self,
        work: Box<CompileWork>,
        traits: JobTraits,
    ) -> Result<BackgroundTicket, EngineError>;

    /// Cancels the work of `ticket` only while no step of it ran: whether it was.
    fn cancel_idle(&mut self, ticket: BackgroundTicket) -> bool;
}

/// How a compilation ended, as the module takes it back.
#[derive(Debug)]
pub enum CompileEnd {
    /// It ran: the form or its refusal is in the work.
    Finished(Box<CompileWork>),
    /// Cancelled — by the module while it rested, or by `module.background.cancel` —: nothing it
    /// holds is used.
    Cancelled(Box<CompileWork>),
    /// It panicked, or the scheduler let it go as it stopped.
    Interrupted,
}

impl CompileEnd {
    /// The end of a work of the background as a compilation: `None` for a work of another type.
    pub fn of(end: BackgroundEnd) -> Option<Self> {
        let downcast = |work: Box<dyn BackgroundWork>| {
            let work: Box<dyn core::any::Any> = work;
            work.downcast::<CompileWork>().ok()
        };
        match end {
            BackgroundEnd::Finished(work) => downcast(work).map(Self::Finished),
            BackgroundEnd::Cancelled(work) => downcast(work).map(Self::Cancelled),
            BackgroundEnd::Interrupted => Some(Self::Interrupted),
        }
    }
}

/// The poster of the tests and what it shares with them: kept apart from any shipped build.
#[cfg(test)]
pub(crate) mod fake {
    use t3dd_base::{EngineError, ErrorCode};
    use t3dd_module::{BackgroundTicket, JobTraits};
    use t3dd_tasks::GraphCompiler;

    use super::{CompileEnd, CompilePoster, CompileWork};
    use crate::graphs::{RenderGraphs, ServeReport};

    /// A work posted to the fake.
    pub(crate) struct Posted {
        pub(crate) ticket: BackgroundTicket,
        pub(crate) work: Box<CompileWork>,
        pub(crate) traits: JobTraits,
        /// Whether its step began: a cancel at rest answers false.
        pub(crate) started: bool,
    }

    /// The poster of the tests: it keeps the works posted, refuses with a code asked, and says
    /// whether a work began.
    #[derive(Default)]
    pub(crate) struct FakePoster {
        pub(crate) posted: Vec<Posted>,
        /// The works its cancels at rest took: each to hand back `Cancelled`.
        pub(crate) cancelled: Vec<(BackgroundTicket, Box<CompileWork>)>,
        /// The code each post is refused with, while it is set.
        pub(crate) refuse: Option<ErrorCode>,
        /// The posts asked, refused or not.
        pub(crate) asked: u32,
        /// The works it holds at most: past them, a post is refused `module.background_busy`.
        pub(crate) cap: Option<usize>,
        /// The cancels at rest asked, with their tickets.
        pub(crate) cancels: Vec<BackgroundTicket>,
        /// The number of post of the last ticket it gave.
        pub(crate) next: u32,
    }

    impl CompilePoster for FakePoster {
        fn post(
            &mut self,
            work: Box<CompileWork>,
            traits: JobTraits,
        ) -> Result<BackgroundTicket, EngineError> {
            self.asked += 1;
            let full = self.cap.is_some_and(|cap| self.posted.len() >= cap);
            let refused = if full {
                Some(t3dd_module::codes::BACKGROUND_BUSY)
            } else {
                self.refuse
            };
            if let Some(code) = refused {
                return Err(EngineError::new(
                    code,
                    t3dd_base::message!("the fake poster refused the post"),
                ));
            }
            self.next += 1;
            let ticket = t3dd_module::test_support::ticket(0, self.next);
            self.posted.push(Posted {
                ticket,
                work,
                traits,
                started: false,
            });
            Ok(ticket)
        }

        fn cancel_idle(&mut self, ticket: BackgroundTicket) -> bool {
            self.cancels.push(ticket);
            let Some(at) = self
                .posted
                .iter()
                .position(|posted| posted.ticket == ticket && !posted.started)
            else {
                return false;
            };
            let posted = self.posted.remove(at);
            self.cancelled.push((posted.ticket, posted.work));
            true
        }
    }

    impl FakePoster {
        /// A poster that refuses every post with `code`, while its refusal is set.
        pub(crate) fn refusing(code: ErrorCode) -> Self {
            Self {
                refuse: Some(code),
                ..Self::default()
            }
        }

        /// The oldest work posted, run here as its step would: its ticket and its end.
        pub(crate) fn play_first(&mut self) -> Option<(BackgroundTicket, CompileEnd)> {
            if self.posted.is_empty() {
                return None;
            }
            let mut posted = self.posted.remove(0);
            posted.work.run(false);
            Some((posted.ticket, CompileEnd::Finished(posted.work)))
        }

        /// Marks the work of `ticket` begun: a cancel at rest of it answers false.
        pub(crate) fn start(&mut self, ticket: BackgroundTicket) {
            for posted in &mut self.posted {
                if posted.ticket == ticket {
                    posted.started = true;
                }
            }
        }

        /// The work of `ticket` taken out to run elsewhere, begun.
        pub(crate) fn take(&mut self, ticket: BackgroundTicket) -> Option<Box<CompileWork>> {
            let at = self
                .posted
                .iter()
                .position(|posted| posted.ticket == ticket)?;
            Some(self.posted.remove(at).work)
        }
    }

    /// Serves `graphs` as the host would: the point of service, then every work it posted played
    /// and taken back, then the point of service again that each end calls; what was done, the
    /// reports together. For the tests that serve and take a form in one call.
    pub(crate) fn serve_through(
        graphs: &mut RenderGraphs,
        compiler: &GraphCompiler,
        now_ns: u64,
    ) -> ServeReport {
        let mut poster = FakePoster::default();
        let mut report = graphs.serve(compiler, now_ns, &mut poster);
        while let Some((ticket, end)) = poster.play_first() {
            add(
                &mut report,
                graphs.compile_ended(ticket, end, compiler, now_ns),
            );
            add(&mut report, graphs.serve(compiler, now_ns, &mut poster));
        }
        report
    }

    /// Adds what `other` did to `report`.
    fn add(report: &mut ServeReport, other: ServeReport) {
        report.applied += other.applied;
        report.posted += other.posted;
        report.compiled += other.compiled;
        report.rebound += other.rebound;
        report.failed += other.failed;
        report.arenas += other.arenas;
        report.arenas_released += other.arenas_released;
        report.codes_taken += other.codes_taken;
    }
}

#[cfg(test)]
mod tests {
    use core::sync::atomic::{AtomicU32, Ordering};
    use std::sync::Arc;

    use t3dd_base::MonotonicClock;
    use t3dd_module::{BackgroundEnd, BackgroundStep, BackgroundWork, JobPriority};

    use super::{CompileEnd, CompileOrder, CompileWork};
    use crate::compile::{CompileInput, Footprint, FootprintSource};
    use crate::error::RenderGraphError;
    use crate::graphs::SHAPE_WORDS;
    use crate::policy::ArenaScope;

    /// A source of footprints that counts its calls.
    struct Counted(Arc<AtomicU32>);

    impl FootprintSource for Counted {
        fn footprint(
            &self,
            _shape: &crate::compile::ResourceShape,
        ) -> Result<Footprint, RenderGraphError> {
            self.0.fetch_add(1, Ordering::AcqRel);
            Ok(Footprint { bytes: 1, align: 1 })
        }
    }

    /// A compilation of one transient, its footprints counted by `calls`.
    fn work(calls: &Arc<AtomicU32>) -> CompileWork {
        work_of(calls, declarations())
    }

    /// The contributions of one transient.
    fn declarations() -> Arc<Vec<crate::declare::PassSet>> {
        let mut builder = crate::declare::PassSetBuilder::new(crate::declare::ContributionId(1), 0);
        let scene = builder.texture(
            t3dd_base::test_support::name_key("scene"),
            &crate::declare::DeclaredTextureDesc {
                extent: crate::declare::Extent::Explicit([4, 4]),
                format: t3dd_gpu::TextureFormat::Rgba8Unorm,
                mips: 1,
                layers: 1,
                samples: 1,
            },
        );
        builder
            .export_texture(
                scene,
                crate::declare::Use::Sampled(crate::declare::ReadStage::Fragment),
            )
            .unwrap_or_else(|error| panic!("{error}"));
        crate::test_kit::clear_pass(
            &mut builder,
            "draw",
            scene,
            crate::nodes_tests::Clear::stamped(&Arc::default(), 0),
        );
        Arc::new(vec![crate::test_kit::declared(builder)])
    }

    /// The compilation of the contributions `sets`, its footprints counted by `calls`.
    fn work_of(calls: &Arc<AtomicU32>, sets: Arc<Vec<crate::declare::PassSet>>) -> CompileWork {
        CompileWork::new(
            sets,
            CompileOrder {
                input: CompileInput {
                    capacity: [16, 16],
                    ..crate::image_tests::small_input(t3dd_gpu::ApiFamily::Vulkan)
                },
                footprints: Box::new(Counted(Arc::clone(calls))),
                words: [0; SHAPE_WORDS],
                capacity: [16, 16],
                scope: ArenaScope::Device,
                priority: JobPriority::Interactive,
                clock: MonotonicClock::start(),
            },
        )
    }

    /// A work of another type.
    struct Other;

    impl BackgroundWork for Other {
        fn step(&mut self, _ctx: &t3dd_module::BackgroundContext<'_>) -> BackgroundStep {
            BackgroundStep::Done
        }
    }

    /// The end of a work of the background comes back as a compilation by a comparison of the
    /// identity of its type; a work of another type is refused. Fault seen failing: the
    /// conversion that takes any work, `Other` taken for a compilation.
    #[test]
    fn a_compilation_end_downcasts_to_its_work() {
        let calls = Arc::default();
        let finished = CompileEnd::of(BackgroundEnd::Finished(Box::new(work(&calls))));
        assert!(matches!(finished, Some(CompileEnd::Finished(_))));
        let cancelled = CompileEnd::of(BackgroundEnd::Cancelled(Box::new(work(&calls))));
        assert!(matches!(cancelled, Some(CompileEnd::Cancelled(_))));
        assert!(matches!(
            CompileEnd::of(BackgroundEnd::Interrupted),
            Some(CompileEnd::Interrupted)
        ));
        assert!(CompileEnd::of(BackgroundEnd::Finished(Box::new(Other))).is_none());
        assert!(CompileEnd::of(BackgroundEnd::Cancelled(Box::new(Other))).is_none());
    }

    /// A work that reads its cancel at the head of its step compiles nothing: its source of
    /// footprints is never asked, and it holds no form. Fault seen failing: the read of the cancel
    /// taken out of `run`; the source is asked.
    #[test]
    fn a_cancelled_work_compiles_nothing() {
        let calls = Arc::new(AtomicU32::new(0));
        let mut cancelled = work(&calls);
        cancelled.run(true);
        assert_eq!(calls.load(Ordering::Acquire), 0);
        assert!(cancelled.into_result().form.is_none());
        let mut ran = work(&calls);
        ran.run(false);
        assert!(
            calls.load(Ordering::Acquire) > 0,
            "the work runs when not cancelled"
        );
        assert!(matches!(ran.into_result().form, Some(Ok(_))));
    }

    /// A work lets its contributions go as soon as it ran, cancelled or not: the output that
    /// deposits before its end is taken holds them alone and copies nothing. Fault seen failing:
    /// the contributions held until the end is taken, two holders after the run.
    #[test]
    fn a_work_lets_its_contributions_go_once_it_ran() {
        let calls = Arc::new(AtomicU32::new(0));
        for cancelled in [false, true] {
            let sets = declarations();
            let mut work = work_of(&calls, Arc::clone(&sets));
            assert_eq!(Arc::strong_count(&sets), 2);
            work.run(cancelled);
            assert_eq!(Arc::strong_count(&sets), 1, "cancelled: {cancelled}");
        }
    }
}
