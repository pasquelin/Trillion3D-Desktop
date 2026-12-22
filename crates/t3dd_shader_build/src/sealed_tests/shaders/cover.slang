// A texture shown on the whole target by one triangle: a sample, a read of one texel, a size.

struct CoverPush
{
    uint texture;
    uint sampler;
    uint2 filling;
};
#define T3DD_PUSH_BLOCK CoverPush
#include "t3dd_binding.slang"

[shader("vertex")]
float4 cover(uint corner : SV_VertexID) : SV_Position
{
    return float4(corner == 1 ? 3.0 : -1.0, corner == 2 ? 3.0 : -1.0, 0.5, 1.0);
}

[shader("fragment")]
float4 show(float4 position : SV_Position) : SV_Target
{
    float2 at = position.xy / float2(texture_size(push.texture));
    return sample_texture(push.texture, push.sampler, at)
        + read_texel(push.texture, uint2(position.xy));
}
