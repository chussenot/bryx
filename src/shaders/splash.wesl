// The splash (`splash_gpu.rs`): the logo's frame, whole and centered on the
// target, black around it.
import package::fx::fullscreen::{fullscreen, FsOut};

struct Place {
    // Where the frame lies on the target, in its uv: left, top, right, bottom.
    area: vec4f,
}

@group(0) @binding(0) var frame: texture_2d<f32>;
@group(0) @binding(1) var linear_clamp: sampler;
@group(0) @binding(2) var<uniform> place: Place;

@vertex
fn vs_main(@builtin(vertex_index) index: u32) -> FsOut {
    return fullscreen(index);
}

@fragment
fn fs_main(in: FsOut) -> @location(0) vec4f {
    let a = place.area;
    let uv = (in.uv - a.xy) / (a.zw - a.xy);
    if (any(uv < vec2f(0.0)) || any(uv > vec2f(1.0))) {
        return vec4f(0.0, 0.0, 0.0, 1.0);
    }
    return vec4f(textureSampleLevel(frame, linear_clamp, uv, 0.0).rgb, 1.0);
}
