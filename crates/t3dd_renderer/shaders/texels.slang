// The textures by their place in the table of the resources: the one file that knows how a graphics
// interface reads a texture there. Under Metal, the place holds the identifier of the texture.
// Another interface adds its line with its bridge; until then the compiler refuses it.

uint uint_texel(StructuredBuffer<uint64_t> table, uint place, uint2 pixel)
{
    __target_switch
    {
    case metal:
        __intrinsic_asm "reinterpret_cast<const device texture2d<uint, access::read>*>($0)[$1].read($2).x";
    }
}

float depth_texel(StructuredBuffer<uint64_t> table, uint place, uint2 pixel)
{
    __target_switch
    {
    case metal:
        __intrinsic_asm "reinterpret_cast<const device depth2d<float, access::read>*>($0)[$1].read($2)";
    }
}

void set_float4_texel(StructuredBuffer<uint64_t> table, uint place, uint2 pixel, float4 value)
{
    __target_switch
    {
    case metal:
        __intrinsic_asm "reinterpret_cast<const device texture2d<float, access::write>*>($0)[$1].write($3, $2)";
    }
}

uint read_uint_texel(uint place, uint2 pixel)
{
    return uint_texel(resources, place, pixel);
}

float read_depth_texel(uint place, uint2 pixel)
{
    return depth_texel(resources, place, pixel);
}

void write_float4_texel(uint place, uint2 pixel, float4 value)
{
    set_float4_texel(resources, place, pixel, value);
}
