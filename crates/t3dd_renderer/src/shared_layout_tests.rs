//! The structures shared with the shaders follow their Slang source, `shaders/scene.slang`: the
//! same fields, in the same order, at the offsets their sizes give in scalar alignment.

use core::mem::{offset_of, size_of};

use t3dd_base::saturated_u64;
use t3dd_base::test_support::without_line_comment;
use t3dd_frame::publish::TransformRecord;
use t3dd_geometry::MeshletHeader;
use t3dd_gpu_kernels::format::RECORD_WORDS;
use t3dd_shader::RecipeDecl;

use crate::cull::meshlet_spread::HEAD_ENTRIES;
use crate::cull::{CullTests, TEST_CONE, TEST_SIZE};
use crate::raster::groups::{GROUP_WORDS, GROUPS, HEAD_WORDS};
use crate::scene::at;
use crate::shaders::generated::{
    CameraBlock, CullCounts, CullInstancesPush, CullMeshletsPush, DrawDelta, GridRecord,
    HelperOrigin, HelperPush, HelperRecord, InstanceRecord, MeshRecord, PlacementMove, PlainLight,
    RasterPush, SceneApplyPush, SceneTable, ShadePush, SortGroupsPush, ViewSetupPush,
};
use crate::view::culling::{INPUT_WORDS, MOST_PLACES, SLOTS_PER_GROUP};
use crate::view::passes::{AXIS_GROUPS, BLOCK_WORDS};

const SOURCE: &str = include_str!("../shaders/scene.slang");

/// The source of the aids, and that of the grid.
const HELPERS: &str = include_str!("../shaders/helpers.slang");
const GRID: &str = include_str!("../shaders/grid.slang");

/// The other sources, which read the structures word by word.
const READERS: [&str; 12] = [
    include_str!("../shaders/words.slang"),
    include_str!("../shaders/placement.slang"),
    include_str!("../shaders/view.slang"),
    include_str!("../shaders/mesh.slang"),
    include_str!("../shaders/view_setup.slang"),
    include_str!("../shaders/cull_instances.slang"),
    include_str!("../shaders/cull_fine.slang"),
    include_str!("../shaders/sort_groups.slang"),
    include_str!("../shaders/scene_apply.slang"),
    include_str!("../shaders/shade_plain.slang"),
    HELPERS,
    GRID,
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
    ($mirror:ident { $($field:ident),+ $(,)? }) => {
        follows!(SOURCE, $mirror { $($field),+ })
    };
    ($source:expr, $mirror:ident { $($field:ident),+ $(,)? }) => {{
        let (fields, size) = fields_in($source, stringify!($mirror));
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
        extent,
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
        draws,
        mesh_pending,
        meshlets_by_cone,
        meshlets_by_size,
        rests,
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
    follows!(
        HELPERS,
        HelperOrigin {
            high,
            low,
            reserved0,
            reserved1,
        }
    );
    follows!(
        HELPERS,
        HelperRecord {
            from,
            to,
            color,
            widths,
        }
    );
    follows!(
        GRID,
        GridRecord {
            step,
            sizes,
            major,
            ink_share,
            axis_share,
            line_px,
            axis_px,
            softness,
            fade_whole,
            fade_gone,
            faintest,
            haze_start,
            haze_end,
            haze_least,
            ink_line,
            ink_major,
            ink_axis_x,
            ink_axis_z,
            tinted,
            reserved0,
            reserved1,
            reserved2,
            reserved3,
            reserved4,
        }
    );
}

macro_rules! pushes {
    ($source:literal, $mirror:ident { $($field:ident),+ $(,)? }) => {{
        follows!(include_str!($source), $mirror { $($field),+ });
        assert_eq!(size_of::<$mirror>() % 16, 0, "{}", stringify!($mirror));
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
            counts,
            heads,
            reserved0,
            reserved1,
            reserved2,
        }
    );
    pushes!(
        "../shaders/cull_instances.slang",
        CullInstancesPush {
            scene,
            views,
            counts,
            list,
            starts,
            owners,
            heads,
            arguments,
            slots,
            grid_width,
            instance_capacity,
            total_word,
        }
    );
    pushes!(
        "../shaders/cull_meshlets.slang",
        CullMeshletsPush {
            scene,
            views,
            counts,
            instances,
            starts,
            owners,
            heads,
            spine,
            list,
            total_word,
            instance_capacity,
            tests,
            reserved0,
            reserved1,
            reserved2,
            reserved3,
        }
    );
    pushes!(
        "../shaders/sort_groups.slang",
        SortGroupsPush {
            counts,
            heads,
            list,
            target,
            records,
            arguments,
            max_triangles,
            view_count,
            reserved0,
            reserved1,
            reserved2,
            reserved3,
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
            heads,
            covered,
            material_group,
            reserved,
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
    pushes!(
        "../shaders/helpers.slang",
        HelperPush {
            items,
            views,
            depth,
            view,
            first,
            kind,
            on_top,
            circle_segments,
            extent,
            capacity,
            arrow_shaft,
            arrow_head,
            softness,
            depth_slack,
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
    for (structure, field, constant) in [
        ("ViewConstants", "clip_from_view", "VIEW_CLIP"),
        ("ViewConstants", "view_from_world", "VIEW_ROWS"),
        ("ViewConstants", "planes", "VIEW_PLANES"),
        ("ViewConstants", "position_high", "VIEW_POSITION_HIGH"),
        ("ViewConstants", "layers", "VIEW_LAYERS"),
        ("ViewTail", "position_low", "VIEW_POSITION_LOW"),
        ("ViewTail", "near_m", "VIEW_NEAR"),
        ("ViewTail", "forward", "VIEW_FORWARD"),
        ("ViewTail", "far_m", "VIEW_FAR"),
        ("ViewTail", "extent", "VIEW_EXTENT"),
        ("CameraBlock", "position_high", "CAMERA_POSITION_HIGH"),
        ("CameraBlock", "position_low", "CAMERA_POSITION_LOW"),
        ("CameraBlock", "rotation", "CAMERA_ROTATION"),
        ("CameraBlock", "half_width", "CAMERA_HALF_WIDTH"),
        ("CameraBlock", "half_height", "CAMERA_HALF_HEIGHT"),
        ("CameraBlock", "near_m", "CAMERA_NEAR"),
        ("CameraBlock", "depth_m", "CAMERA_DEPTH"),
        ("CameraBlock", "layers", "CAMERA_LAYERS"),
        ("CameraBlock", "extent", "CAMERA_EXTENT"),
        ("TransformRecord", "position_high", "TRANSFORM_POSITION"),
        ("TransformRecord", "rotation", "TRANSFORM_ROTATION"),
        ("TransformRecord", "scale", "TRANSFORM_SCALE"),
        ("InstanceRecord", "mesh", "RECORD_MESH"),
        ("InstanceRecord", "layers", "RECORD_LAYERS"),
        ("InstanceRecord", "flags_and_lod", "RECORD_FLAGS"),
        ("InstanceRecord", "distance", "RECORD_DISTANCE"),
        ("InstanceRecord", "tint", "RECORD_TINT"),
        ("PlainLight", "sun_direction", "LIGHT_DIRECTION"),
        ("PlainLight", "exposure", "LIGHT_EXPOSURE"),
        ("PlainLight", "sun_color", "LIGHT_SUN"),
        ("PlainLight", "sky_color", "LIGHT_SKY"),
        ("PlainLight", "ground_color", "LIGHT_GROUND"),
        ("CullCounts", "instances_kept", "COUNT_INSTANCES_KEPT"),
        ("CullCounts", "instances_hidden", "COUNT_INSTANCES_HIDDEN"),
        (
            "CullCounts",
            "instances_by_distance",
            "COUNT_INSTANCES_DISTANCE",
        ),
        (
            "CullCounts",
            "instances_by_frustum",
            "COUNT_INSTANCES_FRUSTUM",
        ),
        ("CullCounts", "meshlets_tested", "COUNT_MESHLETS_TESTED"),
        ("CullCounts", "meshlets_kept", "COUNT_MESHLETS_KEPT"),
        (
            "CullCounts",
            "meshlets_by_frustum",
            "COUNT_MESHLETS_FRUSTUM",
        ),
        ("CullCounts", "meshlets_overflow", "COUNT_MESHLETS_OVERFLOW"),
        ("CullCounts", "triangles", "COUNT_TRIANGLES"),
        ("CullCounts", "draws", "COUNT_DRAWS"),
        ("CullCounts", "mesh_pending", "COUNT_MESH_PENDING"),
        ("CullCounts", "meshlets_by_cone", "COUNT_MESHLETS_CONE"),
        ("CullCounts", "meshlets_by_size", "COUNT_MESHLETS_SIZE"),
        ("MeshRecord", "sphere_center", "MESH_CENTER"),
        ("MeshRecord", "sphere_radius", "MESH_RADIUS"),
        ("MeshRecord", "grid_step", "MESH_GRID_STEP"),
        ("MeshRecord", "meshlet_count", "MESH_MESHLET_COUNT"),
        ("MeshRecord", "headers_buffer", "MESH_HEADERS_BUFFER"),
        ("MeshRecord", "headers_word", "MESH_HEADERS_WORD"),
        ("MeshRecord", "vertices_buffer", "MESH_VERTICES_BUFFER"),
        ("MeshRecord", "vertices_word", "MESH_VERTICES_WORD"),
        ("MeshRecord", "triangles_buffer", "MESH_TRIANGLES_BUFFER"),
        ("MeshRecord", "triangles_word", "MESH_TRIANGLES_WORD"),
        ("MeshRecord", "vertex_words", "MESH_VERTEX_WORDS"),
    ] {
        // The tail of a view follows its constants in one buffer.
        let before = if structure == "ViewTail" {
            fields_of("ViewConstants").1
        } else {
            0
        };
        let offset = fields_of(structure)
            .0
            .into_iter()
            .find_map(|(name, offset)| (name == field).then_some(before + offset));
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

/// The words the shaders of the aids read are those of their structures. Fault to see failing: the
/// ink of the axis x read for that of the axis z.
#[test]
fn the_words_of_the_aids_follow_their_structures() {
    let words = |source, structure, prefix: &str| {
        let (fields, size) = fields_in(source, structure);
        for (field, offset) in fields {
            if field.starts_with("reserved") {
                continue;
            }
            let constant = format!("{prefix}_{}", field.to_uppercase());
            assert_eq!(offset, word_of(&constant) * size_of::<u32>(), "{constant}");
        }
        size
    };
    let origin = words(HELPERS, "HelperOrigin", "ORIGIN");
    assert_eq!(origin, word_of("ORIGIN_WORDS") * size_of::<u32>());
    let record = words(HELPERS, "HelperRecord", "HELPER");
    assert_eq!(record, word_of("HELPER_WORDS") * size_of::<u32>());
    let _ = words(GRID, "GridRecord", "GRID");
}

/// The words read from the header of a meshlet are those of the structure of the geometry. Fault to
/// see failing: the first triangle read in the place of the first vertex.
#[test]
fn the_words_of_a_header_follow_the_geometry() {
    for (offset, constant) in [
        (offset_of!(MeshletHeader, sphere_center), "HEADER_CENTER"),
        (offset_of!(MeshletHeader, sphere_radius), "HEADER_RADIUS"),
        (offset_of!(MeshletHeader, cone_and_flags), "HEADER_CONE"),
        (
            offset_of!(MeshletHeader, first_vertex),
            "HEADER_FIRST_VERTEX",
        ),
        (
            offset_of!(MeshletHeader, first_triangle),
            "HEADER_FIRST_TRIANGLE",
        ),
        (
            offset_of!(MeshletHeader, counts_and_material),
            "HEADER_COUNTS",
        ),
        (offset_of!(MeshletHeader, origin), "HEADER_ORIGIN"),
        (size_of::<MeshletHeader>(), "HEADER_WORDS"),
    ] {
        assert_eq!(offset, word_of(constant) * size_of::<u32>(), "{constant}");
    }
}

/// The shaders and the processor lay a dispatch on grids of one width. Fault to see failing: the
/// width of the shaders changed alone.
#[test]
fn the_grid_of_a_dispatch_has_one_width() {
    assert_eq!(at(AXIS_GROUPS), word_of("AXIS_GROUPS"));
}

/// The shaders and the processor count the groups of a view alike, lay their heads and their records
/// alike, name the tests of a meshlet by the same bits, and share the threads of a group and the bits of
/// a place. Faults to see failing: a group added on one side; the two tests exchanged.
#[test]
fn the_groups_and_the_tests_are_those_of_the_shaders() {
    assert_eq!(GROUPS, word_of("GROUPS"));
    assert_eq!(HEAD_WORDS, saturated_u64(word_of("HEAD_WORDS")));
    assert_eq!(GROUP_WORDS, saturated_u64(word_of("GROUP_WORDS")));
    assert_eq!(at(HEAD_ENTRIES), word_of("HEAD_ENTRIES"));
    assert!(word_of("GROUP_PART") < word_of("GROUP_WORDS"));
    // What the processor writes of a view: its camera, then its part of the list of the meshlets.
    assert_eq!(BLOCK_WORDS, word_of("INPUT_ROOM"));
    assert_eq!(BLOCK_WORDS + 1, word_of("INPUT_FIRST"));
    assert_eq!(INPUT_WORDS, word_of("INPUT_WORDS"));
    assert_eq!(at(RECORD_WORDS), word_of("DRAW_RECORD_WORDS"));
    assert_eq!(at(SLOTS_PER_GROUP), word_of("GROUP_THREADS"));
    assert_eq!(at(MOST_PLACES), 1 << word_of("PLACE_BITS"));
    let both = CullTests {
        backface_cone: true,
        small_meshlets: true,
    };
    assert_eq!(both.word(), TEST_CONE | TEST_SIZE);
    let fine = include_str!("../shaders/cull_fine.slang");
    for (name, bit) in [("TEST_CONE", TEST_CONE), ("TEST_SIZE", TEST_SIZE)] {
        let text = format!("static const uint {name} = 1 << {};", bit.trailing_zeros());
        assert!(fine.contains(&text), "{text}");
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
/// those that subtract two positions keep the order of their operations. Fault to see failing: a
/// recipe renamed on one side; the mode `precise` taken away.
#[test]
fn the_recipes_are_those_of_the_manifest() {
    let manifest = include_str!("../shaders/manifest.toml");
    // Those of the shared kernels are in the manifest of their crate.
    let own = |recipe: &&RecipeDecl| recipe.name.starts_with("render.");
    let recipes: Vec<_> = crate::pipelines::RECIPES.into_iter().filter(own).collect();
    assert_eq!(manifest.matches("[[recipe]]").count(), recipes.len());
    for recipe in recipes {
        let Some((_, rest)) = manifest.split_once(&format!("name = \"{}\"\n", recipe.name)) else {
            panic!("{} is in the manifest", recipe.name);
        };
        let text = rest.split("[[recipe]]").next().unwrap_or(rest);
        for (_, entry) in recipe.entries {
            assert!(text.contains(&format!("name = \"{entry}\"")), "{entry}");
        }
        let subtracts = ["render.cull_instances", "render.helpers", "render.grid"];
        let precise = subtracts.contains(&recipe.name);
        assert_eq!(
            text.contains("math = \"precise\""),
            precise,
            "{}",
            recipe.name
        );
    }
}
