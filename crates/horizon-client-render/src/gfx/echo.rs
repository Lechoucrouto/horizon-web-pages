//! The Echo Vision tweak's GPU pass (`echo.wgsl`).
use glam::{DVec3, Mat4};

/// The voxel volume's size; `echo.wgsl` has the same.
pub const VOLUME: [u32; 3] = [64, 48, 64];
const BOXES: usize = 48;
const FLOATS: usize = 16 + 4 * 4 + BOXES * 8;

/// What the game says about a pulse, each frame it lasts.
pub struct Pulse {
    pub origin: DVec3,
    pub seconds: f32,
    pub radius: f32,
    pub range: f32,
    pub speed: f32,
    /// The volume's lowest corner.
    pub corner: DVec3,
    /// `(low, high)` corners of the mobs.
    pub boxes: Vec<(DVec3, DVec3)>,
}

struct Pipeline {
    pipeline: wgpu::RenderPipeline,
    uniform: wgpu::Buffer,
    cells: wgpu::Texture,
}

#[derive(Default)]
pub(super) struct EchoPass {
    pub(super) pulse: Option<Pulse>,
    /// Cells not uploaded yet, and whether the uploaded ones hold caves.
    pending: Option<Vec<u8>>,
    caves: bool,
    made: Option<Pipeline>,
}

impl EchoPass {
    /// The volume for a new pulse, x fastest then y then z; empty for none.
    pub(super) fn set_cells(&mut self, cells: Vec<u8>) {
        self.caves = !cells.is_empty();
        self.pending = self.caves.then_some(cells);
    }

    #[allow(clippy::too_many_arguments)]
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
        let Some(pulse) = &self.pulse else {
            return;
        };
        let made = self.made.get_or_insert_with(|| make(device, format));
        if let Some(cells) = self.pending.take() {
            let [width, height, layers] = VOLUME;
            queue.write_texture(
                made.cells.as_image_copy(),
                &cells,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(width),
                    rows_per_image: Some(height),
                },
                wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: layers,
                },
            );
        }
        let relative = |at: DVec3| (at - camera).as_vec3();
        let mut data = Vec::with_capacity(FLOATS);
        data.extend(view_proj.inverse().to_cols_array());
        data.extend(relative(pulse.origin).to_array());
        data.push(pulse.seconds);
        let count = pulse.boxes.len().min(BOXES);
        data.extend([pulse.radius, pulse.range, pulse.speed, count as f32]);
        data.extend((camera - pulse.corner).as_vec3().to_array());
        data.push(f32::from(u8::from(self.caves)));
        data.extend([size[0], size[1], depth_size[0], depth_size[1]].map(|v| v as f32));
        for &(low, high) in pulse.boxes.iter().take(BOXES) {
            for corner in [low, high] {
                data.extend(relative(corner).to_array());
                data.push(0.0);
            }
        }
        data.resize(FLOATS, 0.0);
        let bytes: Vec<u8> = data.iter().flat_map(|v| v.to_le_bytes()).collect();
        queue.write_buffer(&made.uniform, 0, &bytes);
        let cells = made.cells.create_view(&Default::default());
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Echo Vision"),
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
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(&cells),
                },
            ],
        });
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("Echo Vision"),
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

fn make(device: &wgpu::Device, format: wgpu::TextureFormat) -> Pipeline {
    let module = device.create_shader_module(wgpu::include_wgsl!("echo.wgsl"));
    // Adds the glow, after dimming what is under it by alpha.
    let blend = wgpu::BlendComponent {
        src_factor: wgpu::BlendFactor::One,
        dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
        operation: wgpu::BlendOperation::Add,
    };
    let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("Echo Vision"),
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
        label: Some("Echo Vision"),
        size: (FLOATS * 4) as u64,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let [width, height, layers] = VOLUME;
    let cells = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("Echo Vision cells"),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: layers,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D3,
        format: wgpu::TextureFormat::R8Uint,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    Pipeline {
        pipeline,
        uniform,
        cells,
    }
}
