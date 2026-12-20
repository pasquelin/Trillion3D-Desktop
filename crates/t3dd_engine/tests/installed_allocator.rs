//! A program that installs another allocator than `memory.allocator` chooses by default: the
//! setting shows the one installed, read only, as the other settings the build fixes, and
//! `memory.info` reads it. A program of its own: one allocator per process.

#[path = "common/calls.rs"]
mod calls;
#[expect(
    dead_code,
    reason = "the helpers of the tests of the facade, shared whole: this program uses a part of them"
)]
mod common;

use t3dd_base::{HostKind, HostProfile};
use t3dd_engine::settings::memory::MemorySettings;
use t3dd_settings::commands::commands::GetCommand;

use self::calls::{call, json};
use self::common::Project;

t3dd_alloc::install_engine_allocator!(mimalloc);

/// Fault seen failing: the setting showed `auto`, its default, whatever the program installed.
#[cfg(not(target_family = "wasm"))]
#[test]
fn the_allocator_of_the_program_is_the_one_shown() {
    let _builder = t3dd_engine::EngineBuilder::new(HostKind::Game, HostProfile::Headless)
        .allocator(ENGINE_ALLOCATOR);
    let project = Project::new(None);
    let mut host = project.launch(&[], &[]);
    let names = serde_json::json!({ "names": [MemorySettings::ALLOCATOR_NAME] }).to_string();
    let envelope = call(&mut host, GetCommand::NAME, &names);
    let answer = json(&host, &envelope);
    let state = &answer["result"]["states"][0];
    assert_eq!(state["value"], "\"mimalloc\"", "{answer}");
    assert_eq!(state["position"], "default, by the build", "{answer}");
    let envelope = call(&mut host, t3dd_engine::MemoryInfoCommand::NAME, "{}");
    let answer = json(&host, &envelope);
    let installed = t3dd_alloc::AllocatorChoice::Mimalloc
        .resolve_for_this_target()
        .map(t3dd_alloc::InstalledAllocator::name);
    assert_eq!(
        answer["result"]["allocator"].as_str(),
        installed,
        "{answer}"
    );
}
