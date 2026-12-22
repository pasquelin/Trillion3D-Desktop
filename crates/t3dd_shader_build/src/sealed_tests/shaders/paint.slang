// An image computed twice at once: its steps of 8 bits, and its colours in reals. The axis `curve`
// chooses how a colour is bent, developed in a program or read when the program runs.

// A tint, read by index.
struct Tint
{
    float3 color;
    float strength;
    float4x4 mix;
};

struct PaintPush
{
    uint2 size;
    uint steps;
    uint colors;
    uint tints;
    uint curve;
    uint2 filling;
};
#define T3DD_PUSH_BLOCK PaintPush
#include "t3dd_binding.slang"

float3 bent(float3 color, uint curve)
{
    if (curve == 0)
        return color;
    if (curve == 1)
        return pow(color, float3(1.0 / 2.4)) * 1.055 - 0.055 * color;
    return color * (1.0 + color * 0.25) / (1.0 + color);
}

[shader("compute")]
[numthreads(8, 8, 1)]
void paint(uint3 at : SV_DispatchThreadID)
{
    if (any(at.xy >= push.size))
        return;
    Tint tint = read_element<Tint>(push.tints, 0);
    float2 place = (float2(at.xy) + 0.5) / float2(push.size);
    float3 color = lerp(float3(place, 1.0 - place.x), tint.color, tint.strength);
    color = bent(mul(tint.mix, float4(color, 1.0)).rgb, T3DD_AXIS_CURVE);
    uint index = at.y * push.size.x + at.x;
    uint3 steps = uint3(round(saturate(color) * 255.0));
    write_element<uint>(push.steps, index, steps.r | steps.g << 8 | steps.b << 16);
    write_element<float4>(push.colors, index, float4(color * 8.0, 1.0));
}
