// The meshes as the card reads them: the record of a mesh, the header of a meshlet, its triangles
// and the positions of its vertices (crates/t3dd_geometry/shaders/meshlet.slang says the format).

// Fixed (format): the words of the record of a mesh, and where its fields start.
static const uint MESH_CENTER = 0;
static const uint MESH_RADIUS = 3;
static const uint MESH_GRID_STEP = 4;
static const uint MESH_MESHLET_COUNT = 5;
static const uint MESH_HEADERS_BUFFER = 6;
static const uint MESH_HEADERS_WORD = 7;
static const uint MESH_VERTICES_BUFFER = 8;
static const uint MESH_VERTICES_WORD = 9;
static const uint MESH_TRIANGLES_BUFFER = 10;
static const uint MESH_TRIANGLES_WORD = 11;
static const uint MESH_VERTEX_WORDS = 12;
static const uint MESH_WORDS = 16;
// Fixed (format): the words of the header of a meshlet, and where its fields start.
static const uint HEADER_CENTER = 0;
static const uint HEADER_RADIUS = 3;
static const uint HEADER_CONE = 4;
static const uint HEADER_FIRST_VERTEX = 5;
static const uint HEADER_FIRST_TRIANGLE = 6;
static const uint HEADER_COUNTS = 7;
static const uint HEADER_ORIGIN = 8;
static const uint HEADER_WORDS = 16;
// Fixed (format): the bits of a count of a header, each kept minus one: the vertices, then the
// triangles.
static const uint HEADER_COUNT_BITS = 8;
static const uint HEADER_COUNT_MASK = (1 << HEADER_COUNT_BITS) - 1;
// Fixed (format): the bits of a code of the cone of a header: the two of its axis, then its sine
// bound.
static const uint CONE_CODE_BITS = 8;
static const uint CONE_CODE_MASK = (1 << CONE_CODE_BITS) - 1;
// Fixed (format): the bits of an offset of a vertex on the grid of its mesh.
static const uint OFFSET_BITS = 16;
static const uint OFFSET_MASK = (1 << OFFSET_BITS) - 1;
// Fixed (format): the corners of a triangle, the bits of a local index.
static const uint CORNERS = 3;
static const uint LOCAL_INDEX_BITS = 8;
static const uint LOCAL_INDEX_MASK = (1 << LOCAL_INDEX_BITS) - 1;

struct Mesh
{
    Words words;

    float3 sphere_center() { return float3_at(words, MESH_CENTER); }
    float sphere_radius() { return asfloat(words[MESH_RADIUS]); }
    float grid_step() { return asfloat(words[MESH_GRID_STEP]); }
    uint meshlet_count() { return words[MESH_MESHLET_COUNT]; }
    Words headers() { return buffer_of(words[MESH_HEADERS_BUFFER]).from(words[MESH_HEADERS_WORD]); }
    Words vertices() { return buffer_of(words[MESH_VERTICES_BUFFER]).from(words[MESH_VERTICES_WORD]); }
    Words triangles() { return buffer_of(words[MESH_TRIANGLES_BUFFER]).from(words[MESH_TRIANGLES_WORD]); }
    uint vertex_words() { return words[MESH_VERTEX_WORDS]; }
};

Mesh mesh_at(Scene scene, uint mesh)
{
    Mesh found;
    found.words = scene.meshes().from(mesh * MESH_WORDS);
    return found;
}

struct Meshlet
{
    Words words;

    float3 sphere_center() { return float3_at(words, HEADER_CENTER); }
    float sphere_radius() { return asfloat(words[HEADER_RADIUS]); }
    uint first_vertex() { return words[HEADER_FIRST_VERTEX]; }
    uint first_triangle() { return words[HEADER_FIRST_TRIANGLE]; }
    uint triangle_count()
    {
        return ((words[HEADER_COUNTS] >> HEADER_COUNT_BITS) & HEADER_COUNT_MASK) + 1;
    }
    // The sine bound of its back-facing cone: one when it never faces away as a whole.
    float cone_sine()
    {
        return float((words[HEADER_CONE] >> (2 * CONE_CODE_BITS)) & CONE_CODE_MASK) / float(CONE_CODE_MASK);
    }
    // The axis of that cone, unit, as the builder measured its bound from it.
    float3 cone_axis()
    {
        uint packed = words[HEADER_CONE];
        float2 code = float2(uint2(packed, packed >> CONE_CODE_BITS) & CONE_CODE_MASK);
        float2 at = code / float(CONE_CODE_MASK) * 2 - 1;
        float up = 1 - abs(at.x) - abs(at.y);
        // Below the equator, the folded corners come back to the lower half.
        float fold = max(-up, 0);
        at.x += at.x >= 0 ? -fold : fold;
        at.y += at.y >= 0 ? -fold : fold;
        return normalize(float3(at, up));
    }
    int3 origin()
    {
        return int3(
            asint(words[HEADER_ORIGIN]),
            asint(words[HEADER_ORIGIN + 1]),
            asint(words[HEADER_ORIGIN + 2]));
    }
};

Meshlet meshlet_at(Mesh mesh, uint meshlet)
{
    Meshlet found;
    found.words = mesh.headers().from(meshlet * HEADER_WORDS);
    return found;
}

// The position of the corner `corner` of the triangle `triangle`, relative to the mesh, in metres.
float3 corner_position(Mesh mesh, Meshlet meshlet, uint triangle, uint corner)
{
    uint byte = CORNERS * (meshlet.first_triangle() + triangle) + corner;
    uint packed = mesh.triangles()[byte / WORD_BYTES];
    uint local = (packed >> ((byte % WORD_BYTES) * LOCAL_INDEX_BITS)) & LOCAL_INDEX_MASK;
    Words vertex = mesh.vertices().from((meshlet.first_vertex() + local) * mesh.vertex_words());
    int3 offset = int3(vertex[0] & OFFSET_MASK, vertex[0] >> OFFSET_BITS, vertex[1] & OFFSET_MASK);
    return float3(meshlet.origin() + offset) * mesh.grid_step();
}

// The largest factor a scale applies to a length.
float largest_scale(float3 scale)
{
    float3 sizes = abs(scale);
    return max(sizes.x, max(sizes.y, sizes.z));
}
