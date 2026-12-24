// Probe `bindless` of the bench prep-shaders-metal: the way the engine reaches a buffer, by its
// address on the GPU read from the table of resources at binding 0, the block of push data at
// binding 2 naming the case.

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
[numthreads(64, 1, 1)]
void bindless_main(uint3 id : SV_DispatchThreadID)
{
    uint* target = (uint*)(resources[push.target]);
    target[id.x] = push.words.x * id.x + push.words.y;
}
