//! `asset-viewer` — browse Diablo's sprites and images.
//!
//! ```text
//! asset-viewer [<archive>] [--start <file name>]
//! ```
//!
//! Keys:
//! * Up / Down: previous / next file (PageUp / PageDown: 20 files, Home / End)
//! * Left / Right: previous / next frame;  Space: play / pause
//! * Tab (Shift+Tab): next (previous) group = direction
//! * P / Shift+P: next / previous palette;  O: PCX's own palette on/off
//! * T / Shift+T: next / previous color translation (TRN)
//! * + / -: zoom;  , / .: slower / faster animation
//! * [ / ]: adjust width by hand;  W: back to the inferred width
//! * Esc: quit

mod state;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use d1_render::{Gpu, GpuImage, IndexedImageRenderer, wgpu};
use winit::application::ApplicationHandler;
use winit::event::{ElementState, KeyEvent, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{Key, ModifiersState, NamedKey};
use winit::window::{Window, WindowId};

use state::ViewerState;

/// Background color: dark blue-gray, so black sprite pixels stay visible.
const BACKGROUND: wgpu::Color = wgpu::Color {
    r: 0.10,
    g: 0.11,
    b: 0.16,
    a: 1.0,
};

fn main() {
    if let Err(message) = run() {
        eprintln!("error: {message}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), String> {
    let mut archive_path = PathBuf::from("assets/DIABDAT.MPQ");
    let mut start = None;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--start" => start = Some(args.next().ok_or("--start needs a file name")?),
            "-h" | "--help" => {
                println!("usage: asset-viewer [<archive>] [--start <file name>]");
                return Ok(());
            }
            path => archive_path = PathBuf::from(path),
        }
    }

    let archive = d1_mpq::Archive::open(&archive_path)
        .map_err(|e| format!("cannot open {}: {e}", archive_path.display()))?;
    let listfile = std::fs::read_to_string("data/listfiles/diabdat.txt")
        .map_err(|e| format!("cannot read data/listfiles/diabdat.txt: {e}"))?;
    let names: Vec<String> = listfile
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(String::from)
        .collect();
    let state = ViewerState::new(archive, &names, start.as_deref());
    if state.image_count() == 0 {
        return Err("no viewable images found".into());
    }

    let event_loop = EventLoop::new().map_err(|e| e.to_string())?;
    let mut app = App {
        state,
        window: None,
        gpu: None,
        renderer: None,
        image: None,
        needs_upload: true,
        modifiers: ModifiersState::empty(),
        next_frame_at: Instant::now(),
    };
    event_loop.run_app(&mut app).map_err(|e| e.to_string())
}

/// The window application: owns the window, the GPU and the viewer state.
struct App {
    state: ViewerState,
    window: Option<Arc<Window>>,
    gpu: Option<Gpu>,
    renderer: Option<IndexedImageRenderer>,
    /// The current image on the GPU (`None` if it couldn't be decoded).
    image: Option<GpuImage>,
    /// The state changed: decode and upload the image again before drawing.
    needs_upload: bool,
    modifiers: ModifiersState,
    /// When the animation should show its next frame.
    next_frame_at: Instant,
}

impl App {
    fn request_redraw(&self) {
        if let Some(window) = &self.window {
            window.request_redraw();
        }
    }

    /// Reacts to a key press. Returns false if the app should quit.
    fn handle_key(&mut self, key: &Key) -> bool {
        let shift = self.modifiers.shift_key();
        let back = |forward: bool| if forward { 1 } else { -1 };
        let s = &mut self.state;
        match key {
            Key::Named(NamedKey::Escape) => return false,
            Key::Named(NamedKey::ArrowDown) => s.step_image(1),
            Key::Named(NamedKey::ArrowUp) => s.step_image(-1),
            Key::Named(NamedKey::PageDown) => s.step_image(20),
            Key::Named(NamedKey::PageUp) => s.step_image(-20),
            Key::Named(NamedKey::Home) => s.jump_image(false),
            Key::Named(NamedKey::End) => s.jump_image(true),
            Key::Named(NamedKey::ArrowRight) => s.step_frame(1),
            Key::Named(NamedKey::ArrowLeft) => s.step_frame(-1),
            Key::Named(NamedKey::Tab) => s.step_group(back(!shift)),
            Key::Named(NamedKey::Space) => s.playing = !s.playing,
            Key::Character(c) => match c.as_str() {
                "p" | "P" => s.step_palette(back(!shift)),
                "o" | "O" => s.toggle_file_palette(),
                "t" | "T" => s.step_translation(back(!shift)),
                "+" | "=" => s.zoom = (s.zoom + 1).min(8),
                "-" => s.zoom = (s.zoom - 1).max(1),
                "," => s.fps = (s.fps.saturating_sub(2)).max(1),
                "." => s.fps = (s.fps + 2).min(60),
                "[" => s.adjust_width(-1),
                "]" => s.adjust_width(1),
                "w" | "W" => s.reset_width(),
                _ => return true,
            },
            _ => return true,
        }
        self.needs_upload = true;
        true
    }

    fn redraw(&mut self) {
        let (Some(window), Some(gpu), Some(renderer)) =
            (&self.window, &mut self.gpu, &self.renderer)
        else {
            return;
        };

        if self.needs_upload {
            self.needs_upload = false;
            renderer.set_palette(gpu, self.state.current_palette());
            self.image = match self.state.current_image() {
                Ok(image) => Some(renderer.upload(gpu, &image)),
                Err(_) => None,
            };
            window.set_title(&format!("asset-viewer — {}", self.state.title()));
        }

        let Some(mut frame) = gpu.begin_frame() else {
            return;
        };
        let (width, height) = gpu.size();
        let placement = self.image.as_ref().map(|image| {
            // The chosen zoom, reduced to the largest whole factor that fits
            // the window (whole factors keep every pixel the same size).
            let fits = (width / image.width.max(1)).min(height / image.height.max(1));
            let zoom = self.state.zoom.min(fits).max(1) as f32;
            let size = [image.width as f32 * zoom, image.height as f32 * zoom];
            // Centered, on whole pixels so scaling stays crisp.
            let pos = [
                ((width as f32 - size[0]) / 2.0).floor(),
                ((height as f32 - size[1]) / 2.0).floor(),
            ];
            (image, pos, size)
        });
        renderer.draw(gpu, &mut frame, BACKGROUND, placement);
        gpu.end_frame(frame);
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let attributes = Window::default_attributes()
            .with_title("asset-viewer")
            .with_inner_size(winit::dpi::LogicalSize::new(1280.0, 800.0));
        let window = match event_loop.create_window(attributes) {
            Ok(window) => Arc::new(window),
            Err(e) => {
                eprintln!("error: cannot create window: {e}");
                event_loop.exit();
                return;
            }
        };
        let size = window.inner_size();
        match Gpu::new(window.clone(), size.width, size.height) {
            Ok(gpu) => {
                self.renderer = Some(IndexedImageRenderer::new(&gpu));
                self.gpu = Some(gpu);
            }
            Err(e) => {
                eprintln!("error: {e}");
                event_loop.exit();
                return;
            }
        }
        self.window = Some(window);
        self.request_redraw();
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(size) => {
                if let Some(gpu) = &mut self.gpu {
                    gpu.resize(size.width, size.height);
                }
                self.request_redraw();
            }
            WindowEvent::ModifiersChanged(modifiers) => self.modifiers = modifiers.state(),
            WindowEvent::KeyboardInput {
                event:
                    KeyEvent {
                        logical_key,
                        state: ElementState::Pressed,
                        ..
                    },
                ..
            } => {
                if !self.handle_key(&logical_key) {
                    event_loop.exit();
                }
                self.request_redraw();
            }
            WindowEvent::RedrawRequested => self.redraw(),
            _ => {}
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        // Animation timer: wake up when the next frame is due.
        if self.state.playing && self.state.is_animated() {
            let now = Instant::now();
            if now >= self.next_frame_at {
                self.state.advance_animation();
                self.needs_upload = true;
                self.request_redraw();
                self.next_frame_at = now + Duration::from_secs(1) / self.state.fps;
            }
            event_loop.set_control_flow(ControlFlow::WaitUntil(self.next_frame_at));
        } else {
            event_loop.set_control_flow(ControlFlow::Wait);
        }
    }
}
