#import bevy_pbr::{mesh_view_bindings::view, mesh_functions, view_transformations::position_world_to_clip}
#ifdef PREPASS_PIPELINE
#import bevy_pbr::prepass_io::{Vertex, VertexOutput}
#import bevy_render::globals::Globals
@group(0) @binding(1) var<uniform> globals: Globals;
#else
#import bevy_pbr::forward_io::{Vertex, VertexOutput}
#import bevy_pbr::mesh_view_bindings::globals
#endif

// The same world-space bend in the light and camera passes keeps shadows
// attached. Weight by height above the root so the hedge stays planted.
fn bend(time: f32, phase: f32, height: f32) -> vec4<f32> {
    let t = time * 1.65 + phase;
    let gust = sin(time * 0.44 + phase * 0.43) * 0.32 + 0.68;
    return vec4(-sin(t), 0.0, sin(t * 0.73 + 0.8) * 0.55, 0.0) * (height * 0.010 * gust);
}

@vertex
fn vertex(v: Vertex) -> VertexOutput {
    var out: VertexOutput;
    let model = mesh_functions::get_world_from_local(v.instance_index);
    var world = mesh_functions::mesh_position_local_to_world(model, vec4(v.position, 1.0));
#ifdef VERTEX_UVS_A
    // Privet has no UVs. Meadow ribbons store phase variation and elevation above the root.
    // Nearby blades share gusts but have different stiffness and flutter.
    out.uv = v.uv;
    let phase = dot(world.xz, vec2(1.35, 0.74)) + v.uv.x;
    let height = v.uv.y * min(21.0, v.uv.y * 115.0);
    let range = distance(world.xyz, view.world_position);
    let visible = smoothstep(0.23, 0.55, range) * (1.0 - smoothstep(2.65, 4.5, range));
    world.y -= (1.0 - visible) * (v.uv.y + 0.12);
#else
    let phase = dot(model[3].xz, vec2(0.36, 0.21));
    let height = max(world.y - model[3].y, 0.0);
#endif
#ifdef PREPASS_PIPELINE
#ifdef MOTION_VECTOR_PREPASS
    out.previous_world_position = world + bend(globals.time - globals.delta_time, phase, height);
#endif
#endif
    world += bend(globals.time, phase, height);
    out.world_position = world;
    out.position = position_world_to_clip(world.xyz);
#ifdef UNCLIPPED_DEPTH_ORTHO_EMULATION
    out.unclipped_depth = out.position.z;
    out.position.z = min(out.position.z, 1.0);
#endif
#ifdef PREPASS_PIPELINE
#ifdef NORMAL_PREPASS_OR_DEFERRED_PREPASS
    out.world_normal = mesh_functions::mesh_normal_local_to_world(v.normal, v.instance_index);
#endif
#else
    out.world_normal = mesh_functions::mesh_normal_local_to_world(v.normal, v.instance_index);
#endif
#ifdef VERTEX_COLORS
    out.color = v.color;
#endif
#ifdef VERTEX_OUTPUT_INSTANCE_INDEX
    out.instance_index = v.instance_index;
#endif
    return out;
}
