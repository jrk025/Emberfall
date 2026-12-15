// The last touches on the lit world (see glow.rs): what is bright and
// colorful shines softly on what is around it.

struct Look {
    strength: f32,  // how much of the glow is added
    corners: f32,   // how much darker the corners of the picture are
    _pad: vec2<f32>,
};

@group(0) @binding(0) var<uniform> look: Look;
@group(0) @binding(1) var smooth_sampler: sampler;
@group(0) @binding(2) var source: texture_2d<f32>;
@group(0) @binding(3) var halo: texture_2d<f32>;

struct VertexOut {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

// One triangle that covers the whole target.
@vertex
fn vs_main(@builtin(vertex_index) vertex: u32) -> VertexOut {
    let corner = vec2<f32>(f32((vertex << 1u) & 2u), f32(vertex & 2u));
    var out: VertexOut;
    out.position = vec4<f32>(corner.x * 2.0 - 1.0, 1.0 - corner.y * 2.0, 0.0, 1.0);
    out.uv = corner;
    return out;
}

fn taken(uv: vec2<f32>) -> vec3<f32> {
    return textureSampleLevel(source, smooth_sampler, uv, 0.0).rgb;
}

// What shines in `color`: flames, lava and spells are bright and colorful;
// bright stone and steel hardly shine, nor does blood. White-hot wicks do.
fn shining(color: vec3<f32>) -> vec3<f32> {
    let most = max(color.r, max(color.g, color.b));
    let least = min(color.r, min(color.g, color.b));
    let colorful = (most - least) / max(most, 0.001);
    let blood = step(color.b, color.r) * (1.0 - smoothstep(0.15, 0.40, color.g / max(color.r, 0.001)));
    let strong = mix(0.35 * smoothstep(0.85, 1.0, most), 1.0, smoothstep(0.35, 0.8, colorful));
    return color * smoothstep(0.42, 0.95, most) * strong * (1.0 - 0.75 * blood);
}

// The first, half as big picture: only what shines.
@fragment
fn fs_pick(in: VertexOut) -> @location(0) vec4<f32> {
    let step = 0.5 / vec2<f32>(textureDimensions(source));
    var sum = shining(taken(in.uv + step * vec2<f32>(-1.0, -1.0)));
    sum += shining(taken(in.uv + step * vec2<f32>(1.0, -1.0)));
    sum += shining(taken(in.uv + step * vec2<f32>(-1.0, 1.0)));
    sum += shining(taken(in.uv + step * vec2<f32>(1.0, 1.0)));
    return vec4<f32>(sum * 0.25, 1.0);
}

// Half as big again, and a little softer.
@fragment
fn fs_shrink(in: VertexOut) -> @location(0) vec4<f32> {
    let step = 1.0 / vec2<f32>(textureDimensions(source));
    var sum = taken(in.uv) * 4.0;
    sum += taken(in.uv + step * vec2<f32>(-1.0, -1.0));
    sum += taken(in.uv + step * vec2<f32>(1.0, -1.0));
    sum += taken(in.uv + step * vec2<f32>(-1.0, 1.0));
    sum += taken(in.uv + step * vec2<f32>(1.0, 1.0));
    return vec4<f32>(sum / 8.0, 1.0);
}

// Back to twice the size; added to what is there.
@fragment
fn fs_grow(in: VertexOut) -> @location(0) vec4<f32> {
    let step = 1.0 / vec2<f32>(textureDimensions(source));
    var sum = vec3<f32>(0.0);
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let weight = f32((2 - abs(x)) * (2 - abs(y)));
            sum += taken(in.uv + step * vec2<f32>(f32(x), f32(y))) * weight;
        }
    }
    return vec4<f32>(sum / 16.0, 1.0);
}

// The finished picture.
@fragment
fn fs_finish(in: VertexOut) -> @location(0) vec4<f32> {
    let world = textureLoad(source, vec2<i32>(in.position.xy), 0).rgb;
    let around = textureSampleLevel(halo, smooth_sampler, in.uv, 0.0).rgb;
    // Light in the air: seen against the dark, not on what is bright itself.
    let most = clamp(max(world.r, max(world.g, world.b)), 0.0, 1.0);
    var color = world + around * look.strength * (1.0 - 0.85 * most);
    // What is brighter than the screen can show gets there softly.
    let knee = 0.85;
    let over = max(color - knee, vec3<f32>(0.0));
    color = min(color, vec3<f32>(knee)) + (1.0 - knee) * (1.0 - exp(-over / (1.0 - knee)));
    let from_middle = in.uv - 0.5;
    color *= 1.0 - look.corners * smoothstep(0.12, 0.5, dot(from_middle, from_middle));
    // A grain too fine to be seen hides the steps in dark slopes of light.
    let grain = fract(52.9829189 * fract(dot(floor(in.position.xy), vec2<f32>(0.06711056, 0.00583715))));
    return vec4<f32>(color + (grain - 0.5) / 255.0, 1.0);
}
