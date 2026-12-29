// The shadow map's casters: depth only. `m` takes a mesh's point to the map's clip space
// (parallel), `cut` is the section plane in the mesh's coordinates: above 0 is cut away.
struct Out {
    @builtin(position) clip: vec4<f32>,
    @location(0) cut: f32,
};

@vertex
fn vs_caster(
    @location(0) pos: vec3<f32>,
    @location(4) m0: vec4<f32>,
    @location(5) m1: vec4<f32>,
    @location(6) m2: vec4<f32>,
    @location(7) m3: vec4<f32>,
    @location(8) cut: vec4<f32>,
) -> Out {
    var out: Out;
    out.clip = mat4x4<f32>(m0, m1, m2, m3) * vec4<f32>(pos, 1.0);
    out.cut = dot(cut, vec4<f32>(pos, 1.0));
    return out;
}

@fragment
fn fs_caster(in: Out) {
    if (in.cut > 0.0) {
        discard;
    }
}
