// A kernel that reads a slice of the upload ring as a shader of the engine does (G-R3 of
// `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/016-gpu-api-publique.md`):
// by the case of the view of its region and its offset in that region, and copies it into a buffer
// named by its case. The case of a view of a buffer holds the address of the first byte it names
// (`002-gpu-architecture.md` §3.7).
//
// `read_span` copies, for each group it runs, the word at the index of the group: read `words.x`
// bytes and the index past the start of the region of the case `words.y`, written `words.z` words and
// the index past the start of the buffer of the case `target`.

struct Push
{
    uint4 words;
    uint target;
};

[[vk::binding(0, 0)]]
StructuredBuffer<uint64_t> resources : register(t0);

[[vk::binding(2, 0)]]
ConstantBuffer<Push> push : register(b2);

[shader("compute")]
[numthreads(1, 1, 1)]
void read_span(uint3 group : SV_GroupID)
{
    uint* region = (uint*)(resources[push.words.y]);
    uint* target = (uint*)(resources[push.target]);
    target[push.words.z + group.x] = region[push.words.x / 4 + group.x];
}
