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

// How far a hanging strip leans, per metre below its knot, in the joint's
// frame, and how hard the wind flutters it.
@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> lean: vec4<f32>;
// The axis the strips are tied round: X and Z in the joint's frame.
@group(constants::MATERIAL_BIND_GROUP) @binding(101) var<uniform> axis: vec4<f32>;

// Each strip swings on its own. Its root stays on the knot and its free end
// trails furthest. `strip` holds the strip's own phase and the distance
// along it from the knot, in metres. The strip never swings in towards the
// head or body it hangs on.
fn sway(local: vec3<f32>, strip: vec2<f32>, time: f32) -> vec3<f32> {
    let along = strip.y * strip.y / (strip.y + 0.04);
    let phase = strip.x * 6.2831853;
    // Some strips are lighter and trail further than others.
    let lightness = fract(strip.x * 7.31);
    let give = 0.80 + 0.40 * lightness;
    // The gust reaches neighbouring fibres at different times. Let a
    // ripple travel down each strand, keeping the knot fixed.
    let gust = time - 0.19 * lightness - 0.65 * strip.y;
    let flutter = vec3(sin(gust * 7.3 + phase * 3.0), 0.0, sin(gust * 5.1 + phase * 2.0)) * 0.6
        + vec3(sin(gust * 13.7 + phase * 5.0), 0.0, cos(gust * 11.3 + phase * 7.0)) * 0.25;
    // Heavier bundles lag the landing. Let each free end recover
    // independently, with the impulse fading to zero at the knot.
    let lift = mix(axis.y, axis.w, lightness);
    let response = vec3(0.0, lift, 0.0);
    var off = (lean.xyz * give + flutter * lean.w + response) * along;
    let out = local.xz - axis.xz;
    let radial = out / max(length(out), 1e-4);
    let inward = min(dot(off.xz, radial), 0.0);
    off = vec3(off.x - inward * radial.x, off.y, off.z - inward * radial.y);
    return off;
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
    @if(PREPASS_PIPELINE && MOTION_VECTOR_PREPASS) {
        var previous = model;
        @if(SKINNED) {
            previous = skinning::skin_prev_model(v.joint_indices, v.joint_weights, input.instance_index);
        }
        let before = v.position + sway(v.position, strip, globals.time - globals.delta_time);
        out.previous_world_position = mesh_functions::mesh_position_local_to_world(previous, vec4(before, 1.0));
    }
    let local = v.position + sway(v.position, strip, globals.time);
    let world = mesh_functions::mesh_position_local_to_world(model, vec4(local, 1.0));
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
    @if(VERTEX_COLORS)
    out.color = v.color;
    @if(VERTEX_OUTPUT_INSTANCE_INDEX)
    out.instance_index = v.instance_index;
    return out;
}
