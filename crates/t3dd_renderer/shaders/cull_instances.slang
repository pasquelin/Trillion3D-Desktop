// The instances each view sees, one phase, one dispatch for the views eliminated together, the view
// on the third axis (docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/
// 004-vues-et-niveaux-de-detail.md §3.8, §3.10, « Au premier lot »): visible, in a layer of the
// view, within its distances, in its volume. A group takes at once the places of those it keeps, in
// the list of its view, with their placement relative to the camera, and in the list of the entries of
// the world: the meshlets of each, which a prefix sum then spreads over the threads (§3.10). One group
// of one thread writes the arguments of the dispatch of the meshlets.
//
// The prefix sum wraps at 32 bits, and a wrapped sum would name meshlets no mesh has: the groups count
// the meshlets past 32 bits too, and the views draw none when there are more than a sum holds.

//   starts:     the meshlets of each entry; for `write_meshlet_dispatch`, the spine of their sums.
//   owners:     the place of the instance of each entry in the lists of the views, and its group.
//   total_word: where the spine holds the meshlets of every entry.
struct CullInstancesPush
{
    uint scene;
    uint views;
    uint counts;
    uint list;
    uint starts;
    uint owners;
    uint heads;
    uint arguments;
    uint slots;
    uint grid_width;
    uint instance_capacity;
    uint total_word;
};

#define T3DD_PUSH_BLOCK CullInstancesPush
#include "words.slang"
#include "placement.slang"
#include "view.slang"
#include "mesh.slang"

// Fixed (format): the bits of a distance.
static const uint DISTANCE_BITS = 16;

// Fixed (structure): the counts of a group, added to those of its view at once: the words of
// `CullCounts` up to the frustum, then these two.
static const uint TALLY_MESH_PENDING = COUNT_INSTANCES_FRUSTUM + 1;
static const uint TALLY_MESHLETS_LOW = TALLY_MESH_PENDING + 1;
static const uint TALLY_MESHLETS_HIGH = TALLY_MESHLETS_LOW + 1;
static const uint TALLIES = TALLY_MESHLETS_HIGH + 1;
// Fixed (format): the bits of the low half of a count of meshlets: a group adds the halves apart, so that
// neither sum wraps.
static const uint HALF_BITS = 16;
static const uint HALF_MASK = (1 << HALF_BITS) - 1;
// Fixed (structure): the most meshlets of the entries: a dispatch runs whole rows of groups, and the
// last thread of the last row that 32 bits hold is under them.
static const uint ROW_THREADS = AXIS_GROUPS * GROUP_THREADS;
static const uint MOST_MESHLETS = 0xFFFFFFFF / ROW_THREADS * ROW_THREADS;
groupshared uint tallies[TALLIES];
// The instances the group keeps, then the first of their places in the list of the view and among the
// entries.
groupshared uint group_kept;
groupshared uint first_rank;
groupshared uint first_entry;

// What becomes of one slot: the word of the count that says it, `NONE` for a slot nobody holds. A kept
// one says its group of the drawing and its meshlets too.
uint test_slot(Words view, uint slot, out SeenInstance seen, out uint material_group, out uint meshlets)
{
    seen = {};
    material_group = GROUP_ONE_SIDED;
    meshlets = 0;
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
    meshlets = mesh.meshlet_count();
    if (meshlets == 0)
    {
        return COUNT_MESH_PENDING;
    }
    if ((flags & FLAG_TWO_SIDED) != 0)
    {
        material_group = GROUP_TWO_SIDED;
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
    // The whole group: its slots are tested for one view, which draws nothing at this image.
    if (view_at(push.views, group.z)[VIEW_RESTS] != 0)
    {
        return;
    }
    if (thread < TALLIES)
    {
        tallies[thread] = 0;
    }
    if (thread == 0)
    {
        group_kept = 0;
    }
    GroupMemoryBarrierWithGroupSync();

    Words counts = counts_at(push.counts, group.z);
    uint slot = rank_of(group, push.grid_width) * GROUP_THREADS + thread;
    SeenInstance seen = {};
    uint end = NONE;
    uint local = 0;
    uint material_group = GROUP_ONE_SIDED;
    uint meshlets = 0;
    if (slot < push.slots)
    {
        end = test_slot(view_at(push.views, group.z), slot, seen, material_group, meshlets);
        if (end != NONE)
        {
            InterlockedAdd(tallies[COUNT_INSTANCES_TESTED], 1);
            if (end == COUNT_INSTANCES_KEPT)
            {
                InterlockedAdd(group_kept, 1, local);
            }
            else
            {
                InterlockedAdd(tallies[tally_of(end)], 1);
            }
        }
    }

    GroupMemoryBarrierWithGroupSync();
    if (thread == 0 && group_kept > 0)
    {
        first_rank = counts.add(COUNT_INSTANCES_KEPT, group_kept);
        first_entry = buffer_of(push.heads).add(HEAD_ENTRIES, group_kept);
    }
    GroupMemoryBarrierWithGroupSync();
    if (end == COUNT_INSTANCES_KEPT)
    {
        // The part of a view holds every slot: nothing to bound.
        uint place = group.z * push.instance_capacity + first_rank + local;
        write_seen(buffer_of(push.list), place, seen);
        Words starts = buffer_of(push.starts);
        Words owners = buffer_of(push.owners);
        starts[first_entry + local] = meshlets;
        owners[first_entry + local] = place | (material_group << PLACE_BITS);
        InterlockedAdd(tallies[TALLY_MESHLETS_LOW], meshlets & HALF_MASK);
        InterlockedAdd(tallies[TALLY_MESHLETS_HIGH], meshlets >> HALF_BITS);
    }

    GroupMemoryBarrierWithGroupSync();
    if (thread == 0)
    {
        counts.count(COUNT_INSTANCES_TESTED, tallies[COUNT_INSTANCES_TESTED]);
        counts.count(COUNT_INSTANCES_HIDDEN, tallies[COUNT_INSTANCES_HIDDEN]);
        counts.count(COUNT_INSTANCES_DISTANCE, tallies[COUNT_INSTANCES_DISTANCE]);
        counts.count(COUNT_INSTANCES_FRUSTUM, tallies[COUNT_INSTANCES_FRUSTUM]);
        counts.count(COUNT_MESH_PENDING, tallies[TALLY_MESH_PENDING]);
        uint low = tallies[TALLY_MESHLETS_LOW];
        uint high = tallies[TALLY_MESHLETS_HIGH] + (low >> HALF_BITS);
        uint tested = (high << HALF_BITS) | (low & HALF_MASK);
        counts.count(COUNT_MESHLETS_TESTED, tested);
        Words heads = buffer_of(push.heads);
        uint before = heads.add(HEAD_MESHLETS, tested);
        uint past = (high >> HALF_BITS) + (before + tested < before ? 1 : 0);
        heads.count(HEAD_MESHLETS_PAST, past);
    }
}

// The arguments of the dispatch of the meshlets, one for the views together: one thread per meshlet of
// every entry, on a grid as wide as one axis allows; none when a sum of 32 bits does not hold them.
[shader("compute")]
[numthreads(1, 1, 1)]
void write_meshlet_dispatch()
{
    Words heads = buffer_of(push.heads);
    uint meshlets = buffer_of(push.starts)[push.total_word];
    if (heads[HEAD_MESHLETS_PAST] != 0 || meshlets > MOST_MESHLETS)
    {
        heads[HEAD_MESHLETS_PAST] = max(heads[HEAD_MESHLETS_PAST], 1);
        meshlets = 0;
    }
    write_grid(buffer_of(push.arguments), meshlets, 1);
}
