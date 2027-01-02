import bevy_pbr::render::{
    mesh_functions,
    skinning,
    view_transformations::position_world_to_clip,
};
@if(PREPASS_PIPELINE)
import bevy_pbr::prepass::io::{Vertex, VertexOutput, decompress_vertex};
@else
import bevy_pbr::render::forward_io::{Vertex, VertexOutput, decompress_vertex};
@if(PREPASS_PIPELINE)
import bevy_render::globals::Globals;
@else
import bevy_pbr::render::mesh_view_bindings::globals;

@if(PREPASS_PIPELINE)
@group(0) @binding(1) var<uniform> globals: Globals;

@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> current: array<vec4<f32>, 1024>;
@group(constants::MATERIAL_BIND_GROUP) @binding(101) var<uniform> prior: array<vec4<f32>, 1024>;

@group(constants::MATERIAL_BIND_GROUP) @binding(102) var<uniform> knots: array<vec4<f32>, 1024>;

// The same world-space support patch is shared with the CPU virtual
// particles. Each row packs twenty heights into five vec4s.
fn control(index: u32, before: bool) -> vec4<f32> {
    if before { return prior[index]; }
    return current[index];
}

fn height(i: u32, before: bool) -> f32 {
    return control(910u + i / 4u, before)[i % 4u];
}

// A point on the rifle axis has no unique radial normal. Use the
// tangent under the sewn knot for the entire strip. Bias it towards
// the sewn side of the sight so a raised rifle can pass above a fold.
fn receiver(knot: vec3<f32>, side: f32, before: bool) -> vec4<f32> {
    let right = control(1023u, before);
    if right.w == 0.0 { return vec4(0.0); }
    let start = control(1011u, before);
    let axis = control(1012u, before);
    let along = clamp(dot(knot - start.xyz, axis.xyz) * axis.w, 0.0, 1.0);
    let centre = start.xyz + along * axis.xyz;
    let d = knot - centre + right.xyz * (side * 0.032);
    var normal = right.xyz;
    if dot(d, d) > 1e-10 { normal = normalize(d); }
    return vec4(normal, dot(normal, centre) + start.w);
}

fn above(at: vec3<f32>, plane: vec4<f32>) -> vec3<f32> {
    return at + plane.xyz * max(0.0, plane.w - dot(plane.xyz, at));
}

fn contact(at: vec3<f32>, field: vec4<f32>, before: bool) -> vec3<f32> {
    if field.z == 0.0 { return at; }
    var p = at;
    // Only the hood consumes its first guard as a tangent plane.
    let first = u32(control(1023u, before).w);
    for (var k = first; k < u32(field.w); k++) {
        let start = control(1011u + 2u * k, before);
        let axis = control(1012u + 2u * k, before);
        // A bent knee can sweep the whole calf under the cape. Bring
        // both edges over it before radial separation, or opposite edges
        // can choose opposite sides of the same leg.
        if axis.w < 0.0 && axis.y > -0.22 {
            let rel = p.xz - start.xz;
            let along = clamp(dot(rel, axis.xz) / max(dot(axis.xz, axis.xz), 1e-6), 0.0, 1.0);
            let across = length(rel - axis.xz * along);
            let over = start.y + axis.y * along + 0.084 - 0.9 * max(0.0, across - 0.045);
            let lift = clamp((0.16 - across) / 0.07, 0.0, 1.0)
                * clamp((axis.y + 0.22) / 0.10, 0.0, 1.0);
            p.y += max(0.0, over - p.y) * lift;
        }
        let v = p - start.xyz;
        let d = v - axis.xyz * clamp(dot(v, axis.xyz) * abs(axis.w), 0.0, 1.0);
        let r2 = dot(d, d);
        if r2 < start.w * start.w {
            p += d * (start.w * inverseSqrt(max(1e-10, r2)) - 1.0);
        }
    }
    let q = clamp((p.xz - field.xy) * field.z, vec2(0.0), vec2(19.0));
    let cell = min(floor(q), vec2(18.0));
    let i = u32(cell.x) + 20u * u32(cell.y);
    let uv = q - cell;
    let a = mix(height(i, before), height(i + 1u, before), uv.x);
    let b = mix(height(i + 20u, before), height(i + 21u, before), uv.x);
    p.y = max(p.y, mix(a, b, uv.y) + 0.003);
    return p;
}

// Allow the fold to straighten by 6%. On the far side of a step the
// nearest feasible point can be back on the knot's side of the lip.
fn draped(at: vec3<f32>, pin: vec3<f32>, reach: f32, field: vec4<f32>, before: bool) -> vec3<f32> {
    var p = contact(at, field, before);
    let span = distance(p, pin);
    if span > reach {
        p = contact(mix(pin, p, reach / span), field, before);
        if distance(p, pin) > reach + 0.0001 {
            p = contact(mix(pin, p, 0.5), field, before);
            if distance(p, pin) > reach + 0.0001 { return pin; }
        }
    }
    return p;
}

fn sway(world: vec4<f32>, strip: vec2<f32>, seam_x: f32, time: f32, before: bool) -> vec4<f32> {
    let field = control(1010u, before);

    // Only the two woven backings have tangent frames and tiled UVs.
    @if(VERTEX_TANGENTS) {
        let side = select(-1.0, 1.0, seam_x > 0.075);
        let woven = above(world.xyz, receiver(world.xyz, side, before));
        return vec4(contact(woven, field, before), 1.0);
    }
    @if(!VERTEX_TANGENTS) {
        let ribbon = floor(strip.x);
        let index = 2u * u32(ribbon);
        let t = select(clamp(2.0 * fract(strip.x) - 0.5, 0.0, 1.0), 0.0, strip.y < 0.0001);
        let mid = control(index, before);
        let end = control(index + 1u, before);
        let lower = max(0.0, (t - 0.68) / 0.32);
        let bend = mix(mid.xyz * min(t / 0.68, 1.0), end.xyz, lower);
        let phase = fract(ribbon * 0.618034) * 6.2831853;
        let gust = time - 0.65 * strip.y;
        let flutter = vec3(sin(gust * 7.3 + phase * 3.0), 0.0, sin(gust * 5.1 + phase * 2.0)) * 0.6
            + vec3(sin(gust * 13.7 + phase * 5.0), 0.0, cos(gust * 11.3 + phase * 7.0)) * 0.25;
        let offset = bend + flutter * (min(strip.y * 0.042, 0.006) * t);
        // Tether the flutter and the fold to the same contact-adjusted
        // backing. If the tether straddles a riser, slide back onto its tread.
        if field.z == 0.0 { return world + vec4(offset, 0.0); }
        let knot = knots[u32(ribbon) + select(0u, 512u, before)];
        let free = knot.w;
        let rest = mix(knot.xyz, world.xyz, free);
        let plane = receiver(knot.xyz, end.w, before);
        let pin = contact(above(knot.xyz, plane), field, before);
        let reach = distance(rest, knot.xyz) * 1.06 + 0.002;
        let anchor = draped(above(rest, plane), pin, reach, field, before);
        let limit = mid.w * t * free;
        var p = draped(above(rest + free * offset, plane), pin, reach, field, before);
        let stretch = distance(p, anchor);
        if stretch > limit {
            p = contact(mix(anchor, p, limit / stretch), field, before);
            if distance(p, anchor) > limit + 0.00001 || distance(p, pin) > reach + 0.0001 {
                p = anchor;
            }
        }
        return vec4(p, 1.0);
    }
}

@vertex
fn vertex(input: Vertex) -> VertexOutput {
    let v = decompress_vertex(input, input.instance_index);
    var out: VertexOutput;
    // The cape's strips are skinned to its bones; the hood's ride the head.
    var model = mesh_functions::get_world_from_local(v.instance_index);
    @if(SKINNED) {
        model = skinning::skin_model(v.joint_indices, v.joint_weights, input.instance_index);
    }
    var strip = vec2(0.0);
    @if(VERTEX_UVS_A) {
        strip = v.uv;
        out.uv = v.uv;
    }
    @if(VERTEX_UVS_B) {
        out.uv_b = v.uv_b;
    }
    @if(PREPASS_PIPELINE && MOTION_VECTOR_PREPASS) {
        var previous = mesh_functions::get_previous_world_from_local(v.instance_index);
        @if(SKINNED) {
            previous = skinning::skin_prev_model(v.joint_indices, v.joint_weights, input.instance_index);
        }
        let before = mesh_functions::mesh_position_local_to_world(previous, vec4(v.position, 1.0));
        out.previous_world_position = sway(before, strip, v.position.x, globals.time - globals.delta_time, true);
    }
    let rest = mesh_functions::mesh_position_local_to_world(model, vec4(v.position, 1.0));
    let world = sway(rest, strip, v.position.x, globals.time, false);
    out.world_position = world;
    out.position = position_world_to_clip(world.xyz);
    @if(UNCLIPPED_DEPTH_ORTHO_EMULATION) {
        out.unclipped_depth = out.position.z;
        out.position.z = min(out.position.z, 1.0);
    }
    @if((!PREPASS_PIPELINE || NORMAL_PREPASS_OR_DEFERRED_PREPASS) && SKINNED)
    out.world_normal = skinning::skin_normals(model, v.normal);
    @if((!PREPASS_PIPELINE || NORMAL_PREPASS_OR_DEFERRED_PREPASS) && !SKINNED)
    out.world_normal = mesh_functions::mesh_normal_local_to_world(v.normal, v.instance_index);
    @if((!PREPASS_PIPELINE || NORMAL_PREPASS_OR_DEFERRED_PREPASS) && VERTEX_TANGENTS)
    out.world_tangent = mesh_functions::mesh_tangent_local_to_world(model, v.tangent, input.instance_index);
    @if(VERTEX_COLORS)
    out.color = v.color;
    @if(VERTEX_OUTPUT_INSTANCE_INDEX)
    out.instance_index = v.instance_index;
    return out;
}
