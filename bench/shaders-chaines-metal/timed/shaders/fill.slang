// Fills a buffer with values between 0 and 1 drawn from their rank: what the shaders timed read.
#include "work.slang"

uint drawn(uint value)
{
    value = (value ^ 61) ^ (value >> 16);
    value *= 9;
    value ^= value >> 4;
    value *= 0x27d4eb2d;
    return value ^ (value >> 15);
}

[shader("compute")]
[numthreads(64, 1, 1)]
void fill(uint3 at : SV_DispatchThreadID)
{
    uint first = at.x * 4;
    uint4 bits = uint4(drawn(first), drawn(first + 1), drawn(first + 2), drawn(first + 3));
    write_element<float4>(push.target, at.x, float4(bits >> 8) / 16777216.0);
}
