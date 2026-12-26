//! The connection to the graphics card: device, queue and the window surface.

use std::fmt;

use crate::sprites::RenderTarget;

/// Something went wrong while setting up the GPU.
#[derive(Debug)]
pub struct GpuError(pub String);

impl fmt::Display for GpuError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "GPU error: {}", self.0)
    }
}

impl std::error::Error for GpuError {}

/// The GPU device plus the surface we draw the window's contents into.
pub struct Gpu {
    /// The logical GPU device: creates textures, buffers, pipelines.
    pub device: wgpu::Device,
    /// Sends work (uploads, draw commands) to the GPU.
    pub queue: wgpu::Queue,
    /// The window's drawable area (none in tests).
    surface: Option<wgpu::Surface<'static>>,
    /// Size, format and presentation mode of the surface.
    pub config: wgpu::SurfaceConfiguration,
    /// Name of the graphics card and driver backend, for example for the debug overlay.
    pub adapter_name: String,
    /// Set when the surface should be reconfigured before the next frame.
    needs_reconfigure: bool,
}

/// One frame being drawn. Get it with [`Gpu::begin_frame`], draw into
/// [`Frame::view`], then hand it to [`Gpu::end_frame`].
pub struct Frame {
    texture: wgpu::SurfaceTexture,
    /// The view to use as the render target.
    pub view: wgpu::TextureView,
    /// Records the draw commands of this frame.
    pub encoder: wgpu::CommandEncoder,
}

impl Gpu {
    /// Connects to the GPU and sets up drawing into `target` (normally a
    /// window, for example an `Arc<winit::window::Window>`) of the given size.
    pub fn new(
        target: impl Into<wgpu::SurfaceTarget<'static>>,
        width: u32,
        height: u32,
    ) -> Result<Gpu, GpuError> {
        // wgpu's setup functions are `async`; `pollster` simply waits for them.
        pollster::block_on(Self::new_async(target, width, height))
    }

    async fn new_async(
        target: impl Into<wgpu::SurfaceTarget<'static>>,
        width: u32,
        height: u32,
    ) -> Result<Gpu, GpuError> {
        let instance = wgpu::Instance::default();
        let surface = instance
            .create_surface(target)
            .map_err(|e| GpuError(format!("cannot create surface: {e}")))?;
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                compatible_surface: Some(&surface),
                force_fallback_adapter: false,
                apply_limit_buckets: false,
            })
            .await
            .map_err(|e| GpuError(format!("no suitable GPU found: {e}")))?;
        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor {
                label: Some("d1 device"),
                required_limits: taller_textures(&adapter),
                ..Default::default()
            })
            .await
            .map_err(|e| GpuError(format!("cannot open GPU device: {e}")))?;

        let mut config = surface
            .get_default_config(&adapter, width.max(1), height.max(1))
            .ok_or_else(|| GpuError("the GPU can't draw to this window".into()))?;
        // Prefer a plain (non-sRGB) format: palette colors are already the
        // final screen values. With an sRGB surface the palette texture is
        // marked sRGB instead, which gives the same result.
        let caps = surface.get_capabilities(&adapter);
        if let Some(&plain) = caps.formats.iter().find(|f| !f.has_srgb_suffix()) {
            config.format = plain;
        }
        config.present_mode = wgpu::PresentMode::AutoVsync;
        surface.configure(&device, &config);
        let info = adapter.get_info();
        let adapter_name = format!("{} ({:?})", info.name, info.backend);

        Ok(Gpu {
            device,
            queue,
            surface: Some(surface),
            config,
            adapter_name,
            needs_reconfigure: false,
        })
    }

    /// A GPU that only draws into images in memory (for tests that need the
    /// graphics card but no window).
    pub fn without_window() -> Result<Gpu, GpuError> {
        let instance = wgpu::Instance::default();
        let adapter = pollster::block_on(instance.request_adapter(&Default::default()))
            .map_err(|e| GpuError(e.to_string()))?;
        let descriptor = wgpu::DeviceDescriptor {
            required_limits: taller_textures(&adapter),
            ..Default::default()
        };
        let (device, queue) = pollster::block_on(adapter.request_device(&descriptor))
            .map_err(|e| GpuError(e.to_string()))?;
        Ok(Gpu {
            device,
            queue,
            surface: None,
            config: wgpu::SurfaceConfiguration {
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                format: wgpu::TextureFormat::Rgba8Unorm,
                color_space: Default::default(),
                width: 64,
                height: 64,
                present_mode: wgpu::PresentMode::AutoVsync,
                desired_maximum_frame_latency: 2,
                alpha_mode: wgpu::CompositeAlphaMode::Auto,
                view_formats: Vec::new(),
            },
            adapter_name: adapter.get_info().name,
            needs_reconfigure: false,
        })
    }

    /// Applies `config` to the window's surface.
    fn configure(&self) {
        if let Some(surface) = &self.surface {
            surface.configure(&self.device, &self.config);
        }
    }

    /// The longest side a texture may have on this GPU.
    pub fn max_texture_side(&self) -> u32 {
        self.device.limits().max_texture_dimension_2d
    }

    /// Current surface size in pixels.
    pub fn size(&self) -> (u32, u32) {
        (self.config.width, self.config.height)
    }

    /// True if the window surface uses an sRGB color format.
    pub fn is_srgb(&self) -> bool {
        self.config.format.has_srgb_suffix()
    }

    /// Turns VSync on (wait for the display refresh, no tearing) or off
    /// (present immediately: lowest latency, highest frame rate).
    pub fn set_vsync(&mut self, on: bool) {
        let mode = if on {
            wgpu::PresentMode::AutoVsync
        } else {
            wgpu::PresentMode::AutoNoVsync
        };
        if self.config.present_mode != mode {
            self.config.present_mode = mode;
            self.configure();
        }
    }

    /// True if VSync is on.
    pub fn vsync(&self) -> bool {
        self.config.present_mode == wgpu::PresentMode::AutoVsync
    }

    /// Call when the window size changes.
    pub fn resize(&mut self, width: u32, height: u32) {
        if width > 0 && height > 0 {
            self.config.width = width;
            self.config.height = height;
            self.configure();
        }
    }

    /// Gets the next image to draw into. Returns `None` if this frame should
    /// be skipped (for example the window is minimized); just try again next frame.
    pub fn begin_frame(&mut self) -> Option<Frame> {
        // Reconfigure only here, while no surface image is held: doing it
        // while an image is in use destroys that image.
        if std::mem::take(&mut self.needs_reconfigure) {
            self.configure();
        }
        let texture = match self.surface.as_ref()?.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(texture) => texture,
            wgpu::CurrentSurfaceTexture::Suboptimal(texture) => {
                // Still usable (for example the window is mid-resize): draw this
                // frame, reconfigure before the next one.
                self.needs_reconfigure = true;
                texture
            }
            wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
                self.configure();
                return None;
            }
            _ => return None,
        };
        let view = texture
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        let encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("frame"),
            });
        Some(Frame {
            texture,
            view,
            encoder,
        })
    }

    /// Makes the whole window black.
    pub fn show_black(&mut self) {
        let Some(mut frame) = self.begin_frame() else {
            return;
        };
        frame
            .encoder
            .begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("black"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &frame.view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
        self.end_frame(frame);
    }

    /// Sends the frame's commands to the GPU and shows the result.
    pub fn end_frame(&self, frame: Frame) {
        self.queue.submit([frame.encoder.finish()]);
        self.queue.present(frame.texture);
    }
}

impl Frame {
    /// The window image of this frame as a render target, plus the command
    /// encoder to record into (borrowed together, so both can be used at once).
    pub fn target_and_encoder(
        &mut self,
        gpu: &Gpu,
    ) -> (RenderTarget<'_>, &mut wgpu::CommandEncoder) {
        (
            RenderTarget {
                view: &self.view,
                format: gpu.config.format,
                size: gpu.size(),
            },
            &mut self.encoder,
        )
    }
}

/// The default limits, but with textures as tall as the sprite atlas can use
/// where `adapter` allows it (most GPUs do: 16384).
fn taller_textures(adapter: &wgpu::Adapter) -> wgpu::Limits {
    let side = adapter
        .limits()
        .max_texture_dimension_2d
        .min(crate::sprites::TALL_ATLAS);
    let defaults = wgpu::Limits::default();
    wgpu::Limits {
        max_texture_dimension_2d: side.max(defaults.max_texture_dimension_2d),
        ..defaults
    }
}
