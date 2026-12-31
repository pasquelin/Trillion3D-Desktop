// Two triangles that each cover the whole target, the near one drawn first: red at a depth of
// 0.25, then green at a depth of 0.75. With the test of depth "nearer passes", the red one stays;
// without it, the green one, drawn last, wins
// (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/042-gpu-suite-metal-pont-l1-frontiere-metal.md`
// §14, lot `metal-pont-dessin`).

struct Corner
{
    float4 position : SV_Position;
    float4 color : COLOR;
};

[shader("vertex")]
Corner depth_pair_vertex(uint vertex : SV_VertexID)
{
    const float2 corners[3] = { float2(-1.0, -1.0), float2(3.0, -1.0), float2(-1.0, 3.0) };
    const bool near = vertex < 3;
    Corner corner;
    corner.position = float4(corners[vertex % 3], near ? 0.25 : 0.75, 1.0);
    corner.color = near ? float4(1.0, 0.0, 0.0, 1.0) : float4(0.0, 1.0, 0.0, 1.0);
    return corner;
}

[shader("fragment")]
float4 depth_pair_fragment(Corner corner) : SV_Target
{
    return corner.color;
}
