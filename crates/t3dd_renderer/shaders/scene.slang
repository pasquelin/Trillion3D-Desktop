// The structures the render shares with its shaders (docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/003-architecture.md
// §3.4, §3.5). The one source of their layout: the Rust structures of `src/shaders/generated.rs`
// follow them, field for field, in scalar alignment. Every field is a 32-bit word or a vector of
// them, so that the three graphics interfaces read it the same way.

// What the extraction says of one entity, or of a step: 64 bytes, a value of the channel
// `render.draw_deltas`. Read by the processor, which turns it into an InstanceRecord.
//   kind_and_flags: bits 0-7 the kind (0 the head of a step, 1 added, 2 changed, 3 removed);
//                   bits 8-15 the kind of the source (0 asset, 1 shape, 2 named); bits 16-31 the
//                   flags of an InstanceRecord, or bit 31 « complete » in the head of a step.
//   source:         an asset, its identity; a shape, bits 0-7 of the first word its kind, bits
//                   8-23 its subdivisions, then three dimensions as floats; a name, its
//                   fingerprint of 64 bits, then zero.
//   lod:            bits 0-7 the bias in eighths, signed; bits 8-15 the forced level, 255 none.
//   distance:       two 16-bit floats, the least then the most, in metres, zero for no bound.
//   tint:           three 16-bit floats, then zero.
struct DrawDelta
{
    uint entity_index;
    uint entity_generation;
    uint kind_and_flags;
    uint4 source;
    uint2 materials;
    uint layers;
    uint lod;
    uint distance;
    uint2 tint;
    uint object_id;
    uint reserved;
};

// What the card keeps of one instance besides its placement: 32 bytes.
//   mesh:          the place of its mesh in the table of the meshes, 0xFFFFFFFF for none.
//   flags_and_lod: bits 0-15 the flags (bit 0 visible, 1 casts a shadow, 2 two-sided, 3 occluder,
//                  4 occludee, 5-6 the hint of motion); bits 16-23 the bias; 24-31 the forced level.
//   distance:      as in DrawDelta.
//   tint:          three values of 10 bits, from zero to one, red in the low bits.
//   mover:         the place of its past states, 0xFFFFFFFF for none.
struct InstanceRecord
{
    uint mesh;
    uint materials;
    uint layers;
    uint flags_and_lod;
    uint distance;
    uint tint;
    uint object_id;
    uint mover;
};

// A record of placement a step publishes, the mirror of the one the frame loop writes: 64 bytes.
struct TransformRecord
{
    uint instance;            // the index of the entity
    uint flags;
    float3 position_high;
    float3 position_low;
    float4 rotation;          // a unit quaternion x, y, z, w
    float3 scale;
    uint reserved;
};

// The placement a place takes before the steps of an image are applied: 8 bytes. A place is a word
// of the table of the entities: a slot, or a waiting place when bit 31 is set.
struct PlacementMove
{
    uint from;                // 0xFFFFFFFF: no placement yet
    uint to;
};

// A mesh the card holds: 64 bytes. A mesh being built has no meshlet, so nothing of it is drawn.
//   *_buffer: the place of the buffer in the table of the resources; *_word: the first word there.
struct MeshRecord
{
    float3 sphere_center;     // bounding sphere, relative to the mesh
    float sphere_radius;
    float grid_step;          // the step of the grid of the positions, in metres
    uint meshlet_count;
    uint headers_buffer;
    uint headers_word;
    uint vertices_buffer;
    uint vertices_word;
    uint triangles_buffer;
    uint triangles_word;
    uint vertex_words;        // the words of a vertex record
    uint reserved0;
    uint reserved1;
    uint reserved2;
};

// The head of the table of the scene: 32 bytes, followed by one word per block, the place of its
// buffer in the table of the resources. A block holds the arrays of `block_slots` slots, one after
// the other: the records, the positions (6 words, the high part then the low one), the rotations and
// scales (7 words), the ranks in the culling (one word).
struct SceneTable
{
    uint block_slots;
    uint block_count;
    uint entities_buffer;     // one word per entity: its place, 0xFFFFFFFF for none
    uint entity_count;
    uint waiting_buffer;      // one TransformRecord per waiting place
    uint waiting_count;
    uint meshes_buffer;       // one MeshRecord per mesh
    uint mesh_count;
};

// The plain light: 64 bytes, written for each image in the upload ring, read there by shade_plain. The colours are
// linear irradiances.
struct PlainLight
{
    float3 sun_direction;     // towards the sun, unit
    float exposure;           // the factor of the exposure, two to its power in EV
    float3 sun_color;
    uint reserved0;
    float3 sky_color;
    uint reserved1;
    float3 ground_color;
    uint reserved2;
};

// The camera of a view: 64 bytes, written for each image in the upload ring, read there by
// view_setup alone.
struct CameraBlock
{
    float3 position_high;
    float3 position_low;
    float4 rotation;          // from the camera to the world; it looks along -z
    float half_width;         // of the image at one metre, or in metres when orthographic
    float half_height;
    float near_m;
    float depth_m;            // the depth of an orthographic view, zero in perspective
    uint layers;
    uint extent;              // of its image in pixels: bits 0-15 the width, 16-31 the height; zero for one past 16 bits
};

// What every pass of a view reads of its camera, written by view_setup: 192 bytes.
struct ViewConstants
{
    float4 clip_from_view[4];  // rows
    float4 view_from_world[3]; // rows, relative to the camera
    float4 planes[4];          // left, right, bottom, top: inward normal, distance, relative to the camera
    float3 position_high;
    uint layers;
};

// The low part of the position of the camera and what else a view says: 48 bytes.
struct ViewTail
{
    float3 position_low;
    float near_m;
    float3 forward;            // where the camera looks
    float far_m;               // zero: no far bound
    float2 extent;             // of its image in pixels, zero when it is not known
    uint2 reserved;
};

// An instance a view keeps, placed relative to its camera: 48 bytes.
struct VisibleInstance
{
    float4 rotation;
    float3 position;          // relative to the camera
    uint slot;
    float3 scale;
    uint mesh;
};

// A meshlet a view keeps: 8 bytes, a place of the list of the visible meshlets. Before the sort by
// groups, bits 30-31 of `instance` are its group.
struct VisibleMeshlet
{
    uint instance;            // in the list of the visible instances
    uint meshlet;             // in its mesh
};

// What the culling of a view counts, 64 bytes, read later by the processor.
struct CullCounts
{
    uint instances_tested;
    uint instances_kept;
    uint instances_hidden;     // not visible, no layer in common, no mesh or no placement
    uint instances_by_distance;
    uint instances_by_frustum;
    uint meshlets_tested;
    uint meshlets_kept;        // those asked, past the capacity included
    uint meshlets_by_frustum;
    uint meshlets_overflow;
    uint triangles;
    uint draws;                // the groups of the view that draw something
    uint mesh_pending;
    uint meshlets_by_cone;     // facing away as a whole
    uint meshlets_by_size;     // over no centre of a pixel
    uint rests;                // one: the view had nothing new to draw, and nothing was counted
    uint reserved;
};
