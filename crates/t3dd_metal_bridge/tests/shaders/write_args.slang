// Kernels that write a buffer named by its case in the table of resources
// (docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/003-gpu-table-des-chemins-dec-142-dec-14.md
// §3.7,
// `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/042-gpu-suite-metal-pont-l1-frontiere-metal.md`
// §14, lot `metal-pont-dessin`): the buffer of the identifiers of the resources at binding 0 holds,
// for a view of a buffer, the address of the buffer on the GPU; the block of push data at binding 2
// names the case and gives the words.
//
// `write_args` writes four words at the start of the buffer: the arguments of an indirect draw of
// one draw (the vertices, the instances, the first vertex, the first instance), or, its first three,
// those of an indirect dispatch (the groups along each axis). `mark_groups` writes, for each group
// it runs, the word 1 at the index of the group, the rows `words.x` groups wide.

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
void write_args()
{
    uint* target = (uint*)(resources[push.target]);
    target[0] = push.words.x;
    target[1] = push.words.y;
    target[2] = push.words.z;
    target[3] = push.words.w;
}

[shader("compute")]
[numthreads(1, 1, 1)]
void mark_groups(uint3 group : SV_GroupID)
{
    uint* target = (uint*)(resources[push.target]);
    target[group.y * push.words.x + group.x] = 1;
}
