//! Drawing palette-index images (sprites, menu art) with the GPU.

use d1_formats::{IndexedImage, Palette};

use crate::gpu::{Frame, Gpu};

/// An [`IndexedImage`] uploaded to the GPU.
pub struct GpuImage {
    view: wgpu::TextureView,
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
}

/// Shader parameters; must match `struct Params` in `indexed.wgsl`.
#[repr(C)]
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Params {
    screen_size: [f32; 2],
    dest_pos: [f32; 2],
    dest_size: [f32; 2],
    image_size: [f32; 2],
}

/// Draws [`GpuImage`]s through the current palette.
pub struct IndexedImageRenderer {
    pipeline: wgpu::RenderPipeline,
    bind_group_layout: wgpu::BindGroupLayout,
    params: wgpu::Buffer,
    palette: wgpu::Texture,
    palette_view: wgpu::TextureView,
}

impl IndexedImageRenderer {
    /// Creates the pipeline. The palette starts out as a gray ramp.
    pub fn new(gpu: &Gpu) -> IndexedImageRenderer {
        let device = &gpu.device;
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("indexed image shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("indexed.wgsl").into()),
        });

        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("indexed image bindings"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                texture_entry(1, wgpu::TextureSampleType::Uint),
                texture_entry(2, wgpu::TextureSampleType::Float { filterable: false }),
            ],
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("indexed image layout"),
            bind_group_layouts: &[Some(&bind_group_layout)],
            immediate_size: 0,
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("indexed image pipeline"),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: gpu.config.format,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });

        let params = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("indexed image params"),
            size: std::mem::size_of::<Params>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        // With an sRGB surface, mark the palette as sRGB too, so the GPU's
        // automatic conversions cancel out and the colors stay exact.
        let palette_format = if gpu.config.format.has_srgb_suffix() {
            wgpu::TextureFormat::Rgba8UnormSrgb
        } else {
            wgpu::TextureFormat::Rgba8Unorm
        };
        let palette = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("palette"),
            size: wgpu::Extent3d {
                width: 256,
                height: 1,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: palette_format,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let palette_view = palette.create_view(&wgpu::TextureViewDescriptor::default());

        let renderer = IndexedImageRenderer {
            pipeline,
            bind_group_layout,
            params,
            palette,
            palette_view,
        };
        renderer.set_palette(gpu, &Palette::grayscale());
        renderer
    }

    /// Replaces the palette used for drawing.
    pub fn set_palette(&self, gpu: &Gpu, palette: &Palette) {
        let rgba: Vec<u8> = palette
            .colors
            .iter()
            .flat_map(|&[r, g, b]| [r, g, b, 255])
            .collect();
        write_texture(gpu, &self.palette, &rgba, 256, 1, 4);
    }

    /// Uploads an image to the GPU.
    pub fn upload(&self, gpu: &Gpu, image: &IndexedImage) -> GpuImage {
        let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("indexed image"),
            size: wgpu::Extent3d {
                width: image.width,
                height: image.height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rg8Uint,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        // Two bytes per pixel: (index, opaque?).
        let texels: Vec<u8> = image
            .pixels
            .iter()
            .flat_map(|p| match p {
                Some(index) => [*index, 1],
                None => [0, 0],
            })
            .collect();
        write_texture(gpu, &texture, &texels, image.width, image.height, 2);
        GpuImage {
            view: texture.create_view(&wgpu::TextureViewDescriptor::default()),
            width: image.width,
            height: image.height,
        }
    }

    /// Clears the frame to `background` and draws `image` with its top-left
    /// corner at `pos`, scaled to `size` (both in pixels).
    pub fn draw(
        &self,
        gpu: &Gpu,
        frame: &mut Frame,
        background: wgpu::Color,
        image: Option<(&GpuImage, [f32; 2], [f32; 2])>,
    ) {
        let mut pass = frame
            .encoder
            .begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("indexed image pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &frame.view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(background),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
        let Some((image, pos, size)) = image else {
            return;
        };

        let (width, height) = gpu.size();
        let params = Params {
            screen_size: [width as f32, height as f32],
            dest_pos: pos,
            dest_size: size,
            image_size: [image.width as f32, image.height as f32],
        };
        gpu.queue
            .write_buffer(&self.params, 0, bytemuck::bytes_of(&params));

        let bind_group = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("indexed image bind group"),
            layout: &self.bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: self.params.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&image.view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(&self.palette_view),
                },
            ],
        });
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &bind_group, &[]);
        pass.draw(0..6, 0..1);
    }
}

/// A texture binding visible to the fragment shader.
fn texture_entry(binding: u32, sample_type: wgpu::TextureSampleType) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Texture {
            sample_type,
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        },
        count: None,
    }
}

/// Copies `data` (rows of `width * bytes_per_texel` bytes) into a texture.
fn write_texture(
    gpu: &Gpu,
    texture: &wgpu::Texture,
    data: &[u8],
    width: u32,
    height: u32,
    bytes_per_texel: u32,
) {
    gpu.queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        data,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(width * bytes_per_texel),
            rows_per_image: Some(height),
        },
        wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
    );
}
