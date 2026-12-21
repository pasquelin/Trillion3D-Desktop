// The texels the common binding does not read or write yet: an integer, a depth, and a colour written
// by a computation. The one file of the render that knows how a graphics interface does it. Under
// Metal, the place of the table holds the identifier of the texture. Elsewhere a texel of another
// type is another array of descriptors, which `t3dd_binding.slang` alone may declare: until it gives
// these three functions, the compiler refuses the file.

#ifdef T3DD_TARGET_METAL

uint metal_uint_texel(StructuredBuffer<uint64_t> table, uint place, uint2 pixel)
{
    __target_switch
    {
    case metal:
        __intrinsic_asm "reinterpret_cast<const device texture2d<uint, access::read>*>($0)[$1].read($2).x";
    }
}

float metal_depth_texel(StructuredBuffer<uint64_t> table, uint place, uint2 pixel)
{
    __target_switch
    {
    case metal:
        __intrinsic_asm "reinterpret_cast<const device depth2d<float, access::read>*>($0)[$1].read($2)";
    }
}

void metal_set_texel(StructuredBuffer<uint64_t> table, uint place, uint2 pixel, float4 value)
{
    __target_switch
    {
    case metal:
        __intrinsic_asm "reinterpret_cast<const device texture2d<float, access::write>*>($0)[$1].write($3, $2)";
    }
}

uint read_uint_texel(uint texture, uint2 at)
{
    return metal_uint_texel(t3dd_resources, texture, at);
}

float read_depth_texel(uint texture, uint2 at)
{
    return metal_depth_texel(t3dd_resources, texture, at);
}

void write_texel(uint texture, uint2 at, float4 value)
{
    metal_set_texel(t3dd_resources, texture, at, value);
}

#endif
