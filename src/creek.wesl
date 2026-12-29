import bevy_pbr::render::{
    forward_io::{VertexOutput, FragmentOutput},
    mesh_view_bindings::{globals, view},
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
    view_transformations::{depth_ndc_to_view_z, position_world_to_view},
};
import bevy_pbr::prepass::utils::prepass_depth;

@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> murk: vec4<f32>;

// Metres of water between the surface and whatever the depth prepass holds
// behind it: the bed, a stone, a submerged log.
@if(DEPTH_PREPASS)
fn thickness(frag: vec4<f32>, world: vec3<f32>) -> f32 {
    let behind = depth_ndc_to_view_z(prepass_depth(frag, 0u));
    return max(0.0, position_world_to_view(world).z - behind);
}
@else
fn thickness(frag: vec4<f32>, world: vec3<f32>) -> f32 {
    return 0.1;
}

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) front: bool) -> FragmentOutput {
    var pbr = pbr_input_from_standard_material(in, front);
    // Ripples run down the channel (+z) at walking pace; a slower cross-chop
    // breaks up their crests.
    let xz = in.world_position.xz;
    let t = globals.time;
    let bend = sin(xz.x * 0.9 + t * 0.4) + 0.6 * sin(xz.y * 0.37 - t * 0.3);
    var slope = vec2(0.0);
    // Six trains on unrelated headings, so no lattice of glints survives.
    let dirs = array<vec3<f32>, 6>(
        vec3(0.31, 0.95, 2.3), vec3(-0.62, 0.78, 3.1), vec3(0.86, 0.51, 4.7),
        vec3(-0.17, 0.98, 6.9), vec3(0.97, -0.24, 9.3), vec3(-0.83, 0.56, 12.1),
    );
    for (var i = 0; i < 6; i++) {
        let d = dirs[i];
        let k = d.z;
        let phase = dot(xz, d.xy) * k - t * sqrt(k) * 1.6 + bend * (0.7 - 0.1 * f32(i));
        slope += d.xy * cos(phase) * 0.055 / sqrt(k);
    }
    // Ripples finer than a pixel average out: distant water lies flatter, so
    // the sun glints in one place instead of silvering the whole run.
    let far = length(in.world_position.xyz - view.world_position);
    slope *= 1.0 / (1.0 + far / 14.0);
    pbr.N = normalize(pbr.N + vec3(slope.x, 0.0, slope.y));
    // Vertex alpha carries how much sky the surface sees (bridges, banks);
    // the darker deep-run tint marks where the channel runs deep.
    let sky = pbr.material.base_color.a;
    let tint = pbr.material.base_color.rgb;
    let deep = saturate((0.1 - dot(tint, vec3(0.2126, 0.7152, 0.0722))) / 0.07);
    // Water itself scatters little light: keep a dim body colour and light
    // the reflection separately so it can be shaded by what overhangs it.
    pbr.material.base_color = vec4(tint * 0.22, 1.0);
    let f0 = pbr.material.reflectance;
    pbr.material.reflectance = vec3(0.0);
    let body = apply_pbr_lighting(pbr).rgb;
    pbr.material.reflectance = f0;
    pbr.material.base_color = vec4(0.0, 0.0, 0.0, 1.0);
    var mirror = apply_pbr_lighting(pbr).rgb;
    // The sky cube knows nothing of the cut banks: low reflected rays meet
    // turf, roots and trunks, so they come back dim and green-brown.
    let ray = reflect(-pbr.V, pbr.N);
    let bank = 1.0 - smoothstep(0.04, 0.42, ray.y);
    mirror = mix(mirror, mirror * vec3(0.13, 0.15, 0.09), bank);
    let thick = thickness(in.position, in.world_position.xyz);
    let transmit = exp(-thick / murk.x - deep * 0.9);
    let facing = saturate(dot(pbr.N, pbr.V));
    let fresnel = 0.02 + 0.98 * pow(1.0 - facing, 5.0);
    // Shaded water mirrors the dark underside, not the open sky.
    let reflect = fresnel * mix(0.12, 1.0, sky * sky);
    let alpha = saturate(1.0 - (1.0 - reflect) * transmit);
    let rgb = (body * (1.0 - reflect) * (1.0 - transmit) + mirror * sky * sky) / max(alpha, 0.001);
    var out: FragmentOutput;
    out.color = main_pass_post_lighting_processing(pbr, vec4(rgb, alpha));
    return out;
}
