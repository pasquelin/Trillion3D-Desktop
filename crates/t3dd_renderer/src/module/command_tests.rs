//! What the commands of the render give of a scene drawn on the reference device, those of the
//! instances read directly, the others called through the registry
//! (`docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/008-surface-de-commande.md`
//! §9).

use std::sync::Arc;

use t3dd_base::test_support::within_limit;
use t3dd_base::{NameKey, NanoDuration, Nanos, TrackId};
use t3dd_command::test_support::{CommandGate, ResourceList, envelope_json, test_registry};
use t3dd_command::{CallRequest, Registry};
use t3dd_gpu::DeviceId;

use super::image_tests::{fill, open};
use super::rig::{Rig, Rules};
use crate::commands::instances::{InstanceGetArgs, InstanceListArgs, get, list};
use crate::component::FIRST_LAYER;
use crate::scene::delta::MeshKey;
use crate::scene::meshes::MeshState;
use crate::state::{HeldScene, ImageTotals, MeshReport, ModuleReport, RenderModule, SceneReport};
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

/// Fixed (test): the bytes the scene of [`Calls`] could give back.
const SPARE_BYTES: u64 = 4_096;
/// Fixed (test): the most triangles of a meshlet of [`Calls`].
const MAX_TRIANGLES: u32 = 124;

/// The commands of the module as a person calls them, through the registry, on a render that serves the
/// device 0 and drew the scene of [`drawn`].
struct Calls {
    registry: Arc<Registry>,
    gate: CommandGate,
    world: ResourceList,
}

impl Calls {
    fn new(rig: &Rig, mut render: RenderModule) -> Self {
        render.note_device(DeviceId(0), true);
        let _ = render.note_report(ModuleReport {
            device: Some(DeviceId(0)),
            max_triangles: MAX_TRIANGLES,
            ..ModuleReport::default()
        });
        let scene = rig.with_scene(|scene| SceneReport::of(DeviceId(0), TrackId::MAIN, scene));
        let scene = SceneReport {
            spare_bytes: SPARE_BYTES,
            ..scene
        };
        let _ = render.note_scenes(core::iter::once(scene));
        let registry = test_registry(&[&crate::commands::SET], Vec::new())
            .unwrap_or_else(|error| panic!("the registry: {error}"));
        let registry = Arc::new(registry);
        let gate = CommandGate::open(&registry).unwrap_or_else(|error| panic!("the gate: {error}"));
        Self {
            registry,
            gate,
            world: ResourceList::new(vec![Box::new(render)]),
        }
    }

    /// The state the commands read and write.
    fn render(&mut self) -> &mut RenderModule {
        self.world
            .resource::<RenderModule>()
            .unwrap_or_else(|| panic!("the state of the module"))
    }
}

/// What `$calls` answers to the command `$name` called with `$args`: the envelope, as JSON, where a
/// number of 64 bits is a text.
macro_rules! answer {
    ($calls:expr, $name:literal, $args:expr) => {{
        let calls: &mut Calls = &mut $calls;
        let envelope = calls
            .gate
            .answer(&mut calls.world, CallRequest::json($name, $args))
            .unwrap_or_else(|error| panic!("{}: {error}", $name));
        envelope_json(&calls.registry, &envelope)
    }};
}

/// `render.scene.trim` says what the scenes give back and asks it of them, once and only when there is
/// something; it refuses a device that is not served. Faults to see failing: the bytes said, the
/// scenes never asked; the device not compared.
#[test]
fn scene_trim_is_played_through_the_registry() {
    within_limit(|| {
        let (rig, render) = drawn();
        let mut calls = Calls::new(&rig, render);
        let refused = answer!(calls, "render.scene.trim", "{\"device\":7}");
        assert_eq!(
            refused["error"]["code"],
            crate::codes::UNKNOWN_DEVICE.as_str()
        );
        assert!(calls.render().take_trims().is_empty());
        let given = answer!(calls, "render.scene.trim", "{}");
        assert_eq!(given["status"], "done");
        assert_eq!(given["result"]["device"], 0);
        assert_eq!(given["result"]["bytes"], SPARE_BYTES.to_string());
        assert_eq!(calls.render().take_trims(), [DeviceId(0)]);
        let _ = calls.render().note_scenes(core::iter::empty());
        let nothing = answer!(calls, "render.scene.trim", "{\"device\":0}");
        assert_eq!(nothing["result"]["bytes"], "0");
        assert!(calls.render().take_trims().is_empty());
    });
}

/// `render.stats.read` gives the last image alone, or as many as asked, the newest first, and why it has
/// no time of the card; no image at all is refused. Faults to see failing: the argument left out; the
/// passes kept given as those left out.
#[test]
fn stats_read_is_played_through_the_registry() {
    within_limit(|| {
        let (rig, render) = drawn();
        let mut calls = Calls::new(&rig, render);
        let output = rig.graph_of(0);
        let first = ImageTotals {
            images: 2,
            recorded: 20,
            ..ImageTotals::default()
        };
        let second = ImageTotals {
            images: 3,
            recorded: 21,
            kept: 4,
            skipped: 5,
            lost: 1,
            changes: 7,
            sent_bytes: 640,
        };
        for (now, totals) in [(1, first), (2, second)] {
            calls
                .render()
                .note_images(&[(output, totals)], (Nanos(now), NanoDuration(100)));
        }
        let last = answer!(calls, "render.stats.read", "{}");
        let images = &last["result"]["images"];
        assert_eq!(images.as_array().map_or(0, Vec::len), 1);
        for (field, expected) in [
            ("image", "3"),
            ("images", "1"),
            ("changes_applied", "7"),
            ("sent_bytes", "640"),
            ("passes_recorded", "1"),
            ("passes_kept", "4"),
            ("passes_skipped", "5"),
            ("images_lost", "1"),
        ] {
            assert_eq!(images[0][field], expected, "{field}");
        }
        assert_eq!(images[0]["output"], output.to_text());
        assert_eq!(last["result"]["card_ns"].as_array().map_or(1, Vec::len), 0);
        let why = last["result"]["card_why"].as_str().unwrap_or_default();
        assert!(why.contains("gpu.timing.get"), "{why}");
        let both = answer!(calls, "render.stats.read", "{\"images\":8}");
        let images = &both["result"]["images"];
        assert_eq!(images[0]["image"], "3");
        assert_eq!(images[1]["image"], "2");
        let refused = answer!(calls, "render.stats.read", "{\"images\":0}");
        let code = t3dd_command::codes::INVALID_ARGUMENTS.as_str();
        assert_eq!(refused["error"]["code"], code);
    });
}

/// `render.policy.list` gives the lines of each device, none measured, and none of a device that is not
/// served. Faults to see failing: the device left out; a line that says « measured ».
#[test]
fn policy_list_is_played_through_the_registry() {
    within_limit(|| {
        let (rig, render) = drawn();
        let mut calls = Calls::new(&rig, render);
        let every = answer!(calls, "render.policy.list", "{}");
        let lines = every["result"]["lines"].as_array().cloned();
        let lines = lines.unwrap_or_else(|| panic!("the lines: {every}"));
        let keys: Vec<_> = lines.iter().map(|line| line["key"].as_str()).collect();
        let expected = [
            "raster_path",
            "visibility_storage",
            "triangle_cull",
            "occlusion_shape",
        ];
        assert_eq!(keys, expected.map(Some));
        for line in &lines {
            assert_eq!(line["device"], 0);
            assert_eq!(line["how"], "unmeasured");
            assert!(line["gain_permille"].is_null());
        }
        assert_eq!(lines[0]["drawn_with"], "instances");
        assert!(lines[3]["drawn_with"].is_null());
        let none = answer!(calls, "render.policy.list", "{\"device\":7}");
        assert_eq!(none["result"]["lines"].as_array().map_or(1, Vec::len), 0);
    });
}

/// `render.policy.set` forces a line, which `render.policy.list` says then, and `auto` gives it back; it
/// refuses another device, a way this build does not draw, and a word of another line. Faults to see
/// failing: the line said forced, the table left as it was; the refusals exchanged.
#[test]
fn policy_set_is_played_through_the_registry() {
    within_limit(|| {
        let (rig, render) = drawn();
        let mut calls = Calls::new(&rig, render);
        for (args, code) in [
            (
                "{\"device\":7,\"key\":\"raster_path\",\"value\":\"instances\"}",
                crate::codes::UNKNOWN_DEVICE,
            ),
            (
                "{\"device\":0,\"key\":\"raster_path\",\"value\":\"mesh\"}",
                crate::codes::CAPABILITY_MISSING,
            ),
            (
                "{\"device\":0,\"key\":\"triangle_cull\",\"value\":\"mesh\"}",
                t3dd_command::codes::INVALID_ARGUMENTS,
            ),
        ] {
            let refused = answer!(calls, "render.policy.set", args);
            assert_eq!(refused["error"]["code"], code.as_str(), "{args}");
        }
        for (value, how) in [("instances", "forced"), ("auto", "unmeasured")] {
            let args = format!("{{\"device\":0,\"key\":\"raster_path\",\"value\":\"{value}\"}}");
            let set = answer!(calls, "render.policy.set", &args);
            let lines = &set["result"]["lines"];
            assert_eq!(lines.as_array().map_or(0, Vec::len), 1);
            assert_eq!(lines[0]["value"], "instances");
            assert_eq!(lines[0]["how"], how);
            let every = answer!(calls, "render.policy.list", "{}");
            assert_eq!(every["result"]["lines"][0], lines[0]);
        }
    });
}

/// `render.mesh.get` gives a mesh by its place or by its name, with its level and how full its meshlets
/// are; it refuses one nobody knows. Faults to see failing: the name left out; the fill counted on the
/// meshlets alone.
#[test]
fn mesh_get_is_played_through_the_registry() {
    within_limit(|| {
        let (rig, render) = drawn();
        let mut calls = Calls::new(&rig, render);
        let Ok(rock) = NameKey::new("rock") else {
            panic!("a name");
        };
        let mesh = MeshReport {
            world: TrackId::MAIN,
            mesh: 3,
            key: MeshKey::of_name(rock),
            state: MeshState::Ready,
            meshlets: 2,
            triangles: MAX_TRIANGLES,
            bytes: 960,
            name: Some(rock),
            users: 5,
        };
        let _ = calls.render().note_meshes([mesh].iter());
        let by_name = answer!(calls, "render.mesh.get", "{\"name\":\"rock\"}");
        let detail = &by_name["result"];
        assert_eq!(detail["name"], "rock");
        assert_eq!(detail["mesh"]["mesh"], 3);
        assert_eq!(detail["mesh"]["state"], "ready");
        assert_eq!(detail["levels"].as_array().map_or(0, Vec::len), 1);
        assert_eq!(detail["levels"][0]["meshlets"], 2);
        assert_eq!(detail["fill_permille"], 500);
        assert_eq!(detail["bytes"], "960");
        let by_place = answer!(calls, "render.mesh.get", "{\"mesh\":3}");
        assert_eq!(&by_place["result"], detail);
        for args in ["{\"mesh\":4}", "{\"name\":\"tree\"}", "{}"] {
            let refused = answer!(calls, "render.mesh.get", args);
            let code = crate::codes::UNKNOWN_MESH.as_str();
            assert_eq!(refused["error"]["code"], code, "{args}");
        }
    });
}

/// `render.mesh.destroy` forgets a mesh and gives what it was, as `render.mesh.create` takes it; it
/// refuses a name nothing is registered under. Faults to see failing: the mesh given, still
/// registered; a name unknown answered as done.
#[test]
fn mesh_destroy_is_played_through_the_registry() {
    within_limit(|| {
        let (rig, render) = drawn();
        let mut calls = Calls::new(&rig, render);
        let args = "{\"name\":\"rock\",\"generator\":{\"seed\":7,\"size\":0.5}}";
        let made = answer!(calls, "render.mesh.create", args);
        assert_eq!(made["status"], "done");
        assert_eq!(calls.render().named_meshes().iter().count(), 1);
        let gone = answer!(calls, "render.mesh.destroy", "{\"name\":\"rock\"}");
        assert_eq!(gone["result"], made["result"]);
        assert_eq!(gone["result"]["name"], "rock");
        assert_eq!(calls.render().named_meshes().iter().count(), 0);
        let again = answer!(calls, "render.mesh.create", &gone["result"].to_string());
        assert_eq!(again["result"], made["result"]);
        let refused = answer!(calls, "render.mesh.destroy", "{\"name\":\"tree\"}");
        let code = crate::codes::UNKNOWN_MESH.as_str();
        assert_eq!(refused["error"]["code"], code);
    });
}
