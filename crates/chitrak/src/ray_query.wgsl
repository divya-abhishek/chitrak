enable wgpu_ray_query;

@group(0) @binding(0) var scene: acceleration_structure;
@group(0) @binding(1) var<storage, read_write> hits: array<vec2f>;

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) id: vec3u) {
    let p = (vec2f(id.xy) + 0.5) / 64.0 * 2.0 - 1.0;
    var query: ray_query;
    rayQueryInitialize(&query, scene, RayDesc(0u, 0xffu, 0.0, 100.0, vec3f(p, -1.0), vec3f(0.0, 0.0, 1.0)));
    while rayQueryProceed(&query) {}
    let hit = rayQueryGetCommittedIntersection(&query);
    var answer = vec2f(0.0);
    if hit.kind != RAY_QUERY_INTERSECTION_NONE {
        answer = vec2f(1.0, hit.t);
    }
    hits[id.y * 64u + id.x] = answer;
}
