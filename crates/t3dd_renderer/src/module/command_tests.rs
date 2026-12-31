//! What the commands of the render give of a scene drawn on the reference device, those of the
//! instances read directly, the others called through the registry
//! (`docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/008-surface-de-commande.md`
//! §9).

use std::sync::Arc;

use t3dd_base::test_support::{TEST_WAIT_LIMIT, until_within, within_limit};
use t3dd_base::{FrameIndex, NameKey, NanoDuration, Nanos, TrackId};
use t3dd_command::test_support::{CommandGate, ResourceList, envelope_json, test_registry};
use t3dd_command::{CallRequest, Registry};
use t3dd_gpu::test_support::time_image;
use t3dd_gpu::{DeviceId, NumberedImage};
use t3dd_math::{Quat, WorldPosition};
use t3dd_render_graph::card::{CardEntry, of_images};

use super::image_tests::{fill, open};
use super::rig::{self, NO_PAUSE, Rig, Rules};
use crate::commands::card;
use crate::commands::instances::{InstanceGetArgs, InstanceListArgs, get, list};
use crate::commands::stats::{self, StatsReadArgs};
use crate::component::FIRST_LAYER;
use crate::scene::delta::MeshKey;
use crate::scene::intake::ran;
use crate::scene::meshes::MeshState;
use crate::state::{HeldScene, ImageTotals, MeshReport, ModuleReport, RenderModule, SceneReport};
use crate::view::camera::{CameraPlace, Projection};
use crate::view::desc::{ViewChange, ViewKind};
use crate::view::passes::ViewRanks;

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
                .note_images(&[(output, totals, None)], (Nanos(now), NanoDuration(100)));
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
        let card = &images[0]["card"];
        assert_eq!(card["passes"].as_array().map_or(1, Vec::len), 0);
        let why = card["card_why"].as_str().unwrap_or_default();
        assert!(why.contains("gpu.status"), "{why}");
        let both = answer!(calls, "render.stats.read", "{\"images\":8}");
        let images = &both["result"]["images"];
        assert_eq!(images[0]["image"], "3");
        assert_eq!(images[1]["image"], "2");
        let refused = answer!(calls, "render.stats.read", "{\"images\":0}");
        let code = t3dd_command::codes::INVALID_ARGUMENTS.as_str();
        assert_eq!(refused["error"]["code"], code);
    });
}

/// The image `number` of the stage of the first output of a rig.
fn numbered(rig: &Rig, number: u64) -> NumberedImage {
    let (stage, generation) = rig
        .report_of(0)
        .stage
        .unwrap_or_else(|| panic!("the stage of the output"));
    NumberedImage {
        output: stage.to_raw(),
        generation,
        number: FrameIndex(number),
    }
}

/// Has the card of `rig` time the passes `names` as those of `image`.
fn time(rig: &Rig, image: NumberedImage, names: &[&str]) {
    let names: Vec<_> = names.iter().map(|name| rig::named(name)).collect();
    time_image(&rig.device, image, &names).unwrap_or_else(|error| panic!("the times: {error}"));
}

/// The names of the passes of `card`.
fn passes_of(card: &CardEntry) -> Vec<&str> {
    card.passes.iter().map(|held| held.pass.as_str()).collect()
}

/// `render.stats.read` gives each image the times of its own passes, joined by the number the conductor
/// gave it, and says why one has none. Faults to see failing: the number of the graph taken for that of
/// the conductor; the times of the last image given to each; an absent time without a reason.
#[test]
fn the_stats_of_an_image_have_its_times_of_the_card() {
    within_limit(|| {
        let (rig, mut render) = drawn();
        let output = rig.graph_of(0);
        let mut totals = ImageTotals::default();
        for (now, number) in [(1, Some(41)), (2, Some(42)), (3, Some(43)), (4, None)] {
            totals.images += 1;
            let card = number.map(|number| numbered(&rig, number));
            let when = (Nanos(now), NanoDuration(100));
            render.note_images(&[(output, totals, card)], when);
        }
        let read = |render: &RenderModule| {
            let args = StatsReadArgs { images: Some(8) };
            let read = stats::read(render, &args, Some(&*rig.device));
            read.images
                .into_iter()
                .map(|held| held.card)
                .collect::<Vec<_>>()
        };
        let why = |card: &CardEntry| card.card_why.clone().unwrap_or_default();
        assert!(why(&read(&render)[1]).contains("clock"), "not calibrated");
        time(&rig, numbered(&rig, 41), &["render_view_setup"]);
        let both = ["render_view_setup", "render_shade_plain"];
        time(&rig, numbered(&rig, 42), &both);
        let [unnumbered, late, second, first] = &read(&render)[..] else {
            panic!("four images");
        };
        assert_eq!((first.image, passes_of(first)), (Some(41), vec![both[0]]));
        assert_eq!((second.image, passes_of(second)), (Some(42), both.to_vec()));
        for timed in [first, second] {
            assert!(
                timed.card_ns.is_some() && timed.card_why.is_none(),
                "{timed:?}"
            );
            assert!(timed.passes.iter().all(|pass| pass.card_ns.is_some()));
        }
        assert_eq!((late.image, late.card_ns), (Some(43), None));
        assert!(why(late).contains("gpu.timing.history_images"), "{late:?}");
        assert_eq!((unnumbered.image, unnumbered.passes.len()), (None, 0));
        assert!(why(unnumbered).contains("did not number"), "{unnumbered:?}");
    });
}

/// `render.view.get` gives the times of the last image of the view that was timed: not one where it
/// rested, not one still on the card, and without the passes of the other views. Faults to see
/// failing: the last image of the output taken; the passes of every view given.
#[test]
fn a_view_has_the_times_of_its_last_image_timed() {
    within_limit(|| {
        let mut rig = Rig::reference(Rules::default());
        let views = [ViewKind::Main, ViewKind::Editor]
            .map(|kind| rig.open_view(0, kind, Projection::default(), CameraPlace::default()));
        let mut render = RenderModule::new(rig.views());
        let _ = render.note_report(ModuleReport {
            outputs: vec![rig.report_of(0)],
            ..ModuleReport::default()
        });
        let card = |render: &RenderModule| card::of_view(render, Some(&*rig.device), views[1]);
        assert!(
            card(&render)
                .card_why
                .is_some_and(|why| why.contains("clock"))
        );
        time(&rig, numbered(&rig, 1), &["render_view_setup"]);
        let undrawn = card(&render);
        assert!(
            undrawn
                .card_why
                .is_some_and(|why| why.contains("no image drew"))
        );
        let ranks = ViewRanks { view: 1, world: 0 };
        let shown = rig
            .views()
            .board()
            .shown(views[1])
            .cloned()
            .unwrap_or_else(|| panic!("the place of the view"));
        for image in [4, 9] {
            shown.note_drawn(views[1].raw().generation(), ranks, (1, image));
        }
        let its = ["render_view_setup", "render_raster_instances_1"];
        // Before its first image, one of another form gave these names to another view.
        time(&rig, numbered(&rig, 3), &its);
        let none = card(&render);
        assert_eq!((none.image, none.passes.len()), (Some(9), 0));
        assert!(
            none.card_why
                .is_some_and(|why| why.contains("no time of this image"))
        );
        time(
            &rig,
            numbered(&rig, 6),
            &[its[0], "render_raster_instances", its[1]],
        );
        time(
            &rig,
            numbered(&rig, 7),
            &[its[0], "render_raster_instances"],
        );
        let timed = card(&render);
        assert_eq!((timed.image, passes_of(&timed)), (Some(6), its.to_vec()));
        assert_eq!(timed.card_why, None);
    });
}

/// Draws two views on `rig`, whose images are numbered and timed (`Rules::timed`), and reads the times
/// as the commands do: those of an image of the output, and those of each view at the last image that
/// drew it, the other one at rest. The way from the number of the conductor to the answer, through the
/// plan, the submission, the card and its history.
pub(super) fn the_times_come_back_to_their_image(rig: &mut Rig) {
    fill(rig, 4);
    let views = [ViewKind::Main, ViewKind::Editor].map(|kind| open(rig, 0, kind));
    rig.settle();
    let both = rig.last_numbered();
    // The second view alone moves, then none does.
    let place = CameraPlace::new(WorldPosition::from_array([0.5, 1.0, 4.0]), Quat::IDENTITY);
    rig.cameras.insert(views[1].raw().to_word(), place);
    rig.serve();
    assert!(rig.image(0, &[]).is_some_and(ran));
    let moved = rig.last_numbered();
    rig.serve();
    assert!(rig.image(0, &[]).is_some_and(ran));
    let mut render = RenderModule::new(rig.views());
    let _ = render.note_report(ModuleReport {
        outputs: vec![rig.report_of(0)],
        ..ModuleReport::default()
    });
    let mut read = None;
    let came = until_within(TEST_WAIT_LIMIT, NO_PAUSE, &mut || {
        rig.serve();
        let device = Some(&*rig.device);
        let cards = views.map(|view| card::of_view(&render, device, view));
        let whole = of_images(device, &[Some(moved)]);
        let is_there = cards[1].image == Some(moved.number.0) && !cards[1].passes.is_empty();
        read = Some((cards, whole));
        is_there
    });
    let Some(([first, second], whole)) = read else {
        panic!("the times were read");
    };
    assert!(
        came,
        "the times of the image {moved:?}: {second:?}, {whole:?}"
    );
    let names = passes_of(&second);
    for name in [
        "render_view_setup",
        "render_raster_instances_1",
        "render_shade_plain_1",
    ] {
        assert!(names.contains(&name), "{name}: {names:?}");
    }
    assert!(!names.contains(&"render_raster_instances"), "{names:?}");
    assert!(
        first.image.is_some_and(|image| image <= both.number.0),
        "{first:?}"
    );
    assert!(
        passes_of(&first).contains(&"render_raster_instances"),
        "{first:?}"
    );
    let [whole] = &whole[..] else {
        panic!("one image asked");
    };
    assert_eq!((whole.image, whole.card_ns), (second.image, second.card_ns));
    assert!(names.iter().all(|name| passes_of(whole).contains(name)));
    let is_timed = |card: &CardEntry| {
        card.card_ns.is_some() && card.passes.iter().all(|pass| pass.card_ns.is_some())
    };
    for card in [&first, &second, whole] {
        assert_eq!(card.card_why.is_none(), is_timed(card), "{card:?}");
    }
}

/// The same way on the reference device. Faults to see failing: the image planned under the number of
/// the graph; the output of the submission numbered otherwise than that of the command.
#[test]
fn the_times_of_an_image_drawn_come_back_to_it() {
    within_limit(|| {
        let mut rig = Rig::reference(Rules {
            timed: true,
            ..Rules::default()
        });
        the_times_come_back_to_their_image(&mut rig);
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

/// `render.mesh.get` gives a mesh by its place, its name or its key, with its level and how full its meshlets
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
        let by_key = format!("{{\"key\":{}}}", detail["key"]);
        let by_key = answer!(calls, "render.mesh.get", &by_key);
        assert_eq!(&by_key["result"], detail);
        for args in [
            "{\"mesh\":4}",
            "{\"name\":\"tree\"}",
            "{\"key\":\"7\"}",
            "{}",
        ] {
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
        assert!(made["result"]["key"].is_string(), "{made}");
        let flat = "{\"name\":\"flat\",\"shape\":{\"sphere\":{\"radius\":0.0,\"segments\":12}}}";
        let refused = answer!(calls, "render.mesh.create", flat);
        let code = crate::codes::MESH_INVALID.as_str();
        assert_eq!(refused["error"]["code"], code, "{refused}");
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
