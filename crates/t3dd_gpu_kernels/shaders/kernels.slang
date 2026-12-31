// The shared compute kernels of the engine (docs/specs/P2-fenetre-carte-graphique-et-affichage/
// 010-carte-graphique/009-gpu-lectures-gpu-vers-processeur-ex.md §3.15; spec
// docs/specs/P3-rendu-3d-editeur-et-personnages/333-carte-graphique-noyaux-somme-prefixe-et-tri):
// the exclusive prefix sum, plain or segmented, the stable radix sort of keys with their values,
// the compaction of indirect draw arguments with the zeros of the slots it leaves, and their encoding
// each at its own place.
//
// No kernel waits on another group: every prefix sum is reduce-then-scan, three dispatches with a
// cut between them, the last one alone when one tile holds every item, so that a kernel is correct on
// a GPU that gives no forward-progress guarantee between groups (Metal, Mali, Adreno, the web). Every group reads its tile into the memory of the
// group first, so that the loads and the stores of the buffers are coalesced.
//
// Binding: that of the engine, `t3dd_binding.slang`: the block of push data names the cases of the
// buffers and gives the words (`KernelPush`, mirrored by `src/shaders/generated.rs`).

// Fixed (format): the threads of a group; one radix bin per thread in the sort.
static const uint GROUP_THREADS = 256;
// Fixed (format): the items one thread reads in a tile.
static const uint ITEMS_PER_THREAD = 4;
// Fixed (format): the items of a tile, one tile per group.
static const uint TILE_ITEMS = GROUP_THREADS * ITEMS_PER_THREAD;
// Fixed (format): the bits of a digit of the radix sort, one pass per digit.
static const uint RADIX_BITS = 8;
// Fixed (format): the bins of a digit.
static const uint RADIX_BINS = 1 << RADIX_BITS;
// Fixed (format): the case that names no buffer.
static const uint NO_CASE = 0xFFFFFFFF;
// Fixed (format): the words of a record of draw arguments the compaction reads: the pipeline, then
// the four words of a draw (vertices, instances, first vertex, first instance).
static const uint RECORD_WORDS = 5;
// Fixed (format): the words of the arguments of a draw it writes.
static const uint DRAW_WORDS = 4;
// Fixed (format): the option that writes zeros past the kept records.
static const uint OPTION_ZERO_TAIL = 1;
// Fixed (format): the words of the spine per tile: whether a segment starts in the tile, then its
// sum, scanned in place.
static const uint SPINE_WORDS_PER_TILE = 2;
// Fixed (format): the word of the spine that holds the total of the items, before the tiles: the same
// whatever their count.
static const uint SPINE_TOTAL_WORD = 0;
// Fixed (format): where the local index sits in a packed entry of the local sort; below it, the
// index in the tile, above it, the digit.
static const uint INDEX_BITS = 16;
static const uint INDEX_MASK = (1 << INDEX_BITS) - 1;

// The block of push data of every kernel, each reading its own words. A case is the place of a view
// of a buffer in the resource table; NO_CASE names none.
//   source:                  the buffer read: the items of a scan, the keys of a pass of the sort,
//                            the records of a compaction or of an encoding.
//   target:                  the buffer written: the sums of a scan, the counts or the keys of a
//                            pass of the sort, the draws.
//   spine:                   the spine of a scan, the total, then two words per tile; the scanned
//                            table of the counts in the scatter of the sort.
//   count, count_word:       the buffer of the count of items the GPU wrote and its word there, or
//                            NO_CASE: the capacity is read.
//   source_values, target_values: the values the sort carries with its keys, or NO_CASE; where the
//                            compaction writes the pipeline of each draw, or NO_CASE.
//   heads:                   the starts of the segments of a scan, one word per item, not zero at a
//                            start, or NO_CASE; the marks, then the places, of a compaction.
//   capacity, tiles, grid_x: the items the buffers hold room for, the tiles of them, the groups along
//                            the first axis of the grid of tiles.
//   shift, digit_mask:       the shift of the digit a pass of the sort reads, and its bits under those
//                            of its keys.
//   bound:                   the pipelines of the list of the draws: a record whose pipeline is at or
//                            past it is never drawn.
//   written_count, written_count_word: where the compaction writes its count of draws.
//   options:                 the options of a compaction: OPTION_ZERO_TAIL.
struct KernelPush
{
    uint source;
    uint target;
    uint spine;
    uint count;
    uint count_word;
    uint source_values;
    uint target_values;
    uint heads;
    uint capacity;
    uint tiles;
    uint shift;
    uint bound;
    uint written_count;
    uint written_count_word;
    uint options;
    uint grid_x;
    uint digit_mask;
    uint reserved0;
    uint reserved1;
    uint reserved2;
};

#define T3DD_PUSH_BLOCK KernelPush
#include "t3dd_binding.slang"

// Fixed (format): the memory of a group, one array that every kernel lays out alike, so that no
// kernel holds the arrays of another (the code Slang writes for Metal declares every array of the
// module in each kernel): first the two arrays of pairs of a scan (whether a segment starts in a
// pair, and the sum since its last start), then, for a scan, its tile (values, then starts of
// segments), or, for the sort, its two arrays of packed entries (digit, index in the tile) and its
// bins.
static const uint PAIR_FLAGS = 0;
static const uint PAIR_VALUES = PAIR_FLAGS + 2 * GROUP_THREADS;
static const uint TILE_VALUES = PAIR_VALUES + 2 * GROUP_THREADS;
static const uint TILE_FLAGS = TILE_VALUES + TILE_ITEMS;
static const uint SORT_ENTRIES = TILE_VALUES;
static const uint BINS = SORT_ENTRIES + 2 * TILE_ITEMS;
static const uint GROUP_WORDS = BINS + RADIX_BINS;
groupshared uint group_words[GROUP_WORDS];

// The words of a buffer, by its case.
struct Words
{
    uint buffer;

    __subscript(uint at) -> uint
    {
        get { return read_element<uint>(buffer, at); }
        [nonmutating] set { write_element<uint>(buffer, at, newValue); }
    }
};

Words buffer_of(uint case_index)
{
    Words words = { case_index };
    return words;
}

// The items the kernel reads: the count the GPU wrote, bounded by the capacity; the capacity when no
// buffer of a count is named.
uint item_count()
{
    if (push.count == NO_CASE)
    {
        return push.capacity;
    }
    return min(buffer_of(push.count)[push.count_word], push.capacity);
}

// The first word of the tile `tile` in the spine, after the total.
uint spine_of(uint tile)
{
    return SPINE_TOTAL_WORD + 1 + SPINE_WORDS_PER_TILE * tile;
}

// The tile of this group, from a grid of two axes; `push.tiles` or more past the last tile.
uint tile_of(uint3 group)
{
    return group.y * push.grid_x + group.x;
}

// `later` after `earlier`: the sum restarts where `later` holds the start of a segment.
void combine(uint earlier_flag, uint earlier_value, inout uint later_flag, inout uint later_value)
{
    later_value = later_flag != 0 ? later_value : earlier_value + later_value;
    later_flag = later_flag | earlier_flag;
}

// The scan of the pairs of the threads of a group: the pair of the threads before `thread`
// (exclusive, the identity for the first), and the pair of the whole group. Every thread calls it.
void group_scan(uint thread, uint flag, uint value, out uint before_flag, out uint before_value,
                out uint total_flag, out uint total_value)
{
    // The threads still read the arrays of a scan before: none writes before all are done.
    GroupMemoryBarrierWithGroupSync();
    uint from = 0;
    group_words[PAIR_FLAGS + thread] = flag;
    group_words[PAIR_VALUES + thread] = value;
    GroupMemoryBarrierWithGroupSync();
    for (uint step = 1; step < GROUP_THREADS; step <<= 1)
    {
        uint to = 1 - from;
        uint mine_flag = group_words[PAIR_FLAGS + from * GROUP_THREADS + thread];
        uint mine_value = group_words[PAIR_VALUES + from * GROUP_THREADS + thread];
        if (thread >= step)
        {
            uint earlier = from * GROUP_THREADS + thread - step;
            combine(group_words[PAIR_FLAGS + earlier], group_words[PAIR_VALUES + earlier], mine_flag, mine_value);
        }
        group_words[PAIR_FLAGS + to * GROUP_THREADS + thread] = mine_flag;
        group_words[PAIR_VALUES + to * GROUP_THREADS + thread] = mine_value;
        GroupMemoryBarrierWithGroupSync();
        from = to;
    }
    before_flag = 0;
    before_value = 0;
    if (thread > 0)
    {
        before_flag = group_words[PAIR_FLAGS + from * GROUP_THREADS + thread - 1];
        before_value = group_words[PAIR_VALUES + from * GROUP_THREADS + thread - 1];
    }
    total_flag = group_words[PAIR_FLAGS + from * GROUP_THREADS + GROUP_THREADS - 1];
    total_value = group_words[PAIR_VALUES + from * GROUP_THREADS + GROUP_THREADS - 1];
}

// The tile `tile` of the source into the memory of the group, coalesced: zeros past `items`, no
// start of a segment where no buffer of starts is named.
void load_tile(uint thread, uint tile, uint items)
{
    Words source = buffer_of(push.source);
    uint base = tile * TILE_ITEMS;
    for (uint k = 0; k < ITEMS_PER_THREAD; k++)
    {
        uint local = k * GROUP_THREADS + thread;
        uint at = base + local;
        uint value = 0;
        uint flag = 0;
        if (at < items)
        {
            value = source[at];
            if (push.heads != NO_CASE)
            {
                flag = buffer_of(push.heads)[at] != 0 ? 1 : 0;
            }
        }
        group_words[TILE_VALUES + local] = value;
        group_words[TILE_FLAGS + local] = flag;
    }
    GroupMemoryBarrierWithGroupSync();
}

// The pair of the items of `thread`, consecutive in the tile, in their order.
void thread_pair(uint thread, out uint flag, out uint value)
{
    flag = 0;
    value = 0;
    for (uint j = 0; j < ITEMS_PER_THREAD; j++)
    {
        uint local = thread * ITEMS_PER_THREAD + j;
        uint item_flag = group_words[TILE_FLAGS + local];
        uint item_value = group_words[TILE_VALUES + local];
        combine(flag, value, item_flag, item_value);
        flag = item_flag;
        value = item_value;
    }
}

// First dispatch of a scan: the pair of each tile, at two words per tile in the spine.
[shader("compute")]
[numthreads(GROUP_THREADS, 1, 1)]
void scan_reduce(uint3 group : SV_GroupID, uint thread : SV_GroupIndex)
{
    uint tile = tile_of(group);
    if (tile >= push.tiles)
    {
        return;
    }
    load_tile(thread, tile, item_count());
    uint flag;
    uint value;
    thread_pair(thread, flag, value);
    uint before_flag;
    uint before_value;
    uint total_flag;
    uint total_value;
    group_scan(thread, flag, value, before_flag, before_value, total_flag, total_value);
    if (thread == 0)
    {
        Words spine = buffer_of(push.spine);
        spine[spine_of(tile)] = total_flag;
        spine[spine_of(tile) + 1] = total_value;
    }
}

// Second dispatch of a scan, one group: each tile of the spine gets the sum of the tiles before it,
// since the last start of a segment, in its second word; the word of the total gets the sum of the
// whole source. The group walks the spine, `GROUP_THREADS` tiles a round, its carry from one
// round to the next.
[shader("compute")]
[numthreads(GROUP_THREADS, 1, 1)]
void scan_spine(uint thread : SV_GroupIndex)
{
    Words spine = buffer_of(push.spine);
    uint carry_flag = 0;
    uint carry_value = 0;
    for (uint first = 0; first < push.tiles; first += GROUP_THREADS)
    {
        uint tile = first + thread;
        uint flag = 0;
        uint value = 0;
        if (tile < push.tiles)
        {
            flag = spine[spine_of(tile)];
            value = spine[spine_of(tile) + 1];
        }
        uint before_flag;
        uint before_value;
        uint total_flag;
        uint total_value;
        group_scan(thread, flag, value, before_flag, before_value, total_flag, total_value);
        combine(carry_flag, carry_value, before_flag, before_value);
        if (tile < push.tiles)
        {
            spine[spine_of(tile) + 1] = before_value;
        }
        combine(carry_flag, carry_value, total_flag, total_value);
        carry_flag = total_flag;
        carry_value = total_value;
    }
    if (thread == 0)
    {
        spine[SPINE_TOTAL_WORD] = carry_value;
    }
}

// Third dispatch of a scan: each item gets the sum of the items before it since the start of its
// segment, zero at a start; the target may be the source. Of one tile it is the only dispatch: nothing
// comes before the tile, and its sum is the total, which it writes.
[shader("compute")]
[numthreads(GROUP_THREADS, 1, 1)]
void scan_downsweep(uint3 group : SV_GroupID, uint thread : SV_GroupIndex)
{
    uint tile = tile_of(group);
    if (tile >= push.tiles)
    {
        return;
    }
    uint items = item_count();
    load_tile(thread, tile, items);
    uint flag;
    uint value;
    thread_pair(thread, flag, value);
    uint before_flag;
    uint before_value;
    uint total_flag;
    uint total_value;
    group_scan(thread, flag, value, before_flag, before_value, total_flag, total_value);
    uint running_flag = before_flag;
    uint running_value = before_value;
    Words spine = buffer_of(push.spine);
    if (push.tiles > 1)
    {
        combine(0, spine[spine_of(tile) + 1], running_flag, running_value);
    }
    else if (thread == 0)
    {
        spine[SPINE_TOTAL_WORD] = total_value;
    }
    for (uint j = 0; j < ITEMS_PER_THREAD; j++)
    {
        uint local = thread * ITEMS_PER_THREAD + j;
        uint item_flag = group_words[TILE_FLAGS + local];
        uint item_value = group_words[TILE_VALUES + local];
        uint written = item_flag != 0 ? 0 : running_value;
        combine(running_flag, running_value, item_flag, item_value);
        running_flag = item_flag;
        running_value = item_value;
        group_words[TILE_VALUES + local] = written;
    }
    GroupMemoryBarrierWithGroupSync();
    Words target = buffer_of(push.target);
    uint base = tile * TILE_ITEMS;
    for (uint k = 0; k < ITEMS_PER_THREAD; k++)
    {
        uint local = k * GROUP_THREADS + thread;
        if (base + local < items)
        {
            target[base + local] = group_words[TILE_VALUES + local];
        }
    }
}

// The digit of `key` this pass sorts by: its bits under `key_bits` alone, so that the last pass of
// a sort of fewer bits than its passes read ignores the bits above.
uint digit_of(uint key)
{
    return (key >> push.shift) & push.digit_mask;
}

// First dispatch of a pass of the sort: the count of each digit in each tile, digit-major (the
// count of digit `d` in tile `t` at `d * tiles + t`), so that the exclusive scan of the whole table
// gives where each tile writes each digit.
[shader("compute")]
[numthreads(GROUP_THREADS, 1, 1)]
void sort_count(uint3 group : SV_GroupID, uint thread : SV_GroupIndex)
{
    uint tile = tile_of(group);
    if (tile >= push.tiles)
    {
        return;
    }
    group_words[BINS + thread] = 0;
    GroupMemoryBarrierWithGroupSync();
    uint items = item_count();
    Words source = buffer_of(push.source);
    uint base = tile * TILE_ITEMS;
    for (uint k = 0; k < ITEMS_PER_THREAD; k++)
    {
        uint at = base + k * GROUP_THREADS + thread;
        if (at < items)
        {
            InterlockedAdd(group_words[BINS + digit_of(source[at])], 1);
        }
    }
    GroupMemoryBarrierWithGroupSync();
    Words counts = buffer_of(push.target);
    counts[thread * push.tiles + tile] = group_words[BINS + thread];
}

// Third dispatch of a pass of the sort, after the scan of the table (`push.spine` names the table
// here): the tile sorted by its digit in the memory of the group, stable, one bit at a time, then
// each key and its value written where the table says, in the order of the tile.
[shader("compute")]
[numthreads(GROUP_THREADS, 1, 1)]
void sort_scatter(uint3 group : SV_GroupID, uint thread : SV_GroupIndex)
{
    uint tile = tile_of(group);
    if (tile >= push.tiles)
    {
        return;
    }
    uint items = item_count();
    Words source = buffer_of(push.source);
    uint base = tile * TILE_ITEMS;
    uint valid = items > base ? min(items - base, TILE_ITEMS) : 0;
    group_words[BINS + thread] = 0;
    GroupMemoryBarrierWithGroupSync();
    for (uint k = 0; k < ITEMS_PER_THREAD; k++)
    {
        uint local = k * GROUP_THREADS + thread;
        // Past the items: the highest digit, after every item since the sort is stable.
        uint digit = RADIX_BINS - 1;
        if (local < valid)
        {
            digit = digit_of(source[base + local]);
            InterlockedAdd(group_words[BINS + digit], 1);
        }
        group_words[SORT_ENTRIES + local] = (digit << INDEX_BITS) | local;
    }
    uint from = 0;
    for (uint bit = 0; bit < RADIX_BITS; bit++)
    {
        GroupMemoryBarrierWithGroupSync();
        uint zeros = 0;
        for (uint j = 0; j < ITEMS_PER_THREAD; j++)
        {
            uint entry = group_words[SORT_ENTRIES + from * TILE_ITEMS + thread * ITEMS_PER_THREAD + j];
            zeros += ((entry >> (INDEX_BITS + bit)) & 1) == 0 ? 1 : 0;
        }
        uint before_flag;
        uint zeros_before;
        uint total_flag;
        uint all_zeros;
        group_scan(thread, 0, zeros, before_flag, zeros_before, total_flag, all_zeros);
        uint to = 1 - from;
        for (uint j = 0; j < ITEMS_PER_THREAD; j++)
        {
            uint at = thread * ITEMS_PER_THREAD + j;
            uint entry = group_words[SORT_ENTRIES + from * TILE_ITEMS + at];
            uint place;
            if (((entry >> (INDEX_BITS + bit)) & 1) == 0)
            {
                place = zeros_before;
                zeros_before++;
            }
            else
            {
                place = all_zeros + at - zeros_before;
            }
            group_words[SORT_ENTRIES + to * TILE_ITEMS + place] = entry;
        }
        from = to;
    }
    // Where each digit starts in the sorted tile.
    uint before_flag;
    uint start;
    uint total_flag;
    uint total;
    group_scan(thread, 0, group_words[BINS + thread], before_flag, start, total_flag, total);
    GroupMemoryBarrierWithGroupSync();
    group_words[BINS + thread] = start;
    GroupMemoryBarrierWithGroupSync();
    Words table = buffer_of(push.spine);
    Words target = buffer_of(push.target);
    for (uint k = 0; k < ITEMS_PER_THREAD; k++)
    {
        uint sorted = k * GROUP_THREADS + thread;
        if (sorted < valid)
        {
            uint entry = group_words[SORT_ENTRIES + from * TILE_ITEMS + sorted];
            uint digit = entry >> INDEX_BITS;
            uint local = entry & INDEX_MASK;
            uint place = table[digit * push.tiles + tile] + sorted - group_words[BINS + digit];
            target[place] = source[base + local];
            if (push.source_values != NO_CASE)
            {
                Words values = buffer_of(push.target_values);
                values[place] = buffer_of(push.source_values)[base + local];
            }
        }
    }
}

// Whether the record `index` of the source draws something with a pipeline of the list: a pipeline
// at or past the bound is never drawn, and its record is left out.
bool record_kept(Words records, uint index)
{
    uint at = index * RECORD_WORDS;
    return records[at] < push.bound && records[at + 1] != 0 && records[at + 2] != 0;
}

// First dispatch of a compaction: one word per record, 1 when it is kept, in `push.heads`, which
// the scan then turns into the place of each kept record.
[shader("compute")]
[numthreads(GROUP_THREADS, 1, 1)]
void args_mark(uint3 group : SV_GroupID, uint thread : SV_GroupIndex)
{
    uint tile = tile_of(group);
    if (tile >= push.tiles)
    {
        return;
    }
    uint items = item_count();
    Words records = buffer_of(push.source);
    Words marks = buffer_of(push.heads);
    uint base = tile * TILE_ITEMS;
    for (uint k = 0; k < ITEMS_PER_THREAD; k++)
    {
        uint at = base + k * GROUP_THREADS + thread;
        if (at < items)
        {
            marks[at] = record_kept(records, at) ? 1 : 0;
        }
    }
}

// Last dispatch of a compaction, after the scan of the marks: each kept record written at its
// place, its four words of a draw in the target and, where a buffer is named, its pipeline in
// `push.target_values`; the count of kept records in `push.written_count`; with the option, zeros
// in every slot of the capacity past that count.
[shader("compute")]
[numthreads(GROUP_THREADS, 1, 1)]
void args_scatter(uint3 group : SV_GroupID, uint thread : SV_GroupIndex)
{
    uint tile = tile_of(group);
    if (tile >= push.tiles)
    {
        return;
    }
    uint items = item_count();
    Words records = buffer_of(push.source);
    Words places = buffer_of(push.heads);
    Words target = buffer_of(push.target);
    Words pipelines = buffer_of(push.target_values);
    uint kept = buffer_of(push.spine)[SPINE_TOTAL_WORD];
    if (tile == 0 && thread == 0)
    {
        Words written = buffer_of(push.written_count);
        written[push.written_count_word] = kept;
    }
    uint base = tile * TILE_ITEMS;
    for (uint k = 0; k < ITEMS_PER_THREAD; k++)
    {
        uint at = base + k * GROUP_THREADS + thread;
        if (at < items && record_kept(records, at))
        {
            uint place = places[at];
            for (uint w = 0; w < DRAW_WORDS; w++)
            {
                target[place * DRAW_WORDS + w] = records[at * RECORD_WORDS + 1 + w];
            }
            if (push.target_values != NO_CASE)
            {
                pipelines[place] = records[at * RECORD_WORDS];
            }
        }
        if ((push.options & OPTION_ZERO_TAIL) != 0 && at >= kept && at < push.capacity)
        {
            for (uint w = 0; w < DRAW_WORDS; w++)
            {
                target[at * DRAW_WORDS + w] = 0;
            }
            if (push.target_values != NO_CASE)
            {
                pipelines[at] = 0;
            }
        }
    }
}

// The one dispatch of an encoding: each record written as the draw of its own place, so that the
// processor draws each place with the pipeline it knows; zeros, which draw nothing, for a record that
// is not drawn and in every slot past the records.
[shader("compute")]
[numthreads(GROUP_THREADS, 1, 1)]
void args_encode(uint3 group : SV_GroupID, uint thread : SV_GroupIndex)
{
    uint tile = tile_of(group);
    if (tile >= push.tiles)
    {
        return;
    }
    uint items = item_count();
    Words records = buffer_of(push.source);
    Words target = buffer_of(push.target);
    uint base = tile * TILE_ITEMS;
    for (uint k = 0; k < ITEMS_PER_THREAD; k++)
    {
        uint at = base + k * GROUP_THREADS + thread;
        if (at < push.capacity)
        {
            bool drawn = at < items && record_kept(records, at);
            for (uint w = 0; w < DRAW_WORDS; w++)
            {
                target[at * DRAW_WORDS + w] = drawn ? records[at * RECORD_WORDS + 1 + w] : 0;
            }
        }
    }
}
