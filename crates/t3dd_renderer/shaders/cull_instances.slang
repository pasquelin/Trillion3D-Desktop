// The instances each view sees, one phase, one dispatch for the views eliminated together, the view
// on the third axis (docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/
// 004-vues-et-niveaux-de-detail.md §3.8, §3.10, « Au premier lot »): visible, in a layer of the
// view, within its distances, in its volume. Each one kept takes the next place of the list of its
// view by an atomic count, with its placement relative to the camera; then one group of one thread
// writes the arguments of the dispatch of the meshlets.

struct CullInstancesPush
{
    uint scene;
    uint views;
    uint counts;
    uint list;
    uint arguments;
    uint slots;
    uint grid_width;
    uint instance_capacity;
    uint view_count;
    uint reserved0;
    uint reserved1;
    uint reserved2;
};

#define T3DD_PUSH_BLOCK CullInstancesPush
#include "words.slang"
#include "placement.slang"
#include "view.slang"
#include "mesh.slang"

// Fixed (format): the threads of a group, one per slot.
static const uint GROUP_THREADS = 64;
// Fixed (format): the words of the record of an instance, and its flags.
static const uint RECORD_MESH = 0;
static const uint RECORD_LAYERS = 2;
static const uint RECORD_FLAGS = 3;
static const uint RECORD_DISTANCE = 4;
static const uint FLAG_VISIBLE = 1 << 0;
static const uint FLAG_TWO_SIDED = 1 << 2;
// Fixed (format): the bits of a distance.
static const uint DISTANCE_BITS = 16;

// Fixed (structure): the counts of a group, added to those of its view at once: the words of
// `CullCounts` up to the frustum, then these two.
static const uint TALLY_MESH_PENDING = COUNT_INSTANCES_FRUSTUM + 1;
static const uint TALLY_DOUBLE_SIDED = TALLY_MESH_PENDING + 1;
static const uint TALLIES = TALLY_DOUBLE_SIDED + 1;
groupshared uint tallies[TALLIES];

// What becomes of one slot: the word of the count that says it, `NONE` for a slot nobody holds.
uint test_slot(Words view, uint slot, out SeenInstance seen)
{
    seen = {};
    Scene scene = scene_at(push.scene);
    Words block = scene.block(slot);
    uint record = scene.record_word(slot);
    uint mesh_place = block[record + RECORD_MESH];
    if (mesh_place >= scene.mesh_count())
    {
        return NONE;
    }
    uint flags = block[record + RECORD_FLAGS];
    if ((flags & FLAG_VISIBLE) == 0 || (block[record + RECORD_LAYERS] & view[VIEW_LAYERS]) == 0)
    {
        return COUNT_INSTANCES_HIDDEN;
    }
    Mesh mesh = mesh_at(scene, mesh_place);
    if (mesh.meshlet_count() == 0)
    {
        return COUNT_MESH_PENDING;
    }
    Placement placement = read_placement(scene, slot);
    if (!placement.is_received())
    {
        return COUNT_INSTANCES_HIDDEN;
    }
    seen.rotation = placement.rotation;
    seen.position = relative_position(
        placement,
        float3_at(view, VIEW_POSITION_HIGH),
        float3_at(view, VIEW_POSITION_LOW));
    seen.slot = slot;
    seen.scale = placement.scale;
    seen.mesh = mesh_place;
    float3 center = seen.place(mesh.sphere_center());
    float radius = mesh.sphere_radius() * largest_scale(placement.scale);

    // Two 16-bit floats, zero for no bound: the nearest and the farthest point of the sphere.
    uint bounds = block[record + RECORD_DISTANCE];
    float least = positive_half(bounds);
    float most = positive_half(bounds >> DISTANCE_BITS);
    float distance = length(center);
    if (distance + radius < least || (most > 0 && distance - radius > most))
    {
        return COUNT_INSTANCES_DISTANCE;
    }
    if (!meets_view(view, center, radius))
    {
        return COUNT_INSTANCES_FRUSTUM;
    }
    return COUNT_INSTANCES_KEPT;
}

// Where the count `word`, the end of a slot, is in the tallies of a group.
uint tally_of(uint word)
{
    return word <= COUNT_INSTANCES_FRUSTUM ? word : TALLY_MESH_PENDING;
}

[shader("compute")]
[numthreads(GROUP_THREADS, 1, 1)]
void cull_instances(uint3 group : SV_GroupID, uint thread : SV_GroupIndex)
{
    if (thread < TALLIES)
    {
        tallies[thread] = 0;
    }
    GroupMemoryBarrierWithGroupSync();

    Words counts = counts_at(push.counts, group.z);
    uint slot = rank_of(group, push.grid_width) * GROUP_THREADS + thread;
    if (slot < push.slots)
    {
        SeenInstance seen;
        uint end = test_slot(view_at(push.views, group.z), slot, seen);
        if (end != NONE)
        {
            InterlockedAdd(tallies[COUNT_INSTANCES_TESTED], 1);
            if (end != COUNT_INSTANCES_KEPT)
            {
                InterlockedAdd(tallies[tally_of(end)], 1);
            }
        }
        if (end == COUNT_INSTANCES_KEPT)
        {
            // The part of a view holds every slot: nothing to bound.
            uint rank = counts.add(COUNT_INSTANCES_KEPT, 1);
            write_seen(instances_at(push.list, group.z * push.instance_capacity), rank, seen);
            Scene scene = scene_at(push.scene);
            uint flags = scene.block(slot)[scene.record_word(slot) + RECORD_FLAGS];
            if ((flags & FLAG_TWO_SIDED) != 0)
            {
                InterlockedAdd(tallies[TALLY_DOUBLE_SIDED], 1);
            }
        }
    }

    GroupMemoryBarrierWithGroupSync();
    if (thread == 0)
    {
        counts.add(COUNT_INSTANCES_TESTED, tallies[COUNT_INSTANCES_TESTED]);
        counts.add(COUNT_INSTANCES_HIDDEN, tallies[COUNT_INSTANCES_HIDDEN]);
        counts.add(COUNT_INSTANCES_DISTANCE, tallies[COUNT_INSTANCES_DISTANCE]);
        counts.add(COUNT_INSTANCES_FRUSTUM, tallies[COUNT_INSTANCES_FRUSTUM]);
        counts.add(COUNT_MESH_PENDING, tallies[TALLY_MESH_PENDING]);
        counts.add(COUNT_DOUBLE_SIDED, tallies[TALLY_DOUBLE_SIDED]);
    }
}

// The arguments of the dispatch of the meshlets, one for the views together: one group per instance
// kept, on a grid as wide as one axis allows, the view on the third axis. The grid is that of the
// view that keeps the most; the groups past the last instance of a view end at once.
[shader("compute")]
[numthreads(1, 1, 1)]
void write_meshlet_dispatch()
{
    uint kept = 0;
    for (uint view = 0; view < push.view_count; view++)
    {
        kept = max(kept, counts_at(push.counts, view)[COUNT_INSTANCES_KEPT]);
    }
    Words arguments = buffer_of(push.arguments);
    arguments[0] = min(kept, AXIS_GROUPS);
    arguments[1] = (kept + AXIS_GROUPS - 1) / AXIS_GROUPS;
    arguments[2] = push.view_count;
}
