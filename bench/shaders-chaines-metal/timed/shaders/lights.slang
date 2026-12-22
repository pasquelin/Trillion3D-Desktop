// The light of a simple material: lights read in a loop, a diffuse part and a specular lobe.
#include "work.slang"

struct Light
{
    float4 position_radius;
    float4 color_intensity;
};

static const float PI = 3.14159265;

float distribution(float n_dot_h, float alpha)
{
    float a2 = alpha * alpha;
    float d = n_dot_h * n_dot_h * (a2 - 1.0) + 1.0;
    return a2 / (PI * d * d);
}

float visibility(float n_dot_v, float n_dot_l, float alpha)
{
    float k = alpha * 0.5;
    return 0.25 / ((n_dot_v * (1.0 - k) + k) * (n_dot_l * (1.0 - k) + k));
}

float3 fresnel(float v_dot_h, float3 f0)
{
    return f0 + (1.0 - f0) * pow(1.0 - v_dot_h, 5.0);
}

[shader("compute")]
[numthreads(64, 1, 1)]
void lights(uint3 at : SV_DispatchThreadID)
{
    float4 drawn = read_element<float4>(push.source, at.x);
    float3 world = drawn.xyz;
    float3 base = drawn.wzy;
    float3 n = normalize(drawn.yzx * 2.0 - 0.999);
    float3 v = normalize(float3(0.5, 0.5, 3.0) - world);
    float alpha = 0.1 + drawn.w * 0.8;
    float3 f0 = lerp(float3(0.04), base, drawn.x);
    float n_dot_v = saturate(dot(n, v)) + 1e-4;
    float3 total = float3(0.0);
    for (uint index = 0; index < push.light_count; index++)
    {
        Light light = read_element<Light>(push.lights, index);
        float3 to_light = light.position_radius.xyz * 2.0 - world;
        float distance = length(to_light);
        float3 l = to_light / max(distance, 1e-4);
        float3 h = normalize(v + l);
        float n_dot_l = saturate(dot(n, l));
        float falloff = saturate(1.0 - distance / (light.position_radius.w + 1.0));
        float3 specular = distribution(saturate(dot(n, h)), alpha)
            * visibility(n_dot_v, n_dot_l, alpha) * fresnel(saturate(dot(v, h)), f0);
        float3 diffuse = (1.0 - drawn.x) * base / PI;
        total += (diffuse + specular) * light.color_intensity.rgb * light.color_intensity.w
            * n_dot_l * falloff * falloff;
    }
    write_element<float4>(push.target, at.x, float4(total, 1.0));
}
