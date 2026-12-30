// Work that is done once per scene: smaller copies of pictures, and the sky
// blurred for every roughness.
struct Job {
    // Face of the cube, roughness, side of the source cube, 0 shine 1 matt.
    n: vec4f,
}
@group(0) @binding(0) var<uniform> job: Job;
@group(0) @binding(1) var smooth_sampler: sampler;
@group(0) @binding(2) var flat_picture: texture_2d<f32>;
@group(0) @binding(3) var cube: texture_cube<f32>;

const PI = 3.14159265359;

struct V {
    @builtin(position) clip: vec4f,
    @location(0) uv: vec2f,
}

@vertex
fn vs(@builtin(vertex_index) i: u32) -> V {
    let p = vec2f(f32(i32(i & 1u) * 4 - 1), f32(i32(i >> 1u) * 4 - 1));
    return V(vec4f(p, 0.0, 1.0), vec2f(p.x, -p.y) * 0.5 + 0.5);
}

@fragment
fn half_size(v: V) -> @location(0) vec4f {
    return textureSampleLevel(flat_picture, smooth_sampler, v.uv, 0.0);
}

fn direction(uv: vec2f) -> vec3f {
    let u = uv.x * 2.0 - 1.0;
    let w = uv.y * 2.0 - 1.0;
    switch i32(job.n.x) {
        case 0: { return normalize(vec3f(1.0, -w, -u)); }
        case 1: { return normalize(vec3f(-1.0, -w, u)); }
        case 2: { return normalize(vec3f(u, 1.0, w)); }
        case 3: { return normalize(vec3f(u, -1.0, -w)); }
        case 4: { return normalize(vec3f(u, -w, 1.0)); }
        default: { return normalize(vec3f(-u, -w, -1.0)); }
    }
}

@fragment
fn to_cube(v: V) -> @location(0) vec4f {
    let d = direction(v.uv);
    let uv = vec2f(atan2(d.z, d.x) / (2.0 * PI) + 0.5, acos(clamp(d.y, -1.0, 1.0)) / PI);
    // Mixes the pixels itself, because the first and the last column are neighbours.
    let size = vec2i(textureDimensions(flat_picture));
    let p = uv * vec2f(size) - 0.5;
    let i = vec2i(floor(p));
    let f = p - vec2f(i);
    var sum = vec3f(0.0);
    for (var k = 0; k < 4; k++) {
        let o = vec2i(k & 1, k >> 1u);
        let q = i + o;
        let at = vec2i((q.x % size.x + size.x) % size.x, clamp(q.y, 0, size.y - 1));
        let w = mix(1.0 - f, f, vec2f(o));
        sum += textureLoad(flat_picture, at, 0).rgb * w.x * w.y;
    }
    return vec4f(min(sum, vec3f(60000.0)), 1.0);
}

fn spread(i: u32, n: u32) -> vec2f {
    return vec2f((f32(i) + 0.5) / f32(n), f32(reverseBits(i)) * 2.3283064365386963e-10);
}

fn around(n: vec3f, v: vec3f) -> vec3f {
    let s = select(-1.0, 1.0, n.z >= 0.0);
    let a = -1.0 / (s + n.z);
    let b = n.x * n.y * a;
    return vec3f(1.0 + s * n.x * n.x * a, s * b, -s * n.x) * v.x
        + vec3f(b, s + n.y * n.y * a, -n.y) * v.y + n * v.z;
}

@fragment
fn blurred(v: V) -> @location(0) vec4f {
    let n = direction(v.uv);
    let matt = job.n.w > 0.5;
    if !matt && job.n.y == 0.0 {
        return vec4f(textureSampleLevel(cube, smooth_sampler, n, 0.0).rgb, 1.0);
    }
    let a = job.n.y * job.n.y;
    let count = select(384u, 1024u, matt);
    let texel = 4.0 * PI / (6.0 * job.n.z * job.n.z);
    var sum = vec3f(0.0);
    var weight = 0.0;
    for (var i = 0u; i < count; i++) {
        let x = spread(i, count);
        let phi = 2.0 * PI * x.y;
        var l: vec3f;
        var pdf: f32;
        var w = 1.0;
        if matt {
            let z = sqrt(1.0 - x.x);
            let r = sqrt(x.x);
            l = vec3f(r * cos(phi), r * sin(phi), z);
            pdf = z / PI;
        } else {
            let z = sqrt((1.0 - x.x) / (1.0 + (a * a - 1.0) * x.x));
            let r = sqrt(max(1.0 - z * z, 0.0));
            let h = vec3f(r * cos(phi), r * sin(phi), z);
            l = vec3f(2.0 * h.z * h.x, 2.0 * h.z * h.y, 2.0 * h.z * h.z - 1.0);
            // What the facets do not hide, seen from straight above. The usual w = l.z
            // loses up to half of the light near the horizon.
            w = select(0.0, 2.0 * l.z / (l.z + sqrt(l.z * l.z * (1.0 - a * a) + a * a)), l.z > 0.0);
            let d = z * z * (a * a - 1.0) + 1.0;
            pdf = a * a / (PI * d * d) * 0.25;
        }
        if w > 0.0 {
            let level = 0.5 * log2(1.0 / (f32(count) * max(pdf, 1e-6)) / texel) + 1.0;
            sum += textureSampleLevel(cube, smooth_sampler, around(n, l), max(level, 0.0)).rgb * w;
            weight += w;
        }
    }
    return vec4f(sum / weight, 1.0);
}

struct Ray {
    toward: vec4f,
    light: vec4f,
}
@group(0) @binding(4) var<storage, read> rays: array<Ray>;

// The weights that `under_matt` in world.wgsl gives to all directions.
@fragment
fn gathered(v: V) -> @location(0) vec4f {
    let n = direction(v.uv);
    var sum = vec4f(0.0);
    for (var i = 0u; i < arrayLength(&rays); i++) {
        sum += max(dot(n, rays[i].toward.xyz), 0.0) * rays[i].light;
    }
    // The sum for as many directions as one subframe has.
    return sum * job.n.y;
}

// How much light a surface reflects in all: x and y for shine (times the
// colour head on, plus), z for cloth. Across: the angle of view, down: roughness.
@fragment
fn reflected(v: V) -> @location(0) vec4f {
    let nv = v.uv.x;
    let a = max(v.uv.y * v.uv.y, 0.0005);
    let eye = vec3f(sqrt(1.0 - nv * nv), 0.0, nv);
    var out = vec3f(0.0);
    let count = 1024u;
    for (var i = 0u; i < count; i++) {
        let x = spread(i, count);
        let phi = 2.0 * PI * x.y;
        let z = sqrt((1.0 - x.x) / (1.0 + (a * a - 1.0) * x.x));
        let r = sqrt(max(1.0 - z * z, 0.0));
        let h = vec3f(r * cos(phi), r * sin(phi), z);
        let vh = max(dot(eye, h), 0.0);
        let nl = 2.0 * vh * h.z - eye.z;
        if nl > 0.0 {
            let ga = nl * sqrt(nv * nv * (1.0 - a * a) + a * a);
            let gb = nv * sqrt(nl * nl * (1.0 - a * a) + a * a);
            let g = 2.0 * nl * vh / ((ga + gb) * max(h.z, 1e-6));
            let f = pow(1.0 - vh, 5.0);
            out += vec3f((1.0 - f) * g, f * g, 0.0);
        }
        // Cloth, with directions spread evenly over the half sphere.
        let lz = x.x;
        let lr = sqrt(1.0 - lz * lz);
        let l = vec3f(lr * cos(phi), lr * sin(phi), lz);
        let half = normalize(l + eye);
        let sine = sqrt(max(1.0 - half.z * half.z, 0.0));
        let d = (2.0 + 1.0 / a) * pow(sine, 1.0 / a) / (2.0 * PI);
        out.z += d / (4.0 * (lz + nv - lz * nv)) * lz * 2.0 * PI;
    }
    out /= f32(count);
    return vec4f(out.xy, min(out.z, 1.0), 1.0);
}
