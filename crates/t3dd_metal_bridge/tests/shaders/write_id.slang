// A triangle that covers its whole target, of one channel of 32-bit unsigned integers, and writes
// there the word its push data gives: the test shader of an integer target (G-R3.9 of
// `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/016-gpu-api-publique.md`). The word is never turned into a float:
// every bit of it reaches the target.

struct Push
{
    uint4 id;
};

[[vk::binding(2, 0)]]
ConstantBuffer<Push> push : register(b2);

struct Corner
{
    float4 position : SV_Position;
};

[shader("vertex")]
Corner write_id_vertex(uint vertex : SV_VertexID)
{
    // Three corners past the target, so that the whole of it is inside the triangle.
    const float2 corners[3] = { float2(-1.0, -1.0), float2(3.0, -1.0), float2(-1.0, 3.0) };
    Corner corner;
    corner.position = float4(corners[vertex % 3], 0.0, 1.0);
    return corner;
}

[shader("fragment")]
uint write_id_fragment() : SV_Target
{
    return push.id.x;
}
