//! The tests of the module that need no host: its declarations, its works of the background run
//! by hand, and its point of service at rest.

use core::sync::atomic::{AtomicU32, Ordering};

use t3dd_base::test_support::{TestFolder, allocations_of, handle_at};
use t3dd_gpu::PipelineId;
use t3dd_gpu::conformance::open_reference;
use t3dd_module::ModuleDefinition;

use super::*;
use crate::recipe::{AxisValues, RecipeId, owner_key};
use crate::system::tests::{package, package_sized, system};
use crate::variants::Candidate;

/// The module declares its settings, its codes, its state and its commands, twice the same.
/// Fault seen failing: a declaration that refuses a set of settings of the module.
#[test]
fn the_module_declares_itself() {
    assert!(MODULE.declare().is_ok());
    assert!(MODULE.declare().is_ok());
}

/// A reading of `path` as the module posts it.
fn reading(path: PathBuf) -> ReadWork {
    ReadWork {
        path,
        reading: Reading::Path,
        layouts: system().layouts().into(),
        max_bytes: u64::MAX,
        part_bytes: usize::MAX,
        given: None,
        outcome: None,
    }
}

/// `package_is_read_by_a_background_work`: the reading of a folder is the work's, never the point
/// of service's: it takes the packages of the folder by their extension, in the order of their
/// names, each then read and checked once by a reading of its own, so that a reading holds one
/// package; a refusal stays with its file; another file is not read. Fault seen failing: a folder
/// read whole by one work, which held all its packages at once.
#[test]
fn package_is_read_by_a_background_work() {
    let folder = std::env::temp_dir().join(format!("t3dd_shader_read_{}", std::process::id()));
    let Ok(()) = std::fs::create_dir_all(&folder) else {
        panic!("a folder of the test");
    };
    let write = |name: &str, bytes: &[u8]| {
        let Ok(()) = std::fs::write(folder.join(name), bytes) else {
            panic!("a file of the test");
        };
    };
    write(
        &format!("b.{PACKAGE_EXTENSION}"),
        package([3; 32]).as_slice(),
    );
    write(&format!("a.{PACKAGE_EXTENSION}"), b"no package");
    write("notes.txt", b"not read");
    let mut work = reading(folder.clone());
    work.run();
    let Some(ReadOutcome::Listed(files)) = work.outcome.take() else {
        let _ = std::fs::remove_dir_all(&folder);
        panic!("a folder is listed, not read");
    };
    let outcomes: Vec<Option<ReadOutcome>> = files
        .iter()
        .map(|file| {
            let mut work = reading(file.clone());
            work.run();
            work.outcome
        })
        .collect();
    let _ = std::fs::remove_dir_all(&folder);
    assert_eq!(files.len(), 2);
    assert!(files[0].ends_with(format!("a.{PACKAGE_EXTENSION}")));
    assert!(matches!(
        outcomes[0],
        Some(ReadOutcome::Read(Err(ShaderError::Package(_))))
    ));
    assert!(matches!(outcomes[1], Some(ReadOutcome::Read(Ok(_)))));
    assert_eq!(work.name(), "shader.read_packages");
}

/// A folder lists its regular files only, and a file listed is read as a file, never listed
/// again: a folder named as a package, or a link that loops back to its folder, lists nothing
/// more. Fault seen failing: an entry named as a package listed whatever it was, and a folder
/// listed again, the readings asked without end.
#[test]
fn a_folder_lists_its_files_only() {
    let folder = std::env::temp_dir().join(format!("t3dd_shader_list_{}", std::process::id()));
    let inner = folder.join(format!("inner.{PACKAGE_EXTENSION}"));
    let Ok(()) = std::fs::create_dir_all(&inner) else {
        panic!("a folder of the test");
    };
    #[cfg(unix)]
    let linked =
        std::os::unix::fs::symlink(&folder, folder.join(format!("loop.{PACKAGE_EXTENSION}")));
    #[cfg(unix)]
    assert!(linked.is_ok(), "a link of the test");
    let mut work = reading(folder.clone());
    work.run();
    let listed = work.outcome.take();
    let mut file = ReadWork {
        reading: Reading::File,
        ..reading(inner.clone())
    };
    file.run();
    let _ = std::fs::remove_dir_all(&folder);
    let Some(ReadOutcome::Listed(files)) = listed else {
        panic!("a folder is listed");
    };
    assert!(files.is_empty(), "nothing but regular files: {files:?}");
    assert!(matches!(
        file.outcome,
        Some(ReadOutcome::Read(Err(ShaderError::Package(_))))
    ));
}

/// A package longer than the size of a part is handed back to be hashed in parts; each part
/// hashed by its own work, the values joined, the package is checked and prepared without being
/// hashed again; a folder that cannot be listed is unreadable. Fault seen failing: no hashing in
/// parts, a hash joined that its check refused.
#[test]
fn a_long_package_is_hashed_in_parts() {
    let folder = TestFolder::new("t3dd_shader_hash");
    let file = folder.path().join(format!("long.{PACKAGE_EXTENSION}"));
    let written = std::fs::write(&file, package_sized([3; 32], 9_000).as_slice());
    assert!(written.is_ok(), "a file of the test");
    let mut work = ReadWork {
        part_bytes: 1_024,
        ..reading(file.clone())
    };
    work.run();
    let Some(ReadOutcome::Hash(bytes)) = work.outcome.take() else {
        panic!("a long package is hashed in parts");
    };
    let bytes = Arc::new(*bytes);
    let parts = bytes.hash_parts(1_024, usize::MAX);
    assert!(parts.len() > 2);
    let values: Option<Vec<HashedPart>> = parts
        .iter()
        .map(|part| {
            let mut hash = HashWork {
                bytes: Arc::clone(&bytes),
                part: part.clone(),
                value: None,
            };
            assert_eq!(hash.name(), "shader.hash_package");
            hash.run();
            hash.value
        })
        .collect();
    let Some((values, mut bytes)) = values.zip(Arc::into_inner(bytes)) else {
        panic!("every part hashed, the bytes whole again");
    };
    assert!(bytes.join_hash(&values));
    let mut checked = ReadWork {
        given: Some(bytes),
        ..reading(file)
    };
    checked.run();
    assert!(matches!(checked.outcome, Some(ReadOutcome::Read(Ok(_)))));
}

/// The parts of a long package are as many as the cores allowed at most, and posted as places
/// free: past the places of the works of the module, a refusal waits for the works in flight,
/// one place left to the other works, and every part ends posted. Fault seen failing: every part
/// posted at once, a package past the places refused and read again without end.
#[test]
fn a_long_package_is_hashed_within_the_places() {
    let bytes = package_sized([5; 32], 200_000);
    assert!(bytes.hash_parts(1_024, usize::MAX).len() > 16);
    assert!(bytes.hash_parts(1_024, 12).len() <= 12);
    let parts = bytes.hash_parts(1_024, 40);
    assert!(parts.len() > 16);
    let mut hashing = Hashing {
        bytes: Arc::new(bytes),
        values: vec![None; parts.len()],
        most: parts.len(),
        next: 0,
        parts,
        path: PathBuf::new(),
    };
    // A shelf of 16 places, one taken by another work of the module.
    const PLACES: usize = 16;
    let mut taken = 1;
    let mut hashes: Vec<usize> = Vec::new();
    assert!(hashing.post(&mut hashes, |_| {
        (taken < PLACES).then(|| {
            taken += 1;
            0
        })
    }));
    assert_eq!(hashes.len(), PLACES - 1);
    assert_eq!(hashing.most, PLACES - 2);
    // As works end, the rest is posted, never past the bound lowered.
    while !hashing.all_posted() {
        let _ = hashes.pop();
        let _ = hashes.pop();
        assert!(hashing.post(&mut hashes, |_| Some(0)));
        assert!(hashes.len() <= PLACES - 2);
    }
    // Refused with none in flight: the reading is lost.
    hashing.next = 0;
    assert!(!hashing.post(&mut Vec::new(), |_| None::<usize>));
}

/// A folder that cannot be listed is unreadable, with the kind of its error. Fault seen failing:
/// a folder not listed read as a file, its error lost.
#[cfg(unix)]
#[test]
fn a_folder_not_listed_is_unreadable() {
    use std::os::unix::fs::PermissionsExt;
    let folder = TestFolder::new("t3dd_shader_shut");
    let shut = std::fs::set_permissions(folder.path(), std::fs::Permissions::from_mode(0o000));
    let mut work = reading(folder.path().to_path_buf());
    work.run();
    // Opened again before the folder of the test removes itself.
    let _ = std::fs::set_permissions(folder.path(), std::fs::Permissions::from_mode(0o755));
    assert!(shut.is_ok());
    assert!(matches!(
        work.outcome,
        Some(ReadOutcome::Read(Err(ShaderError::Package(
            PackageError::Unreadable { .. }
        ))))
    ));
}

/// The pace of a module of the default settings, its warning 10 s.
fn pacing() -> Pacing<u32> {
    Pacing::new(&ShaderSettings::default())
}

/// Fixed (format): a moment of the clock of the tests, far from its start.
const NOW: u64 = 7_000_000_000;

/// The due of service is a moment of the clock, set only to say a gate closed too long: never a
/// period, a creation in flight or not (its end asks the service itself, row 1 of
/// `010-carte-graphique/docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`).
/// Fault seen failing: a due at every point of service while a creation runs, which polled
/// the creations.
#[test]
fn the_due_follows_the_clock() {
    let mut pacing = pacing();
    let _ = pacing.end_of_service(NOW, None, false);
    assert_eq!(pacing.due, None);
    let _ = pacing.end_of_service(NOW, Some(1), false);
    assert_eq!(
        pacing.due,
        Some(NOW + u64::from(ShaderSettings::default().prepare.warn_after_ms) * NS_PER_MS)
    );
    let _ = pacing.end_of_service(NOW, None, false);
    assert_eq!(pacing.due, None);
}

/// `shader.prepare.retry_ms` after `now`, for the settings of the tests.
fn retry_at(now: u64) -> u64 {
    now + u64::from(ShaderSettings::default().prepare.retry_ms) * NS_PER_MS
}

/// A building of the table that could not be posted, or that was lost, is owed and posted again:
/// with no building in flight whose end would post it, the module wants a point of service
/// `shader.prepare.retry_ms` later, and none once it is posted. Fault seen failing: a building
/// refused by the scheduler (`task.job_table_full`) with no work of the module in flight, never
/// built again.
#[test]
fn a_lost_table_is_built_again() {
    let mut pacing = pacing();
    assert!(pacing.table_wanted(true));
    pacing.table_posted(None, false);
    let _ = pacing.end_of_service(NOW, None, false);
    assert_eq!(pacing.due, Some(retry_at(NOW)));
    assert!(pacing.table_wanted(false));
    pacing.table_posted(Some(4), false);
    assert!(!pacing.table_wanted(true));
    assert_eq!(pacing.ended(4, false), Ended::Table);
    assert!(pacing.table_wanted(false));
    pacing.table_posted(Some(5), false);
    assert_eq!(pacing.ended(5, true), Ended::Table);
    assert!(!pacing.table_wanted(false));
    let _ = pacing.end_of_service(NOW, None, false);
    assert_eq!(pacing.due, None);
}

/// A building refused because the scheduler stops is owed, never tried again by a due: the module
/// is stopped next. Fault seen failing: a wake every `shader.prepare.retry_ms` while the scheduler
/// stops.
#[test]
fn a_table_refused_by_a_stop_wants_no_due() {
    let mut pacing = pacing();
    assert!(pacing.table_wanted(true));
    pacing.table_posted(None, true);
    let _ = pacing.end_of_service(NOW, None, false);
    assert_eq!(pacing.due, None);
    assert!(pacing.table_wanted(false));
    pacing.table_posted(None, false);
    let _ = pacing.end_of_service(NOW, None, false);
    assert_eq!(pacing.due, Some(retry_at(NOW)));
}

/// Pipelines the layer had no place to take back (its queue of retirements full) make the module
/// want a point of service `shader.prepare.retry_ms` later, before the warning of a gate closed
/// when it comes sooner; none once they are taken back.
/// Fault seen failing: a pipeline forgotten and never given back once the game is loaded, its
/// native object and its bytes kept.
#[test]
fn a_giving_back_owed_is_tried_again() {
    let mut pacing = pacing();
    let _ = pacing.end_of_service(NOW, None, true);
    assert_eq!(pacing.due, Some(retry_at(NOW)));
    let _ = pacing.end_of_service(NOW, Some(1), true);
    assert_eq!(pacing.due, Some(retry_at(NOW)));
    let _ = pacing.end_of_service(NOW, None, false);
    assert_eq!(pacing.due, None);
}

/// `the_loading_ends_without_a_package`, by the layer (row 3 of
/// `010-carte-graphique/docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`): with no
/// package, the module stays in its loading until the module `gpu` says the loading done on the
/// device (`mark_loading_done`), and follows it at its next point of service, once. Fault seen
/// failing: a module that holds a loading of its own, or never ends it.
#[test]
fn the_loading_ends_without_a_package() {
    let Ok(device) = open_reference() else {
        panic!("the reference device");
    };
    let mut system = system();
    system.follow_loading(&device);
    assert!(!system.loading_done());
    let _ = system.serve(&device, &[], false);
    assert!(!system.loading_done());
    device.mark_loading_done();
    system.follow_loading(&device);
    assert!(system.loading_done());
    system.follow_loading(&device);
    assert!(system.loading_done());
}

/// A reading cancelled or interrupted is said lost, for the module to count it refused and say
/// it. Fault seen failing: a reading lost forgotten in silence.
#[test]
fn a_lost_reading_is_said() {
    let mut pacing = pacing();
    pacing.reading = Some(2);
    assert_eq!(pacing.ended(2, false), Ended::Read { lost: true });
    assert_eq!(pacing.reading, None);
    assert_eq!(pacing.ended(9, true), Ended::Other);
}

/// A gate closed past `shader.prepare.warn_after_ms` is said once per closing, the module served
/// at that moment. Fault seen failing: the setting read nowhere.
#[test]
fn a_gate_closed_too_long_is_said() {
    let mut pacing = pacing();
    let warn = 10_000 * NS_PER_MS;
    assert_eq!(pacing.end_of_service(NOW, Some(1), false), None);
    assert_eq!(pacing.due, Some(NOW + warn));
    assert_eq!(
        pacing.end_of_service(NOW + warn, Some(1), false),
        Some(10_000)
    );
    assert_eq!(pacing.end_of_service(NOW + 2 * warn, Some(1), false), None);
    let _ = pacing.end_of_service(NOW + 2 * warn, None, false);
    let _ = pacing.end_of_service(NOW + 3 * warn, Some(2), false);
    assert_eq!(
        pacing.end_of_service(NOW + 4 * warn, Some(2), false),
        Some(10_000)
    );
}

/// A gate that opened and closed again between two points of service is a new closing, said again
/// when it stays closed too long. Fault seen failing: the closing said once, the gate seen closed
/// at both points, never said again.
#[test]
fn a_gate_closed_again_unseen_is_said_again() {
    let mut pacing = pacing();
    let warn = 10_000 * NS_PER_MS;
    let _ = pacing.end_of_service(NOW, Some(1), false);
    assert_eq!(
        pacing.end_of_service(NOW + warn, Some(1), false),
        Some(10_000)
    );
    assert_eq!(pacing.end_of_service(NOW + 2 * warn, Some(2), false), None);
    assert_eq!(pacing.due, Some(NOW + 3 * warn));
    assert_eq!(
        pacing.end_of_service(NOW + 3 * warn, Some(2), false),
        Some(10_000)
    );
}

/// A case seen with no room left is said too. Fault seen failing: `shader.unforeseen` said only
/// for the cases captured.
#[test]
fn unforeseen_said_when_not_captured() {
    assert_eq!(unforeseen_words(Drained::default()), None);
    assert_eq!(
        unforeseen_words(Drained {
            new_cases: 0,
            not_captured: 2
        }),
        Some([0, 2, 0, 0, 0, 0])
    );
}

/// `variant_table_rebuilt_off_the_service_point`: the table is built by its work from what the
/// point of service copied, and the point of service only publishes it: a variant ready made
/// after is found in the table the work built, not in the one published before.
/// Fault seen failing: a table built at the point of service, or a work that builds nothing.
#[test]
fn variant_table_rebuilt_off_the_service_point() {
    let queue = UnforeseenQueue::new(NonZeroUsize::MIN);
    let recipe = RecipeId::from_raw(handle_at(0));
    let pipeline = PipelineId::from_raw(handle_at(3));
    let before = VariantTableBuilder::new().build(UnforeseenFallback::Branching, true, &queue);
    let mut builder = VariantTableBuilder::new();
    builder.recipe(recipe, None, None);
    builder.variant(
        recipe,
        AxisValues(1),
        Candidate {
            pipeline,
            ready: true,
        },
    );
    let mut work = TableWork {
        builder: Some(builder),
        fallback: UnforeseenFallback::Branching,
        capture: true,
        queue: Arc::clone(&queue),
        build: 1,
        built: None,
    };
    work.run();
    assert!(before.get(recipe, AxisValues(1)).is_none());
    let Some(built) = work.built else {
        panic!("the work built a table");
    };
    assert_eq!(
        built
            .get(recipe, AxisValues(1))
            .map(|resolved| resolved.pipeline),
        Some(pipeline)
    );
    assert_eq!(work.builder.map(|_| ()), None);
}

/// `idle_shader_module_does_nothing_per_image`: a point of service with nothing asked, nothing
/// in flight and no case deposited changes nothing, asks no table and allocates nothing.
/// Fault seen failing: a table built again at each service, or a list made for nothing.
#[test]
fn idle_shader_module_does_nothing_per_image() {
    let Ok(device) = open_reference() else {
        panic!("the reference device");
    };
    let mut system = system();
    let _ = system.serve(&device, &[], false);
    let mut served = (true, crate::known::Drained::default());
    let counted = allocations_of!(|| {
        served = system.serve(&device, &[], false);
    });
    assert_eq!(counted, 0);
    assert!(!served.0);
    assert_eq!(served.1, crate::known::Drained::default());
    assert_eq!(system.waiting(), (0, 0));
}

/// The module `shader` the test hosts beside `gpu`, which it requires.
pub(crate) static SHADER: t3dd_module::PresentModule = t3dd_module::PresentModule::new(
    MODULE_NAME,
    &["gpu"],
    t3dd_base::HostSet::of(&[t3dd_base::HostKind::Game]),
    &MODULE,
);

/// A command names the device of the module `gpu` once `shader` is installed, its state set by the
/// installation itself, nothing posed by hand: `{"device":0}` is taken whenever `{}` is, another
/// number refused. (The host serves the module in the lot of its installation, so the state is
/// read after that lot.) Fault seen failing: the device of the state never set by the module.
#[test]
fn a_command_names_the_device_of_a_module_just_installed() {
    let Ok(topology) =
        t3dd_topology::CpuTopology::given_one_level(t3dd_topology::test_support::TEST_CORES)
    else {
        panic!("the machine of the test");
    };
    let Ok(scheduler) = t3dd_tasks::test_support::test_scheduler(&topology) else {
        panic!("the scheduler of the test");
    };
    let (mut host, _) = crate::sealed_tests::load::host_of_modules(
        &scheduler,
        &[&crate::sealed_tests::load::GPU, &SHADER],
        Vec::new(),
    );
    let Ok(mut world) =
        t3dd_ecs::test_support::test_world(t3dd_module::test_support::types_of(&host))
    else {
        panic!("the world of the test");
    };
    let mut ctx = t3dd_module::ServiceContext::main(&mut world);
    // The installations: `gpu`, then `shader`, whose first point of service is only asked.
    crate::sealed_tests::load::serve(&mut host, &mut ctx);
    {
        let Ok(state) = ctx.world.resource::<ShaderState>() else {
            panic!("the module shader is installed");
        };
        let Some(device) = state.device() else {
            panic!("the state knows the device of the module gpu from its installation");
        };
        let number = device.id().0;
        drop(device);
        assert!(crate::commands::on_device(&state, None).is_ok());
        assert!(crate::commands::on_device(&state, Some(number)).is_ok());
        assert!(crate::commands::on_device(&state, Some(number + 1)).is_err());
    }
    // The table of a device the module does not serve holds nothing; the one served is the table
    // published (amendment 4 line 2).
    {
        let Ok(mut state) = ctx.world.resource_mut::<ShaderState>() else {
            panic!("the module shader is installed");
        };
        let Some(served) = state.device_id() else {
            panic!("the device of the module gpu");
        };
        let recipe = RecipeId::from_raw(handle_at(0));
        let mut builder = VariantTableBuilder::new();
        builder.recipe(recipe, None, None);
        builder.variant(
            recipe,
            AxisValues(1),
            Candidate {
                pipeline: PipelineId::from_raw(handle_at(1)),
                ready: true,
            },
        );
        let queue = Arc::clone(state.system.unforeseen_queue());
        state.table = builder.build(UnforeseenFallback::Branching, false, &queue);
        assert_eq!(state.variant_table(served).variants(), 1);
        assert_eq!(state.variant_table(DeviceId(served.0 + 1)).variants(), 0);
    }
    host.stop_all(&mut ctx, t3dd_module::ChangeCause::HostStop);
    drop(host);
    scheduler.stop();
}

/// A module of the tests that follows the packages from its installation, and counts the services
/// it is given.
pub(crate) struct PackageFollower {
    pub(crate) served: &'static AtomicU32,
}

/// Fixed (test): the owner of the follower, numbered as no other of its tests.
const FOLLOWER: OwnerKey = owner_key(0xfe);

impl ModuleDefinition for PackageFollower {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        Ok(ModuleDeclarations::new())
    }

    fn prepare(
        &self,
        context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        Ok(Box::new(Following {
            served: self.served,
            opener: context.opener().clone(),
        }))
    }
}

/// The follower, prepared then running.
struct Following {
    served: &'static AtomicU32,
    opener: ModuleOpener,
}

impl PreparedModule for Following {
    fn install(
        self: Box<Self>,
        ctx: &mut ServiceContext<'_>,
        _output: &mut StartOutput,
    ) -> Result<Box<dyn RunningModule>, EngineError> {
        let Ok(mut state) = ctx.world.resource_mut::<ShaderState>() else {
            panic!("the module shader is installed first");
        };
        // Given twice, as by two lives: one follower.
        for _ in 0..2 {
            state.follow_packages(FOLLOWER, self.opener.service_requester());
        }
        assert_eq!(state.package_followers.len(), 1);
        drop(state);
        Ok(self)
    }
}

impl RunningModule for Following {
    t3dd_module::trims_nothing!();

    fn serve(&mut self, _ctx: &mut ServiceContext<'_>) {
        self.served.fetch_add(1, Ordering::Relaxed);
    }

    fn stop(self: Box<Self>, _context: &mut StopContext<'_>) {}
}

/// The place of `follower` in a host of the tests, after `shader`.
pub(crate) const fn follower_module(
    follower: &'static PackageFollower,
) -> t3dd_module::PresentModule {
    t3dd_module::PresentModule::new(
        ModuleName("test_package_follower"),
        &[MODULE_NAME.0],
        t3dd_base::HostSet::of(&[t3dd_base::HostKind::Game]),
        follower,
    )
}

static ASKED: AtomicU32 = AtomicU32::new(0);
static P_ASKED: t3dd_module::PresentModule = follower_module(&PackageFollower { served: &ASKED });

/// A module that follows the packages is served when one is said loaded, and not before by that
/// word. The reading of a real package says it in the sealed test
/// `a_package_loaded_later_wakes_its_followers`. Fault to be seen: the followers never asked.
#[test]
fn the_followers_of_the_packages_are_served() {
    let Ok(topology) =
        t3dd_topology::CpuTopology::given_one_level(t3dd_topology::test_support::TEST_CORES)
    else {
        panic!("the machine of the test");
    };
    let Ok(scheduler) = t3dd_tasks::test_support::test_scheduler(&topology) else {
        panic!("the scheduler of the test");
    };
    let (mut host, _) = crate::sealed_tests::load::host_of_modules(
        &scheduler,
        &[&crate::sealed_tests::load::GPU, &SHADER, &P_ASKED],
        Vec::new(),
    );
    let Ok(mut world) =
        t3dd_ecs::test_support::test_world(t3dd_module::test_support::types_of(&host))
    else {
        panic!("the world of the test");
    };
    let mut ctx = ServiceContext::main(&mut world);
    // The installations, then the points of service they asked.
    for _ in 0..4 {
        crate::sealed_tests::load::serve(&mut host, &mut ctx);
    }
    let before = ASKED.load(Ordering::Relaxed);
    {
        let Ok(state) = ctx.world.resource::<ShaderState>() else {
            panic!("the module shader is installed");
        };
        state.ask_package_followers();
    }
    crate::sealed_tests::load::serve(&mut host, &mut ctx);
    assert_eq!(ASKED.load(Ordering::Relaxed), before + 1);
    host.stop_all(&mut ctx, t3dd_module::ChangeCause::HostStop);
    drop(host);
    scheduler.stop();
}
