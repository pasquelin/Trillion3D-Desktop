//! The game measured: the engine of a shipped game started by its facade, with one module that
//! dates the steps of the start it sees, then waits for the two measures of the machine the start
//! leaves to the background: the calibration of the stopwatch and the saturation of the copies.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use bench_runner::ParamsReader;
use serde_json::{Value, json};
use t3dd_alloc::AllocatorChoice;
use t3dd_base::{
    EngineError, HostKind, HostProfile, HostSet, ModuleName, MonotonicClock, NO_MODULES,
    NanoDuration, Nanos, ThreadStopwatch,
};
use t3dd_command::{CallRequest, CallSource, Grants, Registry};
use t3dd_engine::EngineBuilder;
use t3dd_module::{
    BuildMark, ModuleDeclarations, ModuleDefinition, PrepareContext, PreparedModule, PresentModule,
    RunningModule, ServiceContext, StartOutput, StopContext,
};

use crate::fields;

/// The command that says what the engine knows of its machine.
const INFO: &str = "engine.info";
/// The command that stops the game.
const STOP: &str = "engine.stop";
/// The field of the answer of [`INFO`]: the threads past which a copy saturates.
const SATURATION: &str = "copy_saturation_threads";
/// Fixed (format): the milliseconds of a second.
const MILLIS: f64 = 1e3;
/// Fixed (structure): how often the module looks at the two measures, which dates their end to
/// this much: a hundredth of the calibration at its longest.
const LOOK: NanoDuration = NanoDuration::from_millis(2);

/// The entry of the program, and the most its measures are waited for.
static ASKED: OnceLock<(Instant, Duration)> = OnceLock::new();
/// What the module dated, and why it gave up, if it did.
static SEEN: Mutex<(BTreeMap<&str, Value>, Option<String>)> = Mutex::new((BTreeMap::new(), None));

/// Starts the game, and gives what its module saw once it stopped. `entered` is the entry of the
/// program.
pub fn run(
    reader: &ParamsReader<'_>,
    entered: Instant,
    allocator: AllocatorChoice,
) -> Result<Value, String> {
    let limit = reader.millis(fields::WAIT_LIMIT_MS)?;
    let cache = reader.text(fields::CACHE)?;
    ASKED
        .set((entered, limit))
        .map_err(|_| "one launch measures one start".to_owned())?;
    let _status = EngineBuilder::new(HostKind::Game, HostProfile::ShippedGame)
        .modules(MODULES, NO_MODULES, MARK)
        .arguments(vec![format!("--fact=os.user_cache_dir={cache}")])
        .allocator(allocator)
        .run_to_exit();
    let (seen, why) = std::mem::take(&mut *SEEN.lock().unwrap_or_else(PoisonError::into_inner));
    match why {
        Some(why) => Err(why),
        None if seen.contains_key(fields::COPIES_MS) => Ok(json!(seen)),
        None => Err("the engine stopped before the end of the measure".to_owned()),
    }
}

/// Dates `step` from the entry of the program, the first time it is seen.
fn date(step: &'static str) {
    if let Some((entered, _)) = ASKED.get() {
        let after = entered.elapsed().as_secs_f64() * MILLIS;
        let mut seen = SEEN.lock().unwrap_or_else(PoisonError::into_inner);
        seen.0.entry(step).or_insert_with(|| json!(after));
    }
}

/// The module of the bench.
#[derive(Debug)]
struct StartWatch;

static WATCH: StartWatch = StartWatch;

impl ModuleDefinition for StartWatch {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        date(fields::DECLARED_MS);
        Ok(ModuleDeclarations::new())
    }

    fn prepare(
        &self,
        context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        context.opener().request_service();
        Ok(Box::new(Prepared {
            commands: context.shared_commands(),
            clock: context.clock(),
        }))
    }
}

/// The module prepared.
struct Prepared {
    commands: Arc<Registry>,
    clock: MonotonicClock,
}

impl PreparedModule for Prepared {
    fn install(
        self: Box<Self>,
        _context: &mut ServiceContext<'_>,
        _output: &mut StartOutput,
    ) -> Result<Box<dyn RunningModule>, EngineError> {
        date(fields::INSTALLED_MS);
        Ok(Box::new(Running {
            next_look: Some(self.clock.now()),
            commands: self.commands,
            clock: self.clock,
        }))
    }
}

/// The module in service, until both measures are seen done.
struct Running {
    commands: Arc<Registry>,
    clock: MonotonicClock,
    next_look: Option<Nanos>,
}

impl Running {
    /// The answer to the command `name`, when it comes at once.
    fn answer(&self, name: &str) -> Option<Value> {
        let mut source = CallSource::interface(self.commands.take_source_number()?);
        source.set_grants(Grants::interface().grant_all());
        let envelope = self
            .commands
            .call(&mut source, CallRequest::json(name, "{}"))
            .ready()?;
        serde_json::from_str(&envelope.to_json(&self.commands)).ok()
    }

    /// The threads past which a copy saturates, once the engine tells them.
    fn saturation(&self) -> Option<u64> {
        let info = self.answer(INFO)?;
        // A whole number of 64 bits is written as a text.
        info["result"][SATURATION].as_str()?.parse().ok()
    }

    /// Whether the wait is over: both measures seen done, or the limit passed.
    fn over(&self) -> bool {
        let calibrated = ThreadStopwatch::calibrated();
        if calibrated {
            date(fields::CALIBRATED_MS);
        }
        let saturation = self.saturation();
        let told = saturation.is_some();
        if let Some(threads) = saturation {
            date(fields::COPIES_MS);
            let mut seen = SEEN.lock().unwrap_or_else(PoisonError::into_inner);
            seen.0.insert(fields::COPIES_THREADS, json!(threads));
        }
        if calibrated && told {
            return true;
        }
        let late = ASKED
            .get()
            .is_none_or(|(entered, limit)| entered.elapsed() > *limit);
        if late {
            let mut seen = SEEN.lock().unwrap_or_else(PoisonError::into_inner);
            seen.1 = Some(format!(
                "past the limit of the wait: stopwatch calibrated: {calibrated}, saturation of \
                 the copies told: {told}"
            ));
        }
        late
    }
}

impl RunningModule for Running {
    t3dd_module::trims_nothing!();

    fn serve(&mut self, _context: &mut ServiceContext<'_>) {
        if self.next_look.is_none() {
            return;
        }
        date(fields::SERVED_MS);
        self.next_look = if self.over() {
            let _ = self.answer(STOP);
            None
        } else {
            Some(self.clock.now().saturating_add(LOOK))
        };
    }

    fn service_due(&self) -> Option<Nanos> {
        self.next_look
    }

    fn stop(self: Box<Self>, _context: &mut StopContext<'_>) {}
}

/// The one module of the game.
static MODULES: &[&PresentModule] = &[&PresentModule::new(
    ModuleName("bench_start"),
    &[],
    HostSet::of(&[HostKind::Game]),
    &WATCH,
)];

/// No list of modules is generated for this program.
const MARK: BuildMark = BuildMark("");
