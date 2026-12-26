// Copies an offscreen image (e.g. the classic 640x480 picture) onto a
// rectangle of the window, as sharp as it gets (see blit.rs).

struct Params {
    target_size: vec2<f32>,
    _pad: vec2<f32>,
    dest: vec4<f32>,  // x, y, width, height in target pixels
};

@group(0) @binding(0) var<uniform> params: Params;
@group(0) @binding(1) var source: texture_2d<f32>;
@group(0) @binding(2) var source_sampler: sampler;

struct VertexOut {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) vertex: u32) -> VertexOut {
    let corner = vec2<f32>(f32(vertex & 1u), f32((vertex >> 1u) & 1u));
    let pixel = params.dest.xy + corner * params.dest.zw;
    var out: VertexOut;
    out.position = vec4<f32>(
        pixel.x / params.target_size.x * 2.0 - 1.0,
        1.0 - pixel.y / params.target_size.y * 2.0,
        0.0,
        1.0,
    );
    out.uv = corner;
    return out;
}

@fragment
fn fs_main(in: VertexOut) -> @location(0) vec4<f32> {
    // Each pixel of the picture stays a sharp block: only where two blocks
    // meet within one pixel of the window are they mixed.
    let size = vec2<f32>(textureDimensions(source));
    let at = in.uv * size;
    let seam = floor(at + 0.5);
    let across = clamp((at - seam) / fwidth(at), vec2<f32>(-0.5), vec2<f32>(0.5));
    return textureSample(source, source_sampler, (seam + across) / size);
}
