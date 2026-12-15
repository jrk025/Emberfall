// Draws one palette-index image as a rectangle on the screen.
//
// The image texture holds two 8-bit integers per pixel:
//   r = palette index, g = 1 if the pixel is opaque, 0 if transparent.
// The palette is a 256x1 color texture. Looking up the color in the shader
// (instead of converting to RGB on the CPU) keeps Diablo's palette tricks,
// such as palette-based lighting and color cycling, cheap.

struct Params {
    // Size of the render target in pixels.
    screen_size: vec2<f32>,
    // Top-left corner of the rectangle on screen, in pixels.
    dest_pos: vec2<f32>,
    // Size of the rectangle on screen, in pixels.
    dest_size: vec2<f32>,
    // Size of the image in texels.
    image_size: vec2<f32>,
};

@group(0) @binding(0) var<uniform> params: Params;
@group(0) @binding(1) var image: texture_2d<u32>;
@group(0) @binding(2) var palette: texture_2d<f32>;

struct VertexOut {
    @builtin(position) position: vec4<f32>,
    // Position inside the image, in texels.
    @location(0) texel: vec2<f32>,
};

// Two triangles making a rectangle, generated from the vertex number,
// so no vertex buffer is needed.
@vertex
fn vs_main(@builtin(vertex_index) index: u32) -> VertexOut {
    var corners = array<vec2<f32>, 6>(
        vec2(0.0, 0.0), vec2(1.0, 0.0), vec2(0.0, 1.0),
        vec2(0.0, 1.0), vec2(1.0, 0.0), vec2(1.0, 1.0),
    );
    let corner = corners[index];
    let pixel = params.dest_pos + corner * params.dest_size;
    // Pixels (y down) to clip space (-1..1, y up).
    let clip = vec2(pixel.x / params.screen_size.x * 2.0 - 1.0,
                    1.0 - pixel.y / params.screen_size.y * 2.0);
    var out: VertexOut;
    out.position = vec4(clip, 0.0, 1.0);
    out.texel = corner * params.image_size;
    return out;
}

@fragment
fn fs_main(in: VertexOut) -> @location(0) vec4<f32> {
    // Nearest-neighbor: take the texel the pixel center falls into.
    let max_texel = vec2<i32>(params.image_size) - vec2(1, 1);
    let texel = clamp(vec2<i32>(floor(in.texel)), vec2(0, 0), max_texel);
    let sample = textureLoad(image, texel, 0);
    if sample.g == 0u {
        discard;
    }
    return textureLoad(palette, vec2<i32>(i32(sample.r), 0), 0);
}
