// Arithmetic alone: a loop of functions of reals over one value read.
#include "work.slang"

[shader("compute")]
[numthreads(64, 1, 1)]
void alu(uint3 at : SV_DispatchThreadID)
{
    float4 value = read_element<float4>(push.source, at.x);
    for (uint turn = 0; turn < push.rounds; turn++)
        value = sin(value) * 1.01 + cos(value.yzwx) * 0.99;
    write_element<float4>(push.target, at.x, value);
}
