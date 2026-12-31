// What a pixel of the visibility buffer shows: the one reconstruction of a surface, for the light,
// the materials, the velocity and the diagnostics (§3.14).

struct Surface
{
    uint slot;                // of its instance
    float3 corners[3];        // relative to the camera, in the axes of the world
    float3 normal;            // of the triangle, unit: outwards, or towards the viewer for two sides
};

// The surface of the payload of a pixel that is not empty.
Surface surface_of(uint payload, Scene scene, Words view, Words instances, Words list)
{
    uint rank = payload >> TRIANGLE_BITS;
    uint triangle = payload & TRIANGLE_MASK;
    SeenInstance seen = read_seen(instances, list[rank * VISIBLE_MESHLET_WORDS]);
    Mesh mesh = mesh_at(scene, seen.mesh);
    Meshlet meshlet = meshlet_at(mesh, list[rank * VISIBLE_MESHLET_WORDS + 1]);
    Surface surface;
    surface.slot = seen.slot;
    for (uint corner = 0; corner < CORNERS; corner++)
    {
        surface.corners[corner] = seen.place(corner_position(mesh, meshlet, triangle, corner));
    }
    float3 normal = cross(surface.corners[1] - surface.corners[0], surface.corners[2] - surface.corners[0]);
    surface.normal = normalize(seen.is_mirrored() ? -normal : normal);
    // An orthographic view has one direction for all.
    float3 ray = asfloat(view[VIEW_FAR]) > 0 ? float3_at(view, VIEW_FORWARD) : surface.corners[0];
    // The flags are read for a face seen from behind only: most pixels show a front.
    if (dot(surface.normal, ray) > 0)
    {
        uint flags = scene.block(seen.slot)[scene.record_word(seen.slot) + RECORD_FLAGS];
        if ((flags & FLAG_TWO_SIDED) != 0)
        {
            surface.normal = -surface.normal;
        }
    }
    return surface;
}
