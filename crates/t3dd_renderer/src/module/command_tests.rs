//! What the commands of the instances give of a scene drawn on the reference device
//! (`docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/008-surface-de-commande.md`
//! §9).

use std::sync::Arc;

use t3dd_base::test_support::within_limit;
use t3dd_gpu::DeviceId;

use super::image_tests::{fill, open};
use super::rig::{Rig, Rules};
use crate::commands::instances::{InstanceGetArgs, InstanceListArgs, get, list};
use crate::component::FIRST_LAYER;
use crate::state::{HeldScene, RenderModule};
use crate::view::desc::{ViewChange, ViewKind};

/// Fixed (test): the objects of the scene.
const OBJECTS: u32 = 5;

/// A scene of [`OBJECTS`] objects drawn once, with the state of the module that reads it.
fn drawn() -> (Rig, RenderModule) {
    let mut rig = Rig::reference(Rules::default());
    fill(&mut rig, OBJECTS);
    open(&mut rig, 0, ViewKind::Main);
    rig.settle();
    let mut render = RenderModule::new(rig.views());
    render.note_held(core::iter::once(HeldScene {
        device: DeviceId(0),
        world: t3dd_base::TrackId::MAIN,
        shared: Arc::downgrade(rig.shared()),
    }));
    (rig, render)
}

/// The entities of the pages `args` asks, from the first to the last.
fn pages(render: &RenderModule, args: &InstanceListArgs) -> Vec<String> {
    let mut args = args.clone();
    let mut found = Vec::new();
    loop {
        let page = list(render, &args).unwrap_or_else(|error| panic!("the page: {error:?}"));
        found.extend(page.instances.into_iter().map(|held| held.entity));
        if page.next_cursor == 0 {
            return found;
        }
        args.cursor = page.next_cursor;
    }
}

/// The pages give each instance once, whatever their size; a layer nothing is in gives none, a view
/// what it may show. Faults to see failing: the last instance of a page given again by the next one;
/// the layers asked, or those of the view, left out.
#[test]
fn the_pages_of_the_instances_give_each_one_once() {
    within_limit(|| {
        let (rig, render) = drawn();
        let every: Vec<String> = (0..OBJECTS).map(|index| format!("{index}v1")).collect();
        for limit in [0, 1, 2, OBJECTS] {
            let args = InstanceListArgs {
                limit,
                ..InstanceListArgs::default()
            };
            let mut found = pages(&render, &args);
            found.sort();
            assert_eq!(found, every, "pages of {limit}");
        }
        let elsewhere = InstanceListArgs {
            device: Some(1),
            ..InstanceListArgs::default()
        };
        assert!(pages(&render, &elsewhere).is_empty());
        for (layers, expected) in [(FIRST_LAYER, every.len()), (!FIRST_LAYER, 0)] {
            let args = InstanceListArgs {
                layers: Some(layers),
                ..InstanceListArgs::default()
            };
            assert_eq!(pages(&render, &args).len(), expected, "layers {layers:#x}");
        }
        let views = rig.views();
        let view = views
            .board()
            .with(|table| table.iter().map(|(view, _)| view).next());
        let Some(view) = view else {
            panic!("a view is open");
        };
        let seen = InstanceListArgs {
            view: Some(view.to_string()),
            ..InstanceListArgs::default()
        };
        assert_eq!(pages(&render, &seen).len(), every.len());
        let none = ViewChange {
            layers: Some(0),
            ..ViewChange::default()
        };
        assert!(views.set_view(view, none).is_ok());
        assert!(pages(&render, &seen).is_empty());
        let unknown = InstanceListArgs {
            view: Some("9v9".to_owned()),
            ..InstanceListArgs::default()
        };
        assert!(list(&render, &unknown).is_err());
    });
}

/// An entity gives its instance; one that took its index later does not give that of the one before,
/// and a scene that left is not read. Fault to see failing: the generation left out.
#[test]
fn an_instance_is_that_of_its_entity() {
    within_limit(|| {
        let (rig, render) = drawn();
        let of = |entity: &str| {
            get(
                &render,
                &InstanceGetArgs {
                    entity: entity.to_owned(),
                },
            )
        };
        let held = of("3v1").unwrap_or_else(|error| panic!("the instance: {error:?}"));
        assert!(held.slot.is_some() && held.mesh.is_some());
        assert_eq!(held.views.len(), 1);
        assert!(held.views[0].may_show && held.flags.contains(&"visible".to_owned()));
        assert!(of("3v2").is_err() && of("77v1").is_err() && of("three").is_err());
        drop(rig);
        assert!(of("3v1").is_err());
    });
}
