//! A mod's full-screen effect: its own WGSL, run over the finished world with
//! the depth buffer. The shader must have `vs` and `fs` entry points and, in
//! group 0, this uniform at binding 0 and the depth texture at binding 1:
//! `struct Effect { inverse: mat4x4<f32>, screen: vec4<f32>,
//! data: array<vec4<f32>, 4>, points: array<vec4<f32>, 48> }`.
//! Output is premultiplied: colour is added, alpha dims what is under it.
use glam::{DVec3, Mat4};

const POINTS: usize = 48;
const FLOATS: usize = 16 + 4 + 16 + POINTS * 4;

pub struct SceneEffect {
    pub shader: &'static str,
    pub data: [f32; 16],
    /// World positions, each with a number of the mod's; the shader gets them
    /// relative to the camera.
    pub points: Vec<(DVec3, f32)>,
}

struct Pipeline {
    shader: &'static str,
    pipeline: wgpu::RenderPipeline,
    uniform: wgpu::Buffer,
}

#[derive(Default)]
pub(super) struct EffectPass {
    pub(super) effect: Option<SceneEffect>,
    made: Option<Pipeline>,
}

impl EffectPass {
    pub(super) fn draw(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        (target, format, size): (&wgpu::TextureView, wgpu::TextureFormat, [u32; 2]),
        (depth, depth_size): (&wgpu::TextureView, [u32; 2]),
        view_proj: Mat4,
        camera: DVec3,
    ) {
        let Some(effect) = &self.effect else {
            return;
        };
        if self.made.as_ref().is_none_or(|m| m.shader != effect.shader) {
            self.made = Some(make(device, format, effect.shader));
        }
        let Some(made) = &self.made else {
            return;
        };
        let mut data = Vec::with_capacity(FLOATS);
        data.extend(view_proj.inverse().to_cols_array());
        data.extend([size[0], size[1], depth_size[0], depth_size[1]].map(|v| v as f32));
        data.extend(effect.data);
        for &(at, extra) in effect.points.iter().take(POINTS) {
            data.extend((at - camera).as_vec3().to_array());
            data.push(extra);
        }
        data.resize(FLOATS, 0.0);
        let bytes: Vec<u8> = data.iter().flat_map(|v| v.to_le_bytes()).collect();
        queue.write_buffer(&made.uniform, 0, &bytes);
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Mod effect"),
            layout: &made.pipeline.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: made.uniform.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(depth),
                },
            ],
        });
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("Mod effect"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target,
                resolve_target: None,
                depth_slice: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        pass.set_pipeline(&made.pipeline);
        pass.set_bind_group(0, &group, &[]);
        pass.draw(0..3, 0..1);
    }
}

fn make(device: &wgpu::Device, format: wgpu::TextureFormat, shader: &'static str) -> Pipeline {
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("Mod effect"),
        source: wgpu::ShaderSource::Wgsl(shader.into()),
    });
    let blend = wgpu::BlendComponent {
        src_factor: wgpu::BlendFactor::One,
        dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
        operation: wgpu::BlendOperation::Add,
    };
    let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("Mod effect"),
        layout: None,
        vertex: wgpu::VertexState {
            module: &module,
            entry_point: Some("vs"),
            compilation_options: Default::default(),
            buffers: &[],
        },
        primitive: Default::default(),
        depth_stencil: None,
        multisample: Default::default(),
        fragment: Some(wgpu::FragmentState {
            module: &module,
            entry_point: Some("fs"),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: Some(wgpu::BlendState {
                    color: blend,
                    alpha: blend,
                }),
                write_mask: wgpu::ColorWrites::COLOR,
            })],
        }),
        multiview_mask: None,
        cache: None,
    });
    let uniform = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("Mod effect"),
        size: (FLOATS * 4) as u64,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    Pipeline {
        shader,
        pipeline,
        uniform,
    }
}
