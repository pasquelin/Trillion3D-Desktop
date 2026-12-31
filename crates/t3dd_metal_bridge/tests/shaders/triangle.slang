// A triangle that covers its whole target, of the color its push data gives: the test shader of the
// drawing of the boundary of Metal
// (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/042-gpu-suite-metal-pont-l1-frontiere-metal.md`
// §14, lot `metal-pont-dessin`). The three buffers of the form of the shaders of the engine (§3.7):
// the identifiers of the resources at binding 0, the samplers at binding 1, the block of push data
// at binding 2.

struct Push
{
    float4 color;
};

[[vk::binding(2, 0)]]
ConstantBuffer<Push> push : register(b2);

struct Corner
{
    float4 position : SV_Position;
};

[shader("vertex")]
Corner triangle_vertex(uint vertex : SV_VertexID)
{
    // Three corners past the target, so that the whole of it is inside the triangle.
    const float2 corners[3] = { float2(-1.0, -1.0), float2(3.0, -1.0), float2(-1.0, 3.0) };
    Corner corner;
    corner.position = float4(corners[vertex % 3], 0.5, 1.0);
    return corner;
}

[shader("fragment")]
float4 triangle_fragment() : SV_Target
{
    return push.color;
}
