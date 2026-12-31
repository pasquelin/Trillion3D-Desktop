// What the interface shows over a view: the rectangles its painter painted there, laid over the drawn
// view before it is copied into the window. One draw per rectangle, blended by the state of the recipe:
// the painted colours are multiplied by their opacity, and both images are encoded for the screen, so
// that an edge or a shadow comes out as the painter would have mixed it.

struct CoverPush
{
    // The left, top, right and bottom edges of the rectangle, in the coordinates of the target, from
    // -1 to 1, the top at 1.
    float4 edges;
    // The corner of the view in the window: what a pixel of the target adds to find its painted texel.
    uint2 corner;
    // The index of the painted texture, which has the pixels of the window.
    uint painted;
    uint filling;
};
#define T3DD_PUSH_BLOCK CoverPush
#include "t3dd_binding.slang"

[shader("vertex")]
float4 cover_vertex(uint vertex : SV_VertexID) : SV_Position
{
    // Two triangles, by the ranks of their edges.
    const uint2 corners[6] = {
        uint2(0, 1), uint2(2, 1), uint2(0, 3),
        uint2(0, 3), uint2(2, 1), uint2(2, 3),
    };
    uint2 corner = corners[vertex % 6];
    float4 edges = push.edges;
    return float4(edges[corner.x], edges[corner.y], 0.5, 1.0);
}

[shader("fragment")]
float4 cover_fragment(float4 position : SV_Position) : SV_Target
{
    return read_texel(push.painted, uint2(position.xy) + push.corner);
}
