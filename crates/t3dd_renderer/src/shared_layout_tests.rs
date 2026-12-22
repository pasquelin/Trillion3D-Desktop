//! The structures shared with the shaders follow their Slang source, `shaders/scene.slang`: the
//! same fields, in the same order, at the offsets their sizes give in scalar alignment.

use core::mem::{offset_of, size_of};

use t3dd_base::test_support::without_line_comment;
use t3dd_frame::publish::TransformRecord;

use crate::shaders::generated::{
    CameraBlock, CullCounts, CullInstancesPush, CullMeshletsPush, DrawDelta, InstanceRecord,
    MeshRecord, PlacementMove, PlainLight, RasterPush, SceneApplyPush, SceneTable, ShadePush,
    ViewSetupPush,
};

const SOURCE: &str = include_str!("../shaders/scene.slang");

/// The other sources, which read the structures word by word.
const READERS: [&str; 7] = [
    include_str!("../shaders/placement.slang"),
    include_str!("../shaders/view.slang"),
    include_str!("../shaders/mesh.slang"),
    include_str!("../shaders/view_setup.slang"),
    include_str!("../shaders/cull_instances.slang"),
    include_str!("../shaders/scene_apply.slang"),
    include_str!("../shaders/shade_plain.slang"),
];

/// The bytes of a type of the shared structures, all of 32-bit words.
fn bytes_of(kind: &str) -> usize {
    let words = match kind {
        "uint" | "float" => 1,
        "uint2" | "float2" => 2,
        "float3" => 3,
        "uint4" | "float4" => 4,
        other => panic!("{other} is no type of a shared structure"),
    };
    words * size_of::<u32>()
}

/// The fields of the structure `name` of the source and their offsets, then its size.
fn fields_of(name: &str) -> (Vec<(String, usize)>, usize) {
    fields_in(SOURCE, name)
}

/// The same, in the text `source`.
fn fields_in(source: &str, name: &str) -> (Vec<(String, usize)>, usize) {
    let head = format!("struct {name}\n{{");
    let Some((body, _)) = source
        .split_once(&head)
        .and_then(|(_, rest)| rest.split_once("\n};"))
    else {
        panic!("{name} is in the source");
    };
    let mut offset = 0;
    let mut fields = Vec::new();
    for line in body.lines() {
        let line = without_line_comment(line).trim().trim_end_matches(';');
        let Some((kind, field)) = line.split_once(' ') else {
            continue;
        };
        let (field, count) = match field.trim().trim_end_matches(']').split_once('[') {
            Some((field, count)) => (field, count.parse().ok()),
            None => (field.trim(), Some(1)),
        };
        let Some(count) = count else {
            panic!("the length of {field} is a number");
        };
        fields.push((field.to_owned(), offset));
        offset += bytes_of(kind) * count;
    }
    (fields, offset)
}

macro_rules! follows {
    ($mirror:ident { $($field:ident),+ $(,)? }) => {{
        let (fields, size) = fields_of(stringify!($mirror));
        let mirror: Vec<(String, usize)> = vec![
            $((stringify!($field).to_owned(), offset_of!($mirror, $field))),+
        ];
        assert_eq!(fields, mirror, "{}", stringify!($mirror));
        assert_eq!(size, size_of::<$mirror>(), "{}", stringify!($mirror));
    }};
}

/// Fault to see failing: two fields of a mirror exchanged; a word left out of the source.
#[test]
fn shared_structs_match_their_slang_source() {
    follows!(DrawDelta {
        entity_index,
        entity_generation,
        kind_and_flags,
        source,
        materials,
        layers,
        lod,
        distance,
        tint,
        object_id,
        reserved,
    });
    follows!(InstanceRecord {
        mesh,
        materials,
        layers,
        flags_and_lod,
        distance,
        tint,
        object_id,
        mover,
    });
    follows!(MeshRecord {
        sphere_center,
        sphere_radius,
        grid_step,
        meshlet_count,
        headers_buffer,
        headers_word,
        vertices_buffer,
        vertices_word,
        triangles_buffer,
        triangles_word,
        vertex_words,
        reserved0,
        reserved1,
        reserved2,
    });
    follows!(CameraBlock {
        position_high,
        position_low,
        rotation,
        half_width,
        half_height,
        near_m,
        depth_m,
        layers,
        reserved,
    });
    follows!(CullCounts {
        instances_tested,
        instances_kept,
        instances_hidden,
        instances_by_distance,
        instances_by_frustum,
        meshlets_tested,
        meshlets_kept,
        meshlets_by_frustum,
        meshlets_overflow,
        triangles,
        double_sided_as_one,
        mesh_pending,
        reserved,
    });
    follows!(PlacementMove { from, to });
    follows!(SceneTable {
        block_slots,
        block_count,
        entities_buffer,
        entity_count,
        waiting_buffer,
        waiting_count,
        meshes_buffer,
        mesh_count,
    });
    follows!(PlainLight {
        sun_direction,
        exposure,
        sun_color,
        reserved0,
        sky_color,
        reserved1,
        ground_color,
        reserved2,
    });
}

macro_rules! pushes {
    ($source:literal, $mirror:ident { $($field:ident),+ $(,)? }) => {{
        let (fields, size) = fields_in(include_str!($source), stringify!($mirror));
        let mirror: Vec<(String, usize)> = vec![
            $((stringify!($field).to_owned(), offset_of!($mirror, $field))),+
        ];
        assert_eq!(fields, mirror, "{}", stringify!($mirror));
        assert_eq!(size, size_of::<$mirror>(), "{}", stringify!($mirror));
        assert_eq!(size % 16, 0, "{}", stringify!($mirror));
    }};
}

/// Fault to see failing: the two lists of the meshlets pass exchanged.
#[test]
fn the_pushed_blocks_match_their_shaders() {
    pushes!(
        "../shaders/scene_apply.slang",
        SceneApplyPush {
            scene,
            records,
            records_word,
            count,
            grid_width,
            reserved0,
            reserved1,
            reserved2,
        }
    );
    pushes!(
        "../shaders/view_setup.slang",
        ViewSetupPush {
            cameras,
            cameras_at,
            views,
            counts
        }
    );
    pushes!(
        "../shaders/cull_instances.slang",
        CullInstancesPush {
            scene,
            views,
            counts,
            list,
            arguments,
            slots,
            grid_width,
            instance_capacity,
            view_count,
            reserved0,
            reserved1,
            reserved2,
        }
    );
    pushes!(
        "../shaders/cull_meshlets.slang",
        CullMeshletsPush {
            scene,
            views,
            counts,
            instances,
            list,
            arguments,
            meshlet_capacity,
            instance_capacity,
            max_triangles,
            reserved0,
            reserved1,
            reserved2,
        }
    );
    pushes!(
        "../shaders/raster_instances.slang",
        RasterPush {
            scene,
            views,
            instances,
            list,
            view,
            first_instance,
            first_meshlet,
            reserved,
            covered,
            reserved1,
            reserved2,
        }
    );
    pushes!(
        "../shaders/shade_plain.slang",
        ShadePush {
            light,
            light_at,
            extent,
            scene,
            views,
            instances,
            list,
            view,
            first_instance,
            first_meshlet,
            visibility,
            depth,
            color,
            reserved0,
            reserved1,
        }
    );
}

/// The word the constant `name` of a shader gives.
fn word_of(name: &str) -> usize {
    let head = format!("static const uint {name} = ");
    let value = READERS.iter().find_map(|source| {
        let (_, rest) = source.split_once(&head)?;
        rest.split_once(';')?.0.parse().ok()
    });
    let Some(value) = value else {
        panic!("{name} is a number of a shader");
    };
    value
}

/// The words the shaders read are those of the fields of the source. Fault to see failing: the
/// layers of a view read one word too early.
#[test]
fn the_words_of_the_shaders_follow_the_structures() {
    let (_, view_bytes) = fields_of("ViewConstants");
    // The tail follows the constants in one buffer.
    let (mut tail, _) = fields_of("ViewTail");
    for (_, offset) in &mut tail {
        *offset += view_bytes;
    }
    let structures = [
        (fields_of("ViewConstants").0, "clip_from_view", "VIEW_CLIP"),
        (fields_of("ViewConstants").0, "view_from_world", "VIEW_ROWS"),
        (fields_of("ViewConstants").0, "planes", "VIEW_PLANES"),
        (
            fields_of("ViewConstants").0,
            "position_high",
            "VIEW_POSITION_HIGH",
        ),
        (fields_of("ViewConstants").0, "layers", "VIEW_LAYERS"),
        (tail.clone(), "position_low", "VIEW_POSITION_LOW"),
        (tail.clone(), "near_m", "VIEW_NEAR"),
        (tail.clone(), "forward", "VIEW_FORWARD"),
        (tail, "far_m", "VIEW_FAR"),
        (
            fields_of("CameraBlock").0,
            "position_high",
            "CAMERA_POSITION_HIGH",
        ),
        (
            fields_of("CameraBlock").0,
            "position_low",
            "CAMERA_POSITION_LOW",
        ),
        (fields_of("CameraBlock").0, "rotation", "CAMERA_ROTATION"),
        (
            fields_of("CameraBlock").0,
            "half_width",
            "CAMERA_HALF_WIDTH",
        ),
        (
            fields_of("CameraBlock").0,
            "half_height",
            "CAMERA_HALF_HEIGHT",
        ),
        (fields_of("CameraBlock").0, "near_m", "CAMERA_NEAR"),
        (fields_of("CameraBlock").0, "depth_m", "CAMERA_DEPTH"),
        (fields_of("CameraBlock").0, "layers", "CAMERA_LAYERS"),
        (
            fields_of("TransformRecord").0,
            "position_high",
            "TRANSFORM_POSITION",
        ),
        (
            fields_of("TransformRecord").0,
            "rotation",
            "TRANSFORM_ROTATION",
        ),
        (fields_of("TransformRecord").0, "scale", "TRANSFORM_SCALE"),
        (fields_of("InstanceRecord").0, "mesh", "RECORD_MESH"),
        (fields_of("InstanceRecord").0, "layers", "RECORD_LAYERS"),
        (
            fields_of("InstanceRecord").0,
            "flags_and_lod",
            "RECORD_FLAGS",
        ),
        (fields_of("InstanceRecord").0, "distance", "RECORD_DISTANCE"),
        (fields_of("InstanceRecord").0, "tint", "RECORD_TINT"),
        (
            fields_of("PlainLight").0,
            "sun_direction",
            "LIGHT_DIRECTION",
        ),
        (fields_of("PlainLight").0, "exposure", "LIGHT_EXPOSURE"),
        (fields_of("PlainLight").0, "sun_color", "LIGHT_SUN"),
        (fields_of("PlainLight").0, "sky_color", "LIGHT_SKY"),
        (fields_of("PlainLight").0, "ground_color", "LIGHT_GROUND"),
        (
            fields_of("CullCounts").0,
            "instances_kept",
            "COUNT_INSTANCES_KEPT",
        ),
        (
            fields_of("CullCounts").0,
            "instances_hidden",
            "COUNT_INSTANCES_HIDDEN",
        ),
        (
            fields_of("CullCounts").0,
            "instances_by_distance",
            "COUNT_INSTANCES_DISTANCE",
        ),
        (
            fields_of("CullCounts").0,
            "instances_by_frustum",
            "COUNT_INSTANCES_FRUSTUM",
        ),
        (
            fields_of("CullCounts").0,
            "meshlets_tested",
            "COUNT_MESHLETS_TESTED",
        ),
        (
            fields_of("CullCounts").0,
            "meshlets_kept",
            "COUNT_MESHLETS_KEPT",
        ),
        (
            fields_of("CullCounts").0,
            "meshlets_by_frustum",
            "COUNT_MESHLETS_FRUSTUM",
        ),
        (
            fields_of("CullCounts").0,
            "meshlets_overflow",
            "COUNT_MESHLETS_OVERFLOW",
        ),
        (fields_of("CullCounts").0, "triangles", "COUNT_TRIANGLES"),
        (
            fields_of("CullCounts").0,
            "double_sided_as_one",
            "COUNT_DOUBLE_SIDED",
        ),
        (
            fields_of("CullCounts").0,
            "mesh_pending",
            "COUNT_MESH_PENDING",
        ),
    ];
    for (fields, field, constant) in structures {
        let offset = fields
            .iter()
            .find(|(name, _)| name == field)
            .map(|(_, offset)| *offset);
        assert_eq!(
            offset,
            Some(word_of(constant) * size_of::<u32>()),
            "{constant}"
        );
    }
    for (structure, constant) in [
        ("SceneTable", "SCENE_TABLE_WORDS"),
        ("InstanceRecord", "RECORD_WORDS"),
        ("TransformRecord", "TRANSFORM_WORDS"),
        ("PlacementMove", "MOVE_WORDS"),
        ("MeshRecord", "MESH_WORDS"),
        ("VisibleInstance", "VISIBLE_INSTANCE_WORDS"),
        ("VisibleMeshlet", "VISIBLE_MESHLET_WORDS"),
        ("CullCounts", "COUNT_WORDS"),
        ("CameraBlock", "CAMERA_WORDS"),
    ] {
        assert_eq!(
            fields_of(structure).1,
            word_of(constant) * size_of::<u32>(),
            "{constant}"
        );
    }
}

/// The parts of the views follow one another at the size of the constants and their tail. Fault to
/// see failing: the tail left out of the size.
#[test]
fn the_part_of_a_view_holds_its_constants_and_their_tail() {
    let bytes = fields_of("ViewConstants").1 + fields_of("ViewTail").1;
    assert_eq!(bytes, word_of("VIEW_WORDS") * size_of::<u32>());
}

/// The record the frame loop writes is the one the shaders read. Its last word is private there:
/// the size holds it. Fault to see failing: the scale read before the rotation.
#[test]
fn transform_record_layout_matches_its_shader_mirror() {
    let (fields, size) = fields_of("TransformRecord");
    let known = [
        ("instance", offset_of!(TransformRecord, instance)),
        ("flags", offset_of!(TransformRecord, flags)),
        ("position_high", offset_of!(TransformRecord, position_high)),
        ("position_low", offset_of!(TransformRecord, position_low)),
        ("rotation", offset_of!(TransformRecord, rotation)),
        ("scale", offset_of!(TransformRecord, scale)),
    ];
    for ((field, offset), (name, at)) in fields.iter().zip(known) {
        assert_eq!((field.as_str(), *offset), (name, at));
    }
    assert_eq!(fields.len(), known.len() + 1);
    assert_eq!(size, size_of::<TransformRecord>());
}

/// The recipes the module asks are those of the manifest, by their names and their entry points, and
/// the one that subtracts two positions keeps the order of its operations. Fault to see failing: a
/// recipe renamed on one side; the mode `precise` taken away.
#[test]
fn the_recipes_are_those_of_the_manifest() {
    let manifest = include_str!("../shaders/manifest.toml");
    let recipes = crate::pipelines::RECIPES;
    assert_eq!(manifest.matches("[[recipe]]").count(), recipes.len());
    for recipe in recipes {
        let Some((_, rest)) = manifest.split_once(&format!("name = \"{}\"\n", recipe.name)) else {
            panic!("{} is in the manifest", recipe.name);
        };
        let text = rest.split("[[recipe]]").next().unwrap_or(rest);
        for (_, entry) in recipe.entries {
            assert!(text.contains(&format!("name = \"{entry}\"")), "{entry}");
        }
        let precise = recipe.name == "render.cull_instances";
        assert_eq!(
            text.contains("math = \"precise\""),
            precise,
            "{}",
            recipe.name
        );
    }
}
