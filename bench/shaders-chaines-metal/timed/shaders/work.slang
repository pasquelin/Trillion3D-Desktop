// The block of pushed data every shader of the bench takes.
struct WorkPush
{
    uint elements;
    uint source;
    uint target;
    uint lights;
    uint light_count;
    uint rounds;
    uint2 filling;
};
#define T3DD_PUSH_BLOCK WorkPush
#include "t3dd_binding.slang"
