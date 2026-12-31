// Reads by index through the table of the resources, each at a place the turn before gave.
#include "work.slang"

[shader("compute")]
[numthreads(64, 1, 1)]
void memory(uint3 at : SV_DispatchThreadID)
{
    uint place = at.x;
    float4 sum = float4(0.0);
    for (uint turn = 0; turn < push.rounds; turn++)
    {
        float4 value = read_element<float4>(push.source, place);
        sum += value;
        place = (place * 5 + uint(value.x * 1024.0) + 1) % push.elements;
    }
    write_element<float4>(push.target, at.x, sum);
}
