// A texture read by its index: compiled, never timed. Nearly every material asks it, so a way that
// refuses it cannot be chosen.
#include "work.slang"

[shader("compute")]
[numthreads(64, 1, 1)]
void textured(uint3 at : SV_DispatchThreadID)
{
    float4 texel = read_texel(push.source, uint2(at.x % push.elements, 0));
    write_element<float4>(push.target, at.x, texel);
}
