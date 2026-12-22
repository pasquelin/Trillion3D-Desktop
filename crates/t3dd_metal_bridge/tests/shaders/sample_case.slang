// A kernel and a drawing that read a texture through a sampler, both named by their cases in the two
// tables: the test shaders of the samplers
// (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/003-gpu-table-des-chemins-dec-142-dec-14.md` §3.7).
// The case of a sampler holds its identifier, 64 bits, as an argument buffer lays it out.
//
// `sample_case` reads, for each group it runs, the texture of the case `words.y` through the sampler
// of the case `words.z`, at `start + step * group` along each axis, from 0 to 1 across the texture:
// `step` is the distance between two readings, so more than a texel is a minification. It writes the
// first channel, scaled to 0..255 and rounded, and the second above it, eight bits up, at the index
// `words.w` and the group in the buffer of the case `target`, the rows `words.x` groups wide.
//
// `stretch` covers its target, `words.zw` texels, with the texture of the case `words.x` read through
// the sampler of the case `words.y`.

struct Push
{
    uint4 words;
    uint target;
    float start;
    float step;
};

[[vk::binding(0, 0)]]
StructuredBuffer<uint64_t> resources : register(t0);

[[vk::binding(1, 0)]]
StructuredBuffer<uint64_t> samplers : register(t1);

[[vk::binding(2, 0)]]
ConstantBuffer<Push> push : register(b2);

// The texture of the case `texture` read at `at` through the sampler of the case `sampler`, the next
// reading `step` further along each axis.
float4 sampled(
    StructuredBuffer<uint64_t> textures, uint texture, StructuredBuffer<uint64_t> filters,
    uint sampler, float2 at, float2 across, float2 down)
{
    __target_switch
    {
    case metal:
        __intrinsic_asm "(reinterpret_cast<const device texture2d<float>*>($0)[$1].sample(reinterpret_cast<const device sampler*>($2)[$3], $4, gradient2d($5, $6)))";
    }
}

[shader("compute")]
[numthreads(1, 1, 1)]
void sample_case(uint3 group : SV_GroupID)
{
    float2 at = push.start + push.step * float2(group.xy);
    float4 texel = sampled(
        resources, push.words.y, samplers, push.words.z, at, float2(push.step, 0.0),
        float2(0.0, push.step));
    uint2 channels = uint2(texel.xy * 255.0 + 0.5);
    uint* target = (uint*)(resources[push.target]);
    target[push.words.w + group.y * push.words.x + group.x] = channels.x | (channels.y << 8);
}

struct Corner
{
    float4 position : SV_Position;
};

[shader("vertex")]
Corner stretch_vertex(uint vertex : SV_VertexID)
{
    // Three corners past the target, so that the whole of it is inside the triangle.
    const float2 corners[3] = { float2(-1.0, -1.0), float2(3.0, -1.0), float2(-1.0, 3.0) };
    Corner corner;
    corner.position = float4(corners[vertex % 3], 0.5, 1.0);
    return corner;
}

[shader("fragment")]
float4 stretch_fragment(float4 position : SV_Position) : SV_Target
{
    float2 texel = 1.0 / float2(push.words.zw);
    return sampled(
        resources, push.words.x, samplers, push.words.y, position.xy * texel, float2(texel.x, 0.0),
        float2(0.0, texel.y));
}
