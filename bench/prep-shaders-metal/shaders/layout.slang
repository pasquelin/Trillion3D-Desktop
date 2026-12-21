// Probe `layout` of the bench prep-shaders-metal: the layout each chain gives a structure with
// vectors of three components. Read by index from a structured buffer, the scalar layout puts
// `b` at byte 12 and makes the element 28 bytes; the layout of std430 or of a constant buffer
// of 16-byte steps makes it 32. The block of push data takes the same structure.

struct Shared
{
    float3 a;
    float3 b;
    float c;
};

[[vk::push_constant]]
ConstantBuffer<Shared> pushed;

StructuredBuffer<Shared> source;
RWStructuredBuffer<Shared> target;

[shader("compute")]
[numthreads(64, 1, 1)]
void layout_main(uint3 id : SV_DispatchThreadID)
{
    Shared read = source[id.x];
    read.a += pushed.a;
    read.b += pushed.b;
    read.c += pushed.c;
    target[id.x] = read;
}
