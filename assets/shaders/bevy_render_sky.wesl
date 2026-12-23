// Bevy 0.20.1 の atmosphere/render_sky.wesl（MIT / Apache-2.0）を、坑内用に1か所だけ直したもの。
// 坑内には日光が差さないので、出口より手前では空気のかすみを足さない。
// 出口までの距離（cm）と雲の流れは、使っていない sky_max_samples に入れて渡す（cavelight.rs）。
// 空には、高いところの薄いすじ雲を足す。
import package::atmosphere::{
    bindings::{view, settings, lights},
    bruneton_functions::sample_transmittance_lut_segment,
    functions::{
        sample_transmittance_lut,
        sample_sky_view_lut, direction_world_to_atmosphere,
        uv_to_ray_direction, uv_to_ndc, sample_aerial_view_lut,
        sample_sun_radiance, ndc_to_camera_dist, raymarch_atmosphere, 
        get_view_position, max_atmosphere_distance
    },
};

import bevy_core_pipeline::fullscreen_vertex_shader::FullscreenVertexOutput;

@if(DUAL_SOURCE_BLENDING)
enable dual_source_blending;

@if(MULTISAMPLED)
@group(0) @binding(13) var depth_texture: texture_depth_multisampled_2d;
@else
@group(0) @binding(13) var depth_texture: texture_depth_2d;

fn hash(p: vec2<f32>) -> f32 {
    var q = fract(vec3(p.xyx) * 0.1031);
    q += dot(q, q.yzx + 33.33);
    return fract((q.x + q.y) * q.z);
}
fn noise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = p - i;
    let u = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);
    return mix(mix(hash(i), hash(i + vec2(1.0, 0.0)), u.x), mix(hash(i + vec2(0.0, 1.0)), hash(i + vec2(1.0, 1.0)), u.x), u.y);
}
fn turn(p: vec2<f32>) -> vec2<f32> { return vec2(p.x * 0.8 - p.y * 0.6, p.x * 0.6 + p.y * 0.8) * 2.07; }
fn layers(p0: vec2<f32>, n: i32) -> f32 {
    var p = p0;
    var a = 0.5;
    var s = 0.0;
    for (var i = 0; i < n; i++) { s += noise(p) * a; p = turn(p) + 13.7; a *= 0.52; }
    return s;
}
// すじ雲の濃さ（0〜1）。上空の風に流されて、一方向へ長く伸びる
fn cirrus(d: vec3<f32>, drift: f32) -> f32 {
    if (d.y <= 0.03) { return 0.0; }
    let q = d.xz / (d.y + 0.12) * 1.6 + vec2(drift * 0.0011, drift * 0.0004);
    let veil = smoothstep(0.42, 0.78, layers(q * 0.42 + 9.0, 3) + 0.02);
    if (veil <= 0.0) { return 0.0; }
    let w = vec2(layers(q * 0.55 + 3.1, 3), layers(q * 0.55 + 41.7, 3)) - 0.45;
    // 風の向きにそって伸ばす
    let s = vec2(q.x * 0.82 + q.y * 0.57, -q.x * 0.57 + q.y * 0.82) + w * 1.5;
    let fiber = layers(s * vec2(0.9, 4.2), 5);
    let puff = layers(s * vec2(1.7, 2.6) + 77.0, 5);
    let k = smoothstep(0.4, 0.86, fiber * 0.62 + puff * 0.44) * veil;
    return k * smoothstep(0.03, 0.22, d.y);
}

struct RenderSkyOutput {
    @if(DUAL_SOURCE_BLENDING)
    @location(0) @blend_src(0) inscattering: vec4<f32>,
    @if(DUAL_SOURCE_BLENDING)
    @location(0) @blend_src(1) transmittance: vec4<f32>,
    @else
    @location(0) inscattering: vec4<f32>,
}

@fragment
fn main(in: FullscreenVertexOutput) -> RenderSkyOutput {
    let depth = textureLoad(depth_texture, vec2<i32>(in.position.xy), 0);

    let ray_dir_ws = uv_to_ray_direction(in.uv);
    let world_pos = get_view_position();
    let r = length(world_pos);
    let up = normalize(world_pos);
    let mu = dot(ray_dir_ws, up);
    let max_samples = settings.sky_max_samples;
    let should_raymarch = settings.rendering_method == 1u;

    var transmittance: vec3<f32>;
    var inscattering: vec3<f32>;

    if depth == 0.0 {
        let ray_dir_as = direction_world_to_atmosphere(ray_dir_ws);
        transmittance = sample_transmittance_lut(r, mu);
        inscattering = sample_sky_view_lut(r, ray_dir_as);
        if should_raymarch {
            let t_max = max_atmosphere_distance(r, mu);
            let result = raymarch_atmosphere(world_pos, ray_dir_ws, t_max, max_samples, in.uv, true);
            inscattering = result.inscattering;
            transmittance = result.transmittance;
        }
        // 雲は大気の上のほうにあるので、日光は手前の空気をほとんど通らずに当たる。太陽に近い側ほど強く光る
        let thick = cirrus(ray_dir_ws, f32(max_samples >> 19u)) * 0.62;
        if (thick > 0.002) {
            var lit = vec3(0.0);
            for (var i = 0u; i < lights.n_directional_lights; i++) {
                let l = lights.directional_lights[i].direction_to_light;
                let c = dot(l, ray_dir_ws);
                let forward = 0.055 + 0.1 * pow(saturate(c * 0.5 + 0.5), 6.0) + 0.5 * pow(saturate(c), 60.0);
                lit += lights.directional_lights[i].color.rgb * sample_transmittance_lut(r + 6000.0, dot(l, up)) * forward * smoothstep(-0.09, 0.02, dot(l, up));
            }
            inscattering = mix(inscattering, inscattering * 0.8 + lit * transmittance, thick);
        }
        inscattering += sample_sun_radiance(ray_dir_ws) * transmittance * (1.0 - thick * 0.6);
    } else {
        let t = ndc_to_camera_dist(vec3(uv_to_ndc(in.uv), depth));
        let mouth = f32(settings.sky_max_samples & 0x7FFFFu) * 0.01;
        inscattering = sample_aerial_view_lut(in.uv, t) * select(smoothstep(mouth, mouth + 45.0, t), 1.0, mouth <= 0.0);
        transmittance = sample_transmittance_lut_segment(r, mu, t);
        if should_raymarch {
            let result = raymarch_atmosphere(world_pos, ray_dir_ws, t, max_samples, in.uv, false);
            inscattering = result.inscattering;
            transmittance = result.transmittance;
        }
    }

    // exposure compensation
    inscattering *= view.exposure;
    
    @if(DUAL_SOURCE_BLENDING)
    return RenderSkyOutput(vec4(inscattering, 0.0), vec4(transmittance, 1.0));
    @if(!DUAL_SOURCE_BLENDING)
    let mean_transmittance = (transmittance.r + transmittance.g + transmittance.b) / 3.0;
    @if(!DUAL_SOURCE_BLENDING)
    return RenderSkyOutput(vec4(inscattering, mean_transmittance));
    
}
