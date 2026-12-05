//! The module `controls` taken and unused costs nothing but its settings (docs/design/editeur.md
//! §3.14, §12, DEC-101): what a host does when it takes it — inscribe its sets in its registry,
//! which holds them as it holds those of any module, then make the look from their values — starts
//! no thread, and the look allocates nothing. Only a control made, or a text made, takes memory.
//! Taken and off, the host makes neither look nor control: nothing of the crate runs.

use std::path::Path;

use t3dd_base::{HostKind, HostProfile, KnownModule, ModuleName};
use t3dd_settings::SettingsBuilder;

use crate::public_surface_tests::sources;
use crate::settings::{LookValues, SETTING_SETS};
use crate::widgets::{Look, SystemLook};

/// No module is known to the registry of this test.
static DIRECTORY: &[KnownModule] = &[];

/// What starts a thread, in the code.
const THREAD_STARTS: &[&str] = &["thread::spawn", "thread::Builder", "thread::scope"];

#[test]
fn controls_taken_and_unused_cost_nothing() {
    // Taken: its sets inscribed in the registry of each host the module declares, as a host
    // does; the registry holds them, the crate keeps nothing of them.
    for host in [HostKind::Game, HostKind::Editor] {
        let mut builder = SettingsBuilder::new(DIRECTORY, host, HostProfile::Development);
        for set in SETTING_SETS {
            if let Err(error) = builder.add_set(ModuleName("controls"), set) {
                panic!("{error}");
            }
        }
        if let Err(error) = builder.freeze() {
            panic!("{host:?}: {error}");
        }
    }
    // The look made from the values at two densities; nothing allocated.
    let values = LookValues::default();
    let system = SystemLook::default();
    let counted = allocation_counter::measure(|| {
        let look = Look::chart(&values, &system, 1.0);
        let dense = Look::chart(&values, &system, 2.0);
        assert!(dense.control > look.control);
    });
    assert_eq!(counted.count_total, 0, "{counted:?}");
    // No thread: nothing in the crate starts one.
    let mut files = Vec::new();
    sources(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
        &mut files,
    );
    assert!(files.len() > 1, "the sources are read");
    for file in files {
        let Ok(code) = std::fs::read_to_string(&file) else {
            panic!("{} reads", file.display());
        };
        for start in THREAD_STARTS {
            assert!(
                !code.contains(start),
                "{} starts a thread ({start})",
                file.display()
            );
        }
    }
}
