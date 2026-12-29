struct Quad
{
    float2 at;
    float2 size;
    float4 from;
    uint colour;
    uint behind;
    uint kind;
    float extra;
};

struct Frame
{
    float2 screen;
    float2 window_at;
    float2 window_size;
    float radius;
    float cell_width;
    float2 moved;
};

static const uint FILL = 0;
static const uint COVERAGE = 1;
static const uint COLOURED = 2;
static const uint PICTURE = 3;
static const uint SHADOW = 4;
static const uint LINE = 5;
static const uint BORDER = 6;
static const uint SMEAR = 7;
static const uint LIGHT = 8;

static const uint UNDERLINE_SINGLE = 1;
static const uint UNDERLINE_DOUBLE = 2;
static const uint UNDERLINE_CURLY = 3;
static const uint UNDERLINE_DOTTED = 4;
static const uint UNDERLINE_DASHED = 5;

static const float PI = 3.14159265;
static const float3 LUMINANCE = float3(0.2126, 0.7152, 0.0722);

[[vk::push_constant]]
ConstantBuffer<Frame> frame;

[[vk::binding(0, 0)]]
StructuredBuffer<Quad> quads;
[[vk::binding(1, 0)]]
Texture2DArray<float> coverage;
[[vk::binding(2, 0)]]
Texture2DArray<float4> colours;
[[vk::binding(0, 1)]]
Sampler2D picture;

struct Corner
{
    float4 position : SV_Position;
    float2 pixel : PIXEL;
    nointerpolation uint quad : QUAD;
};

float to_linear(float value)
{
    return value <= 0.04045 ? value / 12.92 : pow((value + 0.055) / 1.055, 2.4);
}

float from_linear(float value)
{
    return value <= 0.0031308 ? value * 12.92 : 1.055 * pow(value, 1.0 / 2.4) - 0.055;
}

float4 unpacked(uint colour)
{
    float4 parts = float4(colour & 255, colour >> 8 & 255, colour >> 16 & 255, colour >> 24) / 255.0;

    return float4(to_linear(parts.r), to_linear(parts.g), to_linear(parts.b), parts.a);
}

float distance_to_box(float2 from_center, float2 half_size, float radius)
{
    float2 outside = abs(from_center) - half_size + radius;

    return length(max(outside, 0.0)) + min(max(outside.x, outside.y), 0.0) - radius;
}

float within_box(float2 pixel, float2 at, float2 size, float radius)
{
    if (radius <= 0.0)
        return 1.0;

    return saturate(0.5 - distance_to_box(pixel - at - size / 2.0, size / 2.0, radius));
}

float evened(float covered, float3 letter, float3 behind)
{
    float light = dot(letter, LUMINANCE);
    float dark = dot(behind, LUMINANCE);

    if (abs(light - dark) < 0.001)
        return covered;

    float mixed = to_linear(lerp(from_linear(dark), from_linear(light), covered));

    return saturate((mixed - dark) / (light - dark));
}

float band(float at, float middle, float thickness)
{
    return saturate(thickness / 2.0 + 0.5 - abs(at - middle));
}

float lined(Quad quad, float2 pixel)
{
    float2 within = pixel - quad.at;
    uint underline = uint(quad.extra);
    float thickness = quad.from.y;
    float middle = quad.from.x + thickness / 2.0;
    float covered = 0.0;

    if (underline == UNDERLINE_SINGLE)
        covered = band(within.y, middle, thickness);

    if (underline == UNDERLINE_DOUBLE)
    {
        float apart = max(thickness * 2.0, 2.0);
        float lower = min(middle + thickness, quad.size.y - thickness / 2.0);

        covered = max(band(within.y, lower, thickness), band(within.y, lower - apart, thickness));
    }

    if (underline == UNDERLINE_CURLY)
    {
        float height = max(thickness, frame.cell_width / 8.0);
        float turn = pixel.x * 2.0 * PI / frame.cell_width;
        float lowest = quad.size.y - thickness / 2.0 - height;
        float wave = min(middle, lowest) + height * sin(turn);
        float slope = height * cos(turn) * 2.0 * PI / frame.cell_width;

        covered = saturate(thickness / 2.0 + 0.5 - abs(within.y - wave) / sqrt(1.0 + slope * slope));
    }

    if (underline == UNDERLINE_DOTTED)
    {
        float step = max(thickness, 1.0) * 2.0;

        covered = band(within.y, middle, thickness) * float(fmod(floor(pixel.x), step) < step / 2.0);
    }

    if (underline == UNDERLINE_DASHED)
    {
        float place = frac(pixel.x / frame.cell_width);

        covered = band(within.y, middle, thickness) * float(place < 0.3 || place >= 0.7);
    }

    if (quad.from.z >= 0.0)
        covered = max(covered, band(within.y, quad.from.z + thickness / 2.0, thickness));

    if (quad.from.w >= 0.0)
        covered = max(covered, band(within.y, quad.from.w + thickness / 2.0, thickness));

    return covered;
}

float2 crossed(float from, float to, float least, float most)
{
    float way = to - from;

    if (abs(way) < 0.01)
        return from >= least && from <= most ? float2(0.0, 1.0) : float2(1.0, 0.0);

    float2 at = float2(least - from, most - from) / way;

    return float2(min(at.x, at.y), max(at.x, at.y));
}

float smeared(Quad quad, float2 within)
{
    static const float2 SAMPLES[4] = {
        float2(-0.375, -0.125), float2(0.125, -0.375), float2(0.375, 0.125), float2(-0.125, 0.375)
    };
    static const float FAINTEST = 0.25;

    float2 tail = quad.from.xy;
    float2 head = quad.from.zw;
    float2 size = quad.size - abs(head - tail);
    float covered = 0.0;

    for (int sample = 0; sample < 4; sample++)
    {
        float2 at = within + SAMPLES[sample];
        float2 across = crossed(tail.x, head.x, at.x - size.x, at.x);
        float2 down = crossed(tail.y, head.y, at.y - size.y, at.y);
        float first = max(max(across.x, down.x), 0.0);
        float last = min(min(across.y, down.y), 1.0);

        if (first <= last)
            covered += lerp(FAINTEST, 1.0, last) / 4.0;
    }

    return covered;
}

float lit(Quad quad, float2 within)
{
    float middle = quad.from.x;
    float reach = quad.from.y;
    float shown = quad.from.z;
    float step = quad.from.w;
    float away = reach > 0.0 ? (within.x - middle) / reach : 0.0;
    bool is_in_a_gap = step > 0.0 && fmod(floor(within.x), step) >= shown;

    return is_in_a_gap ? 0.0 : exp(-away * away);
}

[shader("vertex")]
Corner quad_corner(uint vertex : SV_VulkanVertexID, uint instance : SV_VulkanInstanceID)
{
    static const float2 CORNERS[6] = {
        float2(0, 0), float2(1, 0), float2(0, 1), float2(0, 1), float2(1, 0), float2(1, 1)
    };

    Quad quad = quads[instance];
    float2 pixel = quad.at + quad.size * CORNERS[vertex];
    Corner corner;

    corner.position = float4((pixel + frame.moved) / frame.screen * 2.0 - 1.0, 0.0, 1.0);
    corner.pixel = pixel;
    corner.quad = instance;

    return corner;
}

[shader("fragment")]
float4 quad_pixel(Corner corner) : SV_Target
{
    Quad quad = quads[corner.quad];
    float2 pixel = corner.pixel;
    float2 within = pixel - quad.at;
    float4 colour = unpacked(quad.colour);
    float shown = within_box(pixel + frame.moved, frame.window_at, frame.window_size, frame.radius);

    if (quad.kind == FILL)
        shown *= colour.a * within_box(pixel, quad.at, quad.size, quad.extra);

    if (quad.kind == COVERAGE)
    {
        int4 texel = int4(int2(quad.from.xy + within), int(quad.from.z), 0);
        float covered = coverage.Load(texel);

        shown *= colour.a * evened(covered, colour.rgb, unpacked(quad.behind).rgb);
    }

    if (quad.kind == COLOURED)
    {
        int4 texel = int4(int2(quad.from.xy + within), int(quad.from.z), 0);
        float4 found = colours.Load(texel);

        shown *= colour.a * found.a;
        colour.rgb = found.rgb;
    }

    if (quad.kind == PICTURE)
    {
        float4 found = picture.SampleGrad(quad.from.xy + quad.from.zw * within / quad.size,
            float2(quad.from.z / quad.size.x, 0.0), float2(0.0, quad.from.w / quad.size.y));

        shown *= colour.a * found.a;
        colour.rgb = found.rgb;
    }

    if (quad.kind == SHADOW)
    {
        float reach = quad.extra;
        float outside = distance_to_box(within - quad.size / 2.0, quad.size / 2.0 - reach, quad.from.y);
        float near = saturate(1.0 - outside / reach);
        bool is_within_the_window = quad.from.x > 0.0;

        shown = colour.a * near * near * near * (is_within_the_window ? shown : 1.0 - shown);
    }

    if (quad.kind == LINE)
        shown *= colour.a * lined(quad, pixel);

    if (quad.kind == LIGHT)
        shown *= colour.a * lit(quad, within) * within_box(pixel, quad.at, quad.size, quad.extra);

    if (quad.kind == SMEAR)
        shown *= colour.a * smeared(quad, within);

    if (quad.kind == BORDER)
    {
        float2 half_size = quad.size / 2.0;
        float edge = distance_to_box(within - half_size, half_size, quad.extra);

        shown *= colour.a * saturate(0.5 - edge) * saturate(0.5 + edge + quad.from.x);
    }

    return float4(colour.rgb * shown, shown);
}
