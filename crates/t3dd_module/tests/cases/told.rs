//! What node S3 tells (docs/design/core.md §3.7): the core first, then each module running, of
//! the sets of settings a pass changed — each module of its own sets only —; and each module of
//! the facts it reads that changed — by their declared names, a family by its pattern —, at its
//! installation of those that changed while it was prepared; the facts a module gives go absent
//! with its life; the facts a rank published are read by the next rank.

use core::cell::RefCell;
use core::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use t3dd_base::test_support::Outcome;

use super::common::{
    DIRECTORY, ask, closed, commands, installed, prepared_host, present, put_facts, scheduler,
    serve_with, settings_service, until, values, world, write_setting,
};
use super::settings::TunedSettings;
use super::threads::LingerSettings;
use t3dd_alloc::{TrimReport, TrimScope};
use t3dd_base::{EngineError, MonotonicClock, TrackId};
use t3dd_module::{
    ModuleDeclarations, ModuleDefinition, ModuleHost, ModuleState, PrepareContext, PrepareInputs,
    PreparedModule, PresentModule, RunningModule, ServeReport, ServiceContext, StartOutput,
    StopContext,
};
use t3dd_settings::commands::SettingsService;
use t3dd_settings::{
    FactSet, FactValue, FieldBits, SettingSetDecl, SettingSetValue, SettingValue, SettingsRegistry,
};

/// The fact the tellers read: one that changes while the program runs.
const READ_FACT: &str = "power.thermal_state";
/// A fact that changes and that no teller reads.
const UNREAD_FACT: &str = "cpu.allowed_units";
/// The family the tellers read, and a member of it.
const FAMILY: &str = "platform.a11y.*";
const MEMBER: &str = "platform.a11y.reduce_motion";

/// What one teller of the tests was told, and in which order with the core.
struct Told {
    /// Its calls of `settings_changed`.
    settings: AtomicUsize,
    /// The names each call of `facts_changed` gave, and the value of the fact read it saw.
    facts: Mutex<Vec<(Vec<&'static str>, FactValue)>>,
    /// The tellers and the core, in the order they were told of a set.
    order: Option<&'static Mutex<Vec<&'static str>>>,
}

impl Told {
    const fn new(order: Option<&'static Mutex<Vec<&'static str>>>) -> Self {
        Self {
            settings: AtomicUsize::new(0),
            facts: Mutex::new(Vec::new()),
            order,
        }
    }

    /// What `facts_changed` gave since the last call, taken.
    fn facts(&self) -> Vec<(Vec<&'static str>, FactValue)> {
        core::mem::take(&mut *self.facts.lock().unwrap_or_else(PoisonError::into_inner))
    }

    fn settings(&self) -> usize {
        self.settings.load(Ordering::Relaxed)
    }
}

/// Writes `who` in `order`.
fn note(order: Option<&Mutex<Vec<&'static str>>>, who: &'static str) {
    if let Some(order) = order {
        order
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(who);
    }
}

/// A module that declares the set `set` and reads the facts `reads`, and keeps what it is
/// told; its preparation keeps the value of the fact read it was handed.
struct Teller {
    name: &'static str,
    set: Option<&'static SettingSetDecl>,
    reads: &'static [&'static str],
    told: &'static Told,
}

impl ModuleDefinition for Teller {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        super::common::declaring(|declared| {
            if let Some(set) = self.set {
                declared.settings(set);
            }
            for &fact in self.reads {
                declared.reads_fact(fact);
            }
        })
    }

    fn prepare(
        &self,
        _context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        Ok(Box::new(Telling {
            name: self.name,
            told: self.told,
        }))
    }
}

/// A teller prepared, then running.
struct Telling {
    name: &'static str,
    told: &'static Told,
}

impl PreparedModule for Telling {
    fn install(
        self: Box<Self>,
        _ctx: &mut ServiceContext<'_>,
        _output: &mut StartOutput,
    ) -> Result<Box<dyn RunningModule>, EngineError> {
        Ok(self)
    }
}

impl RunningModule for Telling {
    fn trim(&mut self, _scope: TrimScope, _report: &mut TrimReport) {}

    fn settings_changed(
        &mut self,
        _set: &'static SettingSetDecl,
        _changed: &FieldBits,
        _values: &dyn SettingSetValue,
        _ctx: &mut ServiceContext<'_>,
    ) {
        self.told.settings.fetch_add(1, Ordering::Relaxed);
        note(self.told.order, self.name);
    }

    fn facts_changed(
        &mut self,
        changed: &[&'static str],
        facts: &FactSet,
        _ctx: &mut ServiceContext<'_>,
    ) {
        self.told
            .facts
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push((changed.to_vec(), facts.get(READ_FACT).clone()));
    }

    fn stop(self: Box<Self>, _context: &mut StopContext<'_>) {}
}

/// What the core of the tests was told: the ranks of each call, the width it read, and the
/// order it shares with the tellers.
struct CoreSeen {
    ranks: Mutex<Vec<Vec<usize>>>,
    width: AtomicU64,
    order: Option<&'static Mutex<Vec<&'static str>>>,
}

/// The application of the settings of the core of the tests.
struct CoreSink {
    seen: &'static CoreSeen,
}

impl t3dd_module::CoreSettingsSink for CoreSink {
    fn sets_changed(&mut self, sets: &[usize], registry: &SettingsRegistry) {
        self.seen
            .ranks
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(sets.to_vec());
        if let Some(tuned) = registry
            .current(TunedSettings::DECL, None)
            .and_then(|values| t3dd_reflect::value_as::<TunedSettings>(values))
        {
            self.seen
                .width
                .store(u64::from(tuned.width), Ordering::Relaxed);
        }
        note(self.seen.order, "core");
    }
}

/// The sets of the tests of the settings: the tuned one, and the lingering one.
const SETS: [(&str, &SettingSetDecl); 2] = [
    ("tuned", TunedSettings::DECL),
    ("linger", LingerSettings::DECL),
];

/// The width the tests write.
const WRITTEN_WIDTH: u64 = 24;

/// The rank of `set` in the registry of `service`, read while the pass that changed it is the
/// last.
fn rank_of(service: &SettingsService, set: &'static SettingSetDecl) -> Option<usize> {
    let registry = service.registry();
    (0..registry.set_count()).find(|&rank| {
        registry
            .changed_set(rank)
            .is_some_and(|(decl, _, _)| core::ptr::eq(decl, set))
    })
}

static ALONE_CORE: CoreSeen = CoreSeen {
    ranks: Mutex::new(Vec::new()),
    width: AtomicU64::new(0),
    order: None,
};

/// A host without any module is still the one taker of the sets a pass changed: its core is
/// told of the rank of the set changed, and reads the value written.
#[test]
fn a_host_without_modules_applies_a_core_setting() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    let mut service = settings_service(&SETS, &[], FactSet::new(), &[])?;
    let (mut host, mut world) = installed(&[], &mut service, &scheduler, &commands)?;
    host.set_core_settings(Box::new(CoreSink { seen: &ALONE_CORE }));
    let mut ctx = ServiceContext {
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    write_setting(
        &mut service,
        &commands,
        "tuned.width",
        SettingValue::Unsigned(WRITTEN_WIDTH),
    );
    let rank = rank_of(&service, TunedSettings::DECL).ok_or("the tuned set changed")?;
    serve_with(&mut host, &mut ctx, &mut service);
    let ranks = ALONE_CORE
        .ranks
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone();
    assert_eq!(ranks, [vec![rank]]);
    assert_eq!(ALONE_CORE.width.load(Ordering::Relaxed), WRITTEN_WIDTH);
    scheduler.stop();
    assert!(closed(host), "the host kept its board");
    Ok(())
}

static FIRST_ORDER: Mutex<Vec<&'static str>> = Mutex::new(Vec::new());
static FIRST_CORE: CoreSeen = CoreSeen {
    ranks: Mutex::new(Vec::new()),
    width: AtomicU64::new(0),
    order: Some(&FIRST_ORDER),
};
static FIRST_TOLD: Told = Told::new(Some(&FIRST_ORDER));
static FIRST_TELLER: Teller = Teller {
    name: "tuned",
    set: Some(TunedSettings::DECL),
    reads: &[],
    told: &FIRST_TOLD,
};
static P_FIRST_TELLER: PresentModule = present("tuned", &[], &FIRST_TELLER);

/// The core is told of a set changed before the module that declares it.
#[test]
fn core_settings_told_before_the_modules() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    let mut service = settings_service(&SETS, &[], FactSet::new(), &[])?;
    let (mut host, mut world) = installed(&[&P_FIRST_TELLER], &mut service, &scheduler, &commands)?;
    host.set_core_settings(Box::new(CoreSink { seen: &FIRST_CORE }));
    let mut ctx = ServiceContext {
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    FIRST_ORDER
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clear();
    write_setting(
        &mut service,
        &commands,
        "tuned.width",
        SettingValue::Unsigned(WRITTEN_WIDTH),
    );
    serve_with(&mut host, &mut ctx, &mut service);
    let order = FIRST_ORDER
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone();
    assert_eq!(order, ["core", "tuned"]);
    scheduler.stop();
    assert!(closed(host), "the host kept its board");
    Ok(())
}

static OWN_TUNED_TOLD: Told = Told::new(None);
static OWN_TUNED: Teller = Teller {
    name: "tuned",
    set: Some(TunedSettings::DECL),
    reads: &[],
    told: &OWN_TUNED_TOLD,
};
static OWN_LINGER_TOLD: Told = Told::new(None);
static OWN_LINGER: Teller = Teller {
    name: "linger",
    set: Some(LingerSettings::DECL),
    reads: &[],
    told: &OWN_LINGER_TOLD,
};
static P_OWN_TUNED: PresentModule = present("tuned", &[], &OWN_TUNED);
static P_OWN_LINGER: PresentModule = present("linger", &[], &OWN_LINGER);

/// A set changed is told to the module that declares it, and to no other module running.
#[test]
fn a_set_change_tells_only_its_module() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    let mut service = settings_service(&SETS, &[], FactSet::new(), &[])?;
    let (mut host, mut world) = installed(
        &[&P_OWN_TUNED, &P_OWN_LINGER],
        &mut service,
        &scheduler,
        &commands,
    )?;
    let mut ctx = ServiceContext {
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    let (tuned, linger) = (OWN_TUNED_TOLD.settings(), OWN_LINGER_TOLD.settings());
    write_setting(
        &mut service,
        &commands,
        "tuned.width",
        SettingValue::Unsigned(WRITTEN_WIDTH),
    );
    let report = serve_with(&mut host, &mut ctx, &mut service);
    assert_eq!(report.settings_told, 1, "{report:?}");
    assert_eq!(OWN_TUNED_TOLD.settings(), tuned + 1);
    assert_eq!(OWN_LINGER_TOLD.settings(), linger);
    scheduler.stop();
    assert!(closed(host), "the host kept its board");
    Ok(())
}

/// The facts of the launch of the tests of the facts: the fact read, the fact not read, and a
/// member of the family read.
fn launch_facts() -> FactSet {
    let mut facts = FactSet::new();
    facts.set(READ_FACT, FactValue::Text(Box::from("cool")));
    facts.set(UNREAD_FACT, FactValue::Unsigned(4));
    facts.set(MEMBER, FactValue::Bool(false));
    facts
}

/// The facts `name` holds `value`, the others as at the launch.
fn one_fact(name: &str, value: FactValue) -> FactSet {
    let mut facts = FactSet::new();
    facts.set(name, value);
    facts
}

/// The service of the tests of the facts: no set, the facts of the launch.
fn facts_service() -> Outcome<SettingsService> {
    settings_service(&[], &[], launch_facts(), &[])
}

static READER_TOLD: Told = Told::new(None);
static READER: Teller = Teller {
    name: "reader",
    set: None,
    reads: &[READ_FACT, FAMILY],
    told: &READER_TOLD,
};
static P_READER: PresentModule = present("reader", &[], &READER);

/// A module is told of a fact it reads that changed, by its declared name, with the new value
/// in the facts it is handed.
#[test]
fn a_module_is_told_the_facts_it_reads() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    let mut service = facts_service()?;
    let (mut host, mut world) = installed(&[&P_READER], &mut service, &scheduler, &commands)?;
    // The launch handed the preparation no facts: the installation told the facts read.
    drop(READER_TOLD.facts());
    let mut ctx = ServiceContext {
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    let warm = FactValue::Text(Box::from("warm"));
    put_facts(&mut service, &commands, one_fact(READ_FACT, warm.clone()));
    let report = serve_with(&mut host, &mut ctx, &mut service);
    assert_eq!(report.facts_told, 1, "{report:?}");
    assert_eq!(READER_TOLD.facts(), [(vec![READ_FACT], warm)]);
    scheduler.stop();
    assert!(closed(host), "the host kept its board");
    Ok(())
}

static DEAF_TOLD: Told = Told::new(None);
static DEAF: Teller = Teller {
    name: "deaf",
    set: None,
    reads: &[READ_FACT, FAMILY],
    told: &DEAF_TOLD,
};
static P_DEAF: PresentModule = present("deaf", &[], &DEAF);

/// A fact a module does not read changes: the module is told nothing.
#[test]
fn a_fact_it_does_not_read_tells_it_nothing() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    let mut service = facts_service()?;
    let (mut host, mut world) = installed(&[&P_DEAF], &mut service, &scheduler, &commands)?;
    // The launch handed the preparation no facts: the installation told the facts read.
    drop(DEAF_TOLD.facts());
    let mut ctx = ServiceContext {
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    put_facts(
        &mut service,
        &commands,
        one_fact(UNREAD_FACT, FactValue::Unsigned(2)),
    );
    let report = serve_with(&mut host, &mut ctx, &mut service);
    assert_eq!(report.facts_told, 0, "{report:?}");
    assert!(DEAF_TOLD.facts().is_empty());
    scheduler.stop();
    assert!(closed(host), "the host kept its board");
    Ok(())
}

static FAMILY_TOLD: Told = Told::new(None);
static FAMILY_READER: Teller = Teller {
    name: "family",
    set: None,
    reads: &[READ_FACT, FAMILY],
    told: &FAMILY_TOLD,
};
static P_FAMILY_READER: PresentModule = present("family", &[], &FAMILY_READER);

/// A member of a family a module reads changes: the module is told the pattern it declared,
/// never the name of the member.
#[test]
fn a_family_member_change_tells_its_pattern() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    let mut service = facts_service()?;
    let (mut host, mut world) =
        installed(&[&P_FAMILY_READER], &mut service, &scheduler, &commands)?;
    // The launch handed the preparation no facts: the installation told the facts read.
    drop(FAMILY_TOLD.facts());
    let mut ctx = ServiceContext {
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    put_facts(
        &mut service,
        &commands,
        one_fact(MEMBER, FactValue::Bool(true)),
    );
    let report = serve_with(&mut host, &mut ctx, &mut service);
    assert_eq!(report.facts_told, 1, "{report:?}");
    let told: Vec<Vec<&str>> = FAMILY_TOLD
        .facts()
        .into_iter()
        .map(|(names, _)| names)
        .collect();
    assert_eq!(told, [vec![FAMILY]]);
    scheduler.stop();
    assert!(closed(host), "the host kept its board");
    Ok(())
}

/// A module that reads the fact read and the family, and counts what it is told without an
/// allocation of its own: declared, prepared, then running.
struct QuietReader {
    told: &'static AtomicUsize,
}

impl ModuleDefinition for QuietReader {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        super::common::declaring(|declared| {
            declared.reads_fact(READ_FACT);
            declared.reads_fact(FAMILY);
        })
    }

    fn prepare(
        &self,
        _context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        Ok(Box::new(QuietReader { told: self.told }))
    }
}

impl PreparedModule for QuietReader {
    fn install(
        self: Box<Self>,
        _ctx: &mut ServiceContext<'_>,
        _output: &mut StartOutput,
    ) -> Result<Box<dyn RunningModule>, EngineError> {
        Ok(self)
    }
}

impl RunningModule for QuietReader {
    fn trim(&mut self, _scope: TrimScope, _report: &mut TrimReport) {}

    fn facts_changed(
        &mut self,
        _changed: &[&'static str],
        _facts: &FactSet,
        _ctx: &mut ServiceContext<'_>,
    ) {
        self.told.fetch_add(1, Ordering::Relaxed);
    }

    fn stop(self: Box<Self>, _context: &mut StopContext<'_>) {}
}

static QUIET_TOLD: AtomicUsize = AtomicUsize::new(0);
static QUIET_READER: QuietReader = QuietReader { told: &QUIET_TOLD };
static P_QUIET_READER: PresentModule = present("quiet_reader", &[], &QUIET_READER);

/// A fact read whose value is a text changes, then a member of a family read: node S3 tells the
/// module each time, and neither the comparison nor the telling allocates.
#[test]
fn telling_a_changed_fact_allocates_nothing() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    let mut service = facts_service()?;
    let (mut host, mut world) = installed(&[&P_QUIET_READER], &mut service, &scheduler, &commands)?;
    let mut ctx = ServiceContext {
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    let changes = [
        (
            "a text",
            one_fact(READ_FACT, FactValue::Text(Box::from("hot"))),
        ),
        ("a member", one_fact(MEMBER, FactValue::Bool(true))),
    ];
    for (what, facts) in changes {
        put_facts(&mut service, &commands, facts);
        let told = QUIET_TOLD.load(Ordering::Relaxed);
        let mut report = ServeReport::default();
        let counted = allocation_counter::measure(|| {
            report = serve_with(&mut host, &mut ctx, &mut service);
        });
        assert_eq!(report.facts_told, 1, "{what}: {report:?}");
        assert_eq!(QUIET_TOLD.load(Ordering::Relaxed), told + 1, "{what}");
        assert_eq!(counted.count_total, 0, "{what}: {counted:?}");
    }
    scheduler.stop();
    assert!(closed(host), "the host kept its board");
    Ok(())
}

static LATE_TOLD: Told = Told::new(None);
static LATE_READER: Teller = Teller {
    name: "late_reader",
    set: None,
    reads: &[READ_FACT],
    told: &LATE_TOLD,
};
static P_LATE_READER: PresentModule = present("late_reader", &[], &LATE_READER);

/// A fact a module reads changes after its preparation was handed its copy: it is told at its
/// installation, with the new value, in the pass that installs it.
#[test]
fn a_fact_changed_during_preparation_is_told_at_install() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    let mut service = facts_service()?;
    let mut host = prepared_host(&[&P_LATE_READER], false, &scheduler, &commands)?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    ask(&host, "late_reader", true, 15)?;
    // The preparation is posted, handed the facts of the launch.
    serve_with(&mut host, &mut ctx, &mut service);
    let hot = FactValue::Text(Box::from("hot"));
    put_facts(&mut service, &commands, one_fact(READ_FACT, hot.clone()));
    let mut installing = None;
    assert!(until(|| {
        let report = serve_with(&mut host, &mut ctx, &mut service);
        if report.installed == 1 {
            installing = Some(report);
        }
        installing.is_some()
    }));
    assert_eq!(host.board().state_of("late_reader"), Some(ModuleState::On));
    assert_eq!(LATE_TOLD.facts(), [(vec![READ_FACT], hot)]);
    let report = installing.ok_or("installed")?;
    assert_eq!(report.facts_told, 0, "told by the installation: {report:?}");
    scheduler.stop();
    assert!(closed(host), "the host kept its board");
    Ok(())
}

/// The fact the giver of the tests gives and its family: both its own.
const GIVEN: &str = "os";

/// A module that gives the fact `os` and the family `platform.a11y.*`, and publishes nothing.
struct Giver;

impl ModuleDefinition for Giver {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        super::common::declaring(|declared| {
            declared.fact(GIVEN);
            declared.fact(FAMILY);
        })
    }

    fn prepare(
        &self,
        _context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        Ok(Box::new(Telling {
            name: "facade",
            told: &GIVER_TOLD,
        }))
    }
}

static GIVER_TOLD: Told = Told::new(None);
static GIVER: Giver = Giver;
static P_GIVER: PresentModule = present("facade", &[], &GIVER);

/// The life of a module that gives facts ends: each fact it gives goes absent, and each member
/// of a family it gives that the registry holds, though it published none of them.
#[test]
fn facts_of_a_stopped_module_go_absent() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    let mut service = facts_service()?;
    let (mut host, mut world) = installed(&[&P_GIVER], &mut service, &scheduler, &commands)?;
    let mut ctx = ServiceContext {
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    ask(&host, "facade", false, 16)?;
    assert_eq!(serve_with(&mut host, &mut ctx, &mut service).stopped, 1);
    let mut taken = FactSet::new();
    host.board().take_facts(&mut taken);
    let mut absent: Vec<(&str, &FactValue)> = taken.iter().collect();
    absent.sort_by_key(|(name, _)| *name);
    assert_eq!(
        absent,
        [(GIVEN, &FactValue::Absent), (MEMBER, &FactValue::Absent)]
    );
    scheduler.stop();
    assert!(closed(host), "the host kept its board");
    Ok(())
}

/// A member of the family the publishing giver publishes.
const PUBLISHED_MEMBER: &str = "platform.a11y.high_contrast";

/// A module that gives `os` and the family `platform.a11y.*`, and publishes `os` and one member
/// from its preparation.
struct PublishingGiver;

impl ModuleDefinition for PublishingGiver {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        GIVER.declare()
    }

    fn prepare(
        &self,
        context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        let out = context.facts_out();
        out.publish(GIVEN, FactValue::Text(Box::from(PUBLISHED_OS)))?;
        out.publish(PUBLISHED_MEMBER, FactValue::Bool(true))?;
        GIVER.prepare(context)
    }
}

static PUBLISHING_GIVER: PublishingGiver = PublishingGiver;
static P_PUBLISHING_GIVER: PresentModule = present("facade", &[], &PUBLISHING_GIVER);

/// A module stopped where the registry of the settings is not lent — the stop of the host —
/// still makes absent each fact it gives and each member of a family it published; once the
/// registry takes them, its facts move a generation and read absent.
#[test]
fn facts_of_a_module_stopped_without_the_registry_go_absent() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    let mut service = settings_service(&[], &[], FactSet::new(), &[])?;
    let (mut host, mut world) =
        installed(&[&P_PUBLISHING_GIVER], &mut service, &scheduler, &commands)?;
    let mut ctx = ServiceContext {
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    let mut published = FactSet::new();
    host.board().take_facts(&mut published);
    put_facts(&mut service, &commands, published);
    assert_eq!(
        service.registry().facts().get(PUBLISHED_MEMBER),
        &FactValue::Bool(true)
    );
    let before = service.registry().facts_generation();
    host.stop_all(&mut ctx, t3dd_module::ChangeCause::HostStop);
    let mut taken = FactSet::new();
    host.board().take_facts(&mut taken);
    let mut absent: Vec<(&str, &FactValue)> = taken.iter().collect();
    absent.sort_by_key(|(name, _)| *name);
    assert_eq!(
        absent,
        [
            (GIVEN, &FactValue::Absent),
            (PUBLISHED_MEMBER, &FactValue::Absent)
        ]
    );
    put_facts(&mut service, &commands, taken);
    assert!(service.registry().facts_generation() > before);
    for name in [GIVEN, PUBLISHED_MEMBER] {
        assert_eq!(
            service.registry().facts().get(name),
            &FactValue::Absent,
            "{name}"
        );
    }
    scheduler.stop();
    assert!(closed(host), "the host kept its board");
    Ok(())
}

/// A module that publishes `os` from its preparation.
struct Publisher;

impl ModuleDefinition for Publisher {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        super::common::declaring(|declared| {
            declared.fact(GIVEN);
        })
    }

    fn prepare(
        &self,
        context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        context
            .facts_out()
            .publish(GIVEN, FactValue::Text(Box::from(PUBLISHED_OS)))?;
        Ok(Box::new(Telling {
            name: "facade",
            told: &GIVER_TOLD,
        }))
    }
}

/// The value the publisher of the tests publishes.
const PUBLISHED_OS: &str = "test-os";

/// What the preparation of the reader of the next rank was handed of `os`.
static NEXT_RANK_SAW: Mutex<Option<FactValue>> = Mutex::new(None);

/// A module that keeps, from its preparation, the value of `os` it was handed.
struct NextRank;

impl ModuleDefinition for NextRank {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        super::common::declaring(|declared| {
            declared.reads_fact(GIVEN);
        })
    }

    fn prepare(
        &self,
        context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        *NEXT_RANK_SAW.lock().unwrap_or_else(PoisonError::into_inner) =
            Some(context.facts().get(GIVEN).clone());
        Ok(Box::new(Telling {
            name: "next_rank",
            told: &GIVER_TOLD,
        }))
    }
}

static PUBLISHER: Publisher = Publisher;
static NEXT_RANK: NextRank = NextRank;
static P_PUBLISHER: PresentModule = present("facade", &[], &PUBLISHER);
static P_NEXT_RANK: PresentModule = present("next_rank", &["facade"], &NEXT_RANK);

/// At the launch, a fact a module of a rank publishes in its preparation is taken between the
/// ranks, and the preparation of the next rank is handed it.
#[test]
fn a_later_rank_sees_facts_of_an_earlier_one() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    let clock = MonotonicClock::start();
    let mut host = ModuleHost::declare(&[&P_NEXT_RANK, &P_PUBLISHER], DIRECTORY, values(), clock)?;
    let gathered = RefCell::new(FactSet::new());
    host.prepare_all(
        &scheduler.job_spawner(),
        &scheduler.task_opener(),
        &|_| true,
        &mut |_| PrepareInputs::new(Arc::clone(&commands), gathered.borrow().clone(), clock),
        &mut |board| board.take_facts(&mut gathered.borrow_mut()),
        &mut || false,
    )?;
    let saw = NEXT_RANK_SAW
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone();
    assert_eq!(saw, Some(FactValue::Text(Box::from(PUBLISHED_OS))));
    scheduler.stop();
    assert!(closed(host), "the host kept its board");
    Ok(())
}
