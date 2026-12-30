import bevy_render::view::View;

struct Region {
    base_radius: vec4<f32>,
    tint_height: vec4<f32>,
    density: vec4<f32>,
}

@group(0) @binding(0) var<uniform> view: View;
@group(0) @binding(1) var<storage, read> regions: array<Region>;
@group(0) @binding(2) var<uniform> clock: vec4<f32>;
@if(MULTISAMPLED)
@group(0) @binding(3) var depth: texture_depth_multisampled_2d;
@else
@group(0) @binding(3) var depth: texture_depth_2d;

struct VertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) @interpolate(flat) region: u32,
}

@vertex
fn vertex(@builtin(vertex_index) vertex_id: u32, @builtin(instance_index) index: u32) -> VertexOutput {
    let region = regions[index];
    let radius = region.base_radius.w;
    let height = region.tint_height.w;
    var lo = vec2(1.0);
    var hi = vec2(-1.0);
    var in_front = false;
    var crosses_near = false;
    // Rasterize the projected bounds. Usually the volume covers only a
    // short strip along the water. Near-plane intersections need care:
    // an unprojectable corner can extend beyond the viewport.
    for (var corner = 0u; corner < 8u; corner++) {
        let local = vec3(
            select(-radius, radius, (corner & 1u) != 0u),
            select(0.0, height, (corner & 2u) != 0u),
            select(-radius, radius, (corner & 4u) != 0u),
        );
        let clip = view.clip_from_world * vec4(region.base_radius.xyz + local, 1.0);
        if clip.w > 0.0 {
            let ndc = clip.xy / clip.w;
            lo = min(lo, ndc);
            hi = max(hi, ndc);
            in_front = true;
        } else {
            crosses_near = true;
        }
    }
    if !in_front {
        lo = vec2(0.0);
        hi = lo;
    } else if crosses_near {
        lo = vec2(-1.0);
        hi = vec2(1.0);
    }
    let corners = array<vec2<f32>, 6>(
        vec2(0.0, 0.0), vec2(1.0, 0.0), vec2(1.0, 1.0),
        vec2(0.0, 0.0), vec2(1.0, 1.0), vec2(0.0, 1.0),
    );
    let xy = mix(clamp(lo, vec2(-1.0), vec2(1.0)), clamp(hi, vec2(-1.0), vec2(1.0)), corners[vertex_id]);
    return VertexOutput(vec4(xy, 0.0, 1.0), index);
}

fn scene_depth(pixel: vec2<i32>) -> f32 {
    @if(MULTISAMPLED) {
        // Nearest reversed-Z depth prevents fog behind a silhouette from
        // spilling into its foreground samples at an MSAA edge.
        var closest = 0.0;
        for (var i = 0u; i < textureNumSamples(depth); i++) {
            closest = max(closest, textureLoad(depth, pixel, i32(i)));
        }
        return closest;
    } @else {
        return textureLoad(depth, pixel, 0);
    }
}

fn hash(cell: vec2<f32>) -> f32 {
    let p = fract(vec3(cell.xyx) * 0.1031);
    let q = p + dot(p, p.yzx + 33.33);
    return fract((q.x + q.y) * q.z);
}

fn noise(p: vec2<f32>) -> f32 {
    let cell = floor(p);
    let f = fract(p);
    let t = f * f * (3.0 - 2.0 * f);
    return mix(
        mix(hash(cell), hash(cell + vec2(1.0, 0.0)), t.x),
        mix(hash(cell + vec2(0.0, 1.0)), hash(cell + 1.0), t.x),
        t.y,
    );
}

@fragment
fn fragment(input: VertexOutput) -> @location(0) vec4<f32> {
    let region = regions[input.region];
    let uv = (input.position.xy - view.main_pass_viewport.xy) / view.main_pass_viewport.zw;
    let ndc = uv * vec2(2.0, -2.0) + vec2(-1.0, 1.0);
    let depth_ndc = scene_depth(vec2<i32>(input.position.xy));
    let end_h = view.world_from_clip * vec4(ndc, depth_ndc, 1.0);
    let ray_scaled = end_h.xyz - view.world_position * end_h.w;
    let ray_length = length(ray_scaled);
    let ray = ray_scaled / ray_length;
    let origin = view.world_position - region.base_radius.xyz;
    let radius = region.base_radius.w;
    let height = region.tint_height.w;

    // Intersect a capped cylinder, then stop at the geometry written by the
    // main pass. Inside a region, start at the viewer.
    let a = max(dot(ray.xz, ray.xz), 1e-8);
    let b = dot(origin.xz, ray.xz);
    let c = dot(origin.xz, origin.xz) - radius * radius;
    let discriminant = b * b - a * c;
    if discriminant <= 0.0 {
        discard;
    }
    let extent = sqrt(discriminant);
    let safe_y = select(min(ray.y, -1e-6), max(ray.y, 1e-6), ray.y >= 0.0);
    let cap_a = -origin.y / safe_y;
    let cap_b = (height - origin.y) / safe_y;
    let scene_distance = ray_length / max(end_h.w, 1e-8);
    let near = max(0.0, max((-b - extent) / a, min(cap_a, cap_b)));
    let far = min(scene_distance, min((-b + extent) / a, max(cap_a, cap_b)));
    if far <= near {
        discard;
    }

    // Midpoint integration over the visible part of the cylinder.
    // Two bands share the same world-space phase in neighbouring volumes.
    let step = (far - near) / 8.0;
    let drift = vec2(0.045, 0.21) * clock.x;
    var depth_sum = 0.0;
    for (var i = 0u; i < 8u; i++) {
        let point = origin + ray * (near + (f32(i) + 0.5) * step);
        let horizontal = 1.0 - smoothstep(0.28, 1.0, length(point.xz) / radius);
        let y = point.y / height;
        let vertical = smoothstep(0.0, 0.10, y) * (1.0 - smoothstep(0.12, 1.0, y));
        let p = point.xz + region.base_radius.xz;
        let broad = noise((p - drift + point.y * vec2(3.2, -1.5)) * vec2(0.11, 0.16));
        let fine = noise((p - drift * 1.45 + point.y * vec2(-1.0, 2.0)) * vec2(0.30, 0.37));
        let patches = mix(0.025, 1.0, smoothstep(0.45, 0.70, 0.64 * broad + 0.36 * fine));
        depth_sum += horizontal * vertical * patches;
    }
    let opacity = 1.0 - exp(-region.density.x * clock.y * depth_sum * step);
    return vec4(region.tint_height.rgb * clock.z * opacity, opacity);
}
