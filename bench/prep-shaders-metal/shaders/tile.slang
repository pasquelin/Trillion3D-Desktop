// Probe `tile` of the bench prep-shaders-metal: a function of tile, the kernel of a pipeline of
// tile that reads and writes the pixels of its tile in the memory of the tile (an argument
// `imageblock` under Metal), written as closely as Slang allows. Slang 2026.24 has no stage of
// tile and no type of imageblock, and refuses the read of the tile outside a fragment: this
// kernel keeps the pixels of its tile (8 by 8) in the memory of its group. Whether each chain
// writes a function of tile is read in the AIR: an argument marked `air.imageblock`.

RWTexture2D<float4> target;
groupshared float4 pixels[64];

[shader("compute")]
[numthreads(8, 8, 1)]
void tile_main(uint3 id : SV_DispatchThreadID, uint index : SV_GroupIndex)
{
    pixels[index] = target[id.xy];
    GroupMemoryBarrierWithGroupSync();
    target[id.xy] = (pixels[index] + pixels[63 - index]) * 0.5;
}
