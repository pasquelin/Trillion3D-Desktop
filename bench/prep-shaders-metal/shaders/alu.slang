// Probe `alu` of the bench prep-shaders-metal: a compute kernel whose work is arithmetic, its
// loop count a specialization constant. What each chain to Metal makes of the constant (a
// function constant of Metal, or a value folded in) and how many instructions it leaves.

[SpecializationConstant]
const int ROUNDS = 64;

struct Scale
{
    float4 factor;
};

[[vk::push_constant]]
ConstantBuffer<Scale> scale;

StructuredBuffer<float4> source;
RWStructuredBuffer<float4> target;

[shader("compute")]
[numthreads(64, 1, 1)]
void alu_main(uint3 id : SV_DispatchThreadID)
{
    float4 value = source[id.x] * scale.factor;
    for (int round = 0; round < ROUNDS; round++)
    {
        value = sin(value) * 1.01 + cos(value.yzwx) * 0.99;
    }
    target[id.x] = value;
}
