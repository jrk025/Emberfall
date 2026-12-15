//! The glow around fire, lava and spells.
//!
//! The lit world is drawn into an HDR image. Its bright parts are picked out,
//! scaled down several times and back up (a cheap wide blur), and added on
//! top.

use std::collections::HashMap;

use crate::gpu::Gpu;
use crate::sprites::RenderTarget;

/// The format of the in-between images (HDR, so values can go above 1).
const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
/// How many times the picture is halved. More makes the glow reach farther.
const HALVINGS: u32 = 5;

/// The strength of the glow and vignette.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Look {
    /// How much of the glow is added (0: none).
    pub strength: f32,
    /// How much darker the corners of the picture are (0: not at all).
    pub corners: f32,
    #[allow(missing_docs)]
    pub _pad: [f32; 2],
}

/// The textures for one screen size.
struct Images {
    size: (u32, u32),
    scene: wgpu::TextureView,
    /// Each half as big as the one before.
    halves: Vec<wgpu::TextureView>,
    /// Reads the scene.
    from_scene: wgpu::BindGroup,
    /// Reads the scene and its finished glow.
    from_both: wgpu::BindGroup,
    /// Reads one of the halves.
    from_halves: Vec<wgpu::BindGroup>,
}

/// Draws the glow. Draw the world into [`Glow::scene`] first.
pub struct Glow {
    shader: wgpu::ShaderModule,
    bindings: wgpu::BindGroupLayout,
    layout: wgpu::PipelineLayout,
    look: wgpu::Buffer,
    sampler: wgpu::Sampler,
    pick: wgpu::RenderPipeline,
    shrink: wgpu::RenderPipeline,
    grow: wgpu::RenderPipeline,
    /// One per target texture format.
    finish: HashMap<wgpu::TextureFormat, wgpu::RenderPipeline>,
    images: Option<Images>,
}

impl Glow {
    /// Creates the pipelines.
    pub fn new(gpu: &Gpu) -> Glow {
        let device = &gpu.device;
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("glow shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("glow.wgsl").into()),
        });
        let entry = |binding, ty| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty,
            count: None,
        };
        let image = wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: true },
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        };
        let bindings = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("glow bindings"),
            entries: &[
                entry(
                    0,
                    wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                ),
                entry(
                    1,
                    wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                ),
                entry(2, image),
                entry(3, image),
            ],
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("glow layout"),
            bind_group_layouts: &[Some(&bindings)],
            immediate_size: 0,
        });
        let pipeline = |entry, add| create_pipeline(gpu, &shader, &layout, FORMAT, entry, add);
        Glow {
            pick: pipeline("fs_pick", false),
            shrink: pipeline("fs_shrink", false),
            grow: pipeline("fs_grow", true),
            finish: HashMap::new(),
            look: device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("glow look"),
                size: std::mem::size_of::<Look>() as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
            sampler: device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("glow"),
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                ..Default::default()
            }),
            shader,
            bindings,
            layout,
            images: None,
        }
    }

    /// The image to draw the world into, `size` pixels big.
    pub fn scene(&mut self, gpu: &Gpu, size: (u32, u32)) -> RenderTarget<'_> {
        if self.images.as_ref().is_none_or(|i| i.size != size) {
            self.images = Some(self.create_images(gpu, size));
        }
        let images = self.images.as_ref().expect("just made");
        RenderTarget {
            view: &images.scene,
            format: FORMAT,
            size,
        }
    }

    /// Records the passes that draw the scene with its glow into `target`
    /// (same size). Call once per frame.
    pub fn draw(
        &mut self,
        gpu: &Gpu,
        encoder: &mut wgpu::CommandEncoder,
        target: RenderTarget<'_>,
        look: Look,
    ) {
        let Some(images) = &self.images else {
            return;
        };
        gpu.queue
            .write_buffer(&self.look, 0, bytemuck::bytes_of(&look));
        let halves = &images.halves;
        let from = &images.from_halves;
        let clear = wgpu::LoadOp::Clear(wgpu::Color::BLACK);
        pass(encoder, &self.pick, &images.from_scene, &halves[0], clear);
        for i in 1..halves.len() {
            pass(encoder, &self.shrink, &from[i - 1], &halves[i], clear);
        }
        for i in (1..halves.len()).rev() {
            let onto = &halves[i - 1];
            pass(encoder, &self.grow, &from[i], onto, wgpu::LoadOp::Load);
        }
        let finish = self.finish.entry(target.format).or_insert_with(|| {
            let (shader, layout) = (&self.shader, &self.layout);
            create_pipeline(gpu, shader, layout, target.format, "fs_finish", false)
        });
        pass(encoder, finish, &images.from_both, target.view, clear);
    }

    fn create_images(&self, gpu: &Gpu, size: (u32, u32)) -> Images {
        let image = |label, (width, height): (u32, u32)| {
            let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: FORMAT,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
                texture_binding_view_dimension: None,
            });
            texture.create_view(&Default::default())
        };
        let half = |i: u32| ((size.0 >> i).max(1), (size.1 >> i).max(1));
        let scene = image("lit world", size);
        let halves: Vec<_> = (1..=HALVINGS).map(|i| image("glow", half(i))).collect();
        // A pass can't read the texture it draws into, so passes that need
        // only one input bind their source twice.
        let reading = |source: &wgpu::TextureView, halo: &wgpu::TextureView| {
            let image = |binding, view| wgpu::BindGroupEntry {
                binding,
                resource: wgpu::BindingResource::TextureView(view),
            };
            gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("glow"),
                layout: &self.bindings,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: self.look.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::Sampler(&self.sampler),
                    },
                    image(2, source),
                    image(3, halo),
                ],
            })
        };
        Images {
            size,
            from_scene: reading(&scene, &scene),
            from_both: reading(&scene, &halves[0]),
            from_halves: halves.iter().map(|h| reading(h, h)).collect(),
            scene,
            halves,
        }
    }
}

/// Records one pass over the whole of `onto`.
fn pass(
    encoder: &mut wgpu::CommandEncoder,
    pipeline: &wgpu::RenderPipeline,
    reads: &wgpu::BindGroup,
    onto: &wgpu::TextureView,
    load: wgpu::LoadOp<wgpu::Color>,
) {
    let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("glow pass"),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: onto,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load,
                store: wgpu::StoreOp::Store,
            },
        })],
        depth_stencil_attachment: None,
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    });
    pass.set_pipeline(pipeline);
    pass.set_bind_group(0, reads, &[]);
    pass.draw(0..3, 0..1);
}

/// A pipeline using fragment shader `entry`; with `add` it blends additively.
fn create_pipeline(
    gpu: &Gpu,
    shader: &wgpu::ShaderModule,
    layout: &wgpu::PipelineLayout,
    format: wgpu::TextureFormat,
    entry: &str,
    add: bool,
) -> wgpu::RenderPipeline {
    let adding = wgpu::BlendComponent {
        src_factor: wgpu::BlendFactor::One,
        dst_factor: wgpu::BlendFactor::One,
        operation: wgpu::BlendOperation::Add,
    };
    gpu.device
        .create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(entry),
            layout: Some(layout),
            vertex: wgpu::VertexState {
                module: shader,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: shader,
                entry_point: Some(entry),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: add.then_some(wgpu::BlendState {
                        color: adding,
                        alpha: adding,
                    }),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        })
}
