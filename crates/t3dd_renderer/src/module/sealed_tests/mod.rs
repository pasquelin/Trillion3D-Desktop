//! The images on the card: the scenes, the views and the passes of the render, drawn by the package
//! of the sealed test shaders the tooling makes (`dev.test_shaders.generate`), which compiles the
//! sources of `tests/shaders/`, and read back. Each test is ignored by default and run by the step
//! `sealed-draw` of `tools/check.sh`; without the package or without an adapter at the floor it says
//! it is skipped, never fails.

mod helpers;
mod ray_casting;

use std::rc::Rc;

use t3dd_base::test_support::{TEST_WAIT_LIMIT, until_within, within_limit};
use t3dd_collections::NameId;
use t3dd_geometry::{
    BuildParams, BuiltMesh, GeometryError, MeshData, MeshPart, ShapeDesc, build_mesh, build_shape,
};
use t3dd_gpu::conformance::{NO_ADAPTER_AT_THE_FLOOR, SealedPackage, open_auto_device};
use t3dd_gpu::{
    DeviceOptions, GpuDevice, PieceUse, PipelineDesc, PipelineFallbacks, PipelineId, PipelineKind,
    PipelineReads, PipelineState, SealedArtifact, StageEntry,
};
use t3dd_gpu_kernels::format::GROUP_THREADS;
use t3dd_gpu_kernels::shaders::generated::KernelPush;
use t3dd_math::{AXES, Quat, Vec3, WorldPosition};
use t3dd_shader::{RecipeDecl, ShaderError};
use t3dd_shader_package::format::Stage;

use super::command_tests::the_times_come_back_to_their_image;
use super::image_tests::passes;
use super::rig::probe::{DEPTH_GROUP_SIDE, DepthCopyPush, Seen};
use super::rig::{NO_PAUSE, Object, Pipes, Rig, Rules, Step, named};
use super::switch_tests::{EVERY, STILL, look_from, still, submitted};
use crate::component::{DrawFlags, MeshShape, MeshSource, RenderedMesh};
use crate::cull::CullTests;
use crate::pipelines::{PipelineTable, Pipelines, Supply};
use crate::scene::intake::ran;
use crate::settings::{RenderMeshletSettings, RenderSceneSettings};
use crate::shaders::generated::{
    CullInstancesPush, CullMeshletsPush, HelperPush, RENDER_SHADE_PLAIN, RasterPush,
    SceneApplyPush, ShadePush, SortGroupsPush, ViewSetupPush,
};
use crate::view::camera::{CameraPlace, Projection};
use crate::view::desc::{ViewKind, ViewOutputId};

/// Fixed (test): the vertical field of view of the views of the tests, a third of a half turn.
const FOV: f32 = core::f32::consts::FRAC_PI_3;
/// Fixed (test): how far a colour of the card may be from that of the processor: a step of the ten
/// bits of a tint, and the sixteen bits of a channel.
const COLOR_TOLERANCE: f32 = 0.004;

/// What copies the depth of a view to a buffer the tests read back.
const COPY_DEPTH: RecipeDecl = RecipeDecl {
    name: "render.tests.copy_depth",
    entries: &[(Stage::Compute, "copy_depth")],
    ..RENDER_SHADE_PLAIN
};

/// What compiles a recipe of the tests: its source in `tests/shaders/`, the threads of its groups,
/// the bytes pushed.
fn source_of(recipe: &RecipeDecl) -> (&'static str, [u32; 3], usize) {
    const ONE: [u32; 3] = [1, 1, 1];
    const SLOTS: [u32; 3] = [64, 1, 1];
    const KERNELS: [u32; 3] = [GROUP_THREADS, 1, 1];
    match recipe.name {
        "render.apply_moves" | "render.apply_steps" => {
            ("render_scene_apply", SLOTS, size_of::<SceneApplyPush>())
        }
        "render.view_setup" => ("render_view_setup", ONE, size_of::<ViewSetupPush>()),
        "render.cull_instances" => {
            let push = size_of::<CullInstancesPush>();
            ("render_cull_instances", SLOTS, push)
        }
        "render.write_meshlet_dispatch" => {
            let push = size_of::<CullInstancesPush>();
            ("render_cull_instances", ONE, push)
        }
        "render.cull_meshlets" => {
            let push = size_of::<CullMeshletsPush>();
            ("render_cull_meshlets", SLOTS, push)
        }
        "gpu_kernels.scan_reduce"
        | "gpu_kernels.scan_spine"
        | "gpu_kernels.scan_downsweep"
        | "gpu_kernels.args_encode" => ("kernels", KERNELS, size_of::<KernelPush>()),
        "render.write_groups" => ("render_sort_groups", ONE, size_of::<SortGroupsPush>()),
        "render.sort_groups" => ("render_sort_groups", SLOTS, size_of::<SortGroupsPush>()),
        "render.raster_instances" | "render.raster_two_sided" => {
            ("render_raster_instances", ONE, size_of::<RasterPush>())
        }
        "render.shade_plain" => ("render_shade_plain", [8, 8, 1], size_of::<ShadePush>()),
        "render.helpers" => ("render_helpers", ONE, size_of::<HelperPush>()),
        "render.grid" => ("render_grid", ONE, size_of::<HelperPush>()),
        "render.tests.copy_depth" => {
            let group = [DEPTH_GROUP_SIDE, DEPTH_GROUP_SIDE, 1];
            ("test_depth_copy", group, size_of::<DepthCopyPush>())
        }
        other => panic!("{other} has a source of the sealed tests"),
    }
}

/// The pipelines of the render made of `package` on `device`.
fn pipelines(package: &SealedPackage, device: &GpuDevice) -> Pipelines {
    let mut table = PipelineTable::default();
    let _ = table.serve(&mut Sealed { package, device });
    table
        .ready()
        .unwrap_or_else(|| panic!("every pipeline is made"))
}

/// The package on a device: each pipeline made at once.
struct Sealed<'p> {
    package: &'p SealedPackage,
    device: &'p GpuDevice,
}

impl Supply for Sealed<'_> {
    fn prepare(&mut self, recipe: &RecipeDecl) -> Result<PipelineId, ShaderError> {
        let (source, group, push) = source_of(recipe);
        let (bytes, index) = self
            .package
            .artifact(source)
            .unwrap_or_else(|fault| panic!("{fault}"));
        let package = self
            .package
            .verified(self.device)
            .unwrap_or_else(|error| panic!("the package verifies: {error:?}"));
        let artifact = SealedArtifact {
            bytes: &bytes,
            package: &package,
            index,
        };
        let entry = |name: &str| {
            let entry: NameId = named(name);
            StageEntry { artifact, entry }
        };
        let kind = match recipe.entries {
            [(_, kernel)] => PipelineKind::Compute {
                kernel: entry(kernel),
                group,
            },
            [(_, vertex), (_, fragment)] => PipelineKind::Render {
                vertex: entry(vertex),
                fragment: Some(entry(fragment)),
            },
            entries => panic!("one kernel, or two stages: {}", entries.len()),
        };
        Ok(self.device.create_pipeline_now(&PipelineDesc {
            name: named("render.tests.sealed"),
            kind,
            constants: &[],
            fixed: recipe.fixed,
            targets: recipe.targets,
            push_bytes: t3dd_base::saturated_u32(push),
            reads: PipelineReads::default(),
            pieces: PieceUse::Whole,
            fallbacks: PipelineFallbacks::default(),
            account: super::rig::account("render.tests.pipelines"),
        }))
    }

    fn state(&self, pipeline: PipelineId) -> PipelineState {
        self.device.pipeline_state(pipeline)
    }

    fn loading_done(&self) -> bool {
        false
    }
}

/// The rig on the card, its views read back; `None`, said "skipped", without a card or a package.
fn open(rules: Rules) -> Option<Rig> {
    let (mut rig, package) = open_unwatched(rules)?;
    watch(&mut rig, &package);
    Some(rig)
}

/// Has the views of `rig` read back: each is drawn at every image from now on.
fn watch(rig: &mut Rig, package: &SealedPackage) {
    let copy_depth = Sealed {
        package,
        device: &rig.device,
    }
    .prepare(&COPY_DEPTH)
    .unwrap_or_else(|error| panic!("the copy of the depth: {error}"));
    rig.watch(copy_depth);
}

/// The rig on the card with the passes of the render alone, and its shaders; `None` as [`open`].
fn open_unwatched(rules: Rules) -> Option<(Rig, Rc<SealedPackage>)> {
    let package = Rc::new(SealedPackage::for_a_test()?);
    let given = Rc::clone(&package);
    let open = || open_auto_device(&t3dd_gpu_metal::REALIZATION, &DeviceOptions::default());
    let pipes: Pipes = Box::new(move |device: &GpuDevice| pipelines(&given, device));
    let rig = Rig::on(rules, &open, &pipes);
    if rig.is_none() {
        eprintln!("skipped: {NO_ADAPTER_AT_THE_FLOOR}");
    }
    Some((rig?, package))
}

/// An image large enough that every object of the tests fills whole pixels.
fn wide() -> Rules {
    Rules {
        extent: [320, 240],
        ..Rules::default()
    }
}

fn perspective() -> Projection {
    Projection::Perspective {
        vertical_fov_rad: FOV,
        near_m: 0.0,
    }
}

/// Opens the main view of the output `rank`, at the origin along `-z`.
fn main_view(rig: &mut Rig, rank: usize) -> ViewOutputId {
    rig.open_view(rank, ViewKind::Main, perspective(), CameraPlace::default())
}

/// A box of `half` metres and of the linear colour `tint`.
fn cuboid(half: [f32; AXES], tint: [f32; AXES]) -> RenderedMesh {
    RenderedMesh {
        mesh: MeshSource::Shape(MeshShape::Box { half }),
        tint,
        ..RenderedMesh::default()
    }
}

/// A cube of one metre at `position`.
fn cube(position: [f64; AXES]) -> Object {
    Object::new(cuboid([0.5; AXES], [1.0; AXES]), position)
}

/// The entities `seen` shows, each with its pixels and the mean of their columns.
fn shown(rig: &Rig, seen: &Seen) -> std::collections::BTreeMap<u32, (u32, f32)> {
    let mut sums = std::collections::BTreeMap::<u32, (u32, f32)>::new();
    for at in seen.pixels() {
        let Some(slot) = seen.slot(at) else { continue };
        let entity = rig
            .entity_of(slot)
            .unwrap_or_else(|| panic!("the slot {slot} shown is held"));
        let sum = sums.entry(entity).or_default();
        *sum = (sum.0 + 1, sum.1 + at[0] as f32);
    }
    for sum in sums.values_mut() {
        sum.1 /= sum.0 as f32;
    }
    sums
}

/// The objects of the first image: boxes turned, stretched and mirrored, one behind another, and a
/// sphere.
fn first_scene() -> Vec<Object> {
    let turned =
        |axis: [f32; AXES], angle| Quat::from_axis_angle(Vec3::from_array(axis).normalize(), angle);
    let sphere = RenderedMesh {
        mesh: MeshSource::Shape(MeshShape::Sphere {
            radius: 0.8,
            segments: 128,
        }),
        tint: [0.2, 0.9, 0.4],
        ..RenderedMesh::default()
    };
    vec![
        Object {
            rotation: turned([1.0, 2.0, 0.5], 0.7),
            ..Object::new(cuboid([0.6, 0.4, 0.5], [0.9, 0.3, 0.2]), [-1.8, 0.7, -6.0])
        },
        Object {
            rotation: turned([0.0, 1.0, 1.0], 1.9),
            scale: Vec3::new(2.0, 0.5, 1.2),
            ..Object::new(cuboid([0.5; AXES], [0.2, 0.4, 0.9]), [1.5, 1.0, -7.0])
        },
        Object {
            rotation: turned([1.0, 0.0, 0.3], -0.8),
            // Mirrored: its faces turn the other way.
            scale: Vec3::new(-1.0, 1.4, 0.8),
            ..Object::new(cuboid([0.7, 0.5, 0.4], [1.0, 1.0, 1.0]), [0.2, -1.2, -5.0])
        },
        // Behind the first one, wider: seen around it.
        Object::new(cuboid([2.5, 1.0, 0.3], [0.5, 0.5, 0.1]), [-1.0, 0.4, -10.0]),
        Object::new(sphere, [2.2, -0.9, -6.0]),
    ]
}

/// Compares what the card shows of `rig` with the picture of the processor, its camera turned by
/// `rotation`: the object of each pixel, the borders of the objects left out, then the colour of
/// each pixel of a flat face and of the sky.
#[track_caller]
fn assert_is_the_picture(rig: &Rig, seen: &Seen, rotation: Quat) {
    let picture = ray_casting::cast(&rig.objects, &rig.light, (rotation, FOV), seen.extent);
    let (mut compared, mut colored) = (0_usize, 0_usize);
    let mut met = std::collections::BTreeSet::new();
    for at in seen.pixels() {
        if !picture.is_inside(at) {
            continue;
        }
        compared += 1;
        let wanted = picture.pixel(at);
        let entity = seen.slot(at).and_then(|slot| rig.entity_of(slot));
        assert_eq!(entity, wanted.entity, "the object of the pixel {at:?}");
        met.extend(entity);
        // The facets of a sphere are not its surface; the sky has another direction per pixel.
        if entity.is_some() && !picture.is_in_a_face(at) {
            continue;
        }
        colored += 1;
        let [red, green, blue, alpha] = seen.color[seen.rank(at)];
        for (channel, wanted) in [red, green, blue].into_iter().zip(wanted.color) {
            assert!(
                (channel - wanted).abs() <= COLOR_TOLERANCE,
                "the pixel {at:?}: {channel}, not {wanted}"
            );
        }
        assert_eq!(alpha, 1.0);
    }
    let all = seen.visibility.len();
    assert!(
        compared * 10 > all * 8,
        "{compared} pixels compared of {all}"
    );
    assert!(
        colored * 10 > all * 7,
        "{colored} colours compared of {all}"
    );
    assert_eq!(met.len(), rig.objects.len(), "every object is seen");
}

/// The first image: the object at each pixel is that of a rasterizer of the processor, borders left
/// out, and its colour that of the plain light. Fault to see failing: the depth compared the other
/// way; the mirrored box drawn inside out.
#[test]
#[ignore = "draws on the card with the sealed test shaders: run by the step sealed-draw"]
fn first_image_matches_the_reference_rasterizer() {
    within_limit(|| {
        let Some(mut rig) = open(wide()) else { return };
        for (index, object) in (0..).zip(first_scene()) {
            let _ = rig.add(index, object);
        }
        let view = main_view(&mut rig, 0);
        rig.settle();
        let seen = rig.seen(0, view);
        assert_eq!(seen.extent, [320, 240]);
        assert_is_the_picture(&rig, &seen, Quat::default());
        assert_eq!(seen.counts.instances_kept, 5);
        assert_eq!(seen.counts.meshlets_overflow, 0);
    });
}

/// On the card as on the reference device: a view with nothing new to show submits none of the passes
/// of the render and sends no byte, image after image; an object that moves draws it again with all of
/// them, then nothing again, and what the view shows is where the object went. Faults to see failing:
/// the passes declared without their switch; the version of the scene left out of the facts.
#[test]
#[ignore = "draws on the card with the sealed test shaders: run by the step sealed-draw"]
fn still_view_submits_none_of_its_passes() {
    within_limit(|| {
        let Some((mut rig, package)) = open_unwatched(wide()) else {
            return;
        };
        let _ = rig.add(0, cube([-1.5, 0.0, -6.0]));
        let _ = rig.add(1, cube([0.0, 0.0, -6.0]));
        let view = main_view(&mut rig, 0);
        rig.settle();
        let assert_still = |rig: &mut Rig| {
            let (_, sent) = rig.brought(0);
            for turn in 0..STILL {
                still(rig, 0);
                assert_eq!(submitted(rig, 0, EVERY), 0, "still image {turn}");
            }
            assert_eq!(rig.brought(0).1, sent, "bytes sent for a still scene");
        };
        assert_still(&mut rig);

        let every = passes(&rig, 0, EVERY).len();
        let (_, sent) = rig.brought(0);
        let moved = rig.move_to(1, [1.5, 0.0, -6.0]);
        assert!(rig.image(0, &[moved]).is_some_and(ran));
        assert_eq!(submitted(&rig, 0, EVERY), every, "an object moved");
        assert!(rig.brought(0).1 > sent, "its placement is sent");
        assert_still(&mut rig);

        // Read back only now: a view read at each image is drawn at each image.
        watch(&mut rig, &package);
        rig.settle();
        let seen = rig.seen(0, view);
        let columns = shown(&rig, &seen);
        let (left, right) = (columns[&0].1, columns[&1].1);
        let middle = seen.extent[0] as f32 * 0.5;
        assert!(left < middle && right > middle, "{left} {right}");
    });
}

/// Two views of one world on one output, one of which moves alone: the card tests no instance and no
/// meshlet for the other, whose last counts and image stay; once it moves it is tested again. Fault
/// to see failing: the elimination made for every view as soon as one is drawn.
#[test]
#[ignore = "draws on the card with the sealed test shaders: run by the step sealed-draw"]
fn a_still_view_costs_nothing_beside_one_that_moves() {
    within_limit(|| {
        let Some((mut rig, _)) = open_unwatched(wide()) else {
            return;
        };
        let _ = rig.add(0, cube([-1.5, 0.0, -6.0]));
        let _ = rig.add(1, cube([1.5, 0.0, -6.0]));
        let place = CameraPlace::default();
        let moving = main_view(&mut rig, 0);
        let still_one = rig.open_view(0, ViewKind::Editor, perspective(), place);
        let last_of = |rig: &Rig, view| {
            let held = rig.counts.iter().find(|(held, ..)| *held == view);
            held.map(|(_, image, counts)| (*image, *counts))
        };
        rig.settle();
        let came = until_within(TEST_WAIT_LIMIT, NO_PAUSE, &mut || {
            rig.serve();
            [moving, still_one]
                .iter()
                .all(|view| last_of(&rig, *view).is_some_and(|(_, held)| held.instances_kept == 2))
        });
        assert!(came, "{:?}", rig.counts);
        let before = last_of(&rig, still_one);
        rig.rested.clear();
        for (moves, rests) in [(moving, still_one), (still_one, moving)] {
            let kept = last_of(&rig, rests);
            look_from(&mut rig, moves, 0.1);
            still(&mut rig, 0);
            let came = until_within(TEST_WAIT_LIMIT, NO_PAUSE, &mut || {
                rig.serve();
                rig.rested.iter().any(|(view, ..)| *view == rests)
            });
            assert!(came, "the counts of the image come back");
            for (view, _, counts) in rig.rested.drain(..) {
                assert_eq!(view, rests);
                assert_eq!((counts.instances_tested, counts.meshlets_tested), (0, 0));
            }
            assert_eq!(last_of(&rig, rests), kept, "its last counts stay");
            let drawn = last_of(&rig, moves).map(|(_, counts)| counts.instances_tested);
            assert_eq!(drawn, Some(2));
        }
        assert_ne!(
            last_of(&rig, still_one),
            before,
            "tested again once it moved"
        );
    });
}

/// Ten thousand kilometres from the origin of the world, the image is the same: every position is
/// taken relative to the camera in two parts. Fault to see failing: the low part of a position
/// forgotten.
#[test]
#[ignore = "draws on the card with the sealed test shaders: run by the step sealed-draw"]
fn the_image_is_the_same_far_from_the_origin() {
    within_limit(|| {
        const FAR: [f64; AXES] = [1.0e7, -2.0e6, 1.0e7];
        let picture = |far: bool| {
            let mut rig = open(wide())?;
            let away = if far { FAR } else { [0.0; AXES] };
            for (index, object) in (0..).zip(first_scene()) {
                let [x, y, z] = object.position.to_array();
                let position = [x + away[0], y + away[1], z + away[2]];
                let position = WorldPosition::from_array(position);
                let _ = rig.add(index, Object { position, ..object });
            }
            let place = CameraPlace::new(WorldPosition::from_array(away), Quat::default());
            let view = rig.open_view(0, ViewKind::Main, perspective(), place);
            rig.settle();
            let seen = rig.seen(0, view);
            Some((shown(&rig, &seen), seen))
        };
        let (Some((near, _)), Some((far, seen))) = (picture(false), picture(true)) else {
            return;
        };
        assert!(seen.covered() > 0);
        assert_eq!(near.len(), far.len());
        for (entity, (pixels, column)) in near {
            let (others, other) = far[&entity];
            // A border may round to its neighbour.
            assert!(
                pixels.abs_diff(others) * 100 <= pixels,
                "{pixels}, {others}"
            );
            assert!((column - other).abs() < 0.1, "{column}, {other}");
        }
    });
}

/// Ten thousand kilometres from the origin of the world, where the camera and the objects say
/// fractions of a millimetre, the place the card gives each object relative to the camera is that
/// of the processor to the millimetre. Fault to see failing: the low part of a position forgotten.
#[test]
#[ignore = "draws on the card with the sealed test shaders: run by the step sealed-draw"]
fn relative_position_is_millimetric_at_1e7_m() {
    within_limit(|| {
        const MILLIMETRE: f64 = 0.001;
        const OBJECTS: u32 = 24;
        // Fixed (format): the words of `VisibleInstance` that hold its place, then its slot.
        const PLACE: core::ops::Range<usize> = 4..7;
        const SLOT: usize = 7;
        let camera = [1.0e7 + 0.123_4, -1.0e7 - 0.567_8, 1.0e7 + 0.901_2];
        let Some(mut rig) = open(wide()) else { return };
        for index in 0..OBJECTS {
            let (column, row) = (f64::from(index % 6), f64::from(index / 6));
            let away = [column * 1.001_3 - 2.5, row * 1.000_7 - 1.5, -9.000_4 - row];
            let _ = rig.add(
                index,
                cube(core::array::from_fn(|axis| camera[axis] + away[axis])),
            );
        }
        let place = CameraPlace::new(WorldPosition::from_array(camera), Quat::default());
        let view = rig.open_view(0, ViewKind::Main, perspective(), place);
        rig.settle();
        let seen = rig.seen(0, view);
        let mut read = 0;
        for words in seen.instances() {
            let entity = rig.entity_of(words[SLOT]);
            let entity = entity.unwrap_or_else(|| panic!("the object of the slot {}", words[SLOT]));
            let object = rig.objects[&entity].position.to_array();
            for (axis, word) in words[PLACE].iter().enumerate() {
                let card = f64::from(f32::from_bits(*word));
                let exact = object[axis] - camera[axis];
                assert!(
                    (card - exact).abs() < MILLIMETRE,
                    "the object {entity}, axis {axis}: {card} for {exact}"
                );
            }
            read += 1;
        }
        assert_eq!(read, OBJECTS);
    });
}

/// An object whose mesh is on its way to the card draws nothing and is counted; the one beside it
/// is drawn, and both are once the mesh came. Fault to see failing: an object without its mesh kept
/// by the elimination.
#[test]
#[ignore = "draws on the card with the sealed test shaders: run by the step sealed-draw"]
fn mesh_pending_draws_nothing_and_counts() {
    within_limit(|| {
        let Some(mut rig) = open(wide()) else { return };
        let _ = rig.add(0, cube([-1.0, 0.0, -6.0]));
        let view = main_view(&mut rig, 0);
        rig.settle();
        let ball = RenderedMesh {
            mesh: MeshSource::Shape(MeshShape::sphere(0.5)),
            ..RenderedMesh::default()
        };
        let added = rig.add(1, Object::new(ball, [1.0, 0.0, -6.0]));
        // No point of service since: nobody built the mesh.
        assert!(rig.image(0, &[added]).is_some_and(|end| end.lost.is_none()));
        assert_eq!(rig.with_scene(|scene| scene.model.mesh_pending()), 1);
        let image = rig.shared().link.images();
        rig.serve();
        let counts = rig.counts.iter().find(|(held, ..)| *held == view);
        let Some((_, read, counts)) = counts else {
            panic!("the counts of the view");
        };
        assert_eq!(*read, image, "the counts of the image without the mesh");
        assert_eq!((counts.instances_kept, counts.mesh_pending), (1, 1));
        rig.settle();
        let seen = rig.seen(0, view);
        assert_eq!(
            (seen.counts.instances_kept, seen.counts.mesh_pending),
            (2, 0)
        );
        assert_eq!(shown(&rig, &seen).len(), 2);
    });
}

/// An instance removed is not drawn at the next image, and the others stay. Fault to see failing:
/// the record of a slot freed left as it was.
#[test]
#[ignore = "draws on the card with the sealed test shaders: run by the step sealed-draw"]
fn vanished_instance_stops_drawing() {
    within_limit(|| {
        let Some(mut rig) = open(wide()) else { return };
        let _ = rig.add(0, cube([-1.0, 0.0, -6.0]));
        let _ = rig.add(1, cube([1.0, 0.0, -6.0]));
        let view = main_view(&mut rig, 0);
        rig.settle();
        let seen = rig.seen(0, view);
        assert_eq!(shown(&rig, &seen).len(), 2);
        let gone = rig.remove(0);
        assert!(rig.image(0, &[gone]).is_some_and(|end| end.lost.is_none()));
        let seen = rig.seen(0, view);
        let left: Vec<u32> = shown(&rig, &seen).into_keys().collect();
        assert_eq!(left, [1]);
        assert_eq!(seen.counts.instances_kept, 1);
    });
}

/// A complete publication replaces the whole scene at once: an instance is where it says from the
/// first image, and one it does not name is gone. Fault to see failing: the absent instances kept.
#[test]
#[ignore = "draws on the card with the sealed test shaders: run by the step sealed-draw"]
fn complete_publication_replaces_without_interpolating() {
    within_limit(|| {
        let Some(mut rig) = open(wide()) else { return };
        let _ = rig.add(0, cube([-2.0, 0.0, -6.0]));
        let _ = rig.add(1, cube([0.0, 0.0, -6.0]));
        let view = main_view(&mut rig, 0);
        rig.settle();
        let before = rig.seen(0, view);
        let before = shown(&rig, &before);
        let _ = rig.remove(1);
        let _ = rig.move_to(0, [2.0, 0.0, -6.0]);
        let whole = rig.whole();
        assert!(rig.image(0, &[whole]).is_some_and(|end| end.lost.is_none()));
        let after = rig.seen(0, view);
        let after = shown(&rig, &after);
        assert_eq!(after.len(), 1);
        // Symmetrical about the middle of the image: there already, not on its way.
        let (left, right) = (before[&0].1, after[&0].1);
        assert!((left + right - 319.0).abs() < 1.0, "{left}, {right}");
    });
}

/// An index destroyed and taken again in one step: its new owner is drawn, where it is. Fault to see
/// failing: the cut after the disappearances removed, the disappearance applied last.
#[test]
#[ignore = "draws on the card with the sealed test shaders: run by the step sealed-draw"]
fn a_vanished_index_and_its_new_owner_in_one_step_keep_their_order() {
    within_limit(|| {
        let Some(mut rig) = open(wide()) else { return };
        for index in 0..32 {
            let _ = rig.add(index, cube([-2.0, 0.0, -6.0]));
        }
        let view = main_view(&mut rig, 0);
        rig.settle();
        let mut step = Step::default();
        for index in 0..32 {
            let gone = rig.remove(index);
            step.head.extend(gone.head);
            step.placements.extend(gone.placements);
            let born = rig.add(
                index,
                Object {
                    generation: 2,
                    ..cube([f64::from(index % 8) - 3.5, f64::from(index / 8) - 1.5, -9.0])
                },
            );
            step.rows.extend(born.rows);
            step.added.extend(born.added);
        }
        assert!(rig.image(0, &[step]).is_some_and(|end| end.lost.is_none()));
        let seen = rig.seen(0, view);
        assert_eq!(shown(&rig, &seen).len(), 32);
        assert_is_the_picture(&rig, &seen, Quat::default());
    });
}

/// The steps read in the memory of the processor and those copied on the card first give the same
/// state, to the bit, two steps of an image that move the same objects included. Fault to see
/// failing: the offset of a unit forgotten on one of the two ways.
#[test]
#[ignore = "draws on the card with the sealed test shaders: run by the step sealed-draw"]
fn both_memories_apply_the_same_step() {
    within_limit(|| {
        const OBJECTS: u32 = 200;
        let state = |unified: bool| {
            let mut rig = open(Rules {
                unified: Some(unified),
                ..wide()
            })?;
            let place = |index: u32, down: f64| {
                let across = f64::from(index % 20) * 0.4 - 3.8;
                [across, f64::from(index / 20) * 0.4 - down, -9.0]
            };
            for index in 0..OBJECTS {
                let small = cuboid([0.12; AXES], [1.0; AXES]);
                let _ = rig.add(index, Object::new(small, place(index, 0.0)));
            }
            let view = main_view(&mut rig, 0);
            rig.settle();
            let mut steps = [Step::default(), Step::default()];
            for (step, down) in steps.iter_mut().zip([1.0, 1.7]) {
                for index in (0..OBJECTS).filter(|index| index % 3 != 0) {
                    let moved = rig.move_to(index, place(index, down));
                    step.placements.extend(moved.placements);
                }
            }
            assert!(rig.image(0, &steps).is_some_and(|end| end.lost.is_none()));
            let seen = rig.seen(0, view);
            assert_eq!(shown(&rig, &seen).len(), 200);
            let bits: Vec<u32> = seen.depth.iter().map(|depth| depth.to_bits()).collect();
            Some((seen.instances(), bits))
        };
        let read = state(true);
        let copied = state(false);
        assert_eq!(read, copied);
    });
}

/// The camera is read by its place at each image, by the elimination, the visibility buffer and the
/// light: another camera, and all three follow, no form compiled. Fault to see failing: the camera
/// of the first image kept by one of them.
#[test]
#[ignore = "draws on the card with the sealed test shaders: run by the step sealed-draw"]
fn camera_is_read_by_address_in_every_pass() {
    within_limit(|| {
        let Some(mut rig) = open(wide()) else { return };
        for (index, object) in (0..).zip(first_scene()) {
            let _ = rig.add(index, object);
        }
        let view = main_view(&mut rig, 0);
        rig.settle();
        let compiled = rig.compiled(0);
        let look = |rig: &mut Rig, angle: f32| {
            let rotation = Quat::from_axis_angle(Vec3::Y, angle);
            let place = CameraPlace::new(WorldPosition::default(), rotation);
            rig.cameras.insert(view.raw().to_word(), place);
            let seen = rig.seen(0, view);
            (rotation, seen)
        };
        // A little to the side: every object at its new pixel, the sky of its new direction.
        let (rotation, seen) = look(&mut rig, 0.05);
        assert_is_the_picture(&rig, &seen, rotation);
        // Behind: the elimination leaves everything out, the sky stays.
        let (_, seen) = look(&mut rig, core::f32::consts::PI);
        assert_eq!(seen.covered(), 0);
        assert_eq!(seen.counts.instances_by_frustum, 5);
        assert_eq!(seen.counts.triangles, 0);
        assert_eq!(rig.compiled(0), compiled);
    });
}

/// A plane of `half` metres cut in `cells` along each side, of one side or of two. It faces `+y`.
fn plane(half: f32, cells: u16, two_sided: bool) -> RenderedMesh {
    RenderedMesh {
        mesh: MeshSource::Shape(MeshShape::Plane {
            half: [half, half],
            cells,
        }),
        flags: DrawFlags {
            two_sided,
            ..DrawFlags::default()
        },
        ..RenderedMesh::default()
    }
}

/// `mesh` at `position`, its `+y` turned towards the camera, or away from it.
fn facing(mesh: RenderedMesh, position: [f64; AXES], towards: bool) -> Object {
    let quarter = core::f32::consts::FRAC_PI_2;
    let angle = if towards { quarter } else { -quarter };
    Object {
        rotation: Quat::from_axis_angle(Vec3::X, angle),
        ..Object::new(mesh, position)
    }
}

/// Neither of the two finer tests of the meshlets.
const NO_FINER_TEST: CullTests = CullTests {
    backface_cone: false,
    small_meshlets: false,
};

/// The meshlets of the mesh of `rig` that has the most.
fn most_meshlets(rig: &Rig) -> u32 {
    rig.with_scene(|scene| {
        let meshes = scene.model.meshes().iter();
        meshes
            .map(|(_, mesh)| mesh.record.meshlet_count)
            .max()
            .unwrap_or(0)
    })
}

/// A surface with two sides shows from its back as from its face, lit the same way; one of one side
/// shows nothing from its back. Faults to see failing: the group of two sides drawn by the pipeline
/// of one side; the normal of a back left as it is.
#[test]
#[ignore = "draws on the card with the sealed test shaders: run by the step sealed-draw"]
fn double_sided_surface_draws_both_sides() {
    within_limit(|| {
        let Some(mut rig) = open(wide()) else { return };
        let _ = rig.add(0, facing(plane(0.8, 4, true), [-2.0, 0.0, -5.0], true));
        let _ = rig.add(1, facing(plane(0.8, 4, true), [2.0, 0.0, -5.0], false));
        let _ = rig.add(2, facing(plane(0.8, 4, false), [0.0, 0.0, -5.0], false));
        let view = main_view(&mut rig, 0);
        rig.settle();
        let seen = rig.seen(0, view);
        let shows = shown(&rig, &seen);
        let drawn: Vec<u32> = shows.keys().copied().collect();
        assert_eq!(drawn, [0, 1]);
        let (face, back) = (shows[&0].0, shows[&1].0);
        assert!(face.abs_diff(back) * 50 <= face, "{face}, {back}");
        // The middle of each: the same normal, towards the viewer, so the same light.
        let color = |column: f32| {
            let at = [column as u32, seen.extent[1] / 2];
            seen.color[seen.rank(at)]
        };
        let (face, back) = (color(shows[&0].1), color(shows[&1].1));
        for (face, back) in face.into_iter().zip(back) {
            assert!((face - back).abs() <= COLOR_TOLERANCE, "{face}, {back}");
        }
        assert_eq!(seen.counts.draws, 1, "nothing is left of one side");
    });
}

/// The meshlets of a view are put by groups, those of one side first, whatever the order of the
/// objects, and none is lost: one draw per group. Faults to see failing: the cursor of a group
/// started at that of the other; the groups exchanged.
#[test]
#[ignore = "draws on the card with the sealed test shaders: run by the step sealed-draw"]
fn opaque_one_and_two_sided_groups_sort_in_order() {
    within_limit(|| {
        const OBJECTS: u32 = 240;
        let Some(mut rig) = open(wide()) else { return };
        for index in 0..OBJECTS {
            let across = f64::from(index % 20) * 0.4 - 3.8;
            let up = f64::from(index / 20) * 0.4 - 2.2;
            let two_sided = index % 3 == 0;
            let _ = rig.add(
                index,
                facing(plane(0.15, 24, two_sided), [across, up, -9.0], true),
            );
        }
        let view = main_view(&mut rig, 0);
        rig.settle();
        let seen = rig.seen(0, view);
        let sides: Vec<bool> = seen
            .visible_meshlets()
            .map(|(slot, _)| {
                let entity = rig.entity_of(slot);
                let entity = entity.unwrap_or_else(|| panic!("the object of the slot {slot}"));
                rig.objects[&entity].mesh.flags.two_sided
            })
            .collect();
        assert!(sides.is_sorted(), "those of one side, then those of two");
        assert!(sides.contains(&false) && sides.contains(&true));
        assert_eq!(seen.counts.meshlets_kept as usize, sides.len());
        assert_eq!(shown(&rig, &seen).len(), OBJECTS as usize);
        assert_eq!(seen.counts.draws, 2);
    });
}

/// A thousand times more objects, and the card executes as many draws: one per group that holds a
/// meshlet, four at most. Fault to see failing: a draw per object.
#[test]
#[ignore = "draws on the card with the sealed test shaders: run by the step sealed-draw"]
fn draw_count_does_not_grow_with_the_scene() {
    within_limit(|| {
        let draws = |objects: u32| {
            let mut rig = open(Rules {
                scene: RenderSceneSettings::default(),
                ..wide()
            })?;
            for index in 0..objects {
                let place = |rank: u32| f64::from(rank) * 0.4 - 12.6;
                let position = [place(index % 64), place(index / 64), -40.0];
                let _ = rig.add(
                    index,
                    facing(plane(0.15, 1, index % 2 == 0), position, true),
                );
            }
            let view = main_view(&mut rig, 0);
            rig.settle();
            let seen = rig.seen(0, view);
            assert_eq!(seen.counts.instances_kept, objects);
            Some(seen.counts.draws)
        };
        let (Some(few), Some(many)) = (draws(4), draws(4_000)) else {
            return;
        };
        assert_eq!(few, many);
        assert!(many <= 4, "{many} draws");
    });
}

/// A mesh of ten thousand meshlets among small ones is spread over the threads as the others are:
/// the list of the visible meshlets holds each meshlet of each instance once, as a thread per
/// instance wrote it, and the mesh shows without a hole, as the small ones do. Faults to see failing:
/// the owner of a thread looked for among the entries of its group alone; a meshlet written twice in
/// the place of its neighbour.
#[test]
#[ignore = "draws on the card with the sealed test shaders: run by the step sealed-draw"]
fn meshlet_cull_balances_an_instance_with_many_meshlets() {
    within_limit(|| {
        const SMALL: u32 = 100;
        const MANY: u32 = 10_000;
        // Without the two finer tests, everything in the field of view is in the list.
        let Some(mut rig) = open(Rules {
            visible_meshlets: Some(1 << 16),
            tests: NO_FINER_TEST,
            ..wide()
        }) else {
            return;
        };
        let small = |index: u32| {
            let across = f64::from(index % 20) * 0.4 - 3.8;
            let position = [across, f64::from(index / 20) * 0.4 + 0.6, -9.0];
            Object::new(cuboid([0.12; AXES], [1.0; AXES]), position)
        };
        for index in 0..SMALL / 2 {
            let _ = rig.add(index, small(index));
        }
        // 810 x 810 cells: past ten thousand meshlets, of 124 triangles at most each.
        let large = facing(plane(1.5, 810, false), [0.0, -1.6, -9.0], true);
        let _ = rig.add(SMALL / 2, large);
        for index in SMALL / 2 + 1..=SMALL {
            let _ = rig.add(index, small(index - 1));
        }
        let view = main_view(&mut rig, 0);
        rig.settle();
        let meshlets = most_meshlets(&rig);
        assert!(meshlets >= MANY, "{meshlets} meshlets");
        let seen = rig.seen(0, view);
        assert_eq!(seen.counts.meshlets_tested, meshlets + SMALL);
        assert_eq!(seen.counts.meshlets_overflow, 0);
        let mut listed: Vec<(u32, u32)> = seen.visible_meshlets().collect();
        listed.sort_unstable();
        let expected: Vec<(u32, u32)> = rig.with_scene(|scene| {
            let meshlets_of = |slot| {
                let mesh = scene.model.instance(slot)?.record.mesh;
                Some(scene.model.meshes().get(mesh)?.record.meshlet_count)
            };
            (0..scene.model.reached())
                .flat_map(|slot| (0..meshlets_of(slot).unwrap_or(0)).map(move |rank| (slot, rank)))
                .collect()
        });
        assert!(listed == expected, "each meshlet once");
        let shows = shown(&rig, &seen);
        assert_eq!(shows.len(), SMALL as usize + 1);
        // Three metres at nine metres, in an image of 240 lines and sixty degrees: 69 pixels a side.
        let (pixels, _) = shows[&(SMALL / 2)];
        assert!((68 * 68..=71 * 71).contains(&pixels), "{pixels} pixels");
    });
}

/// The shapes of the engine, but a plane bent into an open bowl, hollow on its `+y` side: seen from
/// behind its middle, its far edge still shows its face. No shape of the engine does: closed, it hides
/// what it has hollow.
fn bowl(shape: &ShapeDesc, params: &BuildParams) -> Result<BuiltMesh, GeometryError> {
    /// Fixed (test): how deep the bowl is, for a half side of one.
    const DEPTH: f32 = 0.6;
    let ShapeDesc::Plane { half, cells } = *shape else {
        return build_shape(shape, params);
    };
    let across = |rank: u16| f32::from(rank) / f32::from(cells) * 2.0 - 1.0;
    let positions: Vec<[f32; AXES]> = (0..=cells)
        .flat_map(|row| (0..=cells).map(move |column| (across(column), across(row))))
        .map(|(x, z)| [x * half[0], DEPTH * half[0] * (x * x + z * z), z * half[1]])
        .collect();
    let (side, line) = (u32::from(cells), u32::from(cells) + 1);
    let indices: Vec<u32> = (0..side * side)
        .flat_map(|cell| {
            let first = cell / side * line + cell % side;
            let (right, below) = (first + 1, first + line);
            [first, below, right, right, below, below + 1]
        })
        .collect();
    let parts = [MeshPart {
        first_index: 0,
        index_count: t3dd_base::saturated_u32(indices.len()),
        material_slot: 0,
    }];
    let data = MeshData {
        positions: &positions,
        normals: None,
        tangents: None,
        uvs: &[],
        colors: None,
        indices: &indices,
        parts: &parts,
    };
    build_mesh(&data, params)
}

/// Bowls of one meshlet each: two so close that their sphere is wide from the eye, seen from behind
/// their middle, whose far edge still shows; one far away, seen from behind as a whole.
fn bowls() -> Vec<Object> {
    [(-0.5, -1.0, -0.75), (0.5, -1.0, -0.85), (0.0, -9.0, -1.5)]
        .into_iter()
        .map(|(across, ahead, angle)| Object {
            rotation: Quat::from_axis_angle(Vec3::X, angle),
            ..Object::new(plane(0.5, 7, false), [across, 0.0, ahead])
        })
        .collect()
}

/// The image without the two finer tests and the image with them are the same, pixel by pixel, on
/// objects turned, stretched and mirrored, from near and from so far that a meshlet is under a pixel,
/// and on open bowls seen from behind; and each test left something out. Faults to see failing: the
/// cone taken without the radius of the sphere; the size rounded inwards.
#[test]
#[ignore = "draws on the card with the sealed test shaders: run by the step sealed-draw"]
fn backface_cone_and_small_meshlet_never_drop_a_covered_pixel() {
    within_limit(|| {
        let spread = || {
            let ball = |radius: f32, segments: u16| RenderedMesh {
                mesh: MeshSource::Shape(MeshShape::Sphere { radius, segments }),
                ..RenderedMesh::default()
            };
            let mut objects = first_scene();
            for index in 0..60_u32 {
                let across = f64::from(index % 12) - 5.5;
                let position = [across * 1.3, f64::from(index / 12) * 1.7 - 3.4, -14.0];
                let turn = Quat::from_axis_angle(Vec3::Y, index as f32 * 0.37);
                let mirror = if index % 2 == 0 { 1.0 } else { -1.0 };
                objects.push(Object {
                    rotation: turn,
                    scale: Vec3::new(mirror, 1.0, 1.0),
                    ..Object::new(ball(0.45, 96), position)
                });
            }
            for index in 0..40_u32 {
                let position = [f64::from(index) * 3.0 - 58.0, 30.0, -90.0];
                objects.push(Object::new(ball(0.8, 96), position));
            }
            objects
        };
        let picture = |tests: CullTests, objects: Vec<Object>| {
            let mut rig = open(Rules {
                tests,
                build: bowl,
                ..wide()
            })?;
            for (index, object) in (0..).zip(objects) {
                let _ = rig.add(index, object);
            }
            let view = main_view(&mut rig, 0);
            rig.settle();
            let seen = rig.seen(0, view);
            let entities: Vec<Option<u32>> = seen
                .pixels()
                .map(|at| seen.slot(at).and_then(|slot| rig.entity_of(slot)))
                .collect();
            Some((entities, seen))
        };
        let with = CullTests {
            backface_cone: true,
            small_meshlets: true,
        };
        let mut by_size = 0;
        for objects in [spread(), bowls()] {
            let pictures = (
                picture(NO_FINER_TEST, objects.clone()),
                picture(with, objects),
            );
            let (Some((whole, all)), Some((finer, less))) = pictures else {
                return;
            };
            assert!(whole == finer, "the object of each pixel");
            assert!(all.depth == less.depth, "the depth of each pixel");
            assert_eq!(all.counts.meshlets_by_cone, 0);
            assert_eq!(all.counts.meshlets_by_size, 0);
            let (by_cone, small) = (less.counts.meshlets_by_cone, less.counts.meshlets_by_size);
            assert!(by_cone > 0);
            by_size += small;
            assert_eq!(
                all.counts.meshlets_kept,
                less.counts.meshlets_kept + by_cone + small
            );
        }
        assert!(by_size > 0);
    });
}

/// Two outputs drawn at different instants each show the scene of their own image, and a step is
/// given to the scene once. Fault to see failing: the step applied again by the second output.
#[test]
#[ignore = "draws on the card with the sealed test shaders: run by the step sealed-draw"]
fn two_outputs_at_different_instants_each_show_their_own() {
    within_limit(|| {
        let Some(mut rig) = open(Rules {
            outputs: 2,
            ..wide()
        }) else {
            return;
        };
        let _ = rig.add(0, cube([-1.5, 0.0, -6.0]));
        let views = [main_view(&mut rig, 0), main_view(&mut rig, 1)];
        rig.settle();
        let first = rig.seen(0, views[0]);
        let number = rig.last_step() + 1;
        let steps = [rig.move_to(0, [1.5, 0.0, -6.0])];
        assert!(rig.image(1, &steps).is_some_and(|end| end.lost.is_none()));
        let second = rig.seen(1, views[1]);
        let columns = |rig: &Rig, seen: &Seen| shown(rig, seen)[&0].1;
        let (left, right) = (columns(&rig, &first), columns(&rig, &second));
        assert!(left < 160.0 && right > 160.0, "{left}, {right}");
        // The first output meets the step in turn: applied already, its next image shows it.
        rig.head_from(0, number, &steps);
        let carried = rig.shared().link.lots.read(|lot| lot.plan.records());
        assert_eq!(carried, Some(0));
        assert!(rig.passes(0).is_some_and(|end| end.lost.is_none()));
        let third = rig.seen(0, views[0]);
        assert_eq!(columns(&rig, &third), right);
    });
}

/// More visible meshlets than the list holds: those over are counted, the point of service reads the
/// count and says it once, and what is in the list is drawn. Fault to see failing: a meshlet
/// written past the list; the count stopped at its room; the event sent at each image.
#[test]
#[ignore = "draws on the card with the sealed test shaders: run by the step sealed-draw"]
fn visible_overflow_is_counted_and_said() {
    within_limit(|| {
        const ROOM: u32 = 1_024;
        const OBJECTS: u32 = 4_096;
        let Some(mut rig) = open(Rules {
            visible_meshlets: Some(ROOM),
            scene: RenderSceneSettings::default(),
            ..wide()
        }) else {
            return;
        };
        for index in 0..OBJECTS {
            let place = |rank: u32| f64::from(rank) * 0.4 - 12.6;
            let small = cuboid([0.15; AXES], [1.0; AXES]);
            let position = [place(index % 64), place(index / 64), -40.0];
            let _ = rig.add(index, Object::new(small, position));
        }
        let view = main_view(&mut rig, 0);
        rig.settle();
        let seen = rig.seen(0, view);
        assert_eq!(seen.counts.instances_kept, OBJECTS);
        assert_eq!(seen.counts.meshlets_kept, OBJECTS);
        assert_eq!(seen.counts.meshlets_overflow, OBJECTS - ROOM);
        let drawn = t3dd_base::saturated_u32(shown(&rig, &seen).len());
        assert!(drawn > 0 && drawn <= ROOM, "{drawn} objects drawn");
        rig.serve();
        let read = rig.counts.iter().find(|(held, ..)| *held == view);
        let over = read.map(|(_, _, counts)| counts.meshlets_overflow);
        assert_eq!(over, Some(OBJECTS - ROOM));
        // As many images as leave some out, one word of it.
        for _ in 0..3 {
            let _ = rig.seen(0, view);
        }
        rig.serve();
        assert_eq!(rig.overflows_said, 1);
    });
}

/// Two views of one output, whose lists have different rooms: each lists as many meshlets as it has
/// room for, counts the others, and none of them writes in the part of the other. Faults to see
/// failing: the room of the first view taken for both; the part of the second one begun at its room.
#[test]
#[ignore = "draws on the card with the sealed test shaders: run by the step sealed-draw"]
fn two_views_list_their_meshlets_in_parts_of_their_own() {
    within_limit(|| {
        const ROOMS: [u32; 2] = [1_024, 3_000];
        const OBJECTS: u32 = 4_096;
        let Some(mut rig) = open(Rules {
            scene: RenderSceneSettings::default(),
            tests: NO_FINER_TEST,
            ..wide()
        }) else {
            return;
        };
        for index in 0..OBJECTS {
            let place = |rank: u32| f64::from(rank) * 0.4 - 12.6;
            let small = cuboid([0.15; AXES], [1.0; AXES]);
            let position = [place(index % 64), place(index / 64), -40.0];
            let _ = rig.add(index, Object::new(small, position));
        }
        let first = main_view(&mut rig, 0);
        let place = CameraPlace::default();
        let second = rig.open_view(0, ViewKind::Editor, perspective(), place);
        for (view, room) in [first, second].into_iter().zip(ROOMS) {
            rig.ask_room(view, Some(room));
        }
        rig.settle();
        for (view, room) in [first, second].into_iter().zip(ROOMS) {
            let seen = rig.seen(0, view);
            assert_eq!(seen.counts.meshlets_kept, OBJECTS);
            assert_eq!(seen.counts.meshlets_overflow, OBJECTS - room);
            // One meshlet an object: each listed once.
            let mut slots: Vec<u32> = seen.visible_meshlets().map(|(slot, _)| slot).collect();
            slots.sort_unstable();
            slots.dedup();
            assert_eq!(t3dd_base::saturated_u32(slots.len()), room);
            let drawn = t3dd_base::saturated_u32(shown(&rig, &seen).len());
            assert!(drawn > room / 2 && drawn <= room, "{drawn} of {room} drawn");
        }
    });
}

/// The times of the card come back to the image and to the view that drew them, on the card itself.
/// Faults to see failing: those of `the_times_of_an_image_drawn_come_back_to_it`.
#[test]
#[ignore = "draws on the card with the sealed test shaders: run by the step sealed-draw"]
fn the_card_times_the_passes_of_each_view() {
    within_limit(|| {
        let rules = Rules {
            timed: true,
            ..wide()
        };
        let Some((mut rig, _)) = open_unwatched(rules) else {
            return;
        };
        the_times_come_back_to_their_image(&mut rig);
    });
}

/// More meshlets to test than a sum of 32 bits holds: the image draws none of them, and its count says
/// that it left out all it can say; no meshlet is named from a wrapped sum. Fault to see failing: the
/// carry of the groups left out, so that what remains past 32 bits is tested as if it were all.
#[test]
#[ignore = "draws on the card with the sealed test shaders: run by the step sealed-draw"]
fn more_meshlets_than_a_sum_holds_are_refused() {
    within_limit(|| {
        const OBJECTS: u32 = 1 << 16;
        // Two triangles a cell, each a meshlet by itself: a little more than 2^16 meshlets, of a mesh
        // cut in an instant whatever the load of the machine.
        const CELLS: u16 = 182;
        let Some(mut rig) = open(Rules {
            visible_meshlets: Some(1 << 16),
            scene: RenderSceneSettings::default(),
            meshlet: RenderMeshletSettings {
                max_triangles: 1,
                max_vertices: 3,
                ..RenderMeshletSettings::default()
            },
            ..wide()
        }) else {
            return;
        };
        for index in 0..OBJECTS {
            let object = facing(plane(0.5, CELLS, false), [0.0, 0.0, -9.0], true);
            let _ = rig.add(index, object);
        }
        let view = main_view(&mut rig, 0);
        rig.settle();
        let meshlets = most_meshlets(&rig);
        assert!(u64::from(meshlets) * u64::from(OBJECTS) > u64::from(u32::MAX));
        let seen = rig.seen(0, view);
        assert_eq!(seen.counts.instances_kept, OBJECTS);
        assert_eq!(seen.counts.meshlets_kept, 0);
        assert_eq!(seen.counts.draws, 0);
        assert_eq!(seen.counts.meshlets_overflow, u32::MAX);
        assert!(seen.pixels().all(|at| seen.slot(at).is_none()));
    });
}
