// The meshlets each view draws, and how much there is to draw: one dispatch for the views
// eliminated together, the view on the third axis (§3.8). One group per visible instance walks
// the meshlets of its mesh, its own width at a time; each one in the volume of its view takes the
// next place of its list by an atomic count (§3.10 and §3.13, « Au premier lot »). Then one group of
// one thread per view writes the record of its indirect draw: the processor never knows the count.

struct PushBlock
{
    uint scene;
    uint views;
    uint counts;
    uint instances;
    uint list;
    uint arguments;
    uint meshlet_capacity;
    uint instance_capacity;
    uint max_triangles;
    uint reserved0;
    uint reserved1;
    uint reserved2;
};

#include "bindings.slang"
#include "placement.slang"
#include "view.slang"
#include "mesh.slang"

// Fixed (format): the threads of a group, one per meshlet.
static const uint GROUP_THREADS = 64;
// Fixed (platform): the most groups on one axis of a dispatch, on every card: the width of the grid
// `write_meshlet_dispatch` wrote.
static const uint AXIS_GROUPS = 65535;

// Fixed (platform): the words of the record of an indirect draw.
static const uint DRAW_WORDS = 4;

groupshared uint group_kept_triangles;
groupshared uint group_rejected;

[shader("compute")]
[numthreads(GROUP_THREADS, 1, 1)]
void cull_meshlets(uint3 group : SV_GroupID, uint thread : SV_GroupIndex)
{
    uint* counts = counts_at(push.counts, group.z);
    uint rank = rank_of(group, AXIS_GROUPS);
    if (rank >= counts[COUNT_INSTANCES_KEPT])
    {
        return;
    }
    if (thread == 0)
    {
        group_kept_triangles = 0;
        group_rejected = 0;
    }
    GroupMemoryBarrierWithGroupSync();

    uint* view = view_at(push.views, group.z);
    SeenInstance seen = read_seen(instances_at(push.instances, group.z * push.instance_capacity), rank);
    Mesh mesh = mesh_at(scene_at(push.scene), seen.mesh);
    float scale = largest_scale(seen.scale);
    uint* list = meshlets_at(push.list, group.z * push.meshlet_capacity);
    uint meshlets = mesh.meshlet_count();
    for (uint index = thread; index < meshlets; index += GROUP_THREADS)
    {
        Meshlet meshlet = meshlet_at(mesh, index);
        if (!meets_view(view, seen.place(meshlet.sphere_center()), meshlet.sphere_radius() * scale))
        {
            InterlockedAdd(group_rejected, 1);
            continue;
        }
        uint place;
        InterlockedAdd(counts[COUNT_MESHLETS_KEPT], 1, place);
        // Past the capacity, the meshlet is counted and not drawn.
        if (place < push.meshlet_capacity)
        {
            list[place * VISIBLE_MESHLET_WORDS] = rank;
            list[place * VISIBLE_MESHLET_WORDS + 1] = index;
            InterlockedAdd(group_kept_triangles, meshlet.triangle_count());
        }
    }

    GroupMemoryBarrierWithGroupSync();
    if (thread == 0)
    {
        InterlockedAdd(counts[COUNT_MESHLETS_TESTED], meshlets);
        InterlockedAdd(counts[COUNT_MESHLETS_FRUSTUM], group_rejected);
        InterlockedAdd(counts[COUNT_TRIANGLES], group_kept_triangles);
    }
}

// The record of the indirect draw of each view, one group per view: the vertices of the largest meshlet, one instance per meshlet
// kept. Its form is the same under the three graphics interfaces.
[shader("compute")]
[numthreads(1, 1, 1)]
void write_draw(uint3 group : SV_GroupID)
{
    uint* counts = counts_at(push.counts, group.x);
    uint kept = counts[COUNT_MESHLETS_KEPT];
    uint drawn = min(kept, push.meshlet_capacity);
    counts[COUNT_MESHLETS_OVERFLOW] = kept - drawn;
    uint* arguments = buffer_of(push.arguments) + group.x * DRAW_WORDS;
    arguments[0] = push.max_triangles * CORNERS;
    arguments[1] = drawn;
    arguments[2] = 0;
    arguments[3] = 0;
}
