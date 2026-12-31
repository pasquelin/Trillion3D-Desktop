// The cameras of the views eliminated together, one group per view, read where their owner wrote
// them last, turned into what every other pass reads: no other pass reads a camera
// (docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/004-vues-et-niveaux-de-detail.md
// §3.8). It also empties the counts of each view and the heads of its groups, where it writes the part
// the view has in the list of the visible meshlets. A camera that sees no
// width is that of a view with nothing new to draw: the elimination passes it (§3.17).
//
// The depth is reversed: one at the near plane, zero at the far one, at infinity in perspective.

struct ViewSetupPush
{
    uint cameras;
    uint cameras_at;
    uint views;
    uint counts;
    uint heads;
    uint reserved0;
    uint reserved1;
    uint reserved2;
};

#define T3DD_PUSH_BLOCK ViewSetupPush
#include "words.slang"
#include "view.slang"

// Fixed (format): the words of CameraBlock.
static const uint CAMERA_POSITION_HIGH = 0;
static const uint CAMERA_POSITION_LOW = 3;
static const uint CAMERA_ROTATION = 6;
static const uint CAMERA_HALF_WIDTH = 10;
static const uint CAMERA_HALF_HEIGHT = 11;
static const uint CAMERA_NEAR = 12;
static const uint CAMERA_DEPTH = 13;
static const uint CAMERA_LAYERS = 14;
static const uint CAMERA_EXTENT = 15;
static const uint CAMERA_WORDS = 16;
// Fixed (format): what follows the camera of a view: its room in the list of the visible meshlets, its
// first place there; then the words of the whole.
static const uint INPUT_ROOM = 16;
static const uint INPUT_FIRST = 17;
static const uint INPUT_WORDS = 18;
// Fixed (format): the bits of a side of the image.
static const uint SIDE_BITS = 16;
static const uint SIDE_MASK = (1 << SIDE_BITS) - 1;

[shader("compute")]
[numthreads(1, 1, 1)]
void view_setup(uint3 group : SV_GroupID)
{
    Words camera = span_at(push.cameras, push.cameras_at).from(group.x * INPUT_WORDS);
    Words view = view_at(push.views, group.x);
    float4 rotation = float4_at(camera, CAMERA_ROTATION);
    float half_width = asfloat(camera[CAMERA_HALF_WIDTH]);
    float half_height = asfloat(camera[CAMERA_HALF_HEIGHT]);
    float near = asfloat(camera[CAMERA_NEAR]);
    float depth = asfloat(camera[CAMERA_DEPTH]);
    bool flat = depth > 0;
    uint rests = half_width > 0 ? 0 : 1;

    // The camera looks along -z of its own axes: the rows that bring a direction of the world
    // there are its own axes in the world.
    float3 right = turned(rotation, float3(1, 0, 0));
    float3 up = turned(rotation, float3(0, 1, 0));
    float3 back = turned(rotation, float3(0, 0, 1));

    write_float4(view, VIEW_CLIP, float4(1 / half_width, 0, 0, 0));
    write_float4(view, VIEW_CLIP + 4, float4(0, 1 / half_height, 0, 0));
    write_float4(view, VIEW_CLIP + 8, flat ? float4(0, 0, 1 / depth, 1 + near / depth) : float4(0, 0, 0, near));
    write_float4(view, VIEW_CLIP + 12, flat ? float4(0, 0, 0, 1) : float4(0, 0, -1, 0));
    write_float4(view, VIEW_ROWS, float4(right, 0));
    write_float4(view, VIEW_ROWS + 4, float4(up, 0));
    write_float4(view, VIEW_ROWS + 8, float4(back, 0));

    float4 left_side = flat ? float4(right, half_width) : float4(normalize(right - half_width * back), 0);
    float4 right_side = flat ? float4(-right, half_width) : float4(normalize(-right - half_width * back), 0);
    float4 bottom_side = flat ? float4(up, half_height) : float4(normalize(up - half_height * back), 0);
    float4 top_side = flat ? float4(-up, half_height) : float4(normalize(-up - half_height * back), 0);
    write_float4(view, VIEW_PLANES, left_side);
    write_float4(view, VIEW_PLANES + 4, right_side);
    write_float4(view, VIEW_PLANES + 8, bottom_side);
    write_float4(view, VIEW_PLANES + 12, top_side);

    write_float3(view, VIEW_POSITION_HIGH, float3_at(camera, CAMERA_POSITION_HIGH));
    view[VIEW_LAYERS] = camera[CAMERA_LAYERS];
    write_float3(view, VIEW_POSITION_LOW, float3_at(camera, CAMERA_POSITION_LOW));
    view[VIEW_NEAR] = asuint(near);
    write_float3(view, VIEW_FORWARD, -back);
    view[VIEW_FAR] = asuint(flat ? near + depth : 0);

    uint extent = camera[CAMERA_EXTENT];
    view[VIEW_EXTENT] = asuint(float(extent & SIDE_MASK));
    view[VIEW_EXTENT + 1] = asuint(float(extent >> SIDE_BITS));
    view[VIEW_RESTS] = rests;

    Words counts = counts_at(push.counts, group.x);
    for (uint word = 0; word < COUNT_WORDS; word++)
    {
        counts[word] = 0;
    }
    counts[COUNT_RESTS] = rests;
    Words groups = group_at(push.heads, group.x, 0);
    for (uint word = 0; word < GROUPS * GROUP_WORDS; word++)
    {
        groups[word] = 0;
    }
    groups[GROUP_PART] = camera[INPUT_ROOM];
    groups[GROUP_WORDS + GROUP_PART] = camera[INPUT_FIRST];
    if (group.x == 0)
    {
        for (uint word = 0; word < HEAD_WORDS; word++)
        {
            buffer_of(push.heads)[word] = 0;
        }
    }
}
