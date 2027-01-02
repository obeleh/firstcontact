import bevy_pbr::render::{
    forward_io::{VertexOutput, FragmentOutput},
    mesh_view_bindings::view,
    mesh_functions::get_local_from_world,
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{alpha_discard, apply_pbr_lighting, calculate_F0, main_pass_post_lighting_processing},
    pbr_lighting::{EnvBRDFApprox, F_AB},
};

struct Surroundings {
    faces: array<vec4<f32>, 6>,
    thumb: vec3<f32>,
    palm: vec3<f32>,
    ambient: vec3<f32>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(100) var sky: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(101) var sky_sampler: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(102) var<storage, read> local_light: Surroundings;
struct Treatment {
    local: u32,
    hand_shadow: f32,
    wear: f32,
    paint: f32,
    cover: vec4<f32>,
}
@group(constants::MATERIAL_BIND_GROUP) @binding(103) var<uniform> treatment: Treatment;

// Smooth value noise. Evaluate all four lattice corners together.
fn mottle(uv: vec2<f32>) -> f32 {
    let cell = vec2<i32>(floor(uv));
    let seed = bitcast<u32>(cell.x) + 157u * bitcast<u32>(cell.y);
    var h = (vec4<u32>(seed) + vec4<u32>(0u, 1u, 157u, 158u)) * 0x9e3779b9u;
    h = (h ^ (h >> vec4<u32>(16u))) * 0x7feb352du;
    let v = vec4<f32>(h >> vec4<u32>(8u)) * (1.0 / 16777216.0);
    let f = smoothstep(vec2<f32>(0.0), vec2<f32>(1.0), fract(uv));
    let rows = mix(v.xz, v.yw, f.x);
    return mix(rows.x, rows.y, f.y);
}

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
    pbr.material.base_color = alpha_discard(pbr.material.flags, pbr.material.alpha_cutoff, pbr.material.base_color);
    if treatment.paint > 0.0 || treatment.wear > 0.0 {
        // Paint in part space, so it remains registered when the magazine
        // moves or a soldier turns. Keep the underlying fine PBR textures.
        let part = (get_local_from_world(in.instance_index) * in.world_position).xyz;
        let uv = part.zy + part.x * vec2<f32>(0.43, 0.78);
        let broad = mottle(uv * vec2<f32>(11.0, 15.0) + vec2<f32>(1.3, 0.2));
        let grain = mottle(uv * 65.0) - 0.5;
        let flecks = mottle(uv * 265.0) - 0.5;
        if treatment.cover.a > 0.0 {
            // The corners keep their dirt.
            let shade = mix(0.45, 1.0, saturate(pbr.diffuse_occlusion.r));
            let covered = mix(pbr.material.base_color.rgb, treatment.cover.rgb * shade, treatment.cover.a);
            pbr.material.base_color = vec4<f32>(covered, pbr.material.base_color.a);
            pbr.material.perceptual_roughness = max(pbr.material.perceptual_roughness, 0.65 * treatment.paint);
        }
        let color = pbr.material.base_color;
        if treatment.paint > 0.0 {
            let mask = broad + grain * 0.32 + flecks * 0.10;
            let olive = vec3<f32>(0.27, 0.39, 0.21);
            let earth = vec3<f32>(0.24, 0.17, 0.12);
            let pigment = mix(olive, vec3<f32>(1.0), smoothstep(0.35, 0.46, mask));
            let camo = mix(pigment, earth, smoothstep(0.57, 0.66, mask));
            let tint = mix(vec3<f32>(1.0), camo, treatment.paint);
            pbr.material.base_color = vec4<f32>(color.rgb * tint, color.a);
        } else {
            // Polished high points catch light. Leave the deep cuts dark.
            var exposed = 1.0;
            @if(VERTEX_COLORS)
            exposed = smoothstep(0.78, 1.0, in.color.r);
            // Thin lengthwise scuffs break through the coating on rubbed
            // areas. Fade subpixel marks out at third-person distances.
            let scratches = mottle(vec2<f32>(uv.x * 72.0, (uv.y + 0.09 * uv.x) * 1420.0));
            let detail = 1.0 - smoothstep(0.00055, 0.0016, length(fwidth(uv)));
            let scuff = smoothstep(0.76, 0.94, scratches) * detail;
            let rubbed = treatment.wear * exposed * saturate(
                smoothstep(0.38, 0.86, broad + grain * 0.43 + flecks * 0.40) * 0.80 + scuff
            );
            pbr.material.base_color = vec4<f32>(mix(color.rgb, vec3<f32>(0.38, 0.37, 0.33), rubbed * 0.67), color.a);
            pbr.material.perceptual_roughness = max(0.30, pbr.material.perceptual_roughness - rubbed * 0.24);
        }
    }

    var out: FragmentOutput;
    if treatment.local == 0u {
        out.color = main_pass_post_lighting_processing(pbr, apply_pbr_lighting(pbr));
        return out;
    }

    // Follow the moving support hand, including the reach to the magazine.
    let hand_shadow = treatment.hand_shadow;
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
    let radiance = reflection(reflected, roughness) * local_light.ambient * view.exposure;
    // Cool coating on polished lenses, strongest towards the rim.
    let lens = hand_shadow * (1.0 - smoothstep(0.2, 0.3, roughness)) * (1.0 - finish.metallic);
    let rim = pow(1.0 - saturate(dot(pbr.N, pbr.V)), 3.0);
    let coating = mix(vec3<f32>(1.0), vec3<f32>(0.68, 1.15, 1.48) * (1.0 + rim), lens);
    let glint = radiance * coating * specular * occlusion * pbr.specular_occlusion * (1.0 - roughness * 0.78);
    out.color = main_pass_post_lighting_processing(pbr, vec4<f32>(lit.rgb + glint, lit.a));
    return out;
}
