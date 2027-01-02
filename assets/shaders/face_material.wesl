import bevy_pbr::render::{
    forward_io::{VertexOutput, FragmentOutput},
    mesh_functions::get_tag,
    mesh_types::MESH_FLAGS_SHADOW_RECEIVER_BIT,
    mesh_view_bindings::{lights, view},
    mesh_view_types::DIRECTIONAL_LIGHT_FLAGS_SHADOWS_ENABLED_BIT,
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
    pbr_types::PbrInput,
    shadows::fetch_directional_shadow,
};

@group(constants::MATERIAL_BIND_GROUP) @binding(100) var regions: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(101) var region_sampler: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(102) var pores: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(103) var pore_sampler: sampler;

// Actor's right is at lower U. Blend across the centre of the forehead.
fn tension(bits: u32) -> vec3<f32> {
    return vec3<f32>(vec3(bits & 31u, (bits >> 5u) & 63u, (bits >> 11u) & 31u)) / vec3(31.0, 63.0, 31.0);
}

// A rounded Lambert terminator. Only add the difference from max(0, N.L)
// inside the transition band. Red travels further than green and blue.
// Sample the same sun cascade as PBR so a wall still stops that light.
fn scatter(p: PbrInput, skin: f32) -> vec3<f32> {
    if lights.n_directional_lights == 0u || skin == 0.0 { return vec3(0.0); }
    let sun = &lights.directional_lights[0];
    let cosine = dot(p.N, (*sun).direction_to_light);
    if abs(cosine) >= 0.34 { return vec3(0.0); }
    let width = vec3(0.34, 0.24, 0.19);
    let band = max(width - abs(cosine), vec3(0.0));
    let wrap = band * band / (4.0 * width);
    var visibility = 1.0;
    if (p.flags & MESH_FLAGS_SHADOW_RECEIVER_BIT) != 0u &&
        ((*sun).flags & DIRECTIONAL_LIGHT_FLAGS_SHADOWS_ENABLED_BIT) != 0u {
        let z = (view.view_from_world * p.world_position).z;
        visibility = fetch_directional_shadow(0u, p.world_position, p.world_normal, z, p.frag_coord.xy)
            * p.directional_shadow_factor;
    }
    return wrap * p.material.base_color.rgb * (*sun).color.rgb * (0.24 * skin * view.exposure * visibility);
}

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) front: bool) -> FragmentOutput {
    var p = pbr_input_from_standard_material(in, front);
    // Packed crop of the head UVs: skin coverage, sebum, fold height,
    // cavity. Clamped edges have zero coverage outside the crop.
    let map = textureSample(regions, region_sampler, (in.uv - vec2(0.25, 0.09375)) * 2.0);
    let skin = map.r;
    let oil = map.g;
    let tag = get_tag(in.instance_index);
    let drive = mix(tension(tag), tension(tag >> 16u), smoothstep(0.46, 0.54, in.uv.x));
    let region = select(drive.y, drive.x, in.uv.y < 0.24);
    let distance_m = length(view.world_position - in.world_position.xyz);
    let fold = select(region, drive.z, in.uv.y > 0.35) * skin * (1.0 - smoothstep(2.0, 5.0, distance_m));
    let detail = skin * (1.0 - smoothstep(0.85, 2.25, distance_m));
    let du = dpdx(in.uv);
    let dv = dpdy(in.uv);
    var grain = vec3(0.5, 0.5, 0.58);
    if detail > 0.0 {
        grain = textureSampleGrad(pores, pore_sampler, in.uv * 16.0, du * 16.0, dv * 16.0).rgb;
    }

    // Surface gradient in metres. The scans don't both supply tangents.
    // Differentiate the deformed surface so wrinkles move with the rig.
    let dx = dpdx(in.world_position.xyz);
    let dy = dpdy(in.world_position.xyz);
    let u = cross(dy, p.N);
    let v = cross(p.N, dx);
    let det = dot(dx, u);
    let pore_slope = (grain.rg - 0.5) * (0.17 * detail);
    let slope = vec2(dot(du, pore_slope), dot(dv, pore_slope))
        - vec2(dpdx(map.b), dpdy(map.b)) * (0.00094 * fold);
    let delta = (u * slope.x + v * slope.y) * sign(det) / max(abs(det), 1e-10);
    p.N = normalize(p.N + delta * min(1.0, 0.36 * inverseSqrt(max(1e-8, dot(delta, delta)))));

    let cavity = fold * map.a;
    let micro = (grain.b - 0.58) * detail;
    p.material.perceptual_roughness += 0.032 * skin - 0.066 * oil - 0.21 * micro + 0.04 * cavity;
    p.material.reflectance -= vec3(0.018 * skin);
    p.material.base_color *= vec4(vec3(1.0 - 0.27 * cavity + 0.17 * micro), 1.0);

    // Keep broad sky fill separate from the sharp sun reflection. Reduce
    // the uniform backlighting on thicker tissue facing away from the sun.
    p.material.diffuse_transmission *= 1.0 - 0.27 * skin;
    // The brow and cheek planes see more sky than the underside of
    // the nose. Keep this fill proportional to local indirect light.
    let sky = smoothstep(-0.4, 0.65, p.N.y);
    // Preserve the scan hue in shade. The ambient light already carries
    // the sky colour, especially where the oily regions reflect it.
    p.diffuse_occlusion *= 1.0 + (0.18 + sky * 0.42) * skin;
    let color = apply_pbr_lighting(p) + vec4(scatter(p, skin), 0.0);
    var out: FragmentOutput;
    out.color = main_pass_post_lighting_processing(p, color);
    return out;
}
