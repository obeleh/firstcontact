import bevy_pbr::{
    decal::clustered::apply_decals,
    render::{
        forward_io::{VertexOutput, FragmentOutput},
        mesh_view_bindings::{lights, view},
        pbr_fragment::pbr_input_from_standard_material,
        pbr_functions::{alpha_discard, apply_pbr_lighting, main_pass_post_lighting_processing},
        pbr_types::PbrInput,
    },
};

@if(VISIBILITY_RANGE_DITHER)
import bevy_pbr::render::pbr_functions::visibility_range_dither;

// First Contact uses one directional light for the sun. Match the view ray
// against it and keep the response on the underside of the authored leaf
// normal. The normal used by the regular PBR pass stays untouched.
fn backlight(pbr: PbrInput, lit: vec3<f32>) -> vec3<f32> {
    if lights.n_directional_lights == 0u {
        return vec3(0.0);
    }
    let sun = &lights.directional_lights[0u];
    let to_sun = (*sun).direction_to_light;
    let alignment = smoothstep(0.67, 1.0, dot(-pbr.V, to_sun));
    let underside = smoothstep(-0.32, 0.32, dot(pbr.world_normal, to_sun));
    let falloff = alignment * alignment * underside;

    // Scale by the existing lit colour so shaded needles stay dark. Cap the
    // gain by the current sun intensity, including at night and in storms.
    let brightness = dot(lit, vec3(0.2126, 0.7152, 0.0722));
    let sunlight = (*sun).color.rgb * view.exposure;
    let gain = min(brightness * 2.45, max(sunlight.r, sunlight.g) * 0.27);
    // Keep the albedo's variation across the leaf while favouring amber over
    // blue in the light scattered towards the viewer.
    let colour = pbr.material.base_color.rgb;
    let leaf = colour / max(max(colour.r, colour.g), max(colour.b, 0.025));
    return gain * falloff * mix(leaf, vec3(1.0), 0.32) * vec3(1.0, 0.62, 0.09);
}

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) front: bool) -> FragmentOutput {
@if(VISIBILITY_RANGE_DITHER)
    visibility_range_dither(in.position, in.visibility_range_dither);

    var pbr = pbr_input_from_standard_material(in, front);
    pbr.material.base_color = alpha_discard(
        pbr.material.flags,
        pbr.material.alpha_cutoff,
        pbr.material.base_color,
    );
    apply_decals(&pbr);

    let lit = apply_pbr_lighting(pbr);
    var out: FragmentOutput;
    out.color = main_pass_post_lighting_processing(
        pbr, vec4(lit.rgb + backlight(pbr, lit.rgb), lit.a),
    );
    return out;
}
