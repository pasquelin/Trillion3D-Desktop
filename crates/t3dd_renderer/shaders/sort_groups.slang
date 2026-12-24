// The visible meshlets of each view put by groups, one after the other, by a counting sort, and one
// neutral record of a draw per group (docs/specs/P3-rendu-3d-editeur-et-personnages/
// 014-rendu-de-la-scene/005-groupes-de-tramage-et-dessins-indirects.md §3.13). The elimination counted
// the meshlets of each group: one group of one thread sums them, writes the first place of each and
// the records; then each group of threads takes the places of its meshlets at once, per group. The
// processor draws the same few groups whatever the scene, each with its pipeline.

//   list:         the visible meshlets of each view as the elimination left them.
//   target:       the same, by groups.
//   records:      five words per group of a view: its pipeline, then its draw.
struct SortGroupsPush
{
    uint counts;
    uint heads;
    uint list;
    uint target;
    uint records;
    uint arguments;
    uint meshlet_capacity;
    uint max_triangles;
    uint view_count;
    uint reserved0;
    uint reserved1;
    uint reserved2;
};

#define T3DD_PUSH_BLOCK SortGroupsPush
#include "words.slang"
#include "view.slang"

// Fixed (format): the words of a neutral record of a draw.
static const uint DRAW_RECORD_WORDS = 5;
// Fixed (format): the corners of a triangle.
static const uint TRIANGLE_CORNERS = 3;

groupshared uint group_drawn[GROUPS];
groupshared uint first_places[GROUPS];

// What there is to draw, one group for the views together: where each of their groups starts, its
// record, what was left out, and the arguments of the dispatch that sorts, the view on the third axis,
// on the grid of the view that draws the most.
[shader("compute")]
[numthreads(1, 1, 1)]
void write_groups()
{
    // Too many meshlets for a sum: none was tested, and each view says it left out all a count holds.
    bool refused = buffer_of(push.heads)[HEAD_MESHLETS_PAST] != 0;
    uint most = 0;
    for (uint view = 0; view < push.view_count; view++)
    {
        Words counts = counts_at(push.counts, view);
        uint kept = counts[COUNT_MESHLETS_KEPT];
        uint drawn = min(kept, push.meshlet_capacity);
        counts[COUNT_MESHLETS_OVERFLOW] = refused ? NONE : kept - drawn;
        most = max(most, drawn);
        uint first = 0;
        uint draws = 0;
        for (uint rank = 0; rank < GROUPS; rank++)
        {
            Words head = group_at(push.heads, view, rank);
            uint meshlets = head[GROUP_DRAWN];
            head[GROUP_FIRST] = first;
            head[GROUP_CURSOR] = first;
            first += meshlets;
            draws += meshlets > 0 ? 1 : 0;
            Words record = buffer_of(push.records).from((view * GROUPS + rank) * DRAW_RECORD_WORDS);
            record[0] = rank;
            record[1] = push.max_triangles * TRIANGLE_CORNERS;
            record[2] = meshlets;
            record[3] = 0;
            record[4] = 0;
        }
        counts[COUNT_DRAWS] = draws;
    }
    write_grid(buffer_of(push.arguments), most, push.view_count);
}

[shader("compute")]
[numthreads(GROUP_THREADS, 1, 1)]
void sort_groups(uint3 group : SV_GroupID, uint thread : SV_GroupIndex)
{
    // The width of the grid `write_groups` wrote.
    uint first_item = rank_of(group, AXIS_GROUPS) * GROUP_THREADS;
    uint drawn = min(counts_at(push.counts, group.z)[COUNT_MESHLETS_KEPT], push.meshlet_capacity);
    if (first_item >= drawn)
    {
        return;
    }
    if (thread < GROUPS)
    {
        group_drawn[thread] = 0;
    }
    GroupMemoryBarrierWithGroupSync();

    uint item = first_item + thread;
    uint first_of_view = group.z * push.meshlet_capacity;
    Words from = meshlets_at(push.list, first_of_view + item);
    uint instance = 0;
    uint local = 0;
    if (item < drawn)
    {
        instance = from[0];
        InterlockedAdd(group_drawn[instance >> PLACE_BITS], 1, local);
    }

    GroupMemoryBarrierWithGroupSync();
    if (thread < GROUPS && group_drawn[thread] > 0)
    {
        first_places[thread] = group_at(push.heads, group.z, thread).add(GROUP_CURSOR, group_drawn[thread]);
    }
    GroupMemoryBarrierWithGroupSync();
    if (item < drawn)
    {
        Words to = meshlets_at(push.target, first_of_view + first_places[instance >> PLACE_BITS] + local);
        to[0] = instance & PLACE_MASK;
        to[1] = from[1];
    }
}
