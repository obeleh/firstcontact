#import bevy_pbr::{
    forward_io::{VertexOutput, FragmentOutput},
    mesh_view_bindings::{view, lights},
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{alpha_discard, apply_pbr_lighting, calculate_F0, main_pass_post_lighting_processing},
    lighting::{EnvBRDFApprox, F_AB},
}

struct Surroundings {
    faces: array<vec4<f32>, 6>,
    thumb: vec3<f32>,
    palm: vec3<f32>,
}

@group(#{MATERIAL_BIND_GROUP}) @binding(100) var sky: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(101) var sky_sampler: sampler;
@group(#{MATERIAL_BIND_GROUP}) @binding(102) var<storage, read> local_light: Surroundings;
@group(#{MATERIAL_BIND_GROUP}) @binding(103) var<uniform> hand_shadow: f32;

// Ambient cube interpolation, with smooth transitions across face boundaries.
fn surroundings(d: vec3<f32>) -> vec4<f32> {
    let weights = d * d;
    return weights.x * select(local_light.faces[1], local_light.faces[0], d.x > 0.0)
         + weights.y * select(local_light.faces[3], local_light.faces[2], d.y > 0.0)
         + weights.z * select(local_light.faces[5], local_light.faces[4], d.z > 0.0);
}

fn reflection(dir: vec3<f32>, roughness: f32) -> vec3<f32> {
    let env = surroundings(dir);
    // Same equirectangular projection as the map's sky dome.
    let uv = vec2<f32>(fract(atan2(-dir.z, dir.x) / 6.2831853), acos(clamp(dir.y, -1.0, 1.0)) / 3.1415927);
    let max_lod = f32(textureNumLevels(sky) - 1u);
    let sky_color = textureSampleLevel(sky, sky_sampler, uv, max_lod * 0.8 * roughness).rgb;
    let visible = env.a * smoothstep(-0.15 - roughness * 0.3, 0.12 + roughness * 0.3, dir.y);
    return mix(env.rgb * 0.55, sky_color * 3.2, visible);
}

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) front: bool) -> FragmentOutput {
    var pbr = pbr_input_from_standard_material(in, front);
    pbr.material.base_color = alpha_discard(pbr.material, pbr.material.base_color);

    // Follow the moving support hand, including the reach to the magazine.
    let pos = pbr.world_position.xyz;
    let thumb = smoothstep(0.012, 0.041, distance(pos, local_light.thumb));
    let palm = smoothstep(0.028, 0.068, distance(pos, local_light.palm));
    let contact = mix(1.0, min(thumb, palm), 0.68 * hand_shadow);
    let occlusion = pbr.diffuse_occlusion * contact;
    let finish = pbr.material;
    let roughness = finish.perceptual_roughness;
    let reflected = reflect(-pbr.V, pbr.N);
    let f0 = calculate_F0(finish.base_color.rgb, finish.metallic, finish.reflectance);
    let specular = EnvBRDFApprox(f0, F_AB(roughness, saturate(dot(pbr.N, pbr.V))));

    // Keep a soft fill from the local walls and ground. Replace some of
    // the uniform ambient term with the view-dependent sky reflection.
    pbr.diffuse_occlusion = occlusion * (0.25 + 0.65 * surroundings(pbr.N).rgb);
    let lit = apply_pbr_lighting(pbr);
    let radiance = reflection(reflected, roughness) * lights.ambient_color.rgb * view.exposure;
    // Cool coating on polished lenses, strongest towards the rim.
    let lens = hand_shadow * (1.0 - smoothstep(0.2, 0.3, roughness)) * (1.0 - finish.metallic);
    let rim = pow(1.0 - saturate(dot(pbr.N, pbr.V)), 3.0);
    let coating = mix(vec3<f32>(1.0), vec3<f32>(0.68, 1.15, 1.48) * (1.0 + rim), lens);
    let glint = radiance * coating * specular * occlusion * pbr.specular_occlusion * (1.0 - roughness * 0.78);
    var out: FragmentOutput;
    out.color = main_pass_post_lighting_processing(pbr, vec4<f32>(lit.rgb + glint, lit.a));
    return out;
}
