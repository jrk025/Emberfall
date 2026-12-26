// Batched sprite drawing (see sprites.rs).
//
// Every instance is one rectangle. Depending on its mode it shows:
//   0: a paletted sprite from the atlas: index -> recolor table -> light
//      table -> palette color (optionally half see-through; color.a fades it),
//   1: a solid color,
//   2: an atlas image used as a mask, filled with the instance color (text),
//   3: a straight line across the rectangle, in the instance color (params.y:
//      bit 0 = rising (bottom-left to top-right), the rest the line width in
//      sixteenths of a unit; the rectangle has half a width of room around
//      the line's ends),
//   4: a paletted sprite that glides up or down: not snapped to whole pixels
//      in height but blended between them (color.r and .g: how much of its
//      first and last row is hidden, color.a fades it),
//   5: like 0, but lit by the light field where each pixel lies on the floor,
//   6, 7, 8: like 0, but lit along the foot of a wall along x, along y, or
//      of a corner of both,
//   9: like 5, for the tops of rocks,
//   10: like 5, for what stands on the floor: lit where its feet are,
//   11: a soft round spot in the instance color,
//   12: a torn wisp of smoke in the instance color (params.y: its own shape).
// The bits above those of the mode may describe a stain on the sprite (see
// stain.rs); then only the stain is drawn, with the sprite's light.
// What is lit by the field also looks raised: its bright spots are taken for
// bumps that catch the light on the side it comes from.
// Under the sky, modes 5 to 10 add the light field's light to the sky's and
// leave the light tables alone.

struct Globals {
    target_size: vec2<f32>,  // render target size in pixels
    view_offset: vec2<f32>,  // world position shown at the target's top-left
    view_scale: f32,         // target pixels per world pixel
    recolor: u32,            // a recolor table for everything (0: none)
    smoothed: u32,           // 1: smooth pictures
    _pad1: f32,
    sky: vec4<f32>,          // the sky's light; w = 0: there is no sky
    tall: vec4<f32>,         // pillars whose walls lamps light all the way up
};

@group(0) @binding(0) var<uniform> globals: Globals;
@group(1) @binding(0) var atlas: texture_2d<u32>;     // r = palette index, g = opaque
@group(1) @binding(1) var palette: texture_2d<f32>;   // 256 x 1 colors
@group(1) @binding(2) var remap: texture_2d<u32>;     // 256 x 80: light tables, then recolors
@group(1) @binding(3) var field: texture_2d<f32>;     // smooth light: brightness, then its color
@group(1) @binding(4) var stains: texture_2d<f32>;    // how thick stains are, 16 shapes in a row

const LIGHT_LEVELS: u32 = 16u;
// Points of the light field along one side of a pillar.
const FIELD_POINTS: f32 = 2.0;

struct Instance {
    @location(0) dest: vec4<f32>,    // x, y, width, height in world pixels
    @location(1) src: vec4<u32>,     // atlas x, y, width, height in texels
    @location(2) color: vec4<f32>,   // tint / solid color
    @location(3) params: vec2<u32>,  // mode and stain, shade (see Shade::packed in sprites.rs)
    @location(4) flags: u32,         // bit 0: a piece of the level
};

struct VertexOut {
    @builtin(position) position: vec4<f32>,
    @location(0) local: vec2<f32>,                       // texel position inside src
    @location(1) @interpolate(flat) src: vec4<u32>,
    @location(2) @interpolate(flat) color: vec4<f32>,
    @location(3) @interpolate(flat) params: vec2<u32>,
    // Lines: rectangle width and height, and half the line width, in pixels.
    @location(4) @interpolate(flat) line: vec3<f32>,
    @location(5) world: vec2<f32>,                       // position in world pixels
    @location(6) @interpolate(flat) stain: u32,          // 0: none
    @location(7) @interpolate(flat) flags: u32,
};

@vertex
fn vs_main(@builtin(vertex_index) vertex: u32, inst: Instance) -> VertexOut {
    // Triangle strip corners: (0,0) (1,0) (0,1) (1,1).
    let mode = inst.params.x & 15u;
    let corner = vec2<f32>(f32(vertex & 1u), f32((vertex >> 1u) & 1u));
    // Snap the top-left corner to a whole target pixel, so with zoom 2 every
    // texel is exactly a 2x2 block (no uneven 1- or 3-pixel-wide texels),
    // while positions still have full screen-pixel precision.
    let origin = round((inst.dest.xy - globals.view_offset) * globals.view_scale);
    var start = origin;
    var size = inst.dest.zw * globals.view_scale;
    var local = corner * vec2<f32>(inst.src.zw);
    if mode == 4u {
        // Cover every pixel it touches; `local` still tells the exact place.
        let top = (inst.dest.y - globals.view_offset.y) * globals.view_scale;
        start.y = floor(top);
        size.y = ceil(top + size.y) - start.y;
        local.y = (start.y + corner.y * size.y - top) / globals.view_scale;
    }
    let pixel = start + corner * size;
    let ndc = vec2<f32>(
        pixel.x / globals.target_size.x * 2.0 - 1.0,
        1.0 - pixel.y / globals.target_size.y * 2.0,
    );
    var out: VertexOut;
    out.position = vec4<f32>(ndc, 0.0, 1.0);
    out.local = local;
    out.src = inst.src;
    out.color = inst.color;
    out.params = vec2<u32>(mode, inst.params.y);
    out.stain = inst.params.x >> 4u;
    out.flags = inst.flags;
    out.line = vec3<f32>(0.0);
    out.world = inst.dest.xy + corner * inst.dest.zw;
    if mode == 3u {
        let size = inst.dest.zw * globals.view_scale;
        out.local = corner * size;
        let half_width = f32(inst.params.y >> 1u) / 16.0 * globals.view_scale * 0.5;
        out.line = vec3<f32>(size, half_width);
    }
    return out;
}

// The color of palette index `index` at the whole darkness level `light`.
fn at_level(index: u32, light: u32) -> vec4<f32> {
    let lit = textureLoad(remap, vec2<i32>(i32(index), i32(light)), 0).r;
    let shown = textureLoad(remap, vec2<i32>(i32(lit), i32(LIGHT_LEVELS + globals.recolor)), 0).r;
    return textureLoad(palette, vec2<i32>(i32(shown), 0), 0);
}

// The color of palette index `index`, shaded as `shade` says, at darkness
// `light` (0 to 15): between two levels it is a mix of both.
fn shaded_at(index: u32, shade: u32, light: f32) -> vec4<f32> {
    let recolor = shade & 0xffu;
    let recolored = textureLoad(remap, vec2<i32>(i32(index), i32(LIGHT_LEVELS + recolor)), 0).r;
    let level = u32(light);
    var color = at_level(recolored, level);
    let between = fract(light);
    if between > 0.0 {
        color = mix(color, at_level(recolored, min(level + 1u, LIGHT_LEVELS - 1u)), between);
    }
    if ((shade >> 16u) & 1u) == 1u {
        color.a = 0.5;
    }
    return color;
}

// The same at the darkness that `shade` itself says.
fn shaded(index: u32, shade: u32) -> vec4<f32> {
    let light = f32((shade >> 8u) & 0xffu) + f32((shade >> 17u) & 0xfu) / 16.0;
    return shaded_at(index, shade, light);
}

// The light field at `at`, in pillars: brightness, then the light's color.
fn field_at(at: vec2<f32>) -> vec4<f32> {
    let place = (at + 0.5) * FIELD_POINTS - 0.5;
    let first = vec2<i32>(floor(place));
    let part = fract(place);
    let last = vec2<i32>(textureDimensions(field)) - 1;
    let a = textureLoad(field, clamp(first, vec2<i32>(0), last), 0);
    let b = textureLoad(field, clamp(first + vec2<i32>(1, 0), vec2<i32>(0), last), 0);
    let c = textureLoad(field, clamp(first + vec2<i32>(0, 1), vec2<i32>(0), last), 0);
    let d = textureLoad(field, clamp(first + vec2<i32>(1, 1), vec2<i32>(0), last), 0);
    return mix(mix(a, b, part.x), mix(c, d, part.x), part.y);
}

// Where the light for this pixel is taken from, in pillars. Pillar (x, y)'s
// 64 x 32 floor box starts at ((x - y) * 32, (x + y) * 16).
fn lit_place(in: VertexOut) -> vec2<f32> {
    if in.params.x == 5u {
        let u = (in.world.x - 32.0) / 32.0;
        let v = (in.world.y - 16.0) / 16.0;
        return vec2<f32>(v + u, v - u) * 0.5;
    }
    if in.params.x == 9u {
        // As for a floor, but that high, and never off its own pillar.
        let row = f32((in.params.y >> 17u) & 0xffu);
        let height = f32((in.params.y >> 25u) & 0x7fu) * 4.0;
        let u = (in.world.x - 32.0) / 32.0;
        let v = clamp((in.world.y + height - 16.0) / 16.0, row - 1.0, row + 1.0);
        return vec2<f32>(v + u, v - u) * 0.5;
    }
    if in.params.x == 10u {
        let feet = f32((in.params.y >> 17u) & 0x3fffu) / 4.0;
        let u = (in.world.x - 32.0) / 32.0;
        let v = (feet - 16.0) / 16.0;
        return vec2<f32>(v + u, v - u) * 0.5;
    }
    // A wall: at its foot, right below this column of pixels. The foot runs
    // half a pillar in front of the wall's middle.
    let wall = vec2<f32>(
        f32((in.params.y >> 17u) & 0x7fu),
        f32((in.params.y >> 24u) & 0x7fu),
    );
    let across = (in.world.x - 32.0) / 32.0; // x - y
    let along_x = in.params.x == 6u || (in.params.x == 8u && across < wall.x - wall.y);
    if along_x {
        return vec2<f32>(wall.y + 0.5 + across, wall.y);
    }
    return vec2<f32>(wall.x, wall.x + 0.5 - across);
}

// Where the light on `place` comes from, as a direction on the screen: longer
// the clearer it is, at most 1.
fn toward_light(place: vec2<f32>) -> vec2<f32> {
    let x = field_at(place + vec2<f32>(0.6, 0.0)).r - field_at(place - vec2<f32>(0.6, 0.0)).r;
    let y = field_at(place + vec2<f32>(0.0, 0.6)).r - field_at(place - vec2<f32>(0.0, 0.6)).r;
    let toward = vec2<f32>(x - y, (x + y) * 0.5);
    return toward / (length(toward) + 0.06);
}

// How bright the picture itself is at texel `at` of the sprite, or `other`
// where it has none.
fn painted(in: VertexOut, at: vec2<i32>, other: f32) -> f32 {
    let inside = clamp(at, vec2<i32>(0), vec2<i32>(in.src.zw) - 1);
    let texel = textureLoad(atlas, vec2<i32>(in.src.xy) + inside, 0);
    if texel.g == 0u {
        return other;
    }
    return dot(shaded_at(texel.r, in.params.y & 0xffu, 0.0).rgb, vec3<f32>(0.30, 0.59, 0.11));
}

// How much of the light from `toward` falls on texel `at`, whose color in
// full light is `color`: more than 1 where the picture rises against it.
fn facing(in: VertexOut, at: vec2<i32>, color: vec3<f32>, toward: vec2<f32>) -> f32 {
    let here = dot(color, vec3<f32>(0.30, 0.59, 0.11));
    let slope = vec2<f32>(
        painted(in, at + vec2<i32>(1, 0), here) - painted(in, at - vec2<i32>(1, 0), here),
        painted(in, at + vec2<i32>(0, 1), here) - painted(in, at - vec2<i32>(0, 1), here),
    );
    var light = 1.0 - 1.5 * dot(slope, toward);
    if in.params.x == 10u {
        // Bodies are round.
        light += 0.28 * toward.x * (in.local.x / f32(in.src.z) * 2.0 - 1.0);
    }
    return clamp(light, 0.65, 1.4);
}

// How much of a light's color is that of fire: 1 for flames, 0 for white.
fn warmth(light: vec4<f32>) -> f32 {
    return clamp((light.g - light.a) / 0.55, 0.0, 1.0);
}

// How much `color` is light itself: flames, lava, windows, open doors and
// what their light falls on are painted in strong yellows and oranges. Pure
// red is blood.
fn glow(color: vec3<f32>) -> f32 {
    let strong = (color.r - color.b) / max(color.r, 0.01);
    let blood = 1.0 - smoothstep(0.22, 0.40, color.g / max(color.r, 0.01));
    return (1.0 - blood) * smoothstep(0.58, 0.75, strong) * smoothstep(0.3, 0.5, color.r);
}

// How much of a lamp's light gets up to this pixel, whose light is taken from
// `place` on the ground: none to the roofs, but up the tall walls (the
// Cathedral's), fading slowly.
fn lamp_height(in: VertexOut, place: vec2<f32>) -> f32 {
    let above = (place.x + place.y) * 16.0 + 16.0 - in.world.y;
    let t = globals.tall;
    let tall = all(place >= t.xy) && all(place <= t.zw) && t.z > 0.0;
    return 1.0 - smoothstep(16.0, select(64.0, 360.0, tall), above);
}

// A gliding sprite: the mix of the texels that this pixel covers.
fn glide(in: VertexOut) -> vec4<f32> {
    let half = 0.5 / globals.view_scale;
    let top = max(in.local.y - half, in.color.r);
    let bottom = min(in.local.y + half, f32(in.src.w) - in.color.g);
    let x = clamp(i32(floor(in.local.x)), 0, i32(in.src.z) - 1);
    var sum = vec3<f32>(0.0);
    var covered = 0.0;
    for (var y = i32(floor(top)); f32(y) < bottom; y++) {
        let texel = textureLoad(atlas, vec2<i32>(in.src.xy) + vec2<i32>(x, y), 0);
        if texel.g != 0u {
            let part = min(f32(y + 1), bottom) - max(f32(y), top);
            sum += shaded(texel.r, in.params.y).rgb * part;
            covered += part;
        }
    }
    if covered <= 0.0 {
        return vec4<f32>(0.0);
    }
    let see_through = select(1.0, 0.5, ((in.params.y >> 16u) & 1u) == 1u);
    return vec4<f32>(sum / covered, min(covered * globals.view_scale, 1.0) * see_through * in.color.a);
}

// How thick the stain on this sprite is at texel `at`, from 0 to 1.
fn stain_at(in: VertexOut, at: vec2<f32>) -> f32 {
    // From the stain's middle, in world pixels.
    let away = at - (round(in.color.rg * 255.0) - 128.0);
    let plane = in.stain & 3u;
    let turn = (in.stain >> 9u) & 31u;
    let radius = f32(((in.stain >> 14u) & 31u) + 1u) * 0.06;
    var place: vec2<f32>;
    if plane == 0u {
        // On the floor, in pillars.
        let u = away.x / 32.0;
        let v = away.y / 16.0;
        let flat = vec2<f32>(v + u, v - u) * 0.5;
        let angle = f32(turn) * 6.2831853 / 32.0;
        let way = vec2<f32>(cos(angle), sin(angle));
        place = vec2<f32>(dot(flat, way), dot(flat, vec2<f32>(-way.y, way.x))) / radius;
    } else {
        // Down the wall, whose foot goes down one pixel every two.
        let foot = select(-0.5, 0.5, plane == 1u) * away.x;
        let side = select(1.25, -1.25, (turn & 1u) == 1u);
        place = vec2<f32>(away.x * side, away.y - foot) / (radius * 36.0);
    }
    if dot(place, place) >= 1.0 {
        return 0.0;
    }
    let shape = (in.stain >> 2u) & 127u;
    let corner = vec2<i32>(i32(shape % 16u), i32(shape / 16u)) * 128;
    let point = (place * 0.5 + 0.5) * 128.0 - 0.5;
    let first = vec2<i32>(floor(point));
    let part = fract(point);
    let last = vec2<i32>(127);
    let a = textureLoad(stains, corner + clamp(first, vec2<i32>(0), last), 0).r;
    let b = textureLoad(stains, corner + clamp(first + vec2<i32>(1, 0), vec2<i32>(0), last), 0).r;
    let c = textureLoad(stains, corner + clamp(first + vec2<i32>(0, 1), vec2<i32>(0), last), 0).r;
    let d = textureLoad(stains, corner + clamp(first + vec2<i32>(1, 1), vec2<i32>(0), last), 0).r;
    return mix(mix(a, b, part.x), mix(c, d, part.x), part.y);
}

// A stain over texel `at` of the sprite, whose palette index is `index`.
fn stain(in: VertexOut, at: vec2<i32>, index: u32) -> vec4<f32> {
    let here = vec2<f32>(at) + 0.5;
    // What isn't there yet: its thickest points come first.
    let missing = 1.0 - f32((in.stain >> 22u) & 63u) / 63.0;
    let thick = (stain_at(in, here) - missing) / (1.0 - missing);
    if thick <= 0.02 {
        discard;
    }
    let dry = in.color.b;
    let kind = (in.stain >> 19u) & 7u;

    // The light there, as for the sprite itself.
    let plain = shaded_at(index, in.params.y, 0.0);
    if glow(plain.rgb) > 0.4 {
        discard; // lava and flames swallow it
    }
    var light = vec4<f32>(1.0);
    var raised = 1.0;
    var toward = vec2<f32>(0.0);
    if in.params.x >= 5u {
        let place = lit_place(in);
        light = field_at(place);
        toward = toward_light(place);
        raised = facing(in, at, plain.rgb, toward);
        light.r *= 1.0 + 0.45 * light.r * light.r * warmth(light);
    } else {
        let level = f32((in.params.y >> 8u) & 0xffu) + f32((in.params.y >> 17u) & 0xfu) / 16.0;
        light.r = 1.0 - level / f32(LIGHT_LEVELS - 1u);
    }

    // Thin, and thick.
    var thin = mix(vec3<f32>(0.47, 0.035, 0.02), vec3<f32>(0.32, 0.05, 0.03), dry);
    var deep = mix(vec3<f32>(0.30, 0.0, 0.005), vec3<f32>(0.17, 0.02, 0.015), dry);
    var wet = 1.0 - dry;
    var cover = mix(0.72, 0.95, smoothstep(0.0, 0.5, thick));
    if kind == 1u {
        thin = vec3<f32>(0.25, 0.04, 0.03);
        deep = vec3<f32>(0.11, 0.012, 0.015);
        wet *= 0.6;
    } else if kind == 2u {
        thin = mix(vec3<f32>(0.46, 0.50, 0.04), vec3<f32>(0.24, 0.25, 0.05), dry);
        deep = mix(vec3<f32>(0.32, 0.38, 0.02), vec3<f32>(0.13, 0.15, 0.03), dry);
    } else if kind == 3u {
        thin = vec3<f32>(0.12, 0.08, 0.07);
        deep = vec3<f32>(0.07, 0.05, 0.05);
        wet = 0.0;
    } else if kind == 4u {
        thin = vec3<f32>(0.42, 0.38, 0.30);
        deep = vec3<f32>(0.70, 0.65, 0.52);
        wet = 0.0;
    }
    // The stone shows through where it is thin.
    let stone = dot(plain.rgb, vec3<f32>(0.30, 0.59, 0.11));
    let rough = mix(0.6 + 1.5 * stone, 1.0, smoothstep(0.1, 0.8, thick) * 0.7);
    var color = mix(thin, deep, smoothstep(0.05, 0.7, thick)) * rough;

    // Its own surface: round at the edge, where it shines while it is wet.
    let slope = vec2<f32>(
        stain_at(in, here + vec2<f32>(1.0, 0.0)) - stain_at(in, here - vec2<f32>(1.0, 0.0)),
        stain_at(in, here + vec2<f32>(0.0, 1.0)) - stain_at(in, here - vec2<f32>(0.0, 1.0)),
    );
    let rising = clamp(-dot(slope, toward + vec2<f32>(0.0, -0.35)) * 1.6, -0.35, 1.0);
    color *= mix(raised, 1.0, 0.5 * thick) * (1.0 + 0.5 * rising);
    let shine = wet * smoothstep(0.25, 0.8, rising) * 0.30;
    var seen = (color + vec3<f32>(shine)) * light.r * light.gba;
    if kind == 3u {
        // It glows by itself until it is cold.
        let heat = (1.0 - dry) * smoothstep(0.0, 0.9, thick + 0.15 * (1.0 - dry));
        seen += mix(vec3<f32>(0.75, 0.10, 0.01), vec3<f32>(1.0, 0.50, 0.10), heat * heat) * heat;
    }
    if globals.recolor != 0u {
        seen = vec3<f32>(dot(seen, vec3<f32>(0.5, 0.4, 0.1)) * 1.3, 0.0, 0.0);
    }
    let edge = smoothstep(0.02, 0.14, thick);
    return vec4<f32>(seen, edge * cover * in.color.a * plain.a);
}

// Soft random patches, 0 to 1.
fn patches(at: vec2<f32>) -> f32 {
    let cell = floor(at);
    let part = smoothstep(vec2<f32>(0.0), vec2<f32>(1.0), at - cell);
    let a = chance(cell);
    let b = chance(cell + vec2<f32>(1.0, 0.0));
    let c = chance(cell + vec2<f32>(0.0, 1.0));
    let d = chance(cell + vec2<f32>(1.0, 1.0));
    return mix(mix(a, b, part.x), mix(c, d, part.x), part.y);
}

// Random, but always the same at the same place.
fn chance(at: vec2<f32>) -> f32 {
    let p = vec2<u32>(vec2<i32>(floor(at)));
    var n = p.x * 0x9E3779B1u ^ p.y * 0x85EBCA77u;
    n = (n ^ (n >> 15u)) * 0x2C1B3C6Du;
    n = (n ^ (n >> 12u)) * 0x297A2D39u;
    return f32((n ^ (n >> 15u)) & 0xffffu) / 65535.0;
}

// How thick a wisp of smoke is, in the pixels of the game's own pictures. It is
// torn, never round, and has few steps, as if it were painted.
fn smoke(in: VertexOut) -> f32 {
    let size = vec2<f32>(in.src.zw);
    let pixel = floor(in.local) + 0.5;
    let away = (pixel / size - 0.5) * 2.0;
    let own = f32(in.params.y) * 0.37;
    let torn = patches(pixel * vec2<f32>(0.30, 0.20) + own) * 0.6
        + patches(pixel * vec2<f32>(0.62, 0.45) + own * 1.7) * 0.4;
    let thick = clamp((torn - 0.25) * 2.0 - dot(away, away) * 0.9, 0.0, 1.0);
    return floor(thick * 4.0 + chance(pixel + own)) / 4.0 * f32(thick > 0.0);
}

@fragment
fn fs_main(in: VertexOut) -> @location(0) vec4<f32> {
    let mode = in.params.x;
    if mode == 1u {
        return in.color;
    }
    if mode == 4u {
        return glide(in);
    }
    if mode == 11u {
        let away = length(in.local - 0.5) * 2.0;
        return vec4<f32>(in.color.rgb, in.color.a * (1.0 - smoothstep(0.3, 1.0, away)));
    }
    if mode == 12u {
        return vec4<f32>(in.color.rgb, in.color.a * smoke(in));
    }
    if mode == 3u {
        // Keep pixels whose center is within half a line width of the line.
        let half = in.line.z;
        let rising = (in.params.y & 1u) == 1u;
        let a = vec2<f32>(half, select(half, in.line.y - half, rising));
        let b = vec2<f32>(in.line.x - half, select(in.line.y - half, half, rising));
        let ab = b - a;
        let t = clamp(dot(in.local - a, ab) / max(dot(ab, ab), 0.0001), 0.0, 1.0);
        if length(in.local - (a + t * ab)) > half {
            discard;
        }
        return in.color;
    }
    // Nearest-neighbor: take the texel the pixel center falls into.
    let max_texel = vec2<i32>(in.src.zw) - vec2<i32>(1, 1);
    let local = clamp(vec2<i32>(floor(in.local)), vec2<i32>(0, 0), max_texel);
    let texel = textureLoad(atlas, vec2<i32>(in.src.xy) + local, 0);
    let smoothing = globals.smoothed == 1u && mode != 2u && in.stain == 0u;
    var slope = Slope(local, 0.0);
    if smoothing {
        slope = slope_at(in, local);
    }
    if slope.share > 0.0 {
        // On a smoothed step: a mix of this texel and its neighbor's.
        let here = select(vec4<f32>(0.0), colored(in, local, texel.r), texel.g != 0u);
        let other_texel = textureLoad(atlas, vec2<i32>(in.src.xy) + slope.other, 0);
        let there = select(vec4<f32>(0.0), colored(in, slope.other, other_texel.r), other_texel.g != 0u);
        // Where one is empty, the other's color goes to the edge.
        let a = select(there.rgb, here.rgb, here.a > 0.0);
        let b = select(here.rgb, there.rgb, there.a > 0.0);
        let alpha = mix(here.a, there.a, slope.share);
        if alpha <= 0.0 {
            discard;
        }
        return vec4<f32>(mix(a, b, slope.share), alpha);
    }
    if texel.g == 0u {
        discard; // transparent pixel
    }
    if mode == 2u {
        return in.color;
    }
    if in.stain != 0u {
        return stain(in, local, texel.r);
    }
    return colored(in, local, texel.r);
}

// Where a smoothed step cuts across a texel: the neighbor whose color this
// pixel takes, and how much of it.
struct Slope {
    other: vec2<i32>,
    share: f32,
};

// The texel at `at` of the sprite, its edge going on beyond it: palette
// index, then 0 where it is empty.
fn texel_at(in: VertexOut, at: vec2<i32>) -> vec2<u32> {
    let inside = clamp(at, vec2<i32>(0), vec2<i32>(in.src.zw) - 1);
    return textureLoad(atlas, vec2<i32>(in.src.xy) + inside, 0).rg;
}

// Two texels look the same: both empty, or the same color.
fn same(a: vec2<u32>, b: vec2<u32>) -> bool {
    return (a.y == 0u && b.y == 0u) || (a.y != 0u && b.y != 0u && a.x == b.x);
}

// Smooth pictures: where two neighbors of a texel's corner look the same and
// unlike the texel, the step between them becomes a slope. The corner beyond
// the line through the middles of its two edges takes their color (as in
// Scale2x, but cut cleanly at any zoom). Its edge is soft, but sharp on the
// level's pieces against what is empty, for they fit against each other.
fn slope_at(in: VertexOut, local: vec2<i32>) -> Slope {
    let away = in.local - vec2<f32>(local) - 0.5;
    let s = vec2<i32>(select(-1, 1, away.x >= 0.0), select(-1, 1, away.y >= 0.0));
    let here = texel_at(in, local);
    let side = texel_at(in, local + vec2<i32>(s.x, 0));
    let up = texel_at(in, local + vec2<i32>(0, s.y));
    let no = Slope(local, 0.0);
    if !same(side, up) || same(here, side) {
        return no;
    }
    // Lines of one texel stay whole: the far sides must differ.
    if same(side, texel_at(in, local - vec2<i32>(s.x, 0))) || same(up, texel_at(in, local - vec2<i32>(0, s.y))) {
        return no;
    }
    let corner = abs(away.x) + abs(away.y);
    var share: f32;
    if (in.flags & 1u) == 1u && (here.y == 0u || side.y == 0u) {
        share = select(0.0, 1.0, corner > 0.48);
    } else {
        // Half a screen pixel on both sides of the line.
        let soft = 0.71 / max(globals.view_scale, 1.0);
        share = smoothstep(0.5 - soft, 0.5 + soft, corner);
    }
    return Slope(local + vec2<i32>(s.x, 0), share);
}

// The color of texel `local` of the sprite, whose palette index is `index`,
// with its light.
fn colored(in: VertexOut, local: vec2<i32>, index: u32) -> vec4<f32> {
    let mode = in.params.x;
    if mode >= 5u {
        let place = lit_place(in);
        var light = field_at(place);
        let plain = shaded_at(index, in.params.y, 0.0);
        let alpha = plain.a * in.color.a;
        let raised = facing(in, local, plain.rgb, toward_light(place));
        // Fire makes what is near it brighter than its picture; what burns
        // there itself even more.
        let near = light.r * light.r;
        let warm = 1.0 + 0.45 * near * warmth(light);
        let burning = glow(plain.rgb);
        if globals.sky.w > 0.0 {
            // Lamps add to the sky's light, and fire more than a lantern.
            // The painted light of windows and doors stays as it is.
            let here = light.r * lamp_height(in, place);
            let lamps = light.gba * here * mix(0.3, 0.7, warmth(light));
            let lit = mix(globals.sky.rgb + lamps, vec3<f32>(1.15), burning);
            return vec4<f32>(plain.rgb * lit * mix(1.0, raised, here), alpha);
        }
        if mode == 10u && ((in.params.y >> 8u) & 1u) == 1u {
            return vec4<f32>(plain.rgb * light.gba * raised, alpha);
        }
        let dark = (1.0 - light.r) * f32(LIGHT_LEVELS - 1u);
        let color = shaded_at(index, in.params.y, dark).rgb * light.gba;
        let seen = smoothstep(0.1, 0.6, light.r);
        return vec4<f32>(color * raised * warm * (1.0 + 0.15 * burning * seen), alpha);
    }
    return shaded(index, in.params.y) * in.color;
}
