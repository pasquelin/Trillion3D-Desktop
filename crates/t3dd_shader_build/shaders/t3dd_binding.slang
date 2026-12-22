// The one writing of what a shader of the engine is bound to: the resources at binding 0, the
// samplers at binding 1, the pushed data at binding 2, on every API. A source never writes a
// binding itself: it includes this file, which the chain puts on the path of every compilation.
//
//     struct CoverPush { uint texture; uint sampler; uint2 size; };
//     #define T3DD_PUSH_BLOCK CoverPush
//     #include "t3dd_binding.slang"
//
// The block of pushed data is declared by the source, before the inclusion, and named by
// T3DD_PUSH_BLOCK; a source that names none has no pushed data. Its shape is closed: words of 32
// bits, vectors of two or four of them aligned on their own size, no vector of three, no array, no
// nested structure, its size a multiple of 16 bytes. The chain refuses any other.
//
// A resource is named by its index, a field of the pushed data or of a structure read by index,
// never by a binding of its own.

#ifndef T3DD_BINDING_INCLUDED
#define T3DD_BINDING_INCLUDED

// Under Metal the pushed data are a buffer like another; a module of SPIR-V on its way to Metal
// says so too, or its translation would give them the first free binding.
#ifdef T3DD_PUSH_BLOCK
#ifdef T3DD_TARGET_METAL
[[vk::binding(2, 0)]]
#else
[[vk::push_constant]]
#endif
ConstantBuffer<T3DD_PUSH_BLOCK> push : register(b2);
#endif

#ifdef T3DD_TARGET_METAL

// Under Metal, a case of the table is 64 bits: the address of a buffer, or the identifier of a
// texture or of a sampler, as an argument buffer lays them out.
[[vk::binding(0, 0)]]
StructuredBuffer<uint64_t> t3dd_resources : register(t0);
[[vk::binding(1, 0)]]
StructuredBuffer<uint64_t> t3dd_samplers : register(t1);

float4 t3dd_metal_sample(
    StructuredBuffer<uint64_t> resources, uint texture,
    StructuredBuffer<uint64_t> samplers, uint sampler, float2 at, float level)
{
    __target_switch
    {
    case metal:
        __intrinsic_asm "(reinterpret_cast<const device texture2d<float>*>($0)[$1].sample(reinterpret_cast<const device sampler*>($2)[$3], $4, level($5)))";
    }
}

float4 t3dd_metal_read(StructuredBuffer<uint64_t> resources, uint texture, uint2 at, uint level)
{
    __target_switch
    {
    case metal:
        __intrinsic_asm "(reinterpret_cast<const device texture2d<float>*>($0)[$1].read($2, $3))";
    }
}

uint t3dd_metal_read_uint(
    StructuredBuffer<uint64_t> resources, uint texture, uint2 at, uint level)
{
    __target_switch
    {
    case metal:
        __intrinsic_asm "(reinterpret_cast<const device texture2d<uint>*>($0)[$1].read($2, $3).x)";
    }
}

float t3dd_metal_read_depth(
    StructuredBuffer<uint64_t> resources, uint texture, uint2 at, uint level)
{
    __target_switch
    {
    case metal:
        __intrinsic_asm "(reinterpret_cast<const device depth2d<float>*>($0)[$1].read($2, $3))";
    }
}

void t3dd_metal_write(StructuredBuffer<uint64_t> resources, uint texture, uint2 at, float4 value)
{
    __target_switch
    {
    case metal:
        __intrinsic_asm "reinterpret_cast<const device texture2d<float, access::write>*>($0)[$1].write($3, $2)";
    }
}

uint2 t3dd_metal_size(StructuredBuffer<uint64_t> resources, uint texture, uint level)
{
    __target_switch
    {
    case metal:
        __intrinsic_asm "uint2(reinterpret_cast<const device texture2d<float>*>($0)[$1].get_width($2), reinterpret_cast<const device texture2d<float>*>($0)[$1].get_height($2))";
    }
}

#else

// Elsewhere, each table is an array of descriptors, its length that of the table of the device.
[[vk::binding(0, 0)]]
Texture2D<float4> t3dd_textures[] : register(t0, space0);
[[vk::binding(0, 0)]]
Texture2D<uint> t3dd_uint_textures[] : register(t0, space2);
// The format is that of the view: a source names none.
[[vk::binding(0, 0)]]
[format("unknown")]
WTexture2D<float4> t3dd_written_textures[] : register(u0, space2);
[[vk::binding(0, 0)]]
ByteAddressBuffer t3dd_buffers[] : register(t0, space1);
[[vk::binding(0, 0)]]
RWByteAddressBuffer t3dd_written_buffers[] : register(u0, space1);
[[vk::binding(1, 0)]]
SamplerState t3dd_samplers[] : register(s1, space0);

#endif

// The texture `texture`, sampled by the sampler `sampler` at `at`, from 0 to 1, in its level
// `level`.
float4 sample_texture(uint texture, uint sampler, float2 at, float level = 0.0)
{
#ifdef T3DD_TARGET_METAL
    return t3dd_metal_sample(t3dd_resources, texture, t3dd_samplers, sampler, at, level);
#else
    return t3dd_textures[NonUniformResourceIndex(texture)].SampleLevel(
        t3dd_samplers[NonUniformResourceIndex(sampler)], at, level);
#endif
}

// The texel `at` of the level `level` of the texture `texture`.
float4 read_texel(uint texture, uint2 at, uint level = 0)
{
#ifdef T3DD_TARGET_METAL
    return t3dd_metal_read(t3dd_resources, texture, at, level);
#else
    return t3dd_textures[NonUniformResourceIndex(texture)].Load(int3(int2(at), int(level)));
#endif
}

// The first channel of the texel `at` of the level `level` of the texture `texture`, whose channels
// are unsigned integers.
uint read_uint_texel(uint texture, uint2 at, uint level = 0)
{
#ifdef T3DD_TARGET_METAL
    return t3dd_metal_read_uint(t3dd_resources, texture, at, level);
#else
    return t3dd_uint_textures[NonUniformResourceIndex(texture)].Load(int3(int2(at), int(level)));
#endif
}

// The depth of the texel `at` of the level `level` of the depth target `texture`.
float read_depth_texel(uint texture, uint2 at, uint level = 0)
{
#ifdef T3DD_TARGET_METAL
    return t3dd_metal_read_depth(t3dd_resources, texture, at, level);
#else
    return t3dd_textures[NonUniformResourceIndex(texture)].Load(int3(int2(at), int(level))).x;
#endif
}

// Writes `value` as the texel `at` of the texture `texture`, whose view is writable.
void write_texel(uint texture, uint2 at, float4 value)
{
#ifdef T3DD_TARGET_METAL
    t3dd_metal_write(t3dd_resources, texture, at, value);
#else
    t3dd_written_textures[NonUniformResourceIndex(texture)].Store(at, value);
#endif
}

// The size of the level `level` of the texture `texture`, in texels.
uint2 texture_size(uint texture, uint level = 0)
{
#ifdef T3DD_TARGET_METAL
    return t3dd_metal_size(t3dd_resources, texture, level);
#else
    uint2 size;
    uint levels;
    t3dd_textures[NonUniformResourceIndex(texture)].GetDimensions(level, size.x, size.y, levels);
    return size;
#endif
}

// The element `index` of the buffer `buffer`, an array of `T` in scalar layout.
T read_element<T>(uint buffer, uint index)
{
#ifdef T3DD_TARGET_METAL
    return ((T*)(t3dd_resources[buffer]))[index];
#else
    return t3dd_buffers[NonUniformResourceIndex(buffer)].Load<T>(index * sizeof(T));
#endif
}

// Writes `value` as the element `index` of the buffer `buffer`, an array of `T` in scalar layout.
void write_element<T>(uint buffer, uint index, T value)
{
#ifdef T3DD_TARGET_METAL
    ((T*)(t3dd_resources[buffer]))[index] = value;
#else
    t3dd_written_buffers[NonUniformResourceIndex(buffer)].Store<T>(index * sizeof(T), value);
#endif
}

#endif
