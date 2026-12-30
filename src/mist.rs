//! Low, map-authored mist. A single instanced pass blends against the main
//! world depth and uses the same extinction on every graphics preset.
use super::{Controls, atmosphere::Sky, watch::Watch};
use crate::{
    net,
    sim::{Range, maps::MistRegion},
    weather::TimeOfDay,
};
use bevy::{
    core_pipeline::{
        direct_output::{VolumetricDepthRequired, resolve_world},
        schedule::{Core3d, Core3dSystems},
    },
    prelude::*,
    render::{
        Extract, ExtractSchedule, Render, RenderApp, RenderSystems,
        camera::ExtractedCamera,
        diagnostic::RecordDiagnostics,
        render_resource::*,
        renderer::{RenderContext, RenderDevice, RenderQueue, ViewQuery},
        view::{
            ExtractedView, ViewDepthStencilTexture, ViewTarget, ViewUniform, ViewUniformOffset,
            ViewUniforms,
        },
    },
};

const SHADER: Handle<Shader> = bevy::asset::uuid_handle!("1646537c-684c-4452-a64e-4e05d9e13408");

#[derive(ShaderType, Clone, Copy, PartialEq)]
struct Region {
    base_radius: Vec4,
    tint_height: Vec4,
    density: Vec4,
}

#[derive(Resource, Default)]
struct Frame {
    regions: Vec<Region>,
    clock: Vec4,
}

pub(super) fn install(app: &mut App) {
    // Capture and timing baseline. Connected players always receive the mist.
    let baseline = std::env::var("FC_MIST").as_deref() == Ok("0");
    app.insert_resource(Baseline(baseline))
        .init_resource::<Frame>()
        .add_systems(PostUpdate, update);
    app.world_mut()
        .resource_mut::<Assets<Shader>>()
        .insert(
            SHADER.id(),
            Shader::from_wesl(include_str!("mist.wesl"), "mist.wesl"),
        )
        .expect("static shader UUID");
    if let Some(render) = app.get_sub_app_mut(RenderApp) {
        render
            .init_resource::<Frame>()
            .init_resource::<Buffers>()
            .insert_resource(MistPipeline::new())
            .add_systems(ExtractSchedule, extract)
            .add_systems(Render, prepare.in_set(RenderSystems::PrepareResources))
            .add_systems(
                Core3d,
                draw.after(Core3dSystems::MainPass)
                    .before(Core3dSystems::EarlyPostProcess),
            );
    }
}

#[derive(Resource)]
struct Baseline(bool);

fn strength(time: TimeOfDay) -> f32 {
    let Some(minutes) = time.minutes() else {
        return 0.8;
    };
    let morning = ((f32::from(minutes) - 395.) / 175.).clamp(0., 1.);
    let twilight = ((f32::from(minutes) - 270.) / 90.).clamp(0., 1.);
    let smooth = |t: f32| t * t * (3. - 2. * t);
    smooth(twilight) * (1. - smooth(morning))
}

fn update(
    map: Res<Range>,
    (link, watch, controls): (Option<Res<net::Client>>, Res<Watch>, Res<Controls>),
    sky: Res<Sky>,
    time: Res<Time>,
    baseline: Res<Baseline>,
    mut frame: ResMut<Frame>,
    mut cached: Local<Vec<MistRegion>>,
) {
    if map.5.mist.is_empty() || (baseline.0 && link.is_none() && watch.feed().is_none()) {
        frame.regions.clear();
        cached.clear();
        return;
    }
    let first_frame = cached.is_empty();
    if *cached != map.5.mist {
        cached.clone_from(&map.5.mist);
        frame.regions.clear();
        frame.regions.extend(cached.iter().map(|region| {
            let [r, g, b] = region.color;
            let tint = Color::srgb(r, g, b).to_linear().to_vec3();
            Region {
                base_radius: Vec3::from_array(region.position).extend(region.radius),
                tint_height: tint.extend(region.height),
                density: Vec4::splat(region.density),
            }
        }));
    }
    let seconds = watch.feed().map_or_else(
        || {
            link.as_ref().map_or(controls.elapsed, |link| {
                link.snapshot_tick() as f32 * net::DT
            })
        },
        |feed| feed.tick as f32 * net::DT,
    );
    let wanted = strength(sky.time());
    if first_frame {
        frame.clock.y = wanted;
    } else {
        // Changing the admin clock eases into the new density. Match ticks
        // keep the drift phase independent of when a player joined.
        let blend = 1. - (-time.delta_secs() / 1.4).exp();
        frame.clock.y += (wanted - frame.clock.y) * blend;
    }
    frame.clock.x = seconds;
    // Keep shaded dawn fog from emitting midday light over the creek.
    frame.clock.z = 0.72 * (sky.now.ambient_brightness / 8500.).clamp(0.08, 1.).sqrt();
}

fn extract(frame: Extract<Res<Frame>>, mut render_frame: ResMut<Frame>) {
    render_frame.regions.clone_from(&frame.regions);
    render_frame.clock = frame.clock;
}

#[derive(Resource, Default)]
struct Buffers {
    clock: UniformBuffer<Vec4>,
    regions: StorageBuffer<Vec<Region>>,
}

fn prepare(
    frame: Res<Frame>,
    mut buffers: ResMut<Buffers>,
    mut need_depth: ResMut<VolumetricDepthRequired>,
    device: Res<RenderDevice>,
    queue: Res<RenderQueue>,
) {
    if frame.regions.is_empty() || frame.clock.y < 0.001 {
        return;
    }
    // The direct resolve normally discards opaque depth when no volumetric
    // fog is active. The gameplay mist still reads depth in that case.
    need_depth.0 = true;
    buffers.clock.set(frame.clock);
    buffers.clock.write_buffer(&device, &queue);
    if *buffers.regions.get() != frame.regions {
        buffers.regions.get_mut().clone_from(&frame.regions);
        buffers.regions.write_buffer(&device, &queue);
    }
}

#[derive(Resource)]
struct MistPipeline([BindGroupLayoutDescriptor; 2]);

impl MistPipeline {
    fn new() -> Self {
        use binding_types::*;
        Self(std::array::from_fn(|multisampled| {
            BindGroupLayoutDescriptor::new(
                "local mist",
                &BindGroupLayoutEntries::sequential(
                    ShaderStages::VERTEX_FRAGMENT,
                    (
                        uniform_buffer::<ViewUniform>(true),
                        storage_buffer_read_only::<Region>(false),
                        uniform_buffer::<Vec4>(false),
                        if multisampled == 0 {
                            texture_depth_2d()
                        } else {
                            texture_depth_2d_multisampled()
                        }
                        .visibility(ShaderStages::FRAGMENT),
                    ),
                ),
            )
        }))
    }
}

impl SpecializedRenderPipeline for MistPipeline {
    type Key = (TextureFormat, bool);

    fn specialize(&self, (format, multisampled): Self::Key) -> RenderPipelineDescriptor {
        let shader_defs = if multisampled {
            vec!["MULTISAMPLED".into()]
        } else {
            vec![]
        };
        RenderPipelineDescriptor {
            label: Some("local mist".into()),
            layout: vec![self.0[usize::from(multisampled)].clone()],
            vertex: VertexState {
                shader: SHADER,
                shader_defs: shader_defs.clone(),
                ..default()
            },
            fragment: Some(FragmentState {
                shader: SHADER,
                shader_defs,
                targets: vec![Some(ColorTargetState {
                    format,
                    blend: Some(BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask: ColorWrites::RED | ColorWrites::GREEN | ColorWrites::BLUE,
                })],
                ..default()
            }),
            ..default()
        }
    }
}

fn draw(
    world: &World,
    view: ViewQuery<(
        &ExtractedCamera,
        &ExtractedView,
        &ViewTarget,
        &ViewDepthStencilTexture,
        &ViewUniformOffset,
        &Msaa,
    )>,
    mut ctx: RenderContext,
    mut pipelines: Local<SpecializedRenderPipelines<MistPipeline>>,
) {
    let frame = world.resource::<Frame>();
    if frame.regions.is_empty() || frame.clock.y < 0.001 {
        return;
    }
    let entity = view.entity();
    let (camera, extracted, target, depth, offset, msaa) = view.into_inner();
    let buffers = world.resource::<Buffers>();
    let views = world.resource::<ViewUniforms>();
    let Some(depth) = depth.attachment.depth_stencil_views().depth_only_view() else {
        return;
    };
    let (Some(view), Some(regions), Some(clock)) = (
        views.uniforms.binding(),
        buffers.regions.binding(),
        buffers.clock.binding(),
    ) else {
        return;
    };
    let cache = world.resource::<PipelineCache>();
    let mist = world.resource::<MistPipeline>();
    let multisampled = msaa.samples() > 1;
    let key = (extracted.target_format, multisampled);
    let id = pipelines.specialize(cache, mist, key);
    let Some(pipeline) = cache.get_render_pipeline(id) else {
        return;
    };
    let color = resolve_world(world, entity, camera, target, extracted)
        .then(|| target.out_texture())
        .flatten()
        .unwrap_or_else(|| target.main_texture_view());
    let bind_group = ctx.render_device().create_bind_group(
        "local mist",
        &cache.get_bind_group_layout(&mist.0[usize::from(multisampled)]),
        &BindGroupEntries::sequential((view, regions, clock, depth)),
    );
    let diagnostics = ctx.diagnostic_recorder();
    let diagnostics = diagnostics.as_deref();
    let span = diagnostics.time_span(ctx.command_encoder(), "local_mist");
    let mut pass = ctx
        .command_encoder()
        .begin_render_pass(&RenderPassDescriptor {
            label: Some("local mist"),
            color_attachments: &[Some(RenderPassColorAttachment {
                view: color,
                depth_slice: None,
                resolve_target: None,
                ops: Operations {
                    load: LoadOp::Load,
                    store: StoreOp::Store,
                },
            })],
            ..default()
        });
    let UVec4 { x, y, z, w } = extracted.viewport;
    if camera.viewport.is_some() {
        pass.set_viewport(x as f32, y as f32, z as f32, w as f32, 0., 1.);
    }
    pass.set_pipeline(pipeline);
    pass.set_bind_group(0, &bind_group, &[offset.offset]);
    pass.draw(0..6, 0..frame.regions.len() as u32);
    drop(pass);
    span.end(ctx.command_encoder());
}

#[test]
fn dawn_mist_dissipates_as_the_clock_moves_into_daylight() {
    assert_eq!(strength(TimeOfDay::Night), 0.);
    assert_eq!(strength(TimeOfDay::Dawn), 1.);
    assert!(strength(TimeOfDay::Default) > 0.);
    let morning = [395, 420, 470, 510, 570].map(|minutes| strength(TimeOfDay::At(minutes)));
    assert!(morning.windows(2).all(|pair| pair[0] > pair[1]));
    assert_eq!(morning[4], 0.);
    assert_eq!(strength(TimeOfDay::Day), 0.);
    assert_eq!(strength(TimeOfDay::Sunset), 0.);
}
