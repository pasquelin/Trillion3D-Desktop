//! The structures shared with the shaders follow their Slang source, `shaders/scene.slang`: the
//! same fields, in the same order, at the offsets their sizes give in scalar alignment.

use core::mem::{offset_of, size_of};

use t3dd_base::test_support::without_line_comment;
use t3dd_frame::publish::TransformRecord;

use crate::scene::model::PlacementMove;
use crate::shaders::generated::{CameraBlock, CullCounts, DrawDelta, InstanceRecord, MeshRecord};

const SOURCE: &str = include_str!("../shaders/scene.slang");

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
    let head = format!("struct {name}\n{{");
    let Some((body, _)) = SOURCE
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
        fields.push((field.trim().to_owned(), offset));
        offset += bytes_of(kind);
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
        entity_index, entity_generation, kind_and_flags, source, materials, layers, lod, distance,
        tint, object_id, reserved,
    });
    follows!(InstanceRecord {
        mesh, materials, layers, flags_and_lod, distance, tint, object_id, mover,
    });
    follows!(MeshRecord {
        sphere_center, sphere_radius, grid_step, meshlet_count, headers_buffer, headers_word,
        vertices_buffer, vertices_word, triangles_buffer, triangles_word, vertex_words, reserved0,
        reserved1, reserved2,
    });
    follows!(CameraBlock {
        position_high, position_low, rotation, half_width, half_height, near_m, depth_m, layers,
        reserved,
    });
    follows!(CullCounts {
        instances_tested, instances_kept, instances_hidden, instances_by_distance,
        instances_by_frustum, meshlets_tested, meshlets_kept, meshlets_by_frustum,
        meshlets_overflow, triangles, double_sided_as_one, mesh_pending, reserved,
    });
    follows!(PlacementMove { from, to });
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
