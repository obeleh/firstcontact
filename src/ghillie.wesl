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

// The root is fixed by the same joint weights as the woven backing.
// Interpolate two world-space displacements after skinning. Beyond 20 m
// these are zero, leaving only the travelling detail wave.
fn sway(world: vec4<f32>, strip: vec2<f32>, time: f32, before: bool) -> vec4<f32> {
    let ribbon = floor(strip.x);
    let index = 2u * u32(ribbon);
    let t = select(clamp(2.0 * fract(strip.x) - 0.5, 0.0, 1.0), 0.0, strip.y < 0.0001);
    var mid = current[index];
    var end = current[index + 1u];
    if before {
        mid = prior[index];
        end = prior[index + 1u];
    }
    let lower = max(0.0, (t - 0.68) / 0.32);
    let bend = mix(mid.xyz * min(t / 0.68, 1.0), end.xyz, lower);
    let phase = fract(ribbon * 0.618034) * 6.2831853;
    let gust = time - 0.65 * strip.y;
    let flutter = vec3(sin(gust * 7.3 + phase * 3.0), 0.0, sin(gust * 5.1 + phase * 2.0)) * 0.6
        + vec3(sin(gust * 13.7 + phase * 5.0), 0.0, cos(gust * 11.3 + phase * 7.0)) * 0.25;
    let offset = bend + flutter * (min(strip.y * 0.042, 0.006) * t);
    var p = world + vec4(offset, 0.0);
    // Keep the ribbon edges above the same support plane as their centres
    // when the observer rolls onto the pack. Zero weight in sway-only LOD.
    p.y += max(0.0, mid.w - p.y) * end.w;
    return p;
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
        var previous = mesh_functions::get_previous_world_from_local(v.instance_index);
        @if(SKINNED) {
            previous = skinning::skin_prev_model(v.joint_indices, v.joint_weights, input.instance_index);
        }
        let before = mesh_functions::mesh_position_local_to_world(previous, vec4(v.position, 1.0));
        out.previous_world_position = sway(before, strip, globals.time - globals.delta_time, true);
    }
    let rest = mesh_functions::mesh_position_local_to_world(model, vec4(v.position, 1.0));
    let world = sway(rest, strip, globals.time, false);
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
