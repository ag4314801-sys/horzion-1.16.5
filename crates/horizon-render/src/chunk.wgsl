// OpenGL 3.1 / DX11-safe WGSL shader (zero compute, zero storage buffers).

struct CameraUniform {
    view_proj: mat4x4<f32>,
    camera_pos: vec4<f32>,
    fog_color: vec4<f32>,
    fog_params: vec4<f32>, // x = fog_start, y = fog_end, z = unused, w = unused
};

@group(0) @binding(0)
var<uniform> camera: CameraUniform;

@group(1) @binding(0)
var atlas_tex: texture_2d<f32>;

@group(1) @binding(1)
var atlas_sampler: sampler;

struct VertexInput {
    @location(0) position: vec3<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) color_light: vec4<f32>, // rgb = face/biome tint * light, a = alpha
};

struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color_light: vec4<f32>,
    @location(2) view_dist: f32,
};

@vertex
fn vs_main(in: VertexInput) -> VertexOutput {
    var out: VertexOutput;
    out.clip_position = camera.view_proj * vec4<f32>(in.position, 1.0);
    out.uv = in.uv;
    out.color_light = in.color_light;
    let delta = in.position - camera.camera_pos.xyz;
    out.view_dist = length(delta);
    return out;
}

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    let texel = textureSample(atlas_tex, atlas_sampler, in.uv);
    if (texel.a < 0.1) {
        discard;
    }

    let lit = texel.rgb * in.color_light.rgb;
    let fog_start = camera.fog_params.x;
    let fog_end = max(camera.fog_params.y, fog_start + 1.0);
    let fog_factor = clamp((in.view_dist - fog_start) / (fog_end - fog_start), 0.0, 1.0);
    let final_rgb = mix(lit, camera.fog_color.rgb, fog_factor);
    return vec4<f32>(final_rgb, texel.a * in.color_light.a);
}
