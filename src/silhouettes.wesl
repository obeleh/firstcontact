// Soldiers in one flat colour with an outline, in front of everything else
// (see silhouettes.rs).
import bevy_pbr::render::{
    skinning,
    mesh_functions,
    view_transformations::position_world_to_clip,
    mesh_view_bindings::view,
    forward_io::{Vertex, VertexOutput, decompress_vertex},
};

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> color: vec4<f32>;
// How far an outline stands out from the body, a metre away; 0 for the body.
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var<uniform> grown: f32;

@vertex
fn vertex(input: Vertex) -> VertexOutput {
    var out: VertexOutput;
    let v = decompress_vertex(input, input.instance_index);
    @if(SKINNED)
    let model = skinning::skin_model(v.joint_indices, v.joint_weights, input.instance_index);
    @else
    let model = mesh_functions::get_world_from_local(input.instance_index);
    out.world_position = mesh_functions::mesh_position_local_to_world(model, vec4<f32>(v.position, 1.0));
    @if(SKINNED)
    out.world_normal = skinning::skin_normals(model, v.normal);
    @else
    out.world_normal = mesh_functions::mesh_normal_local_to_world(v.normal, input.instance_index);
    var clip = position_world_to_clip(out.world_position.xyz);
    if grown > 0.0 {
        // As wide on screen at any distance.
        let edge = out.world_position.xyz + normalize(out.world_normal) * grown * max(clip.w, 0.0);
        clip = position_world_to_clip(edge);
    }
    // Reversed depth: squeezed towards 1, every soldier is nearer than the
    // world, and they still sort among themselves.
    let z = clip.z / max(clip.w, 0.001) * 400.0;
    clip.z = clip.w * z / (1.0 + z);
    if grown > 0.0 {
        // Just behind the body it surrounds.
        clip.z *= 0.97;
    }
    out.position = clip;
    return out;
}

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    if grown > 0.0 {
        return vec4<f32>(color.rgb, 1.0);
    }
    // Shading keeps limbs and gear apart from the body.
    let v = normalize(view.world_position.xyz - in.world_position.xyz);
    let light = 0.38 + 0.62 * abs(dot(normalize(in.world_normal), v));
    return vec4<f32>(color.rgb * light, 1.0);
}
