// Probe `material` of the bench prep-shaders-metal: a vertex and a fragment of the size of a
// simple material: positions read by the shader, a texture and its sampler, lights read from a
// buffer in a loop, a light model with a specular lobe. The time of a compilation of the size
// the engine compiles most.

struct Light
{
    float4 position_radius;
    float4 color_intensity;
};

struct View
{
    float4x4 clip_from_world;
    float4 eye;
    uint light_count;
    uint first_vertex;
    float roughness;
    float metalness;
};

[[vk::push_constant]]
ConstantBuffer<View> view;

StructuredBuffer<float4> positions;
StructuredBuffer<float4> normals;
StructuredBuffer<Light> lights;
Texture2D<float4> albedo;
SamplerState linear_sampler;

struct Varyings
{
    float4 clip : SV_Position;
    float3 world : WORLD;
    float3 normal : NORMAL;
    float2 uv : TEXCOORD0;
};

[shader("vertex")]
Varyings material_vertex(uint vertex : SV_VertexID)
{
    float4 position = positions[view.first_vertex + vertex];
    Varyings out;
    out.clip = mul(view.clip_from_world, float4(position.xyz, 1.0));
    out.world = position.xyz;
    out.normal = normals[view.first_vertex + vertex].xyz;
    out.uv = position.xy * 0.5 + 0.5;
    return out;
}

float distribution(float n_dot_h, float alpha)
{
    float a2 = alpha * alpha;
    float d = n_dot_h * n_dot_h * (a2 - 1.0) + 1.0;
    return a2 / (3.14159265 * d * d);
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

[shader("fragment")]
float4 material_fragment(Varyings in) : SV_Target0
{
    float3 base = albedo.Sample(linear_sampler, in.uv).rgb;
    float3 n = normalize(in.normal);
    float3 v = normalize(view.eye.xyz - in.world);
    float alpha = view.roughness * view.roughness;
    float3 f0 = lerp(float3(0.04, 0.04, 0.04), base, view.metalness);
    float3 total = float3(0.0, 0.0, 0.0);
    for (uint index = 0; index < view.light_count; index++)
    {
        Light light = lights[index];
        float3 to_light = light.position_radius.xyz - in.world;
        float distance = length(to_light);
        float3 l = to_light / max(distance, 1e-4);
        float3 h = normalize(v + l);
        float n_dot_l = saturate(dot(n, l));
        float n_dot_v = saturate(dot(n, v)) + 1e-4;
        float n_dot_h = saturate(dot(n, h));
        float v_dot_h = saturate(dot(v, h));
        float falloff = saturate(1.0 - distance / light.position_radius.w);
        float3 specular = distribution(n_dot_h, alpha) * visibility(n_dot_v, n_dot_l, alpha)
            * fresnel(v_dot_h, f0);
        float3 diffuse = (1.0 - view.metalness) * base / 3.14159265;
        total += (diffuse + specular) * light.color_intensity.rgb * light.color_intensity.w
            * n_dot_l * falloff * falloff;
    }
    return float4(total, 1.0);
}
