// The finer elimination of a meshlet, after its volume (docs/specs/P3-rendu-3d-editeur-et-personnages/
// 014-rendu-de-la-scene/005-groupes-de-tramage-et-dessins-indirects.md §3.10): the cone of its
// normals, for a meshlet that faces away as a whole, and its size on the screen, for one over no
// centre of a pixel. Neither is ever wrong about a meshlet a pixel shows.

// Fixed (format): the bits of the tests asked, `render.cull.backface_cone` and
// `render.cull.small_meshlets`.
static const uint TEST_CONE = 1 << 0;
static const uint TEST_SIZE = 1 << 1;
// Fixed (platform): the part of a pixel a vertex may move by when the card rounds it to its grid, the
// coarsest one an API takes, of four bits.
static const float SNAP = 0.0625;

// Whether every triangle of `meshlet`, whose sphere is at `center`, shows its back. A scale that is not
// the same on each axis turns the normals apart: the cone does not hold them then.
bool faces_away(Words view, SeenInstance seen, Meshlet meshlet, float3 center, float radius)
{
    float bound = meshlet.cone_sine();
    float3 sizes = abs(seen.scale);
    if (bound >= 1 || any(sizes != sizes.x))
    {
        return false;
    }
    // A mirrored axis turns the normals with it.
    float3 axis = turned(seen.rotation, meshlet.cone_axis() * sign(seen.scale));
    // An orthographic view has one direction for all.
    if (asfloat(view[VIEW_FAR]) > 0)
    {
        return dot(float3_at(view, VIEW_FORWARD), axis) > bound;
    }
    return dot(center, axis) > length(center) * bound + radius * (1 + bound);
}

// What a sphere covers of the axis `axis` of the image, in pixels: its least and its most. `across` is
// its place on that axis of the camera, `depth` its depth, past `radius` in perspective: the two lines
// from the eye that touch the circle the plane of the axis cuts.
float2 covered(Words view, uint axis, float across, float depth, float radius)
{
    float4 clip = float4_at(view, VIEW_CLIP + axis * 4);
    float2 ends;
    if (asfloat(view[VIEW_FAR]) > 0)
    {
        ends = (across + float2(-radius, radius)) * clip[axis] + clip.w;
    }
    else
    {
        float square = depth * depth - radius * radius;
        float reach = radius * sqrt(across * across + square);
        ends = (across * depth + float2(-reach, reach)) / square * clip[axis] - clip.z;
    }
    return (ends * 0.5 + 0.5) * asfloat(view[VIEW_EXTENT + axis]);
}

// Whether the sphere is over no centre of a pixel, on one of the axes of the image.
bool misses_every_pixel(Words view, float3 center, float radius)
{
    float depth = dot(float3_at(view, VIEW_FORWARD), center);
    // Across the near plane, or an image whose size is not known: nothing is said.
    if (depth - radius <= asfloat(view[VIEW_NEAR]) || asfloat(view[VIEW_EXTENT]) == 0)
    {
        return false;
    }
    for (uint axis = 0; axis < 2; axis++)
    {
        float across = dot(float3_at(view, VIEW_ROWS + axis * 4), center);
        float2 ends = covered(view, axis, across, depth, radius);
        // The centres are at a half: the first one past the least end, the last one before the most.
        if (ceil(ends.x - 0.5 - SNAP) > floor(ends.y - 0.5 + SNAP))
        {
            return true;
        }
    }
    return false;
}

// What becomes of a meshlet of `seen`: the word of the count that says it.
uint test_meshlet(Words view, SeenInstance seen, Meshlet meshlet, bool two_sided, uint tests)
{
    float3 center = seen.place(meshlet.sphere_center());
    float radius = meshlet.sphere_radius() * largest_scale(seen.scale);
    if (!meets_view(view, center, radius))
    {
        return COUNT_MESHLETS_FRUSTUM;
    }
    if ((tests & TEST_CONE) != 0 && !two_sided && faces_away(view, seen, meshlet, center, radius))
    {
        return COUNT_MESHLETS_CONE;
    }
    if ((tests & TEST_SIZE) != 0 && misses_every_pixel(view, center, radius))
    {
        return COUNT_MESHLETS_SIZE;
    }
    return COUNT_MESHLETS_KEPT;
}
