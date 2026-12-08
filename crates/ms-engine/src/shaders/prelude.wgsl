struct Uniforms { size: vec2<f32>, pass_index: f32, _pad: f32, p: array<vec4<f32>, 32> };
@group(0) @binding(0) var<uniform> u: Uniforms;
@group(0) @binding(1) var dst: texture_storage_2d<rgba16float, write>;
@group(0) @binding(2) var in0: texture_2d<f32>;
@group(0) @binding(3) var in1: texture_2d<f32>;
@group(0) @binding(4) var in2: texture_2d<f32>;

fn P(i: u32) -> f32 { return u.p[i / 4u][i % 4u]; }
fn PC(i: u32) -> vec4<f32> { return vec4<f32>(P(i), P(i + 1u), P(i + 2u), P(i + 3u)); }
fn gray(v: f32) -> vec4<f32> { return vec4<f32>(v, v, v, 1.0); }

// Euclidean modulo: all sampling wraps so that every node output tiles.
fn wrapi(c: vec2<i32>, d: vec2<i32>) -> vec2<i32> { return ((c % d) + d) % d; }

fn load0(c: vec2<i32>) -> vec4<f32> { let d = vec2<i32>(textureDimensions(in0)); return textureLoad(in0, wrapi(c, d), 0); }
fn load1(c: vec2<i32>) -> vec4<f32> { let d = vec2<i32>(textureDimensions(in1)); return textureLoad(in1, wrapi(c, d), 0); }
fn load2(c: vec2<i32>) -> vec4<f32> { let d = vec2<i32>(textureDimensions(in2)); return textureLoad(in2, wrapi(c, d), 0); }

// Manual bilinear: rgba16float is not filterable on every adapter and we need wrapping.
fn sample0(uv: vec2<f32>) -> vec4<f32> {
    let d = vec2<f32>(textureDimensions(in0));
    let t = uv * d - 0.5;
    let i = floor(t);
    let f = t - i;
    let c = vec2<i32>(i);
    let a = mix(load0(c), load0(c + vec2<i32>(1, 0)), f.x);
    let b = mix(load0(c + vec2<i32>(0, 1)), load0(c + vec2<i32>(1, 1)), f.x);
    return mix(a, b, f.y);
}

// PCG2D: integer hash, so random patterns match across GPU vendors.
fn pcg2d(a: vec2<u32>) -> vec2<u32> {
    var v = a * 1664525u + 1013904223u;
    v.x += v.y * 1664525u;
    v.y += v.x * 1664525u;
    v = v ^ (v >> vec2<u32>(16u));
    v.x += v.y * 1664525u;
    v.y += v.x * 1664525u;
    v = v ^ (v >> vec2<u32>(16u));
    return v;
}
fn hash22(c: vec2<i32>, seed: u32) -> vec2<f32> {
    let h = pcg2d(vec2<u32>(c) + vec2<u32>(seed * 7919u, seed * 104729u));
    return vec2<f32>(h) / 4294967295.0;
}
