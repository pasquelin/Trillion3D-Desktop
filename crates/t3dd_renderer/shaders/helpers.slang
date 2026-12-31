// The aids a view draws over its image, outside the scene: lines, boxes, spheres of lines, arrows,
// handles (docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/
// 005-groupes-de-tramage-et-dessins-indirects.md §3.18). One draw per batch, an instance per aid, six
// vertices per segment. A view has one sample per pixel: each segment is a band of the screen whose
// fragments find the share of the pixel they cover, so that a line is smooth and keeps its width.
// The depth is read, never written: a batch laid on top is not compared with it.

struct HelperPush
{
    uint items;
    uint views;
    uint depth;
    uint view;
    // The word its batch begins at: its origin, then what it draws.
    uint first;
    uint kind;
    // Not zero: drawn through the objects.
    uint on_top;
    // The segments of a circle (`render.helpers.circle_segments`).
    uint circle_segments;
    // The pixels of the view, from the first corner of its target, then those of its target.
    uint2 extent;
    uint2 capacity;
    // The share of an arrow its shaft takes, and how many times wider than it the head begins.
    float arrow_shaft;
    float arrow_head;
    // How many pixels the edge of a segment is spread over, never zero.
    float softness;
    // How much nearer than it is an aid is taken to be, in shares of its distance: one laid on a face
    // of an object is seen whole.
    float depth_slack;
};

// What a batch is placed from: a position of the world in two parts.
struct HelperOrigin
{
    float3 high;
    float3 low;
    uint reserved0;
    uint reserved1;
};

// One aid, its two points relative to the origin of its batch.
struct HelperRecord
{
    float3 from;
    float3 to;
    // Red, green, blue and opacity, a byte each from the low bits, as an interface writes them.
    uint color;
    // Two reals of 16 bits: the width at each end, in pixels, in metres for a handle.
    uint widths;
};

#define T3DD_PUSH_BLOCK HelperPush
#include "words.slang"
#include "view.slang"

// Fixed (format): the words of HelperOrigin and of HelperRecord.
static const uint ORIGIN_HIGH = 0;
static const uint ORIGIN_LOW = 3;
static const uint ORIGIN_WORDS = 8;
static const uint HELPER_FROM = 0;
static const uint HELPER_TO = 3;
static const uint HELPER_COLOR = 6;
static const uint HELPER_WIDTHS = 7;
static const uint HELPER_WORDS = 8;
// Fixed (format): the kinds of aids.
static const uint KIND_LINES = 0;
static const uint KIND_BOXES = 1;
static const uint KIND_SPHERES = 2;
static const uint KIND_ARROWS = 3;
static const uint KIND_HANDLES = 4;
// Fixed (math): the vertices of a segment, two triangles.
static const uint SEGMENT_VERTICES = 6;
// Fixed (math): a whole turn.
static const float TURN = 6.283185307;
// Fixed (math): the least one without perspective: four steps of a real of 32 bits under one.
static const float FLAT_SLACK_LEAST = 0.00000024;

// Where the origin of the batch at `batch` is from the camera of `view`, in the axes of the world.
// The two parts are subtracted apart: compiled as it is written (`math = "precise"`).
float3 origin_from_camera(Words batch, Words view)
{
    float3 high = float3_at(batch, ORIGIN_HIGH) - float3_at(view, VIEW_POSITION_HIGH);
    float3 low = float3_at(batch, ORIGIN_LOW) - float3_at(view, VIEW_POSITION_LOW);
    return high + low;
}

// The point `relative` to the camera, in the axes of the view.
float3 in_view(Words view, float3 relative)
{
    return float3(
        dot(float3_at(view, VIEW_ROWS), relative),
        dot(float3_at(view, VIEW_ROWS + 4), relative),
        dot(float3_at(view, VIEW_ROWS + 8), relative));
}

// The point `seen` of the view, projected.
float4 projected(Words view, float3 seen)
{
    float4 point = float4(seen, 1);
    return float4(
        dot(float4_at(view, VIEW_CLIP), point),
        dot(float4_at(view, VIEW_CLIP + 4), point),
        dot(float4_at(view, VIEW_CLIP + 8), point),
        dot(float4_at(view, VIEW_CLIP + 12), point));
}

// The pixel of a point projected, from the first corner of the view, a real number.
float2 pixel_of(float4 clip)
{
    return (clip.xy / clip.w * float2(0.5, -0.5) + 0.5) * float2(push.extent);
}

// The position a vertex has at `pixel` of the view: the view takes the first corner of its target.
float4 position_at(float2 pixel)
{
    return float4(pixel / float2(push.capacity) * float2(2, -2) + float2(-1, 1), 0.5, 1);
}

// Whether something is drawn before the depth `depth` at `pixel`: the depth is reversed. An aid laid
// on a face wins over it.
bool is_hidden(uint2 pixel, float depth)
{
    Words view = view_at(push.views, push.view);
    float far = asfloat(view[VIEW_FAR]);
    float slack = depth * push.depth_slack;
    if (far > 0)
    {
        // Without perspective the depth is even along the view, and a pixel as large everywhere: the
        // slack is the side of one.
        float per_metre = asfloat(view[VIEW_CLIP + 5]) * 0.5 * float(push.extent.y);
        slack = max(1 / (per_metre * far), FLAT_SLACK_LEAST);
    }
    return push.on_top == 0 && read_depth_texel(push.depth, pixel) > depth + slack;
}

// The linear value of a channel an interface writes, from 0 to 1.
float3 linear_of(float3 shown)
{
    return select(shown <= 0.04045, shown / 12.92, pow((shown + 0.055) / 1.055, float3(2.4)));
}

// A segment of an aid, from its batch, and its width at each end.
struct Segment
{
    float3 from;
    float3 to;
    float2 widths;
};

// The point of rank `rank` of the circle `circle` of a sphere of radius `radius`.
float3 on_circle(uint circle, uint rank, float radius)
{
    float angle = TURN * float(rank % push.circle_segments) / float(push.circle_segments);
    float2 at = float2(cos(angle), sin(angle)) * radius;
    return circle == 0 ? float3(0, at) : circle == 1 ? float3(at.x, 0, at.y) : float3(at, 0);
}

// The segment `rank` of the aid at `item`.
Segment segment_of(Words item, uint rank)
{
    uint packed = item[HELPER_WIDTHS];
    float3 from = float3_at(item, HELPER_FROM);
    float3 to = float3_at(item, HELPER_TO);
    Segment segment = { from, to, float2(positive_half(packed), positive_half(packed >> 16)) };
    if (push.kind != KIND_LINES && push.kind != KIND_HANDLES)
    {
        // These have one width, the first one.
        segment.widths.y = segment.widths.x;
    }
    if (push.kind == KIND_BOXES)
    {
        // Four edges along each axis, at the corners of the two others.
        uint axis = rank / 4;
        float2 side = float2(rank & 1, (rank >> 1) & 1);
        float3 start = axis == 0 ? float3(0, side) : axis == 1 ? float3(side.x, 0, side.y) : float3(side, 0);
        float3 along = float3(axis == 0, axis == 1, axis == 2);
        segment.from = lerp(from, to, start);
        segment.to = lerp(from, to, start + along);
    }
    else if (push.kind == KIND_SPHERES)
    {
        uint circle = rank / push.circle_segments;
        float radius = length(to - from);
        segment.from = from + on_circle(circle, rank, radius);
        segment.to = from + on_circle(circle, rank + 1, radius);
    }
    else if (push.kind == KIND_ARROWS)
    {
        float3 neck = lerp(from, to, push.arrow_shaft);
        if (rank == 0)
        {
            segment.to = neck;
        }
        else
        {
            segment.from = neck;
            segment.widths = float2(segment.widths.x * push.arrow_head, 0);
        }
    }
    return segment;
}

struct HelperVertex
{
    float4 position : SV_Position;
    // Linear, then its opacity.
    nointerpolation float4 ink : INK;
    // The length of the segment, then its width at each end, in pixels.
    nointerpolation float3 shape : SHAPE;
    // The depth of the segment at each end.
    nointerpolation float2 depths : DEPTHS;
    // Along the segment from its start, across it from its middle, in pixels: each goes evenly on the
    // screen, every vertex having the same weight.
    float2 place : PLACE;
};

[shader("vertex")]
HelperVertex helper_vertex(uint vertex : SV_VertexID, uint rank : SV_InstanceID)
{
    Words view = view_at(push.views, push.view);
    Words batch = buffer_of(push.items).from(push.first);
    Words item = batch.from(ORIGIN_WORDS + rank * HELPER_WORDS);
    Segment segment = segment_of(item, vertex / SEGMENT_VERTICES);
    float3 origin = origin_from_camera(batch, view);
    float3 from = in_view(view, origin + segment.from);
    float3 to = in_view(view, origin + segment.to);

    HelperVertex result;
    // Behind every plane: the triangle has no area.
    result.position = float4(0, 0, 0, 0);
    result.ink = float4(0, 0, 0, 0);
    result.shape = float3(0, 0, 0);
    result.depths = float2(0, 0);
    result.place = float2(0, 0);
    // What is before the near plane is cut there: past the eye, a point has no place on the screen.
    float near = asfloat(view[VIEW_NEAR]);
    float2 ahead = -float2(from.z, to.z);
    if (all(ahead < near))
    {
        return result;
    }
    float2 widths = segment.widths;
    if (ahead.x < near)
    {
        float cut = (near - ahead.x) / (ahead.y - ahead.x);
        from = lerp(from, to, cut);
        widths.x = lerp(widths.x, widths.y, cut);
    }
    else if (ahead.y < near)
    {
        float cut = (near - ahead.y) / (ahead.x - ahead.y);
        to = lerp(to, from, cut);
        widths.y = lerp(widths.y, widths.x, cut);
    }
    float4 start = projected(view, from);
    float4 end = projected(view, to);
    if (push.kind == KIND_HANDLES)
    {
        float per_metre = asfloat(view[VIEW_CLIP + 5]) * 0.5 * float(push.extent.y);
        widths *= per_metre / float2(start.w, end.w);
    }
    float2 first = pixel_of(start);
    float2 last = pixel_of(end);
    float span = length(last - first);
    float2 along = span > 0.001 ? (last - first) / span : float2(1, 0);
    float2 across = float2(-along.y, along.x);

    // The corners of two triangles: at the end for 1, 3 and 4, on the far side for 2, 4 and 5.
    uint corner = vertex % SEGMENT_VERTICES;
    bool at_end = corner == 1 || corner == 3 || corner == 4;
    bool far_side = corner == 2 || corner == 4 || corner == 5;
    // Past its edges and its ends, the room of its smooth edge, half a pixel more for the centres of
    // the pixels.
    float border = push.softness + 0.5;
    float reach = max(max(widths.x, widths.y), 1) * 0.5 + border;
    float2 place = float2(at_end ? span + border : -border, far_side ? reach : -reach);
    result.position = position_at(first + along * place.x + across * place.y);
    result.shape = float3(span, widths);
    result.depths = float2(start.z / start.w, end.z / end.w);
    result.place = place;
    uint packed = item[HELPER_COLOR];
    float4 shown = float4(uint4(packed, packed >> 8, packed >> 16, packed >> 24) & 0xFF) / 255;
    result.ink = float4(linear_of(shown.rgb), shown.a);
    return result;
}

[shader("fragment")]
float4 helper_fragment(HelperVertex input) : SV_Target0
{
    uint2 pixel = uint2(input.position.xy);
    float along = input.place.x;
    float span = input.shape.x;
    // Held within its ends: past them, a segment seen from its end would have the depth of a point
    // far from it.
    float share = saturate(along / max(span, 0.001));
    float depth = lerp(input.depths.x, input.depths.y, share);
    if (any(pixel >= push.extent) || is_hidden(pixel, depth))
    {
        discard;
    }
    float width = lerp(input.shape.y, input.shape.z, share);
    // Thinner than a pixel, a line is drawn a pixel wide and paled as much as it was widened.
    float cover = saturate((max(width, 1) * 0.5 - abs(input.place.y)) / push.softness + 0.5) * min(width, 1);
    cover *= saturate(along / push.softness + 1) * saturate((span - along) / push.softness + 1);
    float opacity = input.ink.a * cover;
    if (opacity <= 0)
    {
        discard;
    }
    return float4(input.ink.rgb * opacity, opacity);
}
