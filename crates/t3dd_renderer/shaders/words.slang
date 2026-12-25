// What every shader of the render reads and writes: buffers of 32-bit words, named by their place in
// the table of the resources. The bindings are those of `t3dd_binding.slang`, the one file that
// writes them (docs/specs/P3-rendu-3d-editeur-et-personnages/013-shaders-et-pipelines/
// 002-architecture.md §3.7): a file names its pushed data by T3DD_PUSH_BLOCK, then includes this one.
// No address is formed here, so that the three graphics interfaces take the same source.

#include "t3dd_binding.slang"

// Fixed (format): the place no buffer, slot or mesh has.
static const uint NONE = 0xFFFFFFFF;
// Fixed (format): the bytes of a word.
static const uint WORD_BYTES = 4;
// Fixed (format): the corners of a triangle.
static const uint CORNERS = 3;

// The words of a buffer, from one of them.
struct Words
{
    uint buffer;              // its place in the table of the resources
    uint first;

    __subscript(uint at) -> uint
    {
        get { return read_element<uint>(buffer, first + at); }
        [nonmutating] set { write_element<uint>(buffer, first + at, newValue); }
    }

    // The same buffer, `by` words further.
    Words from(uint by)
    {
        Words further = { buffer, first + by };
        return further;
    }

    // Adds `value` to the word `at` at once: what it held before.
    uint add(uint at, uint value)
    {
        uint before;
#ifdef T3DD_TARGET_METAL
        InterlockedAdd(((uint*)(t3dd_resources[buffer]))[first + at], value, before);
#else
        t3dd_written_buffers[NonUniformResourceIndex(buffer)].InterlockedAdd(
            (first + at) * WORD_BYTES, value, before);
#endif
        return before;
    }

    // The same, `value` often zero: nothing is written then, and no other group waits for it.
    void count(uint at, uint value)
    {
        if (value != 0)
        {
            add(at, value);
        }
    }
};

// The buffer at `place` of the table of the resources.
Words buffer_of(uint place)
{
    Words words = { place, 0 };
    return words;
}

// Bytes of the upload ring, by the place of the view of their region and their offset there, in
// bytes: what the processor writes for one image, read where it wrote it.
Words span_at(uint place, uint offset)
{
    Words words = { place, offset / WORD_BYTES };
    return words;
}

float3 float3_at(Words words, uint at)
{
    return float3(asfloat(words[at]), asfloat(words[at + 1]), asfloat(words[at + 2]));
}

float4 float4_at(Words words, uint at)
{
    return float4(float3_at(words, at), asfloat(words[at + 3]));
}

void write_float3(Words words, uint at, float3 value)
{
    words[at] = asuint(value.x);
    words[at + 1] = asuint(value.y);
    words[at + 2] = asuint(value.z);
}

void write_float4(Words words, uint at, float4 value)
{
    write_float3(words, at, value.xyz);
    words[at + 3] = asuint(value.w);
}

// The groups of a dispatch lie on a grid of two axes, `width` groups wide: one axis alone holds
// 65 535 groups at most. The rank of this one.
uint rank_of(uint3 group, uint width)
{
    return group.y * width + group.x;
}

// Fixed (platform): the most groups on one axis of a dispatch, on every card.
static const uint AXIS_GROUPS = 65535;
// Fixed (format): the threads of a group that walks a list, one per item.
static const uint GROUP_THREADS = 64;

// Writes the arguments of a dispatch of one thread per item, `items` for each of the `layers` of its
// third axis, on a grid as wide as one axis allows.
void write_grid(Words arguments, uint items, uint layers)
{
    uint groups = items / GROUP_THREADS + (items % GROUP_THREADS != 0 ? 1 : 0);
    arguments[0] = min(groups, AXIS_GROUPS);
    arguments[1] = groups / AXIS_GROUPS + (groups % AXIS_GROUPS != 0 ? 1 : 0);
    arguments[2] = layers;
}

// The vector `v` turned by the unit quaternion `q`.
float3 turned(float4 q, float3 v)
{
    float3 t = 2 * cross(q.xyz, v);
    return v + q.w * t + cross(q.xyz, t);
}

// Fixed (format): the fields of a real of 16 bits, and what brings its exponent to that of 32 bits.
static const uint HALF_VALUE_BITS = 0x7FFF;
static const uint HALF_INFINITY = 0x7C00;
static const uint HALF_TO_FLOAT_SHIFT = 13;
static const float HALF_TO_FLOAT_SCALE = 5.192296858534828e33; // two to the power 112
static const uint FLOAT_INFINITY = 0x7F800000;

// The positive real of 16 bits in the low bits of `bits`, in 32-bit operations alone: the types of
// 16 bits are an option of some cards.
float positive_half(uint bits)
{
    uint value = bits & HALF_VALUE_BITS;
    return value >= HALF_INFINITY
        ? asfloat(FLOAT_INFINITY)
        : asfloat(value << HALF_TO_FLOAT_SHIFT) * HALF_TO_FLOAT_SCALE;
}
