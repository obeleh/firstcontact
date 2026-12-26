#import bevy_pbr::{
    forward_io::{VertexOutput, FragmentOutput},
    mesh_view_bindings::{lights, globals},
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
}

@group(#{MATERIAL_BIND_GROUP}) @binding(100) var<uniform> lamps: array<vec4<f32>, 8>;

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) front: bool) -> FragmentOutput {
    var wave = in;
    // A cross-current breaks up long, parallel ridges on broad sheets.
    wave.uv += 0.018 * sin(in.world_position.zx * vec2(1.7, 2.4) + globals.time * 0.7);
    wave.uv.x += globals.time * 0.06;
    var pbr = pbr_input_from_standard_material(wave, front);
    let lit = apply_pbr_lighting(pbr);
    let ray = reflect(-pbr.V, pbr.N);
    let horizon = smoothstep(-0.15, 0.3, ray.y);
    var sky = mix(vec3(0.006, 0.011, 0.014), vec3(0.075, 0.17, 0.345), horizon);
    var daylight = 0.0;
    if lights.n_directional_lights > 0u {
        let sun = lights.directional_lights[0].color.rgb;
        daylight = smoothstep(0.83, 1.04, sun.r / max(0.001, sun.b));
        let bank = vec3(0.06, 0.11, 0.045) * (1.0 + 0.4 * sin(ray.x * 32.0 + ray.z * 28.0));
        sky = mix(sky, mix(bank, vec3(0.53, 0.73, 0.9), horizon), daylight);
        let glint = saturate(dot(ray, lights.directional_lights[0].direction_to_light));
        sky += vec3(0.57, 0.76, 1.0) * (pow(glint, 90.0) + 6.0 * pow(glint, 600.0));
    }
    // Separate the broad reflection from the fine caustic normals. At a
    // grazing angle a single normal-map texel can otherwise erase a lamp.
    let plane = reflect(-pbr.V, vec3(0., 1., 0.));
    let ripples = mix(plane, ray, 0.19);
    let sparkle = 0.32 + 0.9 * smoothstep(0.0, 0.18, ray.y - plane.y);
    var glow = vec3(0.);
    // The projected lantern and its reflection share an azimuth.

    for (var i = 0u; i < 8u; i++) {
        let delta = lamps[i].xyz - pbr.world_position.xyz;
        let dir = delta * inverseSqrt(max(0.01, dot(delta, delta)));
        let gap = (ripples - dir) * vec3(1., 0.22, 1.);
        let falloff = (1.0 + 840.0 * dot(gap, gap)) * (1.0 + dot(delta, delta) * 0.001);
        glow += vec3(1.0, 0.42, 0.085) * lamps[i].w * sparkle * 2.05 / falloff;
    }
    sky += (1. - daylight) * (glow + vec3(0.005, 0.043, 0.065) * (0.65 + 0.32 * ray.y));
    let fresnel = 0.12 + 0.68 * pow(1.0 - saturate(dot(pbr.N, pbr.V)), 4.0);
    var out: FragmentOutput;
    out.color = main_pass_post_lighting_processing(pbr, vec4(mix(lit.rgb, sky, fresnel), lit.a));
    return out;
}
