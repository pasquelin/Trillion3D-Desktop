// The final pass: the image of the engine, in linear light, drawn into the output of a window in the
// colours of its screen
// (`docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/024-presentation-api-publique.md`,
// PF.7 to PF.9). One triangle covers the output. Per pixel: read, clean, bring to linear sRGB, soften,
// encode, dither.
//
// The axis `profile` chooses the program: the rank of `FinalProfile` in `t3dd_present`. A recipe
// without that axis writes the standard range. `src/reference.rs` computes the same on the processor,
// for the tests: the two change together.

#ifndef T3DD_AXIS_PROFILE
#define T3DD_AXIS_PROFILE 0
#endif

// The ranks of the profiles.
#define PROFILE_SDR 0
#define PROFILE_EXTENDED_LINEAR 1
#define PROFILE_HDR10_PQ 2
#define PROFILE_HLG 3

// The bits of `flags`.
static const uint FLAG_NEUTRAL_CURVE = 1;
static const uint FLAG_EXACT_READ = 2;
static const uint FLAG_DITHER = 4;

struct FinalPassPush
{
    // The matrix from the space of the source to linear sRGB, by lines; each fourth part is zero.
    float4 to_srgb_red;
    float4 to_srgb_green;
    float4 to_srgb_blue;
    // The texels of the source per pixel of the output.
    float2 source_scale;
    // The part of the source drawn, in texels, from its first corner.
    uint2 source_size;
    // The indices of the texture and of the sampler of a stretched read.
    uint source;
    uint sampler;
    uint flags;
    // The light of a white sheet: 1 in the standard range, in cd/m² for the perceptual quantiser.
    float paper_white;
};
#define T3DD_PUSH_BLOCK FinalPassPush
#include "t3dd_binding.slang"

// The largest half float: what an infinite light becomes.
static const float LARGEST_HALF = 65504.0;

// The neutral curve of Khronos (PBR Neutral): the reflection of a common matter at normal incidence,
// taken off; where the highlights start to soften, 0.8 less that reflection; how fast they turn white.
static const float REFLECTION = 0.04;
static const float SOFTENS_FROM = 0.76;
static const float TO_WHITE = 0.15;

// Linear Rec. 709 to linear Rec. 2020, both of white D65 (ITU-R BT.2087), by lines.
static const float3 WIDE_RED = float3(0.627403896, 0.329283038, 0.043313066);
static const float3 WIDE_GREEN = float3(0.069097289, 0.919540395, 0.011362316);
static const float3 WIDE_BLUE = float3(0.016391439, 0.088013308, 0.895595253);

#ifdef T3DD_TARGET_METAL
uint2 metal_size_of(StructuredBuffer<uint64_t> resources, uint texture)
{
    __target_switch
    {
    case metal:
        __intrinsic_asm "uint2(reinterpret_cast<const device texture2d<float>*>($0)[$1].get_width(), reinterpret_cast<const device texture2d<float>*>($0)[$1].get_height())";
    }
}
#endif

// The size of the whole texture `texture`, in texels: larger than the part drawn, maybe.
uint2 size_of(uint texture)
{
#ifdef T3DD_TARGET_METAL
    return metal_size_of(t3dd_resources, texture);
#else
    uint2 size;
    t3dd_textures[NonUniformResourceIndex(texture)].GetDimensions(size.x, size.y);
    return size;
#endif
}

// The colour of the source under the centre `at` of a pixel of the output. A stretched read keeps half a
// texel inside the part drawn: the filter never mixes a texel its producer did not draw.
float3 source_at(float2 at)
{
    if ((push.flags & FLAG_EXACT_READ) != 0)
        return read_texel(push.source, uint2(at)).rgb;
    float2 texel = clamp(at * push.source_scale, float2(0.5), float2(push.source_size) - 0.5);
    return sample_texture(push.source, push.sampler, texel / float2(size_of(push.source))).rgb;
}

// A part of a colour with no value that is not finite. Read by its bits: a compiler told that every
// number is finite removes a comparison, never this.
float cleaned(float part)
{
    uint size = asuint(part) & 0x7fffffffu;
    if (size > 0x7f800000u)
        return 0.0;
    if (size == 0x7f800000u)
        return asuint(part) >> 31 != 0 ? -LARGEST_HALF : LARGEST_HALF;
    return clamp(part, -LARGEST_HALF, LARGEST_HALF);
}

// The neutral curve, on a colour in linear Rec. 709 with no negative part: a painted colour stays as it
// is, a highlight softens toward white under 1.
float3 neutral_curve(float3 color)
{
    float least = min(color.r, min(color.g, color.b));
    float taken = least < 2.0 * REFLECTION
        ? least - least * least / (4.0 * REFLECTION)
        : REFLECTION;
    color -= taken;
    float peak = max(color.r, max(color.g, color.b));
    if (peak < SOFTENS_FROM)
        return color;
    float room = 1.0 - SOFTENS_FROM;
    float softened = 1.0 - room * room / (peak + room - SOFTENS_FROM);
    float to_white = 1.0 - 1.0 / (TO_WHITE * (peak - softened) + 1.0);
    return lerp(color * (softened / peak), float3(softened), to_white);
}

// The signal of sRGB of a light from 0 (IEC 61966-2-1).
float3 srgb_signal(float3 light)
{
    float3 low = light * 12.92;
    float3 high = 1.055 * pow(max(light, float3(0.0031308)), float3(1.0 / 2.4)) - 0.055;
    return select(light <= float3(0.0031308), low, high);
}

// The signal of the perceptual quantiser of a light over its peak of 10 000 cd/m² (SMPTE ST 2084).
float3 pq_signal(float3 light)
{
    const float m1 = 2610.0 / 16384.0;
    const float m2 = 2523.0 / 4096.0 * 128.0;
    const float c1 = 3424.0 / 4096.0;
    const float c2 = 2413.0 / 4096.0 * 32.0;
    const float c3 = 2392.0 / 4096.0 * 32.0;
    float3 powered = pow(saturate(light), float3(m1));
    return pow((c1 + c2 * powered) / (1.0 + c3 * powered), float3(m2));
}

// The signal of hybrid log-gamma of the light of a scene, from 0 to 1 (ITU-R BT.2100).
float3 hlg_signal(float3 light)
{
    float3 low = sqrt(3.0 * light);
    float3 high = 0.17883277 * log(max(12.0 * light - 0.28466892, float3(1.0e-6))) + 0.55991073;
    return select(light <= float3(1.0 / 12.0), low, high);
}

// `color`, linear Rec. 709, on the primaries of Rec. 2020.
float3 wide(float3 color)
{
    return max(
        float3(dot(WIDE_RED, color), dot(WIDE_GREEN, color), dot(WIDE_BLUE, color)),
        float3(0.0));
}

// `signal` moved by half a step of `steps` at most, by a pattern of the pixel alone: interleaved
// gradient noise (Jimenez, « Next Generation Post Processing in Call of Duty: Advanced Warfare »,
// 2014). Exact black and exact white stay.
float3 dithered(float3 signal, float2 at, float steps)
{
    if ((push.flags & FLAG_DITHER) == 0)
        return signal;
    float2 pixel = floor(at);
    float pattern = frac(52.9829189 * frac(dot(pixel, float2(0.06711056, 0.00583715))));
    float3 moved = signal + (pattern - 0.5) / steps;
    return select(signal > float3(0.0) && signal < float3(1.0), moved, signal);
}

[shader("vertex")]
float4 final_vertex(uint vertex : SV_VertexID) : SV_Position
{
    // Three corners past the output, so that the whole of it is inside the triangle.
    const float2 corners[3] = { float2(-1.0, -1.0), float2(3.0, -1.0), float2(-1.0, 3.0) };
    return float4(corners[vertex % 3], 0.5, 1.0);
}

[shader("fragment")]
float4 final_fragment(float4 position : SV_Position) : SV_Target
{
    float3 read = source_at(position.xy);
    float3 source = float3(cleaned(read.r), cleaned(read.g), cleaned(read.b));
    float3 color = max(
        float3(
            dot(push.to_srgb_red.xyz, source),
            dot(push.to_srgb_green.xyz, source),
            dot(push.to_srgb_blue.xyz, source)),
        float3(0.0));
    bool neutral = (push.flags & FLAG_NEUTRAL_CURVE) != 0;
    float3 light = (neutral ? neutral_curve(color) : min(color, float3(1.0))) * push.paper_white;
#if T3DD_AXIS_PROFILE == PROFILE_SDR
    float3 signal = dithered(srgb_signal(light), position.xy, 255.0);
#elif T3DD_AXIS_PROFILE == PROFILE_EXTENDED_LINEAR
    float3 signal = light;
#elif T3DD_AXIS_PROFILE == PROFILE_HDR10_PQ
    float3 signal = dithered(pq_signal(wide(light) / 10000.0), position.xy, 1023.0);
#elif T3DD_AXIS_PROFILE == PROFILE_HLG
    float3 signal = dithered(hlg_signal(wide(light)), position.xy, 1023.0);
#else
#error "T3DD_AXIS_PROFILE is not the rank of a profile"
#endif
    return float4(signal, 1.0);
}
