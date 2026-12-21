// The three bindings of every entry point (docs/specs/P3-rendu-3d-editeur-et-personnages/
// 013-shaders-et-pipelines/002-architecture.md §3.7): the resources at 0, the samplers at 1, the
// push block at 2. A file declares its `PushBlock` first, then includes this one. No other file of
// the render writes a binding.

// Fixed (format): the place no buffer, slot or mesh has.
static const uint NONE = 0xFFFFFFFF;

[[vk::binding(0, 0)]]
StructuredBuffer<uint64_t> resources : register(t0);

[[vk::push_constant]]
ConstantBuffer<PushBlock> push : register(b2);

// The buffer at `place` of the table of the resources, in words.
uint* buffer_of(uint place)
{
    return (uint*)(resources[place]);
}

// An image block, at its address.
uint* block_at(uint2 address)
{
    return (uint*)(uint64_t(address.x) | (uint64_t(address.y) << 32));
}

float2 float2_at(uint* words, uint at)
{
    return float2(asfloat(words[at]), asfloat(words[at + 1]));
}

float3 float3_at(uint* words, uint at)
{
    return float3(asfloat(words[at]), asfloat(words[at + 1]), asfloat(words[at + 2]));
}

float4 float4_at(uint* words, uint at)
{
    return float4(float3_at(words, at), asfloat(words[at + 3]));
}

void write_float3(uint* words, uint at, float3 value)
{
    words[at] = asuint(value.x);
    words[at + 1] = asuint(value.y);
    words[at + 2] = asuint(value.z);
}

void write_float4(uint* words, uint at, float4 value)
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

// The vector `v` turned by the unit quaternion `q`.
float3 turned(float4 q, float3 v)
{
    float3 t = 2 * cross(q.xyz, v);
    return v + q.w * t + cross(q.xyz, t);
}
