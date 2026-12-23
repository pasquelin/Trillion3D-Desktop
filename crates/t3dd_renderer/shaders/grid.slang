// The grid of the floor, found at each pixel: a level plane without an end, its lines smooth, of
// several sizes of cells that fade as they come together on the screen and towards the horizon, and
// the two axes of the floor (docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/
// 005-groupes-de-tramage-et-dessins-indirects.md §3.18, DEC-284). How much of the floor a pixel spans
// is reckoned from its ray, never from the pixels beside it: no line shimmers at the edge of an
// object nor far away. `src/helpers/grid.rs` holds the same reckoning for the processor.

// The measures of a grid: they follow no camera.
struct GridRecord
{
    // The finest cells, in metres; how many sizes of cells there are, and how many cells of a size
    // one of the next one spans.
    float step;
    uint sizes;
    float major;
    // The most opacity of a line and of an axis, then their width in pixels.
    float ink_share;
    float axis_share;
    float line_px;
    float axis_px;
    // How many pixels the edge of a line is spread over.
    float softness;
    // The space on the screen between two lines from which they show whole, then at which they are
    // gone, in pixels; the opacity under which a line lays nothing.
    float fade_whole;
    float fade_gone;
    float faintest;
    // The distances at which the floor fades towards the horizon, in heights of the eye above it, and
    // the least height counted, in metres.
    float haze_start;
    float haze_end;
    float haze_least;
    // Red, green and blue as an interface writes them, a byte each from the low bits.
    uint ink_line;
    uint ink_major;
    uint ink_axis_x;
    uint ink_axis_z;
    // Not zero: the lines that fade leave their average tint on the background.
    uint tinted;
    uint reserved0;
    uint reserved1;
    uint reserved2;
    uint reserved3;
    uint reserved4;
};

#include "helpers.slang"

// Fixed (format): the words of GridRecord.
static const uint GRID_STEP = 0;
static const uint GRID_SIZES = 1;
static const uint GRID_MAJOR = 2;
static const uint GRID_INK_SHARE = 3;
static const uint GRID_AXIS_SHARE = 4;
static const uint GRID_LINE_PX = 5;
static const uint GRID_AXIS_PX = 6;
static const uint GRID_SOFTNESS = 7;
static const uint GRID_FADE_WHOLE = 8;
static const uint GRID_FADE_GONE = 9;
static const uint GRID_FAINTEST = 10;
static const uint GRID_HAZE_START = 11;
static const uint GRID_HAZE_END = 12;
static const uint GRID_HAZE_LEAST = 13;
static const uint GRID_INK_LINE = 14;
static const uint GRID_INK_MAJOR = 15;
static const uint GRID_INK_AXIS_X = 16;
static const uint GRID_INK_AXIS_Z = 17;
static const uint GRID_TINTED = 18;
// Fixed (structure): the most sizes of cells.
static const uint GRID_SIZES_MOST = 8;
// Fixed (math): the least softness, so that the edge of a line is never divided by zero.
static const float SOFTNESS_LEAST = 0.015625;

// How many sizes of cells `grid` has.
uint sizes_of(Words grid)
{
    return clamp(grid[GRID_SIZES], uint(1), GRID_SIZES_MOST);
}

struct GridVertex
{
    float4 position : SV_Position;
    // Where the origin of the floor is from the camera, in the axes of the world.
    nointerpolation float3 origin : ORIGIN;
    // Where the crossing of the largest cells the nearest to the camera is from it, along x and z: the
    // lines are counted from there, or a floor far from its origin would lose its finest cells.
    nointerpolation float2 crossing : CROSSING;
};

[shader("vertex")]
GridVertex grid_vertex(uint vertex : SV_VertexID)
{
    // One triangle over the whole target.
    float2 corner = float2((vertex << 1) & 2, vertex & 2);
    GridVertex result;
    result.position = float4(corner * float2(2, -2) + float2(-1, 1), 0.5, 1);
    Words batch = buffer_of(push.items).from(push.first);
    Words view = view_at(push.views, push.view);
    result.origin = origin_from_camera(batch, view);
    Words grid = batch.from(ORIGIN_WORDS);
    float largest = asfloat(grid[GRID_STEP]);
    for (uint size = 1; size < sizes_of(grid); size++)
    {
        largest *= asfloat(grid[GRID_MAJOR]);
    }
    // The whole cells leave the high parts alone, before the low ones are added.
    float2 high = float3_at(batch, ORIGIN_HIGH).xz - float3_at(view, VIEW_POSITION_HIGH).xz;
    float2 low = float3_at(batch, ORIGIN_LOW).xz - float3_at(view, VIEW_POSITION_LOW).xz;
    result.crossing = high - round(high / largest) * largest + low;
    return result;
}

// From 0 to 1, without a corner at its two ends.
float faded(float share)
{
    float within = saturate(share);
    return within * within * (3 - 2 * within);
}

// What the box of a pixel spread by a box `softness` wide adds up to, up to `x` from its middle.
float kernel_below(float x, float softness)
{
    float kernel = (1 + softness) * 0.5;
    float level = abs(1 - softness) * 0.5;
    float within = clamp(x, -kernel, kernel);
    float first = within + kernel;
    float second = max(within + level, 0);
    float third = max(within - level, 0);
    return (first * first - second * second - third * third) * 0.5 / softness;
}

// The share of a pixel a line `width` pixels wide covers, `off` pixels from its middle.
float cover_of(float off, float width, float softness)
{
    return saturate(1 - kernel_below(-off - width * 0.5, softness) - kernel_below(off - width * 0.5, softness));
}

// The ink `packed`, as an interface writes it, from 0 to 1.
float3 shown_ink(uint packed)
{
    return float3(uint3(packed, packed >> 8, packed >> 16) & 0xFF) / 255;
}

// What a layer over others leaves: `under` holds inks times their opacity, then their opacity.
float4 laid_over(float4 under, float3 ink, float opacity)
{
    return under * (1 - opacity) + float4(ink * opacity, opacity);
}

// The opacity of a line whose look gives `opacity`, `share` at most: what is under the faintest is
// nothing, and what is left goes back to the whole of its share.
float without_the_faintest(float opacity, float share, float faintest)
{
    return max(opacity - faintest, 0) * share / max(share - faintest, 0.0000001);
}

[shader("fragment")]
float4 grid_fragment(GridVertex input) : SV_Target0
{
    uint2 pixel = uint2(input.position.xy);
    if (any(pixel >= push.extent))
    {
        discard;
    }
    Words view = view_at(push.views, push.view);
    Words grid = buffer_of(push.items).from(push.first + ORIGIN_WORDS);

    // The ray of the pixel, one metre ahead of the eye for each unit, and how it changes from a pixel
    // to the next one, across and down.
    float2 per_pixel = float2(2, -2)
        / (float2(push.extent) * float2(asfloat(view[VIEW_CLIP]), asfloat(view[VIEW_CLIP + 5])));
    float2 middle = (float2(pixel) + 0.5 - float2(push.extent) * 0.5) * per_pixel;
    float3 right = float3_at(view, VIEW_ROWS);
    float3 up = float3_at(view, VIEW_ROWS + 4);
    float3 forward = -float3_at(view, VIEW_ROWS + 8);
    float3 aside = right * middle.x + up * middle.y;
    // An orthographic view has one direction for all, from another point for each.
    bool is_flat = asfloat(view[VIEW_FAR]) > 0;
    float3 start = is_flat ? aside : float3(0, 0, 0);
    float3 ray = is_flat ? forward : forward + aside;
    float fall = input.origin.y - start.y;
    float ahead = fall / ray.y;
    float height = max(abs(input.origin.y), asfloat(grid[GRID_HAZE_LEAST]));
    float haze_end = asfloat(grid[GRID_HAZE_END]) * height;
    // The floor is on the side the ray goes: said without the division, which a level ray has not.
    if (fall * ray.y <= 0 || ahead >= haze_end)
    {
        discard;
    }
    float4 clip = projected(view, float3(0, 0, -ahead));
    float depth = clip.z / clip.w;
    if (is_hidden(pixel, depth))
    {
        discard;
    }
    float haze = faded((haze_end - ahead) / (haze_end - asfloat(grid[GRID_HAZE_START]) * height));

    // The place on the floor, across x then across z, from its origin for the axes, from the crossing
    // for the lines, and how far it moves from a pixel to the next.
    float2 met = (start + ray * ahead).xz;
    float2 place = met - input.origin.xz;
    float2 in_cell = met - input.crossing;
    float3 change_x = right * per_pixel.x;
    float3 change_y = up * per_pixel.y;
    float reach = is_flat ? 1 : ahead;
    float2 moved_x = (change_x.xz - ray.xz * (change_x.y / ray.y)) * reach;
    float2 moved_y = (change_y.xz - ray.xz * (change_y.y / ray.y)) * reach;
    float2 spread = max(sqrt(moved_x * moved_x + moved_y * moved_y), 1e-12);
    float foot = max(spread.x, spread.y);

    // How much each size of cells shows here.
    uint sizes = sizes_of(grid);
    float major = asfloat(grid[GRID_MAJOR]);
    float whole = asfloat(grid[GRID_FADE_WHOLE]);
    float gone = asfloat(grid[GRID_FADE_GONE]);
    float line_px = asfloat(grid[GRID_LINE_PX]);
    float axis_px = asfloat(grid[GRID_AXIS_PX]);
    // Thinner than a pixel, a line is a pixel wide and paled as much as it was widened.
    float share = asfloat(grid[GRID_INK_SHARE]) * min(line_px, 1);
    float axis_share = asfloat(grid[GRID_AXIS_SHARE]) * min(axis_px, 1);
    float width = max(line_px, 1);
    float softness = max(asfloat(grid[GRID_SOFTNESS]), SOFTNESS_LEAST);
    float faintest = asfloat(grid[GRID_FAINTEST]);
    float3 dim = shown_ink(grid[GRID_INK_LINE]);
    float3 bold = shown_ink(grid[GRID_INK_MAJOR]);
    bool is_tinted = grid[GRID_TINTED] != 0 && read_depth_texel(push.depth, pixel) == 0;

    // The lines of each way: of those a pixel meets, the one that shows most, the largest of its size.
    float2 opacity = float2(0, 0);
    float2 bright = float2(0, 0);
    float2 off = float2(0, 0);
    float4 tint = float4(0, 0, 0, 0);
    float step = asfloat(grid[GRID_STEP]);
    float finer = 0;
    for (uint size = 0; size < sizes; size++)
    {
        float shows = faded((step / foot - gone) / (whole - gone));
        float2 away = abs(in_cell - round(in_cell / step) * step) / spread;
        float2 laid = float2(
            shows * cover_of(away.x, width, softness), shows * cover_of(away.y, width, softness));
        for (uint way = 0; way < 2; way++)
        {
            if (laid[way] > 0 && laid[way] >= opacity[way])
            {
                opacity[way] = laid[way];
                bright[way] = finer;
                off[way] = away[way];
            }
        }
        if (is_tinted && shows < 1)
        {
            float2 covered = min(min(width * spread / step, width / gone), 1);
            float left = size + 1 < sizes ? 1 - 1 / major : 1;
            float mean = (1 - shows) * (1 - (1 - covered.x) * (1 - covered.y)) * left * share;
            tint = laid_over(tint, linear_of(lerp(dim, bold, finer)), mean);
        }
        finer = shows;
        step *= major;
    }
    tint *= haze;

    // Under everything the tint, then the lines across x, across z, and the two axes over them.
    float4 color = tint;
    for (uint side = 0; side < 2; side++)
    {
        float covered = cover_of(off[side], width, softness);
        if (opacity[side] > 0 && covered > 0)
        {
            float shows = opacity[side] / covered;
            float look = without_the_faintest(shows * share * haze, share, faintest);
            color = laid_over(color, linear_of(lerp(dim, bold, bright[side])), look * covered);
        }
    }
    float axis = without_the_faintest(axis_share * haze, axis_share, faintest);
    float2 beside = abs(place) / spread;
    float axis_width = max(axis_px, 1);
    // The line where x is zero is the axis z, and the other way round.
    float2 axes = axis
        * float2(cover_of(beside.x, axis_width, softness), cover_of(beside.y, axis_width, softness));
    if (axes.x > 0)
    {
        color = laid_over(color, linear_of(shown_ink(grid[GRID_INK_AXIS_Z])), axes.x);
    }
    if (axes.y > 0)
    {
        color = laid_over(color, linear_of(shown_ink(grid[GRID_INK_AXIS_X])), axes.y);
    }
    if (color.a <= 0)
    {
        discard;
    }
    return color;
}
