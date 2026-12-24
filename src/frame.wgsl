// The frame's three draws: sprites and glyphs as instanced quads, then the copy to the swapchain.

struct Screen {
    size: vec2<f32>,
    unused: vec2<f32>,
}

@group(0) @binding(0) var<uniform> screen: Screen;

@group(1) @binding(0) var image: texture_2d<f32>;
@group(1) @binding(1) var image_sampler: sampler;

struct Quad {
    // x, y, width, height in pixels from the top left
    @location(0) rect: vec4<f32>,
    // u, v, width, height in the texture
    @location(1) uv: vec4<f32>,
    @location(2) color: vec4<f32>,
}

struct Shaded {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec4<f32>,
}

// Four vertices as a triangle strip.
@vertex
fn quad(@builtin(vertex_index) index: u32, q: Quad) -> Shaded {
    let corner = vec2<f32>(f32(index & 1u), f32(index >> 1u));
    let pixel = q.rect.xy + corner * q.rect.zw;
    var out: Shaded;
    out.position = vec4<f32>(pixel.x / screen.size.x * 2.0 - 1.0, 1.0 - pixel.y / screen.size.y * 2.0, 0.0, 1.0);
    out.uv = q.uv.xy + corner * q.uv.zw;
    out.color = q.color;
    return out;
}

@fragment
fn sprite(in: Shaded) -> @location(0) vec4<f32> {
    return textureSample(image, image_sampler, in.uv) * in.color;
}

@fragment
fn glyph(in: Shaded) -> @location(0) vec4<f32> {
    let coverage = textureSample(image, image_sampler, in.uv).a;
    return vec4<f32>(in.color.rgb, in.color.a * coverage);
}

struct Copied {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
}

// One triangle over the whole screen.
@vertex
fn fullscreen(@builtin(vertex_index) index: u32) -> Copied {
    let uv = vec2<f32>(f32((index << 1u) & 2u), f32(index & 2u));
    var out: Copied;
    out.position = vec4<f32>(uv * vec2<f32>(2.0, -2.0) + vec2<f32>(-1.0, 1.0), 0.0, 1.0);
    out.uv = uv;
    return out;
}

@fragment
fn copy(in: Copied) -> @location(0) vec4<f32> {
    return textureSample(image, image_sampler, in.uv);
}
