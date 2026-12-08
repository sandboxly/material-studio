
@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    if (f32(id.x) >= u.size.x || f32(id.y) >= u.size.y) { return; }
    let uv = (vec2<f32>(id.xy) + 0.5) / u.size;
    textureStore(dst, vec2<i32>(id.xy), shade(uv, vec2<i32>(id.xy)));
}
