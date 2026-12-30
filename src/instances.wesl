import bevy_pbr::render::{
    mesh_functions,
    view_transformations::position_world_to_clip,
};
@if(PREPASS_PIPELINE)
import bevy_pbr::prepass::io::{Vertex, VertexOutput, decompress_vertex};
@else
import bevy_pbr::render::forward_io::{Vertex, VertexOutput, decompress_vertex};

@if(BINDLESS)
import bevy_pbr::render::mesh_bindings::mesh;

@if(BINDLESS)
enable wgpu_binding_array;

struct Placements {
    values: array<vec4<f32>>,
}

@if(BINDLESS) {
    @group(constants::MATERIAL_BIND_GROUP) @binding(100) var<storage, read> indices: array<u32>;
    @group(constants::MATERIAL_BIND_GROUP) @binding(101) var<storage, read> layers: binding_array<Placements>;
} @else {
    @group(constants::MATERIAL_BIND_GROUP) @binding(50) var<storage, read> layer: Placements;
}

fn placement(instance: u32, index: u32) -> vec4<f32> {
    @if(BINDLESS) {
        let slot = mesh[instance].material_and_lightmap_bind_group_slot & 0xffffu;
        return layers[indices[slot]].values[index];
    } @else {
        return layer.values[index];
    }
}

@vertex
fn vertex(input: Vertex) -> VertexOutput {
    var out: VertexOutput;
    let v = decompress_vertex(input, input.instance_index);
    let model = mesh_functions::get_world_from_local(input.instance_index);
    let tag = mesh_functions::get_tag(input.instance_index);
    var local = vec4(v.position, 1.0);
    out.uv = v.uv;

    // Both bamboo meshes carry attachment data in their second UV set.
    // Deform them identically in the camera, depth and shadow passes.
    @if(VERTEX_UVS_B) {
        let plant = placement(input.instance_index, tag);
        if plant.z == 0.0 {
            // Card vertices scale about their twig root. Move the root to
            // the new arch and radius, keeping its 3 cm clearance.
            let i = u32(v.uv_b.x);
            let spine = placement(input.instance_index, i).xyz;
            let radial = placement(input.instance_index, i + 1u);
            let root = spine + radial.xyz * (radial.w + 0.03);
            let moved = spine * plant.x + radial.xyz * (radial.w * plant.y + 0.03);
            local = vec4(moved + (v.position - root) * plant.w, 1.0);
            out.color = v.color * placement(input.instance_index, tag + 1u);
        } else {
            let spine = vec3(v.uv_b, 0.0);
            local = vec4(spine * plant.x + (v.position - spine) * plant.y, 1.0);
            out.uv.y *= plant.z;
            out.color = placement(input.instance_index, tag + 1u);
        }
        out.uv_b = v.uv_b;
    }

    // Apply the original texture periods after projection on the unit box.
    // Roof courses can run across a hip. Cylinder UVs already follow its axis.
    @if(!VERTEX_UVS_B && (!PREPASS_PIPELINE || NORMAL_PREPASS_OR_DEFERRED_PREPASS)) {
        let r = placement(input.instance_index, tag);
        out.color = placement(input.instance_index, tag + 1u);
        var scale = r.xy;
        if r.w != 2.0 {
            if v.normal.y != 0.0 {
                scale = r.xz;
            } else if v.normal.x != 0.0 {
                scale = r.zy;
            }
            if r.w == 1.0 {
                scale = scale.yx;
            }
        }
        out.uv *= scale;
    }
    @if(!PREPASS_PIPELINE || NORMAL_PREPASS_OR_DEFERRED_PREPASS) {
        out.world_normal = mesh_functions::mesh_normal_local_to_world(v.normal, input.instance_index);
        @if(VERTEX_TANGENTS)
        out.world_tangent = mesh_functions::mesh_tangent_local_to_world(model, v.tangent, input.instance_index);
    }

    out.world_position = mesh_functions::mesh_position_local_to_world(model, local);
    out.position = position_world_to_clip(out.world_position.xyz);
    @if(UNCLIPPED_DEPTH_ORTHO_EMULATION) {
        out.unclipped_depth = out.position.z;
        out.position.z = min(out.position.z, 1.0);
    }
    @if(PREPASS_PIPELINE && MOTION_VECTOR_PREPASS)
    out.previous_world_position = mesh_functions::mesh_position_local_to_world(
        mesh_functions::get_previous_world_from_local(input.instance_index), local);
    @if(VERTEX_OUTPUT_INSTANCE_INDEX)
    out.instance_index = input.instance_index;
    return out;
}
