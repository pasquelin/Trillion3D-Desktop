// The plain light: a sun and a hemisphere of sky and ground on a diffuse surface of the colour of
// the instance (docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/
// 005-groupes-de-tramage-et-dessins-indirects.md §3.16). Linear, neither shadow nor reflection. An
// empty pixel shows the hemisphere in the direction of its ray.

struct ShadePush
{
    uint light;
    uint light_at;
    uint2 extent;
    uint scene;
    uint views;
    uint instances;
    uint list;
    uint view;
    uint first_instance;
    uint first_meshlet;
    uint visibility;
    uint depth;
    uint color;
    uint reserved0;
    uint reserved1;
};

#define T3DD_PUSH_BLOCK ShadePush
#include "words.slang"
#include "placement.slang"
#include "view.slang"
#include "mesh.slang"
#include "surface.slang"
#include "texels.slang"

// Fixed (format): the side of a group, in pixels.
static const uint GROUP_SIDE = 8;
// Fixed (math): one over pi, what a diffuse surface sends back of the light it receives.
static const float DIFFUSE = 0.318309886;
// Fixed (format): the words of PlainLight.
static const uint LIGHT_DIRECTION = 0;
static const uint LIGHT_EXPOSURE = 3;
static const uint LIGHT_SUN = 4;
static const uint LIGHT_SKY = 8;
static const uint LIGHT_GROUND = 12;
// Fixed (format): the word of the tint in the record of an instance, three values of 10 bits.
static const uint RECORD_TINT = 5;
static const uint TINT_BITS = 10;
static const uint TINT_MASK = (1 << TINT_BITS) - 1;

float3 tint_of(Scene scene, uint slot)
{
    uint packed = scene.block(slot)[scene.record_word(slot) + RECORD_TINT];
    uint3 parts = uint3(packed, packed >> TINT_BITS, packed >> (2 * TINT_BITS)) & TINT_MASK;
    return float3(parts) / float(TINT_MASK);
}

// The light of the hemisphere on a surface that faces `up_part` upwards, from -1 to 1.
float3 hemisphere(Words light, float up_part)
{
    return lerp(float3_at(light, LIGHT_GROUND), float3_at(light, LIGHT_SKY), up_part * 0.5 + 0.5);
}

// The direction of the ray through the centre of `pixel`, in the axes of the world.
float3 ray_of(Words view, uint2 pixel)
{
    float2 ndc = (float2(pixel) + 0.5) / float2(push.extent) * float2(2, -2) + float2(-1, 1);
    float3 back = float3_at(view, VIEW_ROWS + 8);
    // An orthographic view has one direction for all.
    if (asfloat(view[VIEW_FAR]) > 0)
    {
        return -back;
    }
    float3 right = float3_at(view, VIEW_ROWS) * (ndc.x / asfloat(view[VIEW_CLIP]));
    float3 up = float3_at(view, VIEW_ROWS + 4) * (ndc.y / asfloat(view[VIEW_CLIP + 5]));
    return normalize(right + up - back);
}

[shader("compute")]
[numthreads(GROUP_SIDE, GROUP_SIDE, 1)]
void shade_plain(uint3 thread : SV_DispatchThreadID)
{
    uint2 pixel = thread.xy;
    if (any(pixel >= push.extent))
    {
        return;
    }
    Words light = span_at(push.light, push.light_at);
    Words view = view_at(push.views, push.view);
    float3 color;
    if (read_depth_texel(push.depth, pixel) == 0)
    {
        color = hemisphere(light, ray_of(view, pixel).y);
    }
    else
    {
        Scene scene = scene_at(push.scene);
        uint payload = read_uint_texel(push.visibility, pixel);
        Surface surface = surface_of(
            payload,
            scene,
            instances_at(push.instances, push.first_instance),
            meshlets_at(push.list, push.first_meshlet));
        float facing = saturate(dot(surface.normal, float3_at(light, LIGHT_DIRECTION)));
        color = tint_of(scene, surface.slot)
            * (float3_at(light, LIGHT_SUN) * facing + hemisphere(light, surface.normal.y));
    }
    float exposure = asfloat(light[LIGHT_EXPOSURE]);
    write_texel(push.color, pixel, float4(color * DIFFUSE * exposure, 1));
}
