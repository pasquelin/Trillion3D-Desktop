// Probe `fetch` of the bench prep-shaders-metal: a fragment that reads the color already in its
// target, from the memory of the tile (an input of the subpass, `[[color(0)]]` under Metal),
// without a texture. Whether each chain keeps the read in the tile.

[[vk::input_attachment_index(0)]]
SubpassInput<float4> previous;

[shader("fragment")]
float4 fetch_main(float4 position : SV_Position) : SV_Target0
{
    return previous.SubpassLoad() * 0.5;
}
