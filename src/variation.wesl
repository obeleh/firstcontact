import bevy_pbr::render::{
    forward_io::{VertexOutput, FragmentOutput},
    pbr_bindings::{material, base_color_texture, base_color_sampler},
    pbr_fragment::{pbr_input_from_standard_material, tile_hash},
    pbr_functions::{alpha_discard, apply_pbr_lighting, main_pass_post_lighting_processing},
    pbr_types::{PbrInput, STANDARD_MATERIAL_FLAGS_UNLIT_BIT},
};

struct Variation {
    controls: vec4<f32>,
    scales: vec4<f32>,
    brick: vec4<f32>,
    misc: vec4<f32>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> variation: Variation;

fn noise_plane(p: vec2<f32>) -> f32 {
    let c = floor(p);
    let t = smoothstep(vec2(0.0), vec2(1.0), fract(p));
    return mix(mix(tile_hash(c).z, tile_hash(c + vec2(1.0, 0.0)).z, t.x),
               mix(tile_hash(c + vec2(0.0, 1.0)).z, tile_hash(c + vec2(1.0)).z, t.x), t.y);
}

fn world_noise(p: vec3<f32>, seed: vec2<f32>) -> f32 {
    let layer = floor(p.y);
    let uv = p.xz + seed + layer * vec2(37.0, 17.0);
    return mix(noise_plane(uv), noise_plane(uv + vec2(37.0, 17.0)),
               smoothstep(0.0, 1.0, fract(p.y))) * 2.0 - 1.0;
}

fn texel(uv: vec2<f32>, dx: vec2<f32>, dy: vec2<f32>) -> vec3<f32> {
    return textureSampleGrad(base_color_texture, base_color_sampler, uv, dx, dy).rgb;
}

// Each edge belongs to the tile on its right or below. Two possible
// phases per edge give 16 interiors without requiring a second texture.
// At corners all four tiles converge on the unshifted texture.
fn wang(uv: vec2<f32>, seed: vec2<f32>, dx: vec2<f32>, dy: vec2<f32>) -> vec3<f32> {
    let c = floor(uv) + seed;
    let west_north = step(vec2(0.5), tile_hash(c).xy);
    let east_south = step(vec2(0.5), vec2(tile_hash(c + vec2(1.0, 0.0)).x,
                                          tile_hash(c + vec2(0.0, 1.0)).y));
    let f = fract(uv);
    let edge = select(west_north, east_south, f > vec2(0.5));
    let w = smoothstep(vec2(0.0), vec2(0.23), min(f, 1.0 - f));
    let center = tile_hash(west_north + 2.0 * east_south + seed).xy;
    let side = texel(uv + vec2(0.27, 0.61) * (1.0 + edge.x), dx, dy);
    let end_row = texel(uv + vec2(0.43, 0.19) * (1.0 + edge.y), dx, dy);
    return mix(mix(texel(uv, dx, dy), end_row, w.x),
               mix(side, texel(uv + center, dx, dy), w.x), w.y);
}

// Convert texture coordinates back to mesh UVs so Bevy applies its
// material transform once, including for the normal and depth maps.
fn mesh_uv(uv: vec2<f32>) -> vec2<f32> {
    let m = material.uv_transform;
    let a = m[0].xy;
    let b = m[1].xy;
    let p = uv - m[2].xy;
    return (p.x * vec2(b.y, -a.y) + p.y * vec2(-b.x, a.x)) / (a.x*b.y - b.x*a.y);
}

fn surface(input: VertexOutput, front: bool, uv: vec2<f32>, seed: vec2<f32>) -> PbrInput {
    var v = input;
    let b = variation.brick;
    var interior = 1.0;
    var tone = vec3(0.0);
    let dx = dpdx(uv);
    let dy = dpdy(uv);
    if variation.controls.y > 0.0 {
        // The fork's STOCHASTIC_TILING samples all PBR maps together.
        v.uv = mesh_uv(uv + seed);
    } else if b.x > 0.0 {
        var grid = uv * b.xy;
        grid.x += fract(floor(grid.y) * 0.5);
        let edge = min(fract(grid), 1.0 - fract(grid));
        let mask = smoothstep(vec2(0.045, 0.09), vec2(0.16, 0.26), edge);
        let footprint = max(abs(dx), abs(dy)) * b.xy;
        interior = mask.x * mask.y * (1.0 - smoothstep(0.2, 0.6, max(footprint.x, footprint.y)));
        let random = tile_hash(floor(grid) + seed) * 2.0 - 1.0;
        tone = random * interior;
        v.uv = mesh_uv(uv + random.yz * vec2(0.09, 0.14) * variation.misc.x * interior / b.xy);
    } else {
        v.uv = mesh_uv(uv);
    }
    var pbr = pbr_input_from_standard_material(v, front);
    var rgb = pbr.material.base_color.rgb;
    if variation.controls.w > 0.0 {
        rgb = wang(uv, seed, dx, dy) * material.base_color.rgb;
        @if(VERTEX_COLORS)
        rgb *= input.color.rgb;
    }
    // Vary warmth separately from brightness, preserving the mortar.
    rgb *= 1.0 + (tone.x * 0.8 + tone.z * vec3(0.2, 0.0, -0.2)) * b.z;
    pbr.material.perceptual_roughness = saturate(pbr.material.perceptual_roughness + tone.y * b.w);
    let detail = variation.scales.z;
    if detail > 0.0 {
        // Subtract a coarser mip to retain grain without tinting the
        // surface. Use continuous gradients across tile and brick borders.
        let p = uv * detail + seed;
        let grain = texel(p, dx * detail, dy * detail) -
                    texel(p, dx * detail * 8.0, dy * detail * 8.0);
        rgb *= 1.0 + dot(grain, vec3(0.2126, 0.7152, 0.0722)) * variation.scales.w * interior;
    }
    pbr.material.base_color = vec4(rgb, pbr.material.base_color.a);
    return pbr;
}

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) front: bool) -> FragmentOutput {
    let world = in.world_position.xyz;
    let seed = tile_hash(vec2(variation.controls.x, 31.0)).xy * 64.0;
    let period = variation.controls.z;
    var pbr: PbrInput;
    if period > 0.0 {
        let p = world / period;
        let n = abs(in.world_normal);
        let w = n*n*n*n;
        let k = w / dot(w, vec3(1.0));
        pbr = surface(in, front, p.zy, seed);
        let y = surface(in, front, p.xz, seed);
        let z = surface(in, front, p.xy, seed);
        pbr.material.base_color = pbr.material.base_color * k.x + y.material.base_color * k.y + z.material.base_color * k.z;
        pbr.material.perceptual_roughness = dot(k, vec3(pbr.material.perceptual_roughness,
            y.material.perceptual_roughness, z.material.perceptual_roughness));
        pbr.material.metallic = dot(k, vec3(pbr.material.metallic, y.material.metallic, z.material.metallic));
        pbr.N = normalize(pbr.N * k.x + y.N * k.y + z.N * k.z);
    } else {
        pbr = surface(in, front, (material.uv_transform * vec3(in.uv, 1.0)).xy, seed);
    }
    var rgb = pbr.material.base_color.rgb;
    if variation.scales.x > 0.0 {
        let weather = world_noise(world / variation.scales.x, seed);
        rgb *= 1.0 + vec3(1.0, 0.89, 0.74) * weather * variation.scales.y;
    }
    pbr.material.base_color = alpha_discard(pbr.material.flags, pbr.material.alpha_cutoff,
                                           vec4(rgb, pbr.material.base_color.a));
    var out: FragmentOutput;
    if (pbr.material.flags & STANDARD_MATERIAL_FLAGS_UNLIT_BIT) == 0u {
        out.color = apply_pbr_lighting(pbr);
    } else {
        out.color = pbr.material.base_color;
    }
    out.color = main_pass_post_lighting_processing(pbr, out.color);
    return out;
}
