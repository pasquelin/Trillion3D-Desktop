// Where the last state of an instance is: the only file that knows the arrays of the scene. A
// moving instance and a late one get their source here (§3.6, §3.4 of the scene render).
//
// A placement not received yet is a rotation of zeros, which no unit quaternion is.

// Fixed (format): the words of the head of the table of the scene.
static const uint SCENE_TABLE_WORDS = 8;
// Fixed (format): the words of a record of an instance, of its position, of its rotation and scale.
static const uint RECORD_WORDS = 8;
static const uint POSITION_WORDS = 6;
static const uint ROTATION_SCALE_WORDS = 7;
// Fixed (format): where the fields of the record of an instance start, and its flags.
static const uint RECORD_MESH = 0;
static const uint RECORD_LAYERS = 2;
static const uint RECORD_FLAGS = 3;
static const uint RECORD_DISTANCE = 4;
static const uint RECORD_TINT = 5;
static const uint FLAG_VISIBLE = 1 << 0;
static const uint FLAG_TWO_SIDED = 1 << 2;
// Fixed (format): the words of a record of placement, and where its fields start.
static const uint TRANSFORM_WORDS = 16;
static const uint TRANSFORM_POSITION = 2;
static const uint TRANSFORM_ROTATION = 8;
static const uint TRANSFORM_SCALE = 12;
// Fixed (format): the bit of a place that says it is a waiting one.
static const uint WAITING = 0x80000000;

struct Placement
{
    float3 position_high;
    float3 position_low;
    float4 rotation;
    float3 scale;

    bool is_received()
    {
        return any(rotation != 0);
    }
};

// The table of the scene, by the place of its buffer.
struct Scene
{
    Words table;

    uint block_slots() { return table[0]; }
    uint entity_count() { return table[3]; }
    uint waiting_count() { return table[5]; }
    uint mesh_count() { return table[7]; }

    Words entities() { return buffer_of(table[2]); }
    Words waiting() { return buffer_of(table[4]); }
    Words meshes() { return buffer_of(table[6]); }

    Words block(uint slot)
    {
        return buffer_of(table[SCENE_TABLE_WORDS + slot / block_slots()]);
    }

    uint record_word(uint slot) { return (slot % block_slots()) * RECORD_WORDS; }

    uint position_word(uint slot)
    {
        return block_slots() * RECORD_WORDS + (slot % block_slots()) * POSITION_WORDS;
    }

    uint rotation_scale_word(uint slot)
    {
        return block_slots() * (RECORD_WORDS + POSITION_WORDS)
            + (slot % block_slots()) * ROTATION_SCALE_WORDS;
    }
};

Scene scene_at(uint place)
{
    Scene scene;
    scene.table = buffer_of(place);
    return scene;
}

// The placement a record of 16 words holds.
Placement placement_of_record(Words words, uint at)
{
    Placement placement;
    placement.position_high = float3_at(words, at + TRANSFORM_POSITION);
    placement.position_low = float3_at(words, at + TRANSFORM_POSITION + 3);
    placement.rotation = float4_at(words, at + TRANSFORM_ROTATION);
    placement.scale = float3_at(words, at + TRANSFORM_SCALE);
    return placement;
}

Placement no_placement()
{
    Placement placement;
    placement.position_high = 0;
    placement.position_low = 0;
    placement.rotation = 0;
    placement.scale = 0;
    return placement;
}

// The last placement of the place `place`, a slot or a waiting place.
Placement read_placement(Scene scene, uint place)
{
    if ((place & WAITING) != 0)
    {
        return placement_of_record(scene.waiting(), (place & ~WAITING) * TRANSFORM_WORDS);
    }
    Words block = scene.block(place);
    uint position = scene.position_word(place);
    uint rotation = scene.rotation_scale_word(place);
    Placement placement;
    placement.position_high = float3_at(block, position);
    placement.position_low = float3_at(block, position + 3);
    placement.rotation = float4_at(block, rotation);
    placement.scale = float3_at(block, rotation + 4);
    return placement;
}

void write_placement(Scene scene, uint place, Placement placement)
{
    if ((place & WAITING) != 0)
    {
        uint at = (place & ~WAITING) * TRANSFORM_WORDS;
        Words waiting = scene.waiting();
        write_float3(waiting, at + TRANSFORM_POSITION, placement.position_high);
        write_float3(waiting, at + TRANSFORM_POSITION + 3, placement.position_low);
        write_float4(waiting, at + TRANSFORM_ROTATION, placement.rotation);
        write_float3(waiting, at + TRANSFORM_SCALE, placement.scale);
        return;
    }
    Words block = scene.block(place);
    uint position = scene.position_word(place);
    uint rotation = scene.rotation_scale_word(place);
    write_float3(block, position, placement.position_high);
    write_float3(block, position + 3, placement.position_low);
    write_float4(block, rotation, placement.rotation);
    write_float3(block, rotation + 4, placement.scale);
}

// The position of `placement` relative to a camera, exact to the millimetre far from the origin:
// the high parts first, whose difference is exact when they are near, then the low ones. The order
// is the point: a file that calls it is compiled with `-fp-mode precise`, without which the compiler
// adds the two parts of each position first and loses the low ones.
float3 relative_position(Placement placement, float3 camera_high, float3 camera_low)
{
    float3 high = placement.position_high - camera_high;
    float3 low = placement.position_low - camera_low;
    float3 relative = high + low;
    return relative;
}
