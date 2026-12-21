// What a pixel of the visibility buffer shows: the one reconstruction of a surface, for the light,
// the materials, the velocity and the diagnostics (§3.14).

struct Surface
{
    uint slot;                // of its instance
    float3 corners[3];        // relative to the camera, in the axes of the world
    float3 normal;            // of the triangle, unit, outwards
};

// The surface of the payload of a pixel that is not empty.
Surface surface_of(uint payload, Scene scene, uint* instances, uint* list)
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
    return surface;
}
