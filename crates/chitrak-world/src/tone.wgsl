// Turns the summed light into a picture: exposure, tone and sRGB.
struct Tone {
    // How many subframes were summed, exposure, 0 AgX 1 Neutral 2 none.
    n: vec4f,
    // The background of the scene in sRGB, and 1 if there is glass in front of it.
    back: vec4f,
}
@group(0) @binding(0) var<uniform> tone: Tone;
@group(0) @binding(1) var light: texture_2d<f32>;
// How much of the background each colour lets through.
@group(0) @binding(2) var open: texture_2d<f32>;

@vertex
fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
    return vec4f(f32(i32(i & 1u) * 4 - 1), f32(i32(i >> 1u) * 4 - 1), 0.0, 1.0);
}

// AgX by Troy Sobotka, fitted to the pictures Blender 5.3 makes with it. See suites/tone.
const CURVE = array(
    0.012566, 0.018062, 0.025939, 0.036443, 0.051363, 0.071338, 0.097775, 0.132224, 0.177898, 0.238427,
    0.319354, 0.422849, 0.544634, 0.655981, 0.749429, 0.823855, 0.883516, 0.930439, 0.969215, 1.000039,
);

fn curve(v: f32) -> f32 {
    var all = CURVE;
    let t = clamp(v, 0.0, 1.0) * 19.0;
    let i = min(i32(t), 18);
    let f = t - f32(i);
    let b = all[i];
    let c = all[i + 1];
    var a = 2.0 * b - c;
    if i > 0 { a = all[i - 1]; }
    var d = 2.0 * c - b;
    if i < 18 { d = all[i + 2]; }
    return b + 0.5 * f * (c - a + f * (2.0 * a - 5.0 * b + 4.0 * c - d + f * (3.0 * (b - c) + d - a)));
}

fn agx(color: vec3f) -> vec3f {
    let mixed = max(color * mat3x3f(
        0.554039, 0.342417, 0.103544,
        0.129802, 0.737353, 0.132845,
        0.101154, 0.203529, 0.695318), vec3f(1e-10));
    let v = (log2(mixed) + 12.47393) / 16.499999;
    let c = pow(max(vec3f(curve(v.x), curve(v.y), curve(v.z)), vec3f(0.0)), vec3f(2.4));
    return c * mat3x3f(
        1.928417, -0.767057, -0.161360,
        -0.266336, 1.350358, -0.084022,
        -0.210939, -0.317052, 1.527991);
}

// Khronos PBR Neutral, from its specification.
fn neutral(color: vec3f) -> vec3f {
    let start = 0.8 - 0.04;
    let x = min(color.r, min(color.g, color.b));
    var offset = 0.04;
    if x < 0.08 { offset = x - 6.25 * x * x; }
    var c = color - offset;
    let peak = max(c.r, max(c.g, c.b));
    if peak < start { return c; }
    let d = 1.0 - start;
    let new_peak = 1.0 - d * d / (peak + d - start);
    c *= new_peak / peak;
    let g = 1.0 - 1.0 / (0.15 * (peak - new_peak) + 1.0);
    return mix(c, vec3f(new_peak), g);
}

fn encoded(c: vec3f) -> vec3f {
    return select(1.055 * pow(c, vec3f(1.0 / 2.4)) - 0.055, c * 12.92, c <= vec3f(0.0031308));
}

fn decoded(c: vec3f) -> vec3f {
    return select(pow((c + 0.055) / 1.055, vec3f(2.4)), c / 12.92, c <= vec3f(0.04045));
}

@fragment
fn fs(@builtin(position) at: vec4f) -> @location(0) vec4f {
    let sum = textureLoad(light, vec2i(at.xy), 0) / tone.n.x;
    if sum.a <= 0.0 { return vec4f(0.0); }
    let color = max(sum.rgb / sum.a * tone.n.y, vec3f(0.0));
    var c = color;
    if tone.n.z == 0.0 { c = agx(color); }
    if tone.n.z == 1.0 { c = neutral(color); }
    c = clamp(c, vec3f(0.0), vec3f(1.0));
    let cover = min(sum.a, 1.0);
    if tone.back.w < 0.5 { return vec4f(encoded(c), 1.0) * cover; }
    // A picture has one opacity for all colours, but glass has a tint, and its reflections
    // are brighter than it is opaque. So this finds the opacity and colour that give the
    // right result over this background.
    let through = clamp(textureLoad(open, vec2i(at.xy), 0).rgb / tone.n.x, vec3f(0.0), vec3f(1.0));
    let b = tone.back.rgb;
    // Light adds up as light: the background seen through glass, and what the glass reflects.
    let glass = max(through - (1.0 - cover), vec3f(0.0)) / cover;
    let both = encoded(clamp(c + decoded(glass * b), vec3f(0.0), vec3f(1.0)));
    let want = both * cover + (1.0 - cover) * b;
    let up = (want - b) / max(1.0 - b, vec3f(1e-4));
    let down = (b - want) / max(b, vec3f(1e-4));
    let least = max(max(up.r, max(up.g, up.b)), max(down.r, max(down.g, down.b)));
    let a = clamp(max(1.0 - dot(through, vec3f(1.0 / 3.0)), least), 0.0, 1.0);
    return vec4f(clamp(want - (1.0 - a) * b, vec3f(0.0), vec3f(a)), a);
}
