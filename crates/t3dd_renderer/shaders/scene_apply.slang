// The placements of the steps written over the last state of the instances, on the card
// (docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/003-architecture.md §3.6,
// R2.11, R2.12). First the moves: the instances new to the card take the placement of the place
// they come from, or none. Then the steps, in their order, unit by unit, with a cut between two
// steps and after the records of the head of a step.
//
// The records are read in the buffer `records`, from the word `records_word`: the upload ring where
// the memory is shared, `step_records` elsewhere.

struct SceneApplyPush
{
    uint scene;
    uint records;
    uint records_word;
    uint count;
    uint grid_width;
    uint reserved0;
    uint reserved1;
    uint reserved2;
};

#define T3DD_PUSH_BLOCK SceneApplyPush
#include "words.slang"
#include "placement.slang"

// Fixed (format): the threads of a group, one per record.
static const uint GROUP_THREADS = 64;
// Fixed (format): the words of a move.
static const uint MOVE_WORDS = 2;
// Fixed (format): the flag of a record of placement: the entity is gone, or lost its placement.
static const uint VANISHED = 1 << 3;

[shader("compute")]
[numthreads(GROUP_THREADS, 1, 1)]
void apply_moves(uint3 group : SV_GroupID, uint thread : SV_GroupIndex)
{
    uint rank = rank_of(group, push.grid_width) * GROUP_THREADS + thread;
    if (rank >= push.count)
    {
        return;
    }
    Words moves = buffer_of(push.records);
    uint at = push.records_word + rank * MOVE_WORDS;
    Scene scene = scene_at(push.scene);
    uint from = moves[at];
    Placement placement = no_placement();
    if (from != NONE)
    {
        placement = read_placement(scene, from);
    }
    write_placement(scene, moves[at + 1], placement);
}

[shader("compute")]
[numthreads(GROUP_THREADS, 1, 1)]
void apply_steps(uint3 group : SV_GroupID, uint thread : SV_GroupIndex)
{
    uint rank = rank_of(group, push.grid_width) * GROUP_THREADS + thread;
    if (rank >= push.count)
    {
        return;
    }
    Words records = buffer_of(push.records);
    uint at = push.records_word + rank * TRANSFORM_WORDS;
    Scene scene = scene_at(push.scene);
    // An entity the render does not hold is passed.
    uint entity = records[at];
    if (entity >= scene.entity_count())
    {
        return;
    }
    uint place = scene.entities()[entity];
    if (place == NONE)
    {
        return;
    }
    Placement placement = no_placement();
    if ((records[at + 1] & VANISHED) == 0)
    {
        placement = placement_of_record(records, at);
    }
    write_placement(scene, place, placement);
}
