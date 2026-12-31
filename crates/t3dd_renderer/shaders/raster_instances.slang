// The visibility buffer, by one indirect draw per group of the view: an instance per meshlet of the
// group, a vertex per corner of its triangles, read by the vertex shader (docs/specs/P3-rendu-3d-editeur-et-personnages/
// 014-rendu-de-la-scene/005-groupes-de-tramage-et-dessins-indirects.md §3.13, §3.14). A triangle past
// the count of its meshlet gets a position no pixel is in. The target is empty where the depth is
// zero.

struct RasterPush
{
    uint scene;
    uint views;
    uint instances;
    uint list;
    uint view;
    uint first_instance;
    uint first_meshlet;
    uint heads;
    // The part of the target the view covers from its first corner, on each axis: one when it covers
    // it whole.
    float2 covered;
    uint material_group;
    uint reserved;
};

#define T3DD_PUSH_BLOCK RasterPush
#include "words.slang"
#include "placement.slang"
#include "view.slang"
#include "mesh.slang"

struct RasterVertex
{
    float4 position : SV_Position;
    nointerpolation uint payload : PAYLOAD;
};

[shader("vertex")]
RasterVertex raster_vertex(uint vertex : SV_VertexID, uint instance : SV_InstanceID)
{
    uint rank = group_at(push.heads, push.view, push.material_group)[GROUP_FIRST] + instance;
    Words list = meshlets_at(push.list, push.first_meshlet);
    SeenInstance seen = read_seen(instances_at(push.instances, push.first_instance), list[rank * VISIBLE_MESHLET_WORDS]);
    Mesh mesh = mesh_at(scene_at(push.scene), seen.mesh);
    Meshlet meshlet = meshlet_at(mesh, list[rank * VISIBLE_MESHLET_WORDS + 1]);
    uint triangle = vertex / CORNERS;
    uint corner = vertex % CORNERS;

    RasterVertex result;
    result.payload = (rank << TRIANGLE_BITS) | triangle;
    if (triangle >= meshlet.triangle_count())
    {
        // Behind every plane: the triangle has no area.
        result.position = float4(0, 0, 0, 0);
        return result;
    }
    // A mirrored instance turns its triangles over: their front stays outside.
    if (seen.is_mirrored() && corner != 0)
    {
        corner = CORNERS - corner;
    }
    float3 relative = seen.place(corner_position(mesh, meshlet, triangle, corner));
    Words view = view_at(push.views, push.view);
    float4 in_view = float4(
        dot(float3_at(view, VIEW_ROWS), relative),
        dot(float3_at(view, VIEW_ROWS + 4), relative),
        dot(float3_at(view, VIEW_ROWS + 8), relative),
        1);
    result.position = float4(
        dot(float4_at(view, VIEW_CLIP), in_view),
        dot(float4_at(view, VIEW_CLIP + 4), in_view),
        dot(float4_at(view, VIEW_CLIP + 8), in_view),
        dot(float4_at(view, VIEW_CLIP + 12), in_view));
    // The view takes the first corner of its target: a view that changes size keeps its target.
    float2 left_out = (1 - push.covered) * result.position.w;
    result.position.xy = result.position.xy * push.covered + float2(-left_out.x, left_out.y);
    return result;
}

[shader("fragment")]
uint raster_fragment(RasterVertex input) : SV_Target0
{
    return input.payload;
}
