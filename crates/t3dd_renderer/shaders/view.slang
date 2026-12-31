// What the passes of a view read: the constants `view_setup` derives from the camera, the list of
// the visible instances and that of the visible meshlets. The views an output shows of one world
// are eliminated together (§3.8): each of these buffers holds one part per view, one after the
// other, at the rank of the view.

// Fixed (format): the words of the constants of a view, its tail included, and where they start.
static const uint VIEW_CLIP = 0;
static const uint VIEW_ROWS = 16;
static const uint VIEW_PLANES = 28;
static const uint VIEW_POSITION_HIGH = 44;
static const uint VIEW_LAYERS = 47;
static const uint VIEW_POSITION_LOW = 48;
static const uint VIEW_NEAR = 51;
static const uint VIEW_FORWARD = 52;
static const uint VIEW_FAR = 55;
static const uint VIEW_EXTENT = 56;
// Fixed (format): one for a view that has nothing new to draw: nothing is tested for it.
static const uint VIEW_RESTS = 58;
static const uint VIEW_WORDS = 60;
// Fixed (math): the planes on the sides of the volume of a view.
static const uint SIDE_PLANES = 4;

// Fixed (format): the words of a visible instance and of a visible meshlet.
static const uint VISIBLE_INSTANCE_WORDS = 12;
static const uint VISIBLE_MESHLET_WORDS = 2;

// Fixed (format): the words of CullCounts.
static const uint COUNT_INSTANCES_TESTED = 0;
static const uint COUNT_INSTANCES_KEPT = 1;
static const uint COUNT_INSTANCES_HIDDEN = 2;
static const uint COUNT_INSTANCES_DISTANCE = 3;
static const uint COUNT_INSTANCES_FRUSTUM = 4;
static const uint COUNT_MESHLETS_TESTED = 5;
static const uint COUNT_MESHLETS_KEPT = 6;
static const uint COUNT_MESHLETS_FRUSTUM = 7;
static const uint COUNT_MESHLETS_OVERFLOW = 8;
static const uint COUNT_TRIANGLES = 9;
static const uint COUNT_DRAWS = 10;
static const uint COUNT_MESH_PENDING = 11;
static const uint COUNT_MESHLETS_CONE = 12;
static const uint COUNT_MESHLETS_SIZE = 13;
static const uint COUNT_RESTS = 14;
static const uint COUNT_WORDS = 16;

// Fixed (structure): the groups of a view, in the order they are drawn: the opaque surfaces of one
// side, then those of two sides. A later lot adds its own at the end.
static const uint GROUP_ONE_SIDED = 0;
static const uint GROUP_TWO_SIDED = 1;
static const uint GROUPS = 2;
// Fixed (format): the bits of a place in a list of instances; above them, the group of what is there.
static const uint PLACE_BITS = 30;
static const uint PLACE_MASK = (1 << PLACE_BITS) - 1;
// Fixed (format): the words of the heads of a world: how many instances its views keep together, the
// low word of the count of their meshlets, then how many times that count passed 32 bits (not zero:
// the image draws no meshlet); then, for each view, those of each of its groups: the meshlets drawn,
// the place of the first one in the list of the view, the next place the sort gives, then what the
// processor gave the view of the list of the visible meshlets: its room in the first group, its first
// place there in the second.
static const uint HEAD_ENTRIES = 0;
static const uint HEAD_MESHLETS = 1;
static const uint HEAD_MESHLETS_PAST = 2;
static const uint HEAD_WORDS = 4;
static const uint GROUP_DRAWN = 0;
static const uint GROUP_FIRST = 1;
static const uint GROUP_CURSOR = 2;
static const uint GROUP_PART = 3;
static const uint GROUP_WORDS = 4;

// Fixed (format): the low bits of a pixel of the visibility buffer, the triangle in its meshlet;
// above them, the rank of the meshlet in the list of the view.
static const uint TRIANGLE_BITS = 7;
static const uint TRIANGLE_MASK = (1 << TRIANGLE_BITS) - 1;

// The constants of the view of rank `view`.
Words view_at(uint place, uint view)
{
    return buffer_of(place).from(view * VIEW_WORDS);
}

// The counts of the view of rank `view`.
Words counts_at(uint place, uint view)
{
    return buffer_of(place).from(view * COUNT_WORDS);
}

// The head of the group `material_group` of the view of rank `view`.
Words group_at(uint place, uint view, uint material_group)
{
    return buffer_of(place).from(HEAD_WORDS + (view * GROUPS + material_group) * GROUP_WORDS);
}

// The part of the view of rank `view` in the list of the visible meshlets: its room, then its first
// place.
uint2 part_of(uint place, uint view)
{
    return uint2(group_at(place, view, 0)[GROUP_PART], group_at(place, view, 1)[GROUP_PART]);
}

// The list of the visible instances, from the place `first`: the first one of a view.
Words instances_at(uint place, uint first)
{
    return buffer_of(place).from(first * VISIBLE_INSTANCE_WORDS);
}

// The list of the visible meshlets, from the place `first`: the first one of a view.
Words meshlets_at(uint place, uint first)
{
    return buffer_of(place).from(first * VISIBLE_MESHLET_WORDS);
}

// An instance a view keeps, placed relative to its camera.
struct SeenInstance
{
    float4 rotation;
    float3 position;
    uint slot;
    float3 scale;
    uint mesh;

    // A point of the mesh, relative to the camera, in the axes of the world.
    float3 place(float3 local)
    {
        return position + turned(rotation, local * scale);
    }

    // Whether its scale turns the triangles over.
    bool is_mirrored()
    {
        return scale.x * scale.y * scale.z < 0;
    }
};

SeenInstance read_seen(Words list, uint rank)
{
    uint at = rank * VISIBLE_INSTANCE_WORDS;
    SeenInstance seen;
    seen.rotation = float4_at(list, at);
    seen.position = float3_at(list, at + 4);
    seen.slot = list[at + 7];
    seen.scale = float3_at(list, at + 8);
    seen.mesh = list[at + 11];
    return seen;
}

void write_seen(Words list, uint rank, SeenInstance seen)
{
    uint at = rank * VISIBLE_INSTANCE_WORDS;
    write_float4(list, at, seen.rotation);
    write_float3(list, at + 4, seen.position);
    list[at + 7] = seen.slot;
    write_float3(list, at + 8, seen.scale);
    list[at + 11] = seen.mesh;
}

// Whether the sphere of centre `center`, relative to the camera, and of radius `radius` meets the
// volume of the view. Never false for a sphere a pixel shows.
bool meets_view(Words view, float3 center, float radius)
{
    for (uint plane = 0; plane < SIDE_PLANES; plane++)
    {
        float4 side = float4_at(view, VIEW_PLANES + plane * 4);
        if (dot(side.xyz, center) + side.w < -radius)
        {
            return false;
        }
    }
    float depth = dot(float3_at(view, VIEW_FORWARD), center);
    float far = asfloat(view[VIEW_FAR]);
    return depth + radius >= asfloat(view[VIEW_NEAR]) && (far == 0 || depth - radius <= far);
}
