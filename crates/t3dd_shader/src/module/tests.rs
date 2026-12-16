//! The tests of the module that need no host: its declarations, its works of the background run
//! by hand, and its point of service at rest.

use t3dd_base::test_support::{allocations_of, handle_at};
use t3dd_gpu::PipelineId;
use t3dd_gpu::conformance::open_reference;
use t3dd_module::ModuleDefinition;

use super::*;
use crate::recipe::{AxisValues, RecipeId};
use crate::system::tests::{package, system};
use crate::variants::Candidate;

/// The module declares its settings, its codes, its state and its commands, twice the same.
/// Fault seen failing: a declaration that refuses a set of settings of the module.
#[test]
fn the_module_declares_itself() {
    assert!(MODULE.declare().is_ok());
    assert!(MODULE.declare().is_ok());
}

/// `package_is_read_by_a_background_work`: the reading of a folder is the work's, never the point
/// of service's: it takes the packages of the folder by their extension, in the order of their
/// names, each read and checked once, a refusal kept with its path; another file is not read.
/// Fault seen failing: a folder whose files are all read, or a refusal that stops the others.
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
    let mut work = ReadWork {
        path: folder.clone(),
        layouts: system().layouts(),
        max_bytes: u64::MAX,
        read: Vec::new(),
    };
    work.run();
    let _ = std::fs::remove_dir_all(&folder);
    assert_eq!(work.read.len(), 2);
    assert!(work.read[0].0.ends_with(format!("a.{PACKAGE_EXTENSION}")));
    assert!(matches!(work.read[0].1, Err(ShaderError::Package(_))));
    assert!(work.read[1].1.is_ok());
    assert_eq!(work.name(), "shader.read_packages");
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
    let before = VariantTableBuilder::new().build(UnforeseenFallback::Branching, &queue);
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
        queue: Arc::clone(&queue),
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
    let _ = system.serve(&device);
    let mut served = (true, crate::known::Drained::default());
    let counted = allocations_of!(|| {
        served = system.serve(&device);
    });
    assert_eq!(counted, 0);
    assert!(!served.0);
    assert_eq!(served.1, crate::known::Drained::default());
    assert_eq!(system.waiting(), (0, 0));
}
