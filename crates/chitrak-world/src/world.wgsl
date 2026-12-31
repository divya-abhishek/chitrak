// Draws every surface of the world, and the depth that shadows need.
struct Frame {
    clip: mat4x4f,
    // Where the eye is, and 1 without perspective.
    eye: vec4f,
    // The three sides of the view, and how far a pixel at the edge looks aside.
    right: vec4f,
    up: vec4f,
    back: vec4f,
    // Sine and cosine of its turn, power, 1 if it is seen.
    sky: vec4f,
    // Number of lights, blurred copies of the sky, sharpness of pictures, unused.
    n: vec4f,
    // This subframe from 0 to 1 for see-through things, sides of the picture in pixels.
    sample: vec4f,
    // The colour of the ground, and its height.
    ground: vec4f,
    // 1 if the sky throws shadows, the first direction of this subframe, 1 with a ground, unused.
    rays: vec4f,
}

// Directions of the sky that throw shadows.
struct Ray {
    clip: mat4x4f,
    // Direction, and the size of a shadow pixel or 0 without a shadow picture.
    toward: vec4f,
    // The light times the part of the sky it stands for, and that part.
    light: vec4f,
}

struct Draw {
    model: mat4x4f,
    // Where it is at the middle of the frame, when the shadows of the sky are drawn.
    still: mat4x4f,
    normal: array<vec4f, 3>,
    color: vec4f,
    // The light it gives off, and 1 if it is not lit, 2 if its picture also has the opacity in its light.
    glow: vec4f,
    // Metal, rough, normal scale, shade strength.
    surface: vec4f,
    // Varnish, its roughness, its normal scale, opacity below which there are holes.
    coat: vec4f,
    sheen: vec4f,
    // 0 solid 1 with holes 2 see-through, both sides, mirrored, a number of its own.
    kind: vec4f,
    // For each picture: how its places are turned, moved, which set, and whether it exists.
    // How clear it is, depth, how much it reflects head on, how much it bends light.
    clear: vec4f,
    // How fast each colour fades inside, per metre.
    absorb: vec4f,
    places: array<array<vec4f, 2>, 12>,
}

struct Light {
    // Place, or direction towards a sun. Last: 0 sun, 1 point, 2 spot, 3 area.
    at: vec4f,
    // Where it shines, and the cosine of half its cone.
    toward: vec4f,
    // Strength, and how soft the cone ends.
    power: vec4f,
    // Distance between two samples on the lamp, first shadow, number of shadows, size of a shadow pixel.
    shape: vec4f,
}

@group(0) @binding(0) var<uniform> frame: Frame;
@group(0) @binding(1) var<storage, read> draws: array<Draw>;
@group(0) @binding(2) var<storage, read> lights: array<Light>;
@group(0) @binding(3) var<storage, read> shadow_clips: array<mat4x4f>;
@group(0) @binding(4) var shadows: texture_depth_2d_array;
@group(0) @binding(5) var shadow_sampler: sampler_comparison;
@group(0) @binding(6) var sky_shine: texture_cube<f32>;
@group(0) @binding(7) var sky_matt: texture_cube<f32>;
@group(0) @binding(8) var reflected: texture_2d<f32>;
@group(0) @binding(9) var smooth_sampler: sampler;
@group(0) @binding(11) var<storage, read> rays: array<Ray>;
@group(0) @binding(12) var sky_shadows: texture_depth_2d_array;
// For every normal the weights of all directions, for an average subframe.
@group(0) @binding(13) var sky_matt_sum: texture_cube<f32>;
// Only while shadows are drawn: the view of the light, with the subframe in the second part.
struct Cast {
    clip: mat4x4f,
    sample: vec4f,
}
@group(0) @binding(10) var<uniform> cast_: Cast;

@group(1) @binding(0) var t_color: texture_2d<f32>;
@group(1) @binding(1) var t_metal_rough: texture_2d<f32>;
@group(1) @binding(2) var t_normal: texture_2d<f32>;
@group(1) @binding(3) var t_glow: texture_2d<f32>;
@group(1) @binding(4) var t_shade: texture_2d<f32>;
@group(1) @binding(5) var t_coat: texture_2d<f32>;
@group(1) @binding(6) var t_coat_rough: texture_2d<f32>;
@group(1) @binding(7) var t_coat_normal: texture_2d<f32>;
@group(1) @binding(8) var t_sheen: texture_2d<f32>;
@group(1) @binding(9) var t_sheen_rough: texture_2d<f32>;
@group(1) @binding(10) var t_clear: texture_2d<f32>;
@group(1) @binding(11) var t_thick: texture_2d<f32>;
@group(1) @binding(12) var s_color: sampler;
@group(1) @binding(13) var s_metal_rough: sampler;
@group(1) @binding(14) var s_normal: sampler;
@group(1) @binding(15) var s_glow: sampler;
@group(1) @binding(16) var s_shade: sampler;
@group(1) @binding(17) var s_coat: sampler;
@group(1) @binding(18) var s_coat_rough: sampler;
@group(1) @binding(19) var s_coat_normal: sampler;
@group(1) @binding(20) var s_sheen: sampler;
@group(1) @binding(21) var s_sheen_rough: sampler;
@group(1) @binding(22) var s_clear: sampler;
@group(1) @binding(23) var s_thick: sampler;

// Glass is drawn in layers, the farthest first. What lies behind a layer: its light, and
// for each colour how much of the background of the scene is still seen.
@group(2) @binding(0) var behind_light: texture_2d<f32>;
@group(2) @binding(1) var behind_open: texture_2d<f32>;
// The depth of everything solid, of the layer in front, and of the next layer behind.
@group(2) @binding(2) var solid_depth: texture_depth_2d;
@group(2) @binding(3) var front_depth: texture_depth_2d;
@group(2) @binding(4) var next_depth: texture_depth_2d;

const PI = 3.14159265359;

struct In {
    @location(0) at: vec3f,
    @location(1) normal: vec3f,
    @location(2) tangent: vec4f,
    @location(3) uv: vec4f,
    @location(4) color: vec4f,
    // Its number in `draws`. Direct3D 12 does not count instances from the first one asked for.
    @location(5) draw: u32,
    @location(6) still: vec3f,
}

struct V {
    @invariant @builtin(position) clip: vec4f,
    @location(0) at: vec3f,
    @location(1) normal: vec3f,
    @location(2) tangent: vec4f,
    @location(3) uv: vec4f,
    @location(4) color: vec4f,
    @location(5) @interpolate(flat) draw: u32,
    @location(6) still: vec3f,
}

fn moved(v: In) -> V {
    var out: V;
    let at = draws[v.draw].model * vec4f(v.at, 1.0);
    let n = draws[v.draw].normal;
    out.at = at.xyz;
    out.still = (draws[v.draw].still * vec4f(v.still, 1.0)).xyz;
    out.normal = n[0].xyz * v.normal.x + n[1].xyz * v.normal.y + n[2].xyz * v.normal.z;
    out.tangent = vec4f((draws[v.draw].model * vec4f(v.tangent.xyz, 0.0)).xyz, v.tangent.w);
    out.uv = v.uv;
    out.color = v.color;
    out.draw = v.draw;
    return out;
}

@vertex
fn vs(v: In) -> V {
    var out = moved(v);
    out.clip = frame.clip * vec4f(out.at, 1.0);
    return out;
}

@vertex
fn vs_shadow(v: In) -> V {
    var out = moved(v);
    out.clip = cast_.clip * vec4f(out.at, 1.0);
    return out;
}

fn place(d: u32, slot: u32, uv: vec4f) -> vec2f {
    let turn = draws[d].places[slot][0];
    let move_ = draws[d].places[slot][1];
    let at = select(uv.xy, uv.zw, move_.z > 0.5);
    return vec2f(turn.x * at.x + turn.y * at.y, turn.z * at.x + turn.w * at.y) + move_.xy;
}

// Another number for every pixel and subframe, evenly spread over the subframes.
fn fleck(d: u32, pixel: vec2f, sample: f32) -> f32 {
    let p = floor(pixel) + draws[d].kind.w * 47.0;
    return fract(sample + fract(52.9829189 * fract(dot(p, vec2f(0.06711056, 0.00583715)))));
}

// See-through things cover a pixel in only some of the subframes, so they need no order.
fn hidden(d: u32, alpha: f32, pixel: vec2f, sample: f32) -> bool {
    let kind = draws[d].kind;
    if kind.x == 1.0 { return alpha < draws[d].coat.w; }
    if kind.x == 0.0 { return false; }
    return alpha <= fleck(d, pixel, sample);
}

// How much larger a thing is than its model.
fn size_of(d: u32) -> f32 {
    let m = draws[d].model;
    return (length(m[0].xyz) + length(m[1].xyz) + length(m[2].xyz)) / 3.0;
}

@fragment
fn fs_shadow(v: V) {
    let alpha = draws[v.draw].color.a * v.color.a * textureSample(t_color, s_color, place(v.draw, 0u, v.uv)).a;
    let clear_t = textureSample(t_clear, s_clear, place(v.draw, 10u, v.uv)).r;
    let metal_t = textureSample(t_metal_rough, s_metal_rough, place(v.draw, 1u, v.uv)).b;
    let thick_t = textureSample(t_thick, s_thick, place(v.draw, 11u, v.uv)).g;
    let color_t = textureSample(t_color, s_color, place(v.draw, 0u, v.uv)).rgb;
    if hidden(v.draw, alpha, v.clip.xy, cast_.sample.x) { discard; }
    let clear_ = draws[v.draw].clear;
    if clear_.x > 0.0 {
        // Glass throws a shadow as strong as the light it keeps, but without its colour.
        let color = color_t * draws[v.draw].color.rgb * v.color.rgb * exp(-draws[v.draw].absorb.rgb * thick_t * clear_.y * size_of(v.draw));
        let part = clear_.x * clear_t * (1.0 - clamp(draws[v.draw].surface.x * metal_t, 0.0, 1.0));
        let through = part * (1.0 - clear_.z) * dot(color, vec3f(1.0 / 3.0));
        if 1.0 - through <= fleck(v.draw, v.clip.xy + 17.0, cast_.sample.x) { discard; }
    }
}

// Only the depth, so that hidden surfaces are never lit.
@fragment
fn fs_first(v: V, @builtin(front_facing) front: bool) {
    // What is not lit must not cover either.
    let kind = draws[v.draw].kind;
    if front == (kind.z > 0.5) && kind.y < 0.5 { discard; }
    let alpha = draws[v.draw].color.a * v.color.a * textureSampleBias(t_color, s_color, place(v.draw, 0u, v.uv), frame.n.z).a;
    if hidden(v.draw, alpha, v.clip.xy, frame.sample.x) { discard; }
}

// The depth of one layer of glass: the nearest behind the layer before it.
@fragment
fn fs_glass_first(v: V, @builtin(front_facing) front: bool) {
    let kind = draws[v.draw].kind;
    if front == (kind.z > 0.5) && kind.y < 0.5 { discard; }
    let alpha = draws[v.draw].color.a * v.color.a * textureSampleBias(t_color, s_color, place(v.draw, 0u, v.uv), frame.n.z).a;
    if hidden(v.draw, alpha, v.clip.xy, frame.sample.x) { discard; }
    let p = vec2i(v.clip.xy);
    if v.clip.z >= textureLoad(front_depth, p, 0) || v.clip.z < textureLoad(solid_depth, p, 0) { discard; }
}

fn shine(a: f32, nh: f32, nl: f32, nv: f32) -> f32 {
    let q = nh * nh * (a * a - 1.0) + 1.0;
    let d = a * a / (PI * q * q);
    let g = nl * sqrt(nv * nv * (1.0 - a * a) + a * a) + nv * sqrt(nl * nl * (1.0 - a * a) + a * a);
    return d * 0.5 / max(g, 1e-7);
}

// A normal from a picture. Without tangents they follow from how the picture lies on the surface.
fn bent(n: vec3f, tangent: vec4f, turn: vec4f, dp1: vec3f, dp2: vec3f, uv1: vec2f, uv2: vec2f, t: vec3f, scale: f32) -> vec3f {
    let m = (t * 2.0 - 1.0) * vec3f(scale, scale, 1.0);
    var x = tangent.xyz;
    var y: vec3f;
    if dot(x, x) > 1e-20 {
        x = normalize(x - n * dot(n, x));
        y = cross(n, x) * tangent.w;
        // Tangents belong to the picture as it lay before it was turned or mirrored.
        let a = normalize(turn.xz);
        let b = normalize(turn.yw);
        let turned = x * a.x - y * b.x;
        y = y * b.y - x * a.y;
        x = turned;
    } else {
        let a = cross(dp2, n);
        let b = cross(n, dp1);
        let way = sign(dot(cross(dp1, dp2), n));
        x = (a * uv1.x + b * uv2.x) * way;
        // Places in glTF count downwards, and green points up.
        y = -(a * uv1.y + b * uv2.y) * way;
        let size = max(dot(x, x), dot(y, y));
        if size < 1e-30 { return n; }
        x /= sqrt(size);
        y /= sqrt(size);
    }
    return normalize(x * m.x + y * m.y + n * m.z);
}

fn sky_lit(k: u32, at: vec3f, face: vec3f, l: vec3f) -> f32 {
    let pixel = rays[k].toward.w;
    let q = rays[k].clip * vec4f(at + face * sign(dot(face, l)) * pixel * 1.5 + l * pixel * 0.75, 1.0);
    if any(abs(q.xy) >= vec2f(1.0)) { return 1.0; }
    let uv = vec2f(q.x, -q.y) * 0.5 + 0.5;
    return textureSampleCompareLevel(sky_shadows, shadow_sampler, uv, k, clamp(q.z + 2e-6, 0.0, 1.0));
}

// Rough surfaces shine most a little nearer to their normal than a mirror (Lagarde and de Rousiers 2014).
fn mirrored(eye: vec3f, n: vec3f, rough: f32) -> vec3f {
    let s = 1.0 - rough * rough;
    return normalize(mix(n, reflect(-eye, n), s * (sqrt(s) + rough * rough)));
}

fn turned(d: vec3f) -> vec3f {
    return vec3f(frame.sky.y * d.x - frame.sky.x * d.z, d.y, frame.sky.x * d.x + frame.sky.y * d.z);
}

// How much light reaches the matt part of a painted-on bump. Without this, bumps glow where
// light only grazes the real surface. Estevez, Lecocq and Stein 2019, with the numbers of
// Cycles (kernel/closure/bsdf.h, Apache-2.0).
fn grazed(own: vec3f, n: vec3f, l: vec3f) -> f32 {
    let nn = clamp(dot(own, n), 1e-3, 1.0);
    let nl = clamp(dot(own, l), 1e-4, 1.0);
    let bump = min(0.125 * (1.0 / (nn * nn) - 1.0), 1.0);
    return 2.0 / (1.0 + sqrt(1.0 + bump * (1.0 / (nl * nl) - 1.0)));
}

fn lit(light: u32, at: vec3f, face: vec3f, l: vec3f) -> f32 {
    let shape = lights[light].shape;
    let first = u32(shape.y);
    let side = face * sign(dot(face, l));
    for (var i = first; i < first + u32(shape.z); i++) {
        let c = shadow_clips[i];
        let w = dot(vec4f(c[0].w, c[1].w, c[2].w, c[3].w), vec4f(at, 1.0));
        if w <= 0.0 { continue; }
        // Asks a little beside the surface, so that it does not shade itself.
        let pixel = shape.w * w;
        let p = c * vec4f(at + side * pixel * 1.5 + l * pixel * 0.75, 1.0);
        let q = p.xyz / p.w;
        if all(abs(q.xy) < vec2f(1.0)) {
            let uv = vec2f(q.x, -q.y) * 0.5 + 0.5;
            // Behind everything that throws a shadow, the depth would be below 0, which is empty.
            return textureSampleCompareLevel(shadows, shadow_sampler, uv, i, clamp(q.z + 2e-6, 0.0, 1.0));
        }
    }
    return 1.0;
}

// Directions that one subframe looks at.
const SKY_RAYS = 4u;

// The part of the sky's light that arrives. The exact light of the whole sky is known. Each
// subframe looks along other directions for what things keep away, and all together that is
// right on average, while nothing changes where nothing is in the way.
fn under_matt(n: vec3f, blocked: array<f32, SKY_RAYS>) -> vec3f {
    let first = u32(frame.rays.y);
    var lost = vec3f(0.0);
    for (var k = 0u; k < SKY_RAYS; k++) {
        lost += max(dot(n, rays[first + k].toward.xyz), 0.0) * rays[first + k].light.rgb * blocked[k];
    }
    let all = textureSampleLevel(sky_matt_sum, smooth_sampler, turned(n), 0.0).rgb;
    return 1.0 - lost / (all * frame.rays.x + 1e-9);
}

// The same around a reflection, but within one subframe: skies have lamps so bright that taking
// them away in one subframe and not in the next would leave specks at edges.
fn under_shine(eye: vec3f, n: vec3f, rough: f32, blocked: array<f32, SKY_RAYS>) -> vec3f {
    let first = u32(frame.rays.y);
    let way = reflect(-eye, n);
    var all = vec3f(1e-9);
    var seen = vec3f(1e-9);
    for (var k = 0u; k < SKY_RAYS; k++) {
        let l = rays[first + k].toward.xyz;
        // Directions that only skim the surface count less, or round things would shade themselves.
        let over = clamp(dot(n, l) * 4.0, 0.0, 1.0);
        let near = dot(way, l) - 1.0;
        // A mirror shows shapes, a rough surface gathers light.
        let w = over * mix(vec3f(exp(8.0 * near) * rays[first + k].light.a), exp(1.5 * near) * rays[first + k].light.rgb, rough);
        all += w;
        seen += w * (1.0 - blocked[k]);
    }
    return seen / all;
}

// How much of what a reflection shows is ground.
fn floor_part(eye: vec3f, n: vec3f, rough: f32) -> f32 {
    // What faces straight up, such as the ground itself, does not see any.
    return clamp(2.0 - 2.0 * n.y, 0.0, 1.0) / (1.0 + exp(mix(9.0, 3.0, rough) * reflect(-eye, n).y));
}

struct Look {
    // The light it sends to the eye.
    light: vec3f,
    // The part of the light behind it that it lets through.
    clear: vec3f,
    normal: vec3f,
    own: vec3f,
    eye: vec3f,
    rough: f32,
}

// `glass` is how much of the matt part is clear instead.
fn look(v: V, front: bool, glass: f32) -> Look {
    let i = v.draw;
    let sharp = frame.n.z;
    var base = textureSampleBias(t_color, s_color, place(i, 0u, v.uv), sharp) * draws[i].color * v.color;
    let mr = textureSampleBias(t_metal_rough, s_metal_rough, place(i, 1u, v.uv), sharp);
    let normal_at = place(i, 2u, v.uv);
    let normal_t = textureSampleBias(t_normal, s_normal, normal_at, sharp).xyz;
    let glow_t = textureSampleBias(t_glow, s_glow, place(i, 3u, v.uv), sharp).rgb;
    let shade_t = textureSampleBias(t_shade, s_shade, place(i, 4u, v.uv), sharp).r;
    let coat_t = textureSampleBias(t_coat, s_coat, place(i, 5u, v.uv), sharp).r;
    let coat_rough_t = textureSampleBias(t_coat_rough, s_coat_rough, place(i, 6u, v.uv), sharp).g;
    let coat_normal_at = place(i, 7u, v.uv);
    let coat_normal_t = textureSampleBias(t_coat_normal, s_coat_normal, coat_normal_at, sharp).xyz;
    let sheen_t = textureSampleBias(t_sheen, s_sheen, place(i, 8u, v.uv), sharp).rgb;
    let sheen_rough_t = textureSampleBias(t_sheen_rough, s_sheen_rough, place(i, 9u, v.uv), sharp).a;
    let dp1 = dpdx(v.at);
    let dp2 = dpdy(v.at);
    let normal_1 = dpdx(normal_at);
    let normal_2 = dpdy(normal_at);
    let coat_1 = dpdx(coat_normal_at);
    let coat_2 = dpdy(coat_normal_at);

    let kind = draws[i].kind;
    let outside = front != (kind.z > 0.5);
    if !outside && kind.y < 0.5 { discard; }
    if hidden(i, base.a, v.clip.xy, frame.sample.x) { discard; }
    let glow = draws[i].glow;
    if glow.w > 1.5 { return Look(base.rgb * draws[i].color.a / max(base.a, 1e-3), vec3f(0.0), vec3f(0.0), vec3f(0.0), vec3f(0.0), 0.0); }
    if glow.w > 0.5 { return Look(base.rgb, vec3f(0.0), vec3f(0.0), vec3f(0.0), vec3f(0.0), 0.0); }

    let eye = normalize(select(frame.eye.xyz - v.at, frame.back.xyz, frame.eye.w > 0.5));
    var face = cross(dp1, dp2);
    face = face / max(length(face), 1e-30);
    var still_face = cross(dpdx(v.still), dpdy(v.still));
    still_face = still_face / max(length(still_face), 1e-30);
    let own = normalize(v.normal) * select(-1.0, 1.0, outside);
    var n = own;
    if draws[i].places[2][1].w > 0.5 {
        n = bent(own, v.tangent, draws[i].places[2][0], dp1, dp2, normal_1, normal_2, normal_t, draws[i].surface.z);
    }
    var coat_n = own;
    if draws[i].places[7][1].w > 0.5 {
        coat_n = bent(own, v.tangent, draws[i].places[7][0], dp1, dp2, coat_1, coat_2, coat_normal_t, draws[i].coat.z);
    }

    let color = max(base.rgb, vec3f(0.0));
    let metal = clamp(draws[i].surface.x * mr.b, 0.0, 1.0);
    let rough = clamp(draws[i].surface.y * mr.g, 0.0, 1.0);
    let head_on = mix(vec3f(draws[i].clear.z), color, metal);
    let nv = clamp(dot(n, eye), 0.001, 1.0);
    let table = textureSampleLevel(reflected, smooth_sampler, vec2f(nv, rough), 0.0).rg;
    // Light that bounces between the tiny facets is not lost (Fdez-Aguera 2019).
    let once = head_on * table.x + table.y;
    let all = table.x + table.y;
    let average = head_on + (1.0 - head_on) / 21.0;
    let again = (1.0 - all) * once * average / (1.0 - average * (1.0 - all));
    let enters = color * (1.0 - metal) * (1.0 - once - again);
    let matt = enters * (1.0 - glass);

    let coat = clamp(draws[i].coat.x * coat_t, 0.0, 1.0);
    let coat_rough = clamp(draws[i].coat.y * coat_rough_t, 0.0, 1.0);
    let coat_nv = clamp(dot(coat_n, eye), 0.001, 1.0);
    let coat_table = textureSampleLevel(reflected, smooth_sampler, vec2f(coat_nv, coat_rough), 0.0).rg;
    let coat_all = 0.04 * coat_table.x + coat_table.y;
    let sheen = draws[i].sheen.rgb * sheen_t;
    let sheen_rough = clamp(draws[i].sheen.a * sheen_rough_t, 0.05, 1.0);
    let sheen_all = textureSampleLevel(reflected, smooth_sampler, vec2f(nv, sheen_rough), 0.0).b;
    let under_sheen = 1.0 - max(sheen.r, max(sheen.g, sheen.b)) * sheen_all;
    let under_coat = 1.0 - coat * coat_all;

    let levels = frame.n.y - 1.0;
    let sky_n = textureSampleLevel(sky_matt, smooth_sampler, turned(n), 0.0).rgb;
    let sky_r = textureSampleLevel(sky_shine, smooth_sampler, turned(mirrored(eye, n, rough)), rough * levels).rgb;
    let sky_c = textureSampleLevel(sky_shine, smooth_sampler, turned(mirrored(eye, coat_n, coat_rough)), coat_rough * levels).rgb;
    let shade = mix(1.0, shade_t, draws[i].surface.w);

    var blocked = array<f32, SKY_RAYS>();
    let above = frame.rays.z > 0.5 && v.at.y >= frame.ground.w - 1e-4;
    if frame.rays.x > 0.0 {
        for (var k = 0u; k < SKY_RAYS; k++) {
            let ray = u32(frame.rays.y) + k;
            let l = rays[ray].toward.xyz;
            if above && l.y < 0.0 { blocked[k] = 1.0; }
            else if rays[ray].toward.w > 0.0 {
                // Light that skims the surface is not counted as blocked: flat triangles that stand
                // for something round would shade themselves.
                let clear = smoothstep(0.0, 0.15, dot(own, l));
                if clear > 0.0 { blocked[k] = clear * (1.0 - sky_lit(ray, v.still, still_face, l)); }
            }
        }
    }
    var from_n = sky_n;
    var from_r = sky_r;
    var from_c = sky_c;
    if frame.rays.x > 0.0 {
        from_n *= under_matt(n, blocked);
        from_r *= under_shine(eye, n, rough, blocked);
        if coat > 0.0 { from_c *= under_shine(eye, coat_n, coat_rough, blocked); }
        if above {
            let floor_light = frame.ground.rgb * textureSampleLevel(sky_matt, smooth_sampler, vec3f(0.0, 1.0, 0.0), 0.0).rgb;
            from_n += floor_light * (0.5 - 0.5 * n.y);
            from_r += floor_light * floor_part(eye, n, rough);
            from_c += floor_light * floor_part(eye, coat_n, coat_rough);
        }
    }
    var sum = (once * from_r + (again + matt) * from_n) * under_sheen + sheen * sheen_all * from_n;
    sum = (sum * under_coat + coat * coat_all * from_c) * shade * frame.sky.z;

    let a0 = rough * rough;
    let coat_a0 = coat_rough * coat_rough;
    let bounce = 1.0 + head_on * (1.0 / max(all, 0.05) - 1.0);
    for (var k = 0u; k < u32(frame.n.x); k++) {
        let light = lights[k];
        var l = light.at.xyz;
        var power = light.power.rgb;
        // Each sample stands for its part of the lamp, so its shine is that much wider.
        var wide = light.shape.x * 0.5;
        if light.at.w > 0.5 {
            l = light.at.xyz - v.at;
            let d2 = max(dot(l, l), 1e-8);
            l /= sqrt(d2);
            power /= d2;
            wide = min(wide / sqrt(d2), 1.0);
            let aim = dot(-l, light.toward.xyz);
            if light.at.w > 2.5 {
                power *= max(aim, 0.0);
            } else if light.at.w > 1.5 {
                let cone = light.toward.w;
                power *= smoothstep(0.0, max((1.0 - cone) * light.power.w, 1e-5), aim - cone);
            }
        }
        let nl = dot(n, l);
        if glass > 0.0 && nl < 0.0 && dot(own, l) < 0.0 {
            // A lamp behind the glass: as if it shone from the front, but through.
            let toward = l - 2.0 * nl * n;
            let h = normalize(toward + eye);
            let f = head_on + (1.0 - head_on) * pow(1.0 - max(dot(eye, h), 0.0), 5.0);
            let a = min(sqrt(a0 * a0 + wide * wide + 1e-6), 1.0);
            let part = color * (1.0 - metal) * glass * (1.0 - f) * shine(a, max(dot(n, h), 0.0), -nl, nv);
            sum += part * -nl * under_sheen * under_coat * power * lit(k, v.at, face, l);
            continue;
        }
        let coat_nl = dot(coat_n, l);
        if (nl <= 0.0 && (coat == 0.0 || coat_nl <= 0.0)) || dot(own, l) <= 0.0 || max(power.r, max(power.g, power.b)) <= 0.0 { continue; }
        let reaches = lit(k, v.at, face, l);
        if reaches <= 0.0 { continue; }
        let h = normalize(l + eye);
        let f = pow(1.0 - max(dot(eye, h), 0.0), 5.0);
        var out = vec3f(0.0);
        if nl > 0.0 {
            let nh = max(dot(n, h), 0.0);
            let a = min(sqrt(a0 * a0 + wide * wide + 1e-6), 1.0);
            let soft = grazed(own, n, l);
            out = (head_on + (1.0 - head_on) * f) * shine(a, nh, nl, nv) * bounce + matt / PI * soft;
            let sa = 1.0 / max(sheen_rough * sheen_rough, 0.0005);
            let cloth = (2.0 + sa) * pow(max(1.0 - nh * nh, 0.0), sa * 0.5) / (2.0 * PI) / (4.0 * (nl + nv - nl * nv));
            out = (out * under_sheen + sheen * cloth * soft) * nl * under_coat;
        }
        if coat > 0.0 && coat_nl > 0.0 {
            let a = min(sqrt(coat_a0 * coat_a0 + wide * wide + 1e-6), 1.0);
            out += coat * (0.04 + 0.96 * f) * shine(a, max(dot(coat_n, h), 0.0), coat_nl, coat_nv) * coat_nl;
        }
        sum += out * power * reaches;
    }
    sum += glow.rgb * glow_t * under_coat;
    // One subframe may take away more than it has, the sum of all does not.
    sum = clamp(sum, vec3f(-60000.0), vec3f(60000.0));
    return Look(sum, enters * glass * under_sheen * under_coat, n, own, eye, rough);
}

@fragment
fn fs(v: V, @builtin(front_facing) front: bool) -> @location(0) vec4f {
    return vec4f(look(v, front, 0.0).light, 1.0);
}

struct Behind {
    light: vec3f,
    // For each colour, how much of the background is seen.
    open: vec3f,
}

fn seen(place: vec2f) -> Behind {
    let uv = place * vec2f(0.5, -0.5) + 0.5;
    return Behind(textureSampleLevel(behind_light, smooth_sampler, uv, 0.0).rgb,
        textureSampleLevel(behind_open, smooth_sampler, uv, 0.0).rgb);
}

const STEPS = 16;

// What a ray meets that leaves the glass at `at` towards `l`: steps along its line in the
// picture until something lies in front of it.
fn meets(at: vec3f, l: vec3f, glass: f32, jitter: f32, rough: f32) -> Behind {
    let start = frame.clip * vec4f(at, 1.0);
    let way = frame.clip * vec4f(l, 0.0);
    let a = start.xyz / start.w;
    // Where it is infinitely far away.
    var end = way;
    if frame.eye.w > 0.5 {
        if way.z >= 0.0 { return seen(a.xy); }
        end = start - way * (start.z / way.z);
    } else if way.w <= 1e-6 { return seen(a.xy); }
    let b = end.xyz / end.w;
    let line = b - a;
    let size = frame.sample.yz;
    if length(line.xy * size) < 1.0 { return seen(a.xy); }
    // It cannot be followed beyond the sides of the picture.
    var last = 1.0;
    for (var k = 0; k < 2; k++) {
        if b[k] > 1.0 { last = min(last, (1.0 - a[k]) / line[k]); }
        if b[k] < -1.0 { last = min(last, (-1.0 - a[k]) / line[k]); }
    }
    let inside = last >= 1.0;
    last = clamp(last, 0.0, 1.0);
    let step = last / f32(STEPS);
    var before = 0.0;
    var was_under = false;
    var free = 0.0;
    var depth = depth_at(a.xy);
    let near_enough = abs(line.z) * step * 0.25;
    for (var i = 0; i <= STEPS; i++) {
        let t = min((f32(i) + jitter) * step, last);
        // Where it would meet the surface that was seen at the last step, if that goes on.
        if !was_under && depth > 0.0 && depth < glass && line.z < 0.0 {
            let there = (depth - a.z) / line.z;
            if there >= before && there < t && abs(depth_at(a.xy + line.xy * there) - depth) <= near_enough * 0.1 {
                return seen(a.xy + line.xy * there);
            }
        }
        let old = depth;
        depth = depth_at(a.xy + line.xy * t);
        let under = depth > 0.0 && depth < glass && depth >= a.z + line.z * t;
        // It went into this surface while something nearer hid that place.
        if under && was_under && old - depth > near_enough { return seen(a.xy + line.xy * t); }
        if under && !was_under {
            var low = before;
            var high = t;
            for (var k = 0; k < 5; k++) {
                let middle = (low + high) * 0.5;
                if gap(a + line * middle, glass) >= 0.0 { high = middle; } else { low = middle; }
            }
            // Far under a surface, the ray went past its edge and behind it instead.
            if gap(a + line * high, glass) <= near_enough { return seen(a.xy + line.xy * high); }
        }
        if !under { free = t; }
        was_under = under;
        before = t;
    }
    // It went behind something and never came out again. What it meets there is not in the
    // picture, but most likely goes on from where it was last seen.
    if was_under { return seen(a.xy + line.xy * free); }
    if !inside {
        let side = a + line * last;
        // What hides the place there is nearer than the glass, so it cannot be behind it.
        if depth_at(side.xy) >= glass { return seen(a.xy); }
        return seen(side.xy);
    }
    if frame.sky.w > 0.5 {
        let level = rough * (frame.n.y - 1.0) * 0.5;
        return Behind(textureSampleLevel(sky_shine, smooth_sampler, turned(l), level).rgb * frame.sky.z, vec3f(0.0));
    }
    return Behind(vec3f(0.0), vec3f(1.0));
}

fn depth_at(place: vec2f) -> f32 {
    let size = frame.sample.yz;
    let pixel = clamp(vec2i((place * vec2f(0.5, -0.5) + 0.5) * size), vec2i(0), vec2i(size) - 1);
    return max(textureLoad(solid_depth, pixel, 0), textureLoad(next_depth, pixel, 0));
}

// How far a point is under the surface that is seen there, or -1 in front of it.
fn gap(p: vec3f, glass: f32) -> f32 {
    let depth = depth_at(p.xy);
    // Things nearer than the glass are not behind it.
    if depth <= 0.0 || depth >= glass || depth < p.z { return -1.0; }
    return depth - p.z;
}

struct Glass {
    @location(0) light: vec4f,
    @location(1) open: vec4f,
}

@fragment
fn fs_glass(v: V, @builtin(front_facing) front: bool) -> Glass {
    let i = v.draw;
    let clear_ = draws[i].clear;
    let part = clear_.x * textureSampleBias(t_clear, s_clear, place(i, 10u, v.uv), frame.n.z).r;
    let depth = clear_.y * textureSampleBias(t_thick, s_thick, place(i, 11u, v.uv), frame.n.z).g * size_of(i);
    let own = look(v, front, part);
    if max(own.clear.r, max(own.clear.g, own.clear.b)) <= 0.0 { return Glass(vec4f(own.light, 1.0), vec4f(0.0)); }
    let n = own.normal;
    let a = own.rough * own.rough;
    let s = select(-1.0, 1.0, n.z >= 0.0);
    let q = -1.0 / (s + n.z);
    let x = vec3f(1.0 + s * n.x * n.x * q, s * n.x * n.y * q, -s * n.x);
    let y = vec3f(n.x * n.y * q, s + n.y * n.y * q, -n.y);
    let taps = select(1u, 4u, own.rough > 0.02);
    let noise = vec3f(fleck(i, v.clip.xy, 0.0), fleck(i, v.clip.yx + 31.0, 0.0), fleck(i, v.clip.xy + 89.0, 0.0));
    var light = vec3f(0.0);
    var open = vec3f(0.0);
    for (var k = 0u; k < taps; k++) {
        // Evenly spread over all taps of all subframes (Roberts 2018).
        let number = frame.sample.w * f32(taps) + f32(k);
        let u = fract(noise + number * vec3f(0.8191725134, 0.6710436067, 0.5497004779));
        var h = n;
        if taps > 1u {
            // A tiny facet of the rough surface.
            let z = sqrt((1.0 - u.x) / (1.0 + (a * a - 1.0) * u.x));
            let r = sqrt(max(1.0 - z * z, 0.0));
            h = normalize(x * (r * cos(2.0 * PI * u.y)) + y * (r * sin(2.0 * PI * u.y)) + n * z);
        }
        // It leaves on the other side as a mirror image of the reflection.
        var out = reflect(-own.eye, h);
        let up = dot(out, n);
        out = normalize(out - n * (up + abs(up)));
        var at = v.at;
        var fades = vec3f(1.0);
        if depth > 0.0 {
            // On the way through a plate as thick as this place.
            let in_ = refract(-own.eye, n, 1.0 / clear_.w);
            let long = depth / max(-dot(in_, own.own), 0.2);
            at += in_ * long;
            fades = exp(-draws[i].absorb.rgb * long);
        }
        let there = meets(at, out, v.clip.z, u.z, own.rough);
        light += there.light * fades;
        // The background has display colours, which a tint changes by about this power.
        open += there.open * pow(fades, vec3f(1.0 / 2.2));
    }
    light = own.light + own.clear * light / f32(taps);
    open *= pow(own.clear, vec3f(1.0 / 2.2)) / f32(taps);
    return Glass(vec4f(min(light, vec3f(60000.0)), 1.0), vec4f(open, 1.0));
}

// Where nothing solid is, the background is seen.
@fragment
fn fs_open(@builtin(position) at: vec4f) -> @location(0) vec4f {
    return vec4f(vec3f(1.0 - textureLoad(now, vec2i(at.xy), 0).a), 1.0);
}

struct Far {
    @builtin(position) clip: vec4f,
    @location(0) aside: vec2f,
}

@vertex
fn vs_sky(@builtin(vertex_index) i: u32) -> Far {
    let p = vec2f(f32(i32(i & 1u) * 4 - 1), f32(i32(i >> 1u) * 4 - 1));
    return Far(vec4f(p, 0.0, 1.0), p * vec2f(frame.right.w, frame.up.w));
}

@fragment
fn fs_sky(v: Far) -> @location(0) vec4f {
    let d = normalize(frame.right.xyz * v.aside.x + frame.up.xyz * v.aside.y - frame.back.xyz);
    return vec4f(textureSampleLevel(sky_shine, smooth_sampler, turned(d), 0.0).rgb * frame.sky.z, 1.0);
}

// Adds a subframe to the sum of those before it.
@group(0) @binding(0) var before: texture_2d<f32>;
@group(0) @binding(1) var now: texture_2d<f32>;

@vertex
fn vs_add(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
    return vec4f(f32(i32(i & 1u) * 4 - 1), f32(i32(i >> 1u) * 4 - 1), 0.0, 1.0);
}

@fragment
fn fs_add(@builtin(position) at: vec4f) -> @location(0) vec4f {
    let p = vec2i(at.xy);
    return textureLoad(before, p, 0) + textureLoad(now, p, 0);
}
