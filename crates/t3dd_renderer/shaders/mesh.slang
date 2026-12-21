// The meshes as the card reads them: the record of a mesh, the header of a meshlet, its triangles
// and the positions of its vertices (crates/t3dd_geometry/shaders/meshlet.slang says the format).

// Fixed (format): the words of the record of a mesh and of the header of a meshlet.
static const uint MESH_WORDS = 16;
static const uint HEADER_WORDS = 16;
// Fixed (format): the bits of an offset of a vertex on the grid of its mesh.
static const uint OFFSET_BITS = 16;
static const uint OFFSET_MASK = (1 << OFFSET_BITS) - 1;
// Fixed (format): the corners of a triangle, the bits of a local index, the bytes of a word.
static const uint CORNERS = 3;
static const uint LOCAL_INDEX_BITS = 8;
static const uint LOCAL_INDEX_MASK = (1 << LOCAL_INDEX_BITS) - 1;
static const uint WORD_BYTES = 4;

struct Mesh
{
    uint* words;

    float3 sphere_center() { return float3_at(words, 0); }
    float sphere_radius() { return asfloat(words[3]); }
    float grid_step() { return asfloat(words[4]); }
    uint meshlet_count() { return words[5]; }
    uint* headers() { return buffer_of(words[6]) + words[7]; }
    uint* vertices() { return buffer_of(words[8]) + words[9]; }
    uint* triangles() { return buffer_of(words[10]) + words[11]; }
    uint vertex_words() { return words[12]; }
};

Mesh mesh_at(Scene scene, uint mesh)
{
    Mesh found;
    found.words = scene.meshes() + mesh * MESH_WORDS;
    return found;
}

struct Meshlet
{
    uint* words;

    float3 sphere_center() { return float3_at(words, 0); }
    float sphere_radius() { return asfloat(words[3]); }
    uint first_vertex() { return words[5]; }
    uint first_triangle() { return words[6]; }
    uint triangle_count() { return ((words[7] >> 8) & 0xFF) + 1; }
    int3 origin() { return int3(asint(words[8]), asint(words[9]), asint(words[10])); }
};

Meshlet meshlet_at(Mesh mesh, uint meshlet)
{
    Meshlet found;
    found.words = mesh.headers() + meshlet * HEADER_WORDS;
    return found;
}

// The position of the corner `corner` of the triangle `triangle`, relative to the mesh, in metres.
float3 corner_position(Mesh mesh, Meshlet meshlet, uint triangle, uint corner)
{
    uint byte = CORNERS * (meshlet.first_triangle() + triangle) + corner;
    uint packed = mesh.triangles()[byte / WORD_BYTES];
    uint local = (packed >> ((byte % WORD_BYTES) * LOCAL_INDEX_BITS)) & LOCAL_INDEX_MASK;
    uint* vertex = mesh.vertices() + (meshlet.first_vertex() + local) * mesh.vertex_words();
    int3 offset = int3(vertex[0] & OFFSET_MASK, vertex[0] >> OFFSET_BITS, vertex[1] & OFFSET_MASK);
    return float3(meshlet.origin() + offset) * mesh.grid_step();
}

// The largest factor a scale applies to a length.
float largest_scale(float3 scale)
{
    float3 sizes = abs(scale);
    return max(sizes.x, max(sizes.y, sizes.z));
}
