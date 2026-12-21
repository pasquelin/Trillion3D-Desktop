// A kernel that reads a texture and writes what it read into a buffer, both named by their cases
// in the table of resources: the test shader of a compute that reads what a render pass wrote
// (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 8 (d), `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 4, case (f);
// granted by the maintainer on 2026-12-18). The case of a view of a texture holds the identifier of
// the texture, that of a view of a buffer the address of the buffer on the GPU
// (`002-gpu-architecture.md` §3.7).
//
// `read_texels` reads, for each group it runs, the texel at the place of the group in the texture
// of the case `words.y`, level 0, and writes its first channel, scaled to 0..255 and rounded, at
// the index of the group in the buffer of the case `target`, the rows `words.x` groups wide.

struct Push
{
    uint4 words;
    uint target;
};

[[vk::binding(0, 0)]]
StructuredBuffer<uint64_t> resources : register(t0);

[[vk::binding(2, 0)]]
ConstantBuffer<Push> push : register(b2);

// The texel at `at` of the texture whose identifier the case `index` of `cases` holds. Under Metal,
// a case of the table is laid out as a texture of an argument buffer: its identifier, 64 bits.
float4 texel_of(StructuredBuffer<uint64_t> cases, uint index, uint2 at)
{
    __target_switch
    {
    case metal:
        __intrinsic_asm "(reinterpret_cast<const device texture2d<float>*>($0)[$1].read($2))";
    }
}

[shader("compute")]
[numthreads(1, 1, 1)]
void read_texels(uint3 group : SV_GroupID)
{
    float4 texel = texel_of(resources, push.words.y, group.xy);
    uint* target = (uint*)(resources[push.target]);
    target[group.y * push.words.x + group.x] = uint(texel.x * 255.0 + 0.5);
}
