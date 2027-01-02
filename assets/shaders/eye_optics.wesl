import bevy_pbr::render::{
    forward_io::{VertexOutput, FragmentOutput},
    mesh_functions::{get_world_from_local, get_tag},
    mesh_view_bindings::view,
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
};

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) front: bool) -> FragmentOutput {
    let state = unpack4x8unorm(get_tag(in.instance_index));
    let angles = (state.xy * 255.0 - 128.0) / 160.0;
    let model = get_world_from_local(in.instance_index);
    let basis = mat3x3(normalize(model[0].xyz), normalize(model[1].xyz), -normalize(model[2].xyz));
    let v = normalize(view.world_position - in.world_position.xyz) * basis;

    // Front-projected UVs from give-veteran-eyeballs.py, in millimetres.
    let scale = vec2(26.4, -26.4);
    let xy = (in.uv - 0.5) * scale;
    let r = length(xy);
    let iris = 1.0 - smoothstep(5.2, 5.9, r);
    // View through the curved cap onto a recessed iris. The rim stays
    // fixed; bound the shift at grazing angles by Snell's law.
    let ray = refract(-v, vec3(0.0, 0.0, 1.0), 0.75);
    let behind = xy + ray.xy / max(0.66, -ray.z) * 1.45 * saturate(1.0 - r * r / (5.7 * 5.7));
    let radius = length(behind);
    let pupil = mix(1.25, 2.65, state.w);
    // Map the new pupil edge to the original 1.75 mm edge, and the
    // limbus to itself. No phase shift in the scan's radial fibres.
    let mapped = select(1.75 + (radius - pupil) * 4.15 / (5.9 - pupil),
                        radius * 1.75 / pupil, radius < pupil);
    var surface = in;
    surface.uv = 0.5 + mix(xy, behind * (mapped / max(radius, 0.001)), iris) / scale;
    var pbr = pbr_input_from_standard_material(surface, front);

    // Return to the head frame so the contact shading stays at the
    // lids when the eye turns. The lower margin only wets the globe.
    let z = sqrt(max(0.0, 144.0 - r * r));
    let y = xy.y * cos(angles.y) + z * sin(angles.y);
    let x = xy.x * cos(angles.x) - (z * cos(angles.y) - xy.y * sin(angles.y)) * sin(angles.x);
    let height = y - clamp(angles.y * 10.0, -2.5, 2.5) * (1.0 - state.z);
    let arch = x * x * 0.027;
    let upper = 3.9 - arch - 8.3 * state.z;
    let lower = -4.65 + arch + 0.9 * state.z;
    let lid = smoothstep(-0.7, 3.8, upper - height);
    let corner = smoothstep(5.0, 11.0, abs(x));
    let rim = (1.0 - smoothstep(0.0, 0.68, height - lower)) * (1.0 - corner) * (1.0 - state.z);
    let light = (0.48 + 0.52 * lid) * (1.0 - 0.42 * corner);
    let limbus = smoothstep(4.5, 5.4, r) * (1.0 - smoothstep(5.5, 6.1, r));
    let tint = mix(vec3(0.89, 0.92, 0.96), vec3(1.33, 1.56, 1.82), iris);
    pbr.material.base_color = vec4(pbr.material.base_color.rgb * tint * light * (1.0 - 0.32 * limbus), 1.0);

    // Smooth optical surface over the coarser diffuse globe. Widen
    // subpixel highlights with distance to reduce sparkle in motion.
    let cap = normalize(vec3(xy, z * 0.65));
    // Roll the reflection up at the meniscus without a separate strip.
    pbr.clearcoat_N = basis * normalize(cap + vec3(0.0, rim * 0.82, 0.0));
    // The brow and cheek leave a narrow view of bright sky. Restore
    // contrast in the filtered cube only where the cornea reflects it.
    let reflected = reflect(-pbr.V, pbr.clearcoat_N);
    let aperture = smoothstep(0.58, 1.0, dot(reflected, basis[2]));
    let sky = smoothstep(-0.04, 0.27, reflected.y) * aperture * aperture;
    pbr.specular_occlusion *= 1.0 + 6.0 * sky * (iris + rim * 0.25) * saturate(v.z);
    pbr.diffuse_occlusion *= 1.0 + iris * 0.75;
    // Broaden the glint on the thin lower margin to avoid a second sun spot.
    let wet = max(iris, rim);
    pbr.material.clearcoat *= mix(0.20, 1.0, wet) * (0.86 + 0.14 * lid);
    let pixel = min(1.0, length(fwidth(xy)) / 3.0);
    pbr.material.clearcoat_perceptual_roughness += 0.11 * pixel + 0.21 * (1.0 - wet) + 0.20 * rim;
    var out: FragmentOutput;
    out.color = main_pass_post_lighting_processing(pbr, apply_pbr_lighting(pbr));
    return out;
}
