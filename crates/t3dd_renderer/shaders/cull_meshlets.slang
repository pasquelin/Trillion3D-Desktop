// The meshlets each view draws: one dispatch for the views eliminated together, one thread per meshlet
// of the instances they keep, whatever the mesh each belongs to (docs/specs/
// P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/004-vues-et-niveaux-de-detail.md
// §3.10). The prefix sum of the meshlets of the entries says which one a thread holds: the last whose
// first meshlet is not past it. Each meshlet kept takes a place of the list of its view, with its
// group; `sort_groups` then puts the groups one after the other.

//   starts:     the first meshlet of each entry.
//   owners:     the place of the instance of each entry in the lists of the views, and its group.
//   spine:      where the prefix sum left the meshlets of every entry, at the word total_word.
//   tests:      the tests asked, TEST_CONE and TEST_SIZE.
struct CullMeshletsPush
{
    uint scene;
    uint views;
    uint counts;
    uint instances;
    uint starts;
    uint owners;
    uint heads;
    uint spine;
    uint list;
    uint total_word;
    uint instance_capacity;
    uint tests;
    uint reserved0;
    uint reserved1;
    uint reserved2;
    uint reserved3;
};

#define T3DD_PUSH_BLOCK CullMeshletsPush
#include "words.slang"
#include "placement.slang"
#include "view.slang"
#include "mesh.slang"
#include "cull_fine.slang"

// Fixed (structure): the counts of a group, added to those of its view at once.
static const uint TALLY_FRUSTUM = 0;
static const uint TALLY_CONE = 1;
static const uint TALLY_SIZE = 2;
static const uint TALLY_TRIANGLES = 3;
static const uint TALLY_DRAWN = 4;
static const uint TALLIES = TALLY_DRAWN + GROUPS;
groupshared uint tallies[TALLIES];
// The entry of the first meshlet of the group and its view: the threads of that view, nearly always
// all of them, take their places and count together.
groupshared uint first_entry;
groupshared uint group_view;
// The part of that view in the list.
groupshared uint2 group_part;
groupshared uint group_kept;
groupshared uint first_place;

// The last entry of `low` up to `high`, itself left out, whose first meshlet is not past `item`; that of
// `low` is not.
uint entry_of(Words starts, uint low, uint high, uint item)
{
    while (high - low > 1)
    {
        uint middle = low + (high - low) / 2;
        if (starts[middle] <= item)
        {
            low = middle;
        }
        else
        {
            high = middle;
        }
    }
    return low;
}

// Where the count `word`, the end of a meshlet left out, is in the tallies of a group.
uint tally_of(uint word)
{
    return word == COUNT_MESHLETS_FRUSTUM ? TALLY_FRUSTUM
        : word == COUNT_MESHLETS_CONE ? TALLY_CONE : TALLY_SIZE;
}

[shader("compute")]
[numthreads(GROUP_THREADS, 1, 1)]
void cull_meshlets(uint3 group : SV_GroupID, uint thread : SV_GroupIndex)
{
    // The width of the grid `write_meshlet_dispatch` wrote.
    uint first_item = rank_of(group, AXIS_GROUPS) * GROUP_THREADS;
    uint items = buffer_of(push.spine)[push.total_word];
    if (first_item >= items)
    {
        return;
    }
    Words starts = buffer_of(push.starts);
    Words owners = buffer_of(push.owners);
    uint entries = buffer_of(push.heads)[HEAD_ENTRIES];
    if (thread < TALLIES)
    {
        tallies[thread] = 0;
    }
    if (thread == 0)
    {
        uint found = entry_of(starts, 0, entries, first_item);
        first_entry = found;
        group_view = (owners[found] & PLACE_MASK) / push.instance_capacity;
        group_part = part_of(push.heads, group_view);
        group_kept = 0;
    }
    GroupMemoryBarrierWithGroupSync();

    uint item = first_item + thread;
    uint end = NONE;
    uint view = group_view;
    uint material_group = 0;
    uint at = 0;
    // What the list keeps of it: its instance in the list of its view, under its group; its rank in
    // its mesh.
    uint2 kept = 0;
    uint triangles = 0;
    if (item < items)
    {
        // An entry holds a meshlet at least: that of a thread is no further than its rank.
        uint entry = entry_of(starts, first_entry, min(entries, first_entry + thread + 1), item);
        uint owner = owners[entry];
        uint place = owner & PLACE_MASK;
        view = place / push.instance_capacity;
        material_group = owner >> PLACE_BITS;
        kept.x = (place - view * push.instance_capacity) | (material_group << PLACE_BITS);
        kept.y = item - starts[entry];
        SeenInstance seen = read_seen(buffer_of(push.instances), place);
        Meshlet meshlet = meshlet_at(mesh_at(scene_at(push.scene), seen.mesh), kept.y);
        triangles = meshlet.triangle_count();
        bool two_sided = material_group == GROUP_TWO_SIDED;
        end = test_meshlet(view_at(push.views, view), seen, meshlet, two_sided, push.tests);
    }
    bool together = view == group_view;
    Words counts = counts_at(push.counts, view);
    if (end == COUNT_MESHLETS_KEPT)
    {
        if (together)
        {
            InterlockedAdd(group_kept, 1, at);
        }
        else
        {
            at = counts.add(COUNT_MESHLETS_KEPT, 1);
        }
    }
    else if (end != NONE)
    {
        if (together)
        {
            InterlockedAdd(tallies[tally_of(end)], 1);
        }
        else
        {
            counts.add(end, 1);
        }
    }

    GroupMemoryBarrierWithGroupSync();
    if (thread == 0 && group_kept > 0)
    {
        first_place = counts_at(push.counts, group_view).add(COUNT_MESHLETS_KEPT, group_kept);
    }
    GroupMemoryBarrierWithGroupSync();
    if (end == COUNT_MESHLETS_KEPT)
    {
        at += together ? first_place : 0;
        uint2 part = group_part;
        if (!together)
        {
            part = part_of(push.heads, view);
        }
        // Past the room of the view, the meshlet is counted and not drawn.
        if (at < part.x)
        {
            Words list = meshlets_at(push.list, part.y + at);
            list[0] = kept.x;
            list[1] = kept.y;
            if (together)
            {
                InterlockedAdd(tallies[TALLY_TRIANGLES], triangles);
                InterlockedAdd(tallies[TALLY_DRAWN + material_group], 1);
            }
            else
            {
                counts.add(COUNT_TRIANGLES, triangles);
                group_at(push.heads, view, material_group).add(GROUP_DRAWN, 1);
            }
        }
    }

    GroupMemoryBarrierWithGroupSync();
    if (thread == 0)
    {
        Words shared_counts = counts_at(push.counts, group_view);
        shared_counts.count(COUNT_MESHLETS_FRUSTUM, tallies[TALLY_FRUSTUM]);
        shared_counts.count(COUNT_MESHLETS_CONE, tallies[TALLY_CONE]);
        shared_counts.count(COUNT_MESHLETS_SIZE, tallies[TALLY_SIZE]);
        shared_counts.count(COUNT_TRIANGLES, tallies[TALLY_TRIANGLES]);
        for (uint rank = 0; rank < GROUPS; rank++)
        {
            group_at(push.heads, group_view, rank).count(GROUP_DRAWN, tallies[TALLY_DRAWN + rank]);
        }
    }
}
