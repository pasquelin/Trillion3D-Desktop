// The header of a meshlet: 64 bytes, one per meshlet of a built mesh (docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/001-renderer-sommaire-et-validation.md §3.7).
// The one source of its layout: the Rust structure of `src/shaders/generated.rs` follows it, field
// for field, in scalar alignment (docs/specs/P3-rendu-3d-editeur-et-personnages/013-shaders-et-pipelines/001-shaders-et-pipelines-sommaire-et-validation.md §3.7). The format is versioned by
// MESHLET_FORMAT_VERSION on the Rust side; a change here is a new version.
//
// Every field is a 32-bit word or a vector of them, so that the three graphics interfaces read
// it the same way, none needing an 8-bit or a 16-bit type in a buffer.
//
// Packed words (bit 0 is the lowest):
//   cone_and_flags:      bits 0-7 and 8-15 the axis of the back-facing cone, octahedral, each
//                        coordinate an unsigned 8-bit value mapped to [-1, 1]; bits 16-23 the
//                        sine bound s of the cone, the value over 255, rounded up; bits 24-31
//                        the flags (bit 0: the meshlet was closed by the 16-bit span of its
//                        positions; bits 1 to 7 reserved, zero).
//                        The meshlet is back-facing for a camera at c when
//                        dot(d, axis) > |d| * s + radius * (1 + s), d = center - c.
//   counts_and_material: bits 0-7 the count of the vertices minus one; bits 8-15 the count of
//                        the triangles minus one; bits 16-31 the material slot of the part.
//   displacement_bound:  bits 0-15 the bound of a displacement after the build, a 16-bit float
//                        (zero until a deformation writes it); bits 16-31 reserved, zero.
//
// A vertex of the meshlet is read at first_vertex + local index, in the records of the mesh; its
// position is (origin + offset) * step, the offset three unsigned 16-bit values, the step the
// grid of the mesh. A triangle is three local indices of 8 bits, packed, read at byte
// 3 * (first_triangle + triangle).
struct MeshletHeader
{
    float3 sphere_center;     // bounding sphere, relative to the mesh
    float sphere_radius;
    uint cone_and_flags;
    uint first_vertex;        // in the vertex records of the mesh
    uint first_triangle;      // in the packed triangles of the mesh
    uint counts_and_material;
    int3 origin;              // in steps of the grid of the mesh
    float self_error;         // error of this meshlet, in metres
    float parent_error;       // error of the coarser level, cumulated towards the root
    uint group;               // reserved for the hierarchy of meshlets, zero
    uint page;                // reserved for the paging of the hierarchy, zero
    uint displacement_bound;
};
