import bevy_pbr::render::{
    forward_io::{VertexOutput, FragmentOutput},
    mesh_view_bindings::{lights, globals, view},
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
};

@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> lamps: array<vec4<f32>, 8>;
@group(constants::MATERIAL_BIND_GROUP) @binding(101) var<uniform> far: vec4<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(102) var<uniform> lake: u32;

// Analytic gradient of smooth noise. Four corner heights per cell give a
// continuous surface without scrolling or repeating a texture.
fn lake_slope(p: vec2<f32>) -> vec2<f32> {
    // Give each row a stride wider than the whole lake at the finest scale.
    // Mix the two coordinates before converting the heights to floats.
    let ij = vec2<u32>(vec2<i32>(floor(p)));
    let corner = ij.x + ij.y * 65536u + vec4<u32>(0u, 1u, 65536u, 65537u);
    let a = (corner ^ (corner >> vec4<u32>(16u))) * 0x7feb352du;
    let b = (a ^ (a >> vec4<u32>(15u))) * 0x846ca68bu;
    let h = vec4<f32>(b) * (1. / 4294967296.);
    let f = fract(p);
    let w = f * f * (3. - 2. * f);
    let dx = mix(h.y - h.x, h.w - h.z, w.y);
    let dz = mix(h.z - h.x, h.w - h.y, w.x);
    return 6. * f * (1. - f) * vec2(dx, dz);
}

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) front: bool) -> FragmentOutput {
    var wave = in;
    // A cross-current breaks up long, parallel ridges on broad sheets.
    wave.uv += 0.018 * sin(in.world_position.zx * vec2(1.7, 2.4) + globals.time * 0.7);
    wave.uv.x += globals.time * 0.06;
    var pbr = pbr_input_from_standard_material(wave, front);
    if lake != 0u {
        // A broad swell and two shorter wind ripples travel at different
        // speeds and angles. Fade fine detail before it shimmers at the horizon.
        let xz = in.world_position.xz;
        let t = globals.time;
        let dist = distance(in.world_position.xyz, view.world_position);
        let wind = mat2x2(vec2(0.8, 0.6), vec2(-0.6, 0.8));
        let swell = lake_slope(xz * 1.3 + t * vec2(-0.64, 0.15));
        let chop = lake_slope(wind * xz * vec2(5.3, 2.4) + t * vec2(-1.25, 0.2));
        let fine = lake_slope(xz * vec2(4.5, 9.7) + t * vec2(-0.8, 1.6));
        let slope = (0.023 * swell + 0.058 * (transpose(wind) * chop)
                   + 0.044 * fine * (1. - smoothstep(8., 34., dist))) / (1. + dist * 0.031);
        pbr.N = normalize(vec3(slope.x, 1., slope.y));
        var water: FragmentOutput;
        water.color = main_pass_post_lighting_processing(pbr, apply_pbr_lighting(pbr));
        return water;
    }
    // Long wind waves survive minification of the fine normal texture.
    let xz = in.world_position.xz;
    let drift = sin(xz.yx * vec2(1.38, 2.21) + globals.time * 0.63);
    let wavefronts = sin(vec3(
        dot(xz, vec2(4.1, 7.7)) + drift.x * 2.2,
        dot(xz, vec2(-5.3, 3.8)) + drift.y * 1.8,
        dot(xz, vec2(1.9, 12.3)) + drift.x + drift.y
    ) + globals.time * vec3(1.75, -1.32, 2.54));
    var slope = (wavefronts.xy * 0.044 + wavefronts.z * vec2(0.012, 0.027)) * select(1.0, 0.55, far.w < 1.0);
    let enclosed = far.w < 1.0;
    if enclosed {
        // Close to the player the current wrinkles round every stone: fine
        // ripples that fade out before they could shimmer at a distance.
        let near = 1. - smoothstep(4.0, 14.0, distance(in.world_position.xyz, view.world_position));
        let fine = sin(vec3(
            dot(xz, vec2(23.0, 31.0)) + drift.y * 3.0,
            dot(xz, vec2(-37.0, 19.0)) + drift.x * 2.5,
            dot(xz, vec2(11.0, -43.0)) + drift.x + 2.0 * drift.y
        ) + globals.time * vec3(4.1, -3.3, 5.2));
        slope += near * (fine.xy * 0.009 + fine.z * vec2(0.006, -0.005));
    }
    // Under trees the fine normal texture lit the brook as grey gravel at
    // grazing angles: light it through the long waves only.
    if enclosed {
        pbr.N = normalize(vec3(slope.x, 1., slope.y));
        // The tiled caustics read as white squiggles painted on the brook:
        // seen through the water the bed is a dim olive-brown, broken only
        // into broad patches of stone and silt.
        let bed = 0.5 + 0.5 * sin(xz.x * 0.9 + sin(xz.y * 0.7) * 1.6) * sin(xz.y * 1.1 - xz.x * 0.4);
        pbr.material.base_color = vec4(mix(vec3(0.11, 0.115, 0.075), vec3(0.2, 0.19, 0.13), bed), pbr.material.base_color.a);
    }
    let lit = apply_pbr_lighting(pbr);
    // The brook already uses the wave slope as its lighting normal.
    let surface = select(normalize(pbr.N + vec3(slope.x, 0., slope.y)), pbr.N, enclosed);
    let ray = reflect(-pbr.V, surface);
    let horizon = smoothstep(-0.15, 0.3, ray.y);
    var sky = mix(vec3(0.006, 0.014, 0.022), vec3(0.24, 0.52, 0.85), horizon);
    var daylight = 0.0;
    if lights.n_directional_lights > 0u {
        let sun = lights.directional_lights[0].color.rgb;
        daylight = smoothstep(0.83, 1.04, sun.r / max(0.001, sun.b));
        // Sunlit bamboo on the far bank, mirrored as broken vertical
        // streaks of light green between darker stems.
        let stems = sin(ray.x * 23.0 + ray.z * 31.0 + 2.0 * slope.x * 40.0) * sin(ray.x * 57.0 - ray.z * 41.0);
        let bank = mix(vec3(0.05, 0.08, 0.035), vec3(0.2, 0.27, 0.1), smoothstep(-0.3, 0.6, stems));
        let shore = mix(bank, far.rgb, horizon);
        let open = smoothstep(far.w, far.w + 0.45, ray.y);
        sky = mix(sky, mix(shore, vec3(0.53, 0.73, 0.9), open), daylight);
        if enclosed {
            // The canopy over a valley brook is broken: bright sky shows in
            // its gaps, mirrored as pale patches that ripple with the water.
            let proj = ray.xz / max(ray.y, 0.08) + slope * 3.0;
            let leaves = sin(proj.x * 2.3 + sin(proj.y * 1.7)) * sin(proj.y * 2.9 + sin(proj.x * 1.3));
            let gaps = smoothstep(0.25, 0.8, leaves) * smoothstep(0.1, 0.45, ray.y);
            sky = mix(sky, vec3(0.6, 0.72, 0.8), gaps * daylight * 0.4);
        }
        let glint = saturate(dot(ray, lights.directional_lights[0].direction_to_light));
        // A brook under trees catches only a narrow, broken sun path.
        let calm = select(1.0, 0.15, enclosed);
        sky += calm * vec3(0.57, 0.76, 1.0) * (pow(glint, 90.0 / calm) + 6.0 * pow(glint, 600.0));
    }
    // Separate the broad reflection from the fine caustic normals. At a
    // grazing angle a single normal-map texel can otherwise erase a lamp.
    let plane = reflect(-pbr.V, vec3(0., 1., 0.));
    let ripples = mix(plane, ray, 0.19);
    let sparkle = 0.32 + 0.9 * smoothstep(0.0, 0.18, ray.y - plane.y);
    // The broken silver path follows the moon rather than the camera.
    if lights.n_directional_lights > 0u {
        let moon = lights.directional_lights[0].direction_to_light;
        let miss = (ripples - moon) * vec3(1., 0.24, 1.);
        sky += (1. - daylight) * sparkle * vec3(0.72, 1.04, 1.72)
             / (1. + 270. * dot(miss, miss));
    }
    var glow = vec3(0.);
    // The projected lantern and its reflection share an azimuth.

    for (var i = 0u; i < 8u; i++) {
        let delta = lamps[i].xyz - pbr.world_position.xyz;
        let dir = delta * inverseSqrt(max(0.01, dot(delta, delta)));
        let gap = (ripples - dir) * vec3(1., 0.22, 1.);
        let falloff = (1.0 + 840.0 * dot(gap, gap)) * (1.0 + dot(delta, delta) * 0.001);
        glow += vec3(1.0, 0.42, 0.085) * lamps[i].w * sparkle * 4.65 / falloff;
    }
    sky += (1. - daylight) * (glow + vec3(0.012, 0.12, 0.15) * (0.76 + 0.62 * ray.y));
    let fresnel = 0.12 + 0.68 * pow(1.0 - saturate(dot(pbr.N, pbr.V)), 4.0);
    var out: FragmentOutput;
    out.color = main_pass_post_lighting_processing(pbr, vec4(mix(lit.rgb, sky, fresnel), lit.a));
    return out;
}
