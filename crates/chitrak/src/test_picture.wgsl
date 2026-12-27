// The doctor test picture: maths, texture filtering, exact colour and depth.
@group(0) @binding(0) var pattern: texture_2d<f32>;
@group(0) @binding(1) var smooth_sampler: sampler;

@vertex
fn vs_back(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
    let p = vec2f(f32((i << 1u) & 2u), f32(i & 2u));
    return vec4f(p * 2.0 - 1.0, 1.0, 1.0);
}

@fragment
fn fs_back(@builtin(position) pos: vec4f) -> @location(0) vec4f {
    let cell = vec2u(pos.xy) / 256u;
    let p = fract(pos.xy / 256.0); // 0..1 inside each quarter
    if cell.x == 0u && cell.y == 0u {
        // A lit ball on a gradient.
        let q = p * 2.4 - 1.2;
        let r2 = dot(q, q);
        if r2 < 1.0 {
            let n = vec3f(q.x, -q.y, sqrt(1.0 - r2));
            let l = normalize(vec3f(-0.5, 0.7, 0.6));
            let h = normalize(l + vec3f(0.0, 0.0, 1.0));
            let shade = 0.08 + 0.7 * max(dot(n, l), 0.0);
            return vec4f(vec3f(0.3, 0.6, 0.9) * shade + pow(max(dot(n, h), 0.0), 40.0) * 0.5, 1.0);
        }
        return vec4f(p.x, p.y, 0.25, 1.0);
    }
    if cell.y == 0u {
        // Waves and an exponential fall-off.
        let q = p - 0.5;
        let w = 0.5 + 0.5 * sin(length(q) * 60.0 + atan2(q.y, q.x + 0.0001) * 3.0);
        return vec4f(w, w * exp(-4.0 * length(q)), cos(p.x * 6.0) * 0.5 + 0.5, 1.0);
    }
    if cell.x == 0u {
        return vec4f(textureSampleLevel(pattern, smooth_sampler, p, 0.0).rgb, 1.0);
    }
    if p.x > 0.5 && p.y > 0.5 {
        return vec4f(1.0, 90.0 / 255.0, 0.0, 1.0); // #FF5A00
    }
    return vec4f(vec3f(smoothstep(0.1, 0.9, p.x * p.y)), 1.0);
}

struct Solid {
    @builtin(position) pos: vec4f,
    @location(0) colour: vec3f,
}

// Two triangles that pass through each other around the middle.
@vertex
fn vs_solid(@builtin(vertex_index) i: u32) -> Solid {
    var p = array<vec3f, 6>(
        vec3f(-0.4, -0.31, 0.2), vec3f(0.42, 0.03, 0.8), vec3f(-0.37, 0.35, 0.2),
        vec3f(0.4, -0.33, 0.2), vec3f(0.39, 0.37, 0.2), vec3f(-0.43, 0.01, 0.8),
    );
    var c = array<vec3f, 6>(
        vec3f(1.0, 0.1, 0.1), vec3f(1.0, 0.9, 0.1), vec3f(0.6, 0.0, 0.5),
        vec3f(0.1, 0.2, 1.0), vec3f(0.1, 1.0, 0.9), vec3f(0.0, 0.5, 0.1),
    );
    return Solid(vec4f(p[i], 1.0), c[i]);
}

@fragment
fn fs_solid(s: Solid) -> @location(0) vec4f {
    return vec4f(s.colour, 1.0);
}
