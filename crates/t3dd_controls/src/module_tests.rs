//! The module `controls` taken and unused costs nothing but its settings (docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/010-editeur-architecture.md
//! §3.14, §12, DEC-101): what a host does when it takes it — inscribe its sets in its registry,
//! which holds them as it holds those of any module, then make the look from their values — starts
//! no thread, and the look allocates nothing. Only a control made, or a text made, takes memory.
//! Taken and off, the host makes neither look nor control: nothing of the crate runs.

use std::path::Path;

use t3dd_base::NO_MODULES;
use t3dd_base::{HostKind, HostProfile};
use t3dd_settings::SettingsBuilder;

use crate::public_surface_tests::sources;
use crate::settings::{LookValues, SETTING_SETS};
use crate::widgets::{Look, SystemLook};

/// What starts a thread, in the code.
const THREAD_STARTS: &[&str] = &["thread::spawn", "thread::Builder", "thread::scope"];

/// The sets of the controls inscribed in a registry of `host` under `profile`, as a host does,
/// then frozen; a refusal is a panic that names it.
pub(crate) fn frozen_sets(host: HostKind, profile: HostProfile) {
    let mut builder = SettingsBuilder::new(NO_MODULES, host, profile);
    for set in SETTING_SETS {
        if let Err(error) = builder.add_set(crate::MODULE_NAME, set) {
            panic!("{} on {host:?}: {error}", profile.as_str());
        }
    }
    if let Err(error) = builder.freeze() {
        panic!("{} on {host:?}: {error}", profile.as_str());
    }
}

#[test]
fn controls_taken_and_unused_cost_nothing() {
    // Taken: its sets inscribed in the registry of each host the module declares, as a host
    // does; the registry holds them, the crate keeps nothing of them.
    for host in [HostKind::Game, HostKind::Editor] {
        frozen_sets(host, HostProfile::Development);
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
    let files = sources(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src"));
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
