// The depth of a view copied to a buffer, a word per pixel, by rows: a card may read back a buffer
// where it reads back no texture of depth. Compiled for the sealed tests of
// `src/module/sealed_tests/` alone.
#define T3DD_TARGET_METAL

struct DepthCopyPush
{
    uint depth;
    uint copy;
    uint2 extent;
};

#define T3DD_PUSH_BLOCK DepthCopyPush
#include "../../shaders/words.slang"

[shader("compute")]
[numthreads(8, 8, 1)]
void copy_depth(uint3 thread : SV_DispatchThreadID)
{
    uint2 pixel = thread.xy;
    if (any(pixel >= push.extent))
    {
        return;
    }
    Words words = buffer_of(push.copy);
    words[pixel.y * push.extent.x + pixel.x] = asuint(read_depth_texel(push.depth, pixel));
}
