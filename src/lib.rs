//! A small reproduction of black boxes under text for single frames on Mali GPUs.
//!
//! Each frame records the render passes a 2D game made with Bevy 0.20 (wgpu 30) records for a
//! gallery of four sprites under three lines of text, in the same order and with the same
//! formats, usages and load and store operations, each pass in its own command encoder:
//!
//! 1. `first_camera`: clears the swapchain image and copies the color target onto it, as the
//!    frame before left it. The game has a second camera that draws nothing and shares the
//!    color target; Bevy copies that camera's picture to the window first.
//! 2. `opaque_2d`: clears the color target and a `Depth32Float` target and draws nothing.
//! 3. `transparent_2d`: loads both and draws four 1600 x 1600 sprites with alpha blending.
//! 4. `ui`: loads the color target (no depth) and draws the text's glyphs with alpha blending.
//! 5. `upscaling`: loads the swapchain image and draws the color target over it with alpha
//!    blending, as Bevy does for the second camera that draws into a window.
//!
//! As in Bevy, the five passes are recorded at the same time, each on a thread of its own, and
//! submitted together, in order, in one `vkQueueSubmit`.
//!
//! The bug: in single frames, at random, the text shows on black boxes: every whole tile the text
//! pass draws into is black under the glyphs (16 x 16 on a Mali-G68, 32 x 32 on a Mali-G715). Two
//! system properties switch the conditions off: `debug.malitilebug.first 0` leaves out the first
//! camera's copy and copies the color target onto the window with no blending, and
//! `debug.malitilebug.threads 0` records the passes one after another on one thread. With either,
//! the boxes do not show.

use std::time::{Duration, Instant};

use android_activity::{AndroidApp, InputStatus, MainEvent, PollEvent};
use ndk::native_window::NativeWindow;
use raw_window_handle::{AndroidDisplayHandle, HasWindowHandle, RawDisplayHandle};

const SHADER: &str = include_str!("frame.wgsl");

/// Each sprite's side in texels, as the game's pictures.
const IMAGE_SIDE: u32 = 1600;

/// The gallery's background, in sRGB.
const BACKGROUND: [u8; 3] = [91, 97, 113];

/// The text, three lines as in the game.
const LINES: [(&str, f32, f32, [f32; 4]); 3] = [
    ("MALI TILE BUG", 0.012, 4.0, [0.95, 0.95, 0.95, 1.0]),
    ("BLACK BOXES UNDER THIS TEXT FOR ONE FRAME ARE THE BUG", 0.055, 2.5, [0.85, 0.85, 0.88, 1.0]),
    ("SPRITES IN ONE PASS, THEN THIS TEXT IN A PASS THAT LOADS IT", 0.088, 2.0, [0.7, 0.7, 0.75, 1.0]),
];

/// The glyphs the font has, in the atlas's order.
const CHARACTERS: &str = " ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789,.-";

/// A 5 x 7 font, one row per byte, the leftmost pixel in bit 4.
const FONT: [[u8; 7]; 40] = [
    [0, 0, 0, 0, 0, 0, 0],
    [0x0E, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
    [0x1E, 0x11, 0x11, 0x1E, 0x11, 0x11, 0x1E],
    [0x0E, 0x11, 0x10, 0x10, 0x10, 0x11, 0x0E],
    [0x1E, 0x11, 0x11, 0x11, 0x11, 0x11, 0x1E],
    [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x1F],
    [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x10],
    [0x0E, 0x11, 0x10, 0x17, 0x11, 0x11, 0x0F],
    [0x11, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
    [0x0E, 0x04, 0x04, 0x04, 0x04, 0x04, 0x0E],
    [0x07, 0x02, 0x02, 0x02, 0x02, 0x12, 0x0C],
    [0x11, 0x12, 0x14, 0x18, 0x14, 0x12, 0x11],
    [0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x1F],
    [0x11, 0x1B, 0x15, 0x15, 0x11, 0x11, 0x11],
    [0x11, 0x11, 0x19, 0x15, 0x13, 0x11, 0x11],
    [0x0E, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
    [0x1E, 0x11, 0x11, 0x1E, 0x10, 0x10, 0x10],
    [0x0E, 0x11, 0x11, 0x11, 0x15, 0x12, 0x0D],
    [0x1E, 0x11, 0x11, 0x1E, 0x14, 0x12, 0x11],
    [0x0F, 0x10, 0x10, 0x0E, 0x01, 0x01, 0x1E],
    [0x1F, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04],
    [0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
    [0x11, 0x11, 0x11, 0x11, 0x11, 0x0A, 0x04],
    [0x11, 0x11, 0x11, 0x15, 0x15, 0x15, 0x0A],
    [0x11, 0x11, 0x0A, 0x04, 0x0A, 0x11, 0x11],
    [0x11, 0x11, 0x11, 0x0A, 0x04, 0x04, 0x04],
    [0x1F, 0x01, 0x02, 0x04, 0x08, 0x10, 0x1F],
    [0x0E, 0x11, 0x13, 0x15, 0x19, 0x11, 0x0E],
    [0x04, 0x0C, 0x04, 0x04, 0x04, 0x04, 0x0E],
    [0x0E, 0x11, 0x01, 0x02, 0x04, 0x08, 0x1F],
    [0x1F, 0x02, 0x04, 0x02, 0x01, 0x11, 0x0E],
    [0x02, 0x06, 0x0A, 0x12, 0x1F, 0x02, 0x02],
    [0x1F, 0x10, 0x1E, 0x01, 0x01, 0x11, 0x0E],
    [0x06, 0x08, 0x10, 0x1E, 0x11, 0x11, 0x0E],
    [0x1F, 0x01, 0x02, 0x04, 0x08, 0x08, 0x08],
    [0x0E, 0x11, 0x11, 0x0E, 0x11, 0x11, 0x0E],
    [0x0E, 0x11, 0x11, 0x0F, 0x01, 0x02, 0x0C],
    [0, 0, 0, 0, 0x0C, 0x04, 0x08],
    [0, 0, 0, 0, 0, 0x0C, 0x0C],
    [0, 0, 0, 0x1F, 0, 0, 0],
];

/// Each glyph's cell in the atlas, in texels: the 5 x 7 glyph and a border of empty texels, so
/// linear filtering never reaches the next glyph.
const CELL: u32 = 8;

/// One quad: its rectangle in pixels, its rectangle in the texture and its color.
type Quad = [f32; 12];

#[unsafe(no_mangle)]
fn android_main(app: AndroidApp) {
    android_logger::init_once(
        android_logger::Config::default()
            .with_max_level(log::LevelFilter::Info)
            .with_tag("mali-tile-bug"),
    );
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
        backends: wgpu::Backends::VULKAN,
        flags: wgpu::InstanceFlags::from_build_config().with_env(),
        ..wgpu::InstanceDescriptor::new_without_display_handle()
    });
    let mut gpu: Option<Gpu> = None;
    let mut window: Option<Window> = None;
    let properties = android_system_properties::AndroidSystemProperties::new();
    let number = |name: &str, default: u32| {
        properties.get(name).and_then(|value| value.trim().parse().ok()).unwrap_or(default)
    };
    // See the module's notes: either at 0, the boxes do not show.
    let first = number("debug.malitilebug.first", 1) != 0;
    let threads = number("debug.malitilebug.threads", 1) != 0;
    log::info!("first camera {first}, threads {threads}");
    let mut frames = 0u32;
    let mut counted_since = Instant::now();
    loop {
        let mut opened = false;
        let mut closed = false;
        let mut quit = false;
        let wait = if window.is_some() {
            Some(Duration::ZERO)
        } else {
            None
        };
        app.poll_events(wait, |event| {
            if let PollEvent::Main(main) = event {
                match main {
                    MainEvent::InitWindow { .. } => opened = true,
                    MainEvent::TerminateWindow { .. } => closed = true,
                    MainEvent::Destroy => quit = true,
                    _ => {}
                }
            }
        });
        // A NativeActivity that leaves its input events unread is reported as not responding.
        if let Ok(mut events) = app.input_events_iter() {
            while events.next(|_| InputStatus::Unhandled) {}
        }
        if quit {
            return;
        }
        if closed {
            window = None;
        }
        if opened && let Some(native) = app.native_window() {
            window = Some(Window::open(&instance, &mut gpu, native));
        }
        let (Some(gpu), Some(window)) = (gpu.as_ref(), window.as_mut()) else {
            continue;
        };
        window.draw(gpu, first, threads);
        frames += 1;
        let elapsed = counted_since.elapsed();
        if elapsed >= Duration::from_secs(5) {
            log::info!("{:.1} frames a second", frames as f32 / elapsed.as_secs_f32());
            frames = 0;
            counted_since = Instant::now();
        }
    }
}

/// The device and what does not depend on the window's size.
struct Gpu {
    device: wgpu::Device,
    queue: wgpu::Queue,
    format: wgpu::TextureFormat,
    screen: wgpu::Buffer,
    screen_group: wgpu::BindGroup,
    image_layout: wgpu::BindGroupLayout,
    sprites: Vec<wgpu::BindGroup>,
    atlas: wgpu::BindGroup,
    atlas_width: u32,
    nearest: wgpu::Sampler,
    sprite_pipeline: wgpu::RenderPipeline,
    glyph_pipeline: wgpu::RenderPipeline,
    copy_pipeline: wgpu::RenderPipeline,
    blend_pipeline: wgpu::RenderPipeline,
}

impl Gpu {
    fn new(instance: &wgpu::Instance, surface: &wgpu::Surface<'static>) -> Gpu {
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            force_fallback_adapter: false,
            compatible_surface: Some(surface),
            apply_limit_buckets: false,
        }))
        .expect("no Vulkan adapter");
        log::info!("{:?}", adapter.get_info());
        // As Bevy 0.20 asks by default: every feature and limit the adapter has, experimental
        // features on (bevy_render 0.20.1, src/renderer/mod.rs:315-359). The features decide which
        // Vulkan extensions and device features wgpu turns on.
        log::info!("{:?}", adapter.features());
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: None,
            required_features: adapter.features(),
            required_limits: adapter.limits(),
            // SAFETY: as Bevy 0.20 does; nothing here uses an experimental feature.
            experimental_features: unsafe { wgpu::ExperimentalFeatures::enabled() },
            memory_hints: wgpu::MemoryHints::Performance,
            trace: wgpu::Trace::Off,
        }))
        .expect("no device");
        let capabilities = surface.get_capabilities(&adapter);
        let format = capabilities
            .formats
            .iter()
            .copied()
            .find(|format| format.is_srgb())
            .unwrap_or(capabilities.formats[0]);
        log::info!("swapchain format {format:?}");

        let screen = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("screen"),
            size: 16,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let screen_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("screen"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let screen_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("screen"),
            layout: &screen_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: screen.as_entire_binding(),
            }],
        });
        let image_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("image"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });

        // Bilinear without mipmaps, as the game imports its pictures.
        let linear = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("linear"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let nearest = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("nearest"),
            ..Default::default()
        });
        let sprites = (0..4)
            .map(|index| {
                let pixels = nebula(index);
                let view = upload(&device, &queue, "sprite", IMAGE_SIDE, IMAGE_SIDE, &pixels);
                image_group(&device, &image_layout, &view, &linear)
            })
            .collect();
        let (atlas_width, atlas_pixels) = atlas();
        let atlas_view = upload(&device, &queue, "glyphs", atlas_width, CELL, &atlas_pixels);
        let atlas = image_group(&device, &image_layout, &atlas_view, &linear);

        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("frame"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("frame"),
            bind_group_layouts: &[Some(&screen_layout), Some(&image_layout)],
            immediate_size: 0,
        });
        let quads = wgpu::VertexBufferLayout {
            array_stride: size_of::<Quad>() as u64,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &wgpu::vertex_attr_array![0 => Float32x4, 1 => Float32x4, 2 => Float32x4],
        };
        // As Bevy's sprite pipeline: depth tested, not written, reverse Z.
        let sprite_depth = wgpu::DepthStencilState {
            format: wgpu::TextureFormat::Depth32Float,
            depth_write_enabled: Some(false),
            depth_compare: Some(wgpu::CompareFunction::GreaterEqual),
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState::default(),
        };
        let sprite_pipeline = pipeline(
            &device,
            &layout,
            &shader,
            ("quad", "sprite"),
            Some(quads.clone()),
            Some(sprite_depth),
            format,
            Some(wgpu::BlendState::ALPHA_BLENDING),
        );
        let glyph_pipeline = pipeline(
            &device,
            &layout,
            &shader,
            ("quad", "glyph"),
            Some(quads),
            None,
            format,
            Some(wgpu::BlendState::ALPHA_BLENDING),
        );
        let copy_pipeline = pipeline(&device, &layout, &shader, ("fullscreen", "copy"), None, None, format, None);
        let blend_pipeline = pipeline(
            &device,
            &layout,
            &shader,
            ("fullscreen", "copy"),
            None,
            None,
            format,
            Some(wgpu::BlendState::ALPHA_BLENDING),
        );
        Gpu {
            device,
            queue,
            format,
            screen,
            screen_group,
            image_layout,
            sprites,
            atlas,
            atlas_width,
            nearest,
            sprite_pipeline,
            glyph_pipeline,
            copy_pipeline,
            blend_pipeline,
        }
    }
}

/// The window's surface and the targets of its size.
struct Window {
    // Dropped before the native window it was made on: fields drop in this order.
    surface: wgpu::Surface<'static>,
    native: NativeWindow,
    config: wgpu::SurfaceConfiguration,
    color: wgpu::TextureView,
    depth: wgpu::TextureView,
    copy_group: wgpu::BindGroup,
    sprite_quads: wgpu::Buffer,
    sprite_bytes: Vec<u8>,
    glyph_quads: wgpu::Buffer,
    glyph_bytes: Vec<u8>,
    glyph_count: u32,
}

impl Window {
    fn open(instance: &wgpu::Instance, gpu: &mut Option<Gpu>, native: NativeWindow) -> Window {
        let raw_window_handle = native.window_handle().expect("no window handle").as_raw();
        // SAFETY: the native window is kept beside the surface and dropped after it.
        let surface = unsafe {
            instance.create_surface_unsafe(wgpu::SurfaceTargetUnsafe::RawHandle {
                raw_display_handle: Some(RawDisplayHandle::Android(AndroidDisplayHandle::new())),
                raw_window_handle,
            })
        }
        .expect("no surface");
        let gpu = gpu.get_or_insert_with(|| Gpu::new(instance, &surface));
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format: gpu.format,
            color_space: wgpu::SurfaceColorSpace::Auto,
            width: native.width() as u32,
            height: native.height() as u32,
            present_mode: wgpu::PresentMode::Fifo,
            desired_maximum_frame_latency: 2,
            alpha_mode: wgpu::CompositeAlphaMode::Auto,
            view_formats: vec![],
        };
        surface.configure(&gpu.device, &config);
        let (color, depth, copy_group) = targets(gpu, config.width, config.height);
        let (sprite_bytes, glyph_bytes, glyph_count) = layout(config.width as f32, config.height as f32, gpu.atlas_width);
        let sprite_quads = quad_buffer(&gpu.device, "sprites", sprite_bytes.len());
        let glyph_quads = quad_buffer(&gpu.device, "glyphs", glyph_bytes.len());
        log::info!("drawing at {} x {}", config.width, config.height);
        Window {
            surface,
            native,
            config,
            color,
            depth,
            copy_group,
            sprite_quads,
            sprite_bytes,
            glyph_quads,
            glyph_bytes,
            glyph_count,
        }
    }

    fn draw(&mut self, gpu: &Gpu, first: bool, threads: bool) {
        let (width, height) = (self.native.width() as u32, self.native.height() as u32);
        if (width, height) != (self.config.width, self.config.height) && width > 0 && height > 0 {
            self.config.width = width;
            self.config.height = height;
            self.surface.configure(&gpu.device, &self.config);
            (self.color, self.depth, self.copy_group) = targets(gpu, width, height);
            let (sprite_bytes, glyph_bytes, glyph_count) = layout(width as f32, height as f32, gpu.atlas_width);
            (self.sprite_bytes, self.glyph_bytes, self.glyph_count) = (sprite_bytes, glyph_bytes, glyph_count);
        }
        let frame = match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(frame) | wgpu::CurrentSurfaceTexture::Suboptimal(frame) => frame,
            wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
                self.surface.configure(&gpu.device, &self.config);
                return;
            }
            _ => return,
        };
        let output = frame.texture.create_view(&wgpu::TextureViewDescriptor::default());

        // As a game does each frame: the view's uniform and the batches' instances, written again.
        let screen: Vec<u8> = [self.config.width as f32, self.config.height as f32, 0.0, 0.0]
            .iter()
            .flat_map(|value| value.to_le_bytes())
            .collect();
        gpu.queue.write_buffer(&gpu.screen, 0, &screen);
        gpu.queue.write_buffer(&self.sprite_quads, 0, &self.sprite_bytes);
        gpu.queue.write_buffer(&self.glyph_quads, 0, &self.glyph_bytes);

        let background = wgpu::Color {
            r: linear(BACKGROUND[0]) as f64,
            g: linear(BACKGROUND[1]) as f64,
            b: linear(BACKGROUND[2]) as f64,
            a: 1.0,
        };
        // As in Bevy 0.20, each pass is recorded by its own render system into its own command
        // encoder, on a thread of its own and at the same time as the others, and the five command
        // buffers are submitted together, in order; debug.malitilebug.threads 0 records them one
        // after another on this thread.
        let encoder = |label| gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some(label) });
        let record: [&(dyn Fn() -> wgpu::CommandBuffer + Sync); 5] = [
            &|| {
                // The first camera's output: the color target, still holding the last frame, copied
                // onto the cleared swapchain image with no blending.
                let mut first_camera = encoder("first_camera");
                if first {
                    let mut pass = first_camera.begin_render_pass(&wgpu::RenderPassDescriptor {
                        label: Some("first_camera"),
                        color_attachments: &[Some(color_attachment(&output, wgpu::LoadOp::Clear(background)))],
                        depth_stencil_attachment: None,
                        timestamp_writes: None,
                        occlusion_query_set: None,
                        multiview_mask: None,
                    });
                    pass.set_pipeline(&gpu.copy_pipeline);
                    pass.set_bind_group(0, &gpu.screen_group, &[]);
                    pass.set_bind_group(1, &self.copy_group, &[]);
                    pass.draw(0..3, 0..1);
                }
                first_camera.finish()
            },
            &|| {
                let mut opaque = encoder("opaque_2d");
                // Bevy's main_opaque_pass_2d: nothing opaque, so it only clears.
                drop(opaque.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("opaque_2d"),
                    color_attachments: &[Some(color_attachment(&self.color, wgpu::LoadOp::Clear(background)))],
                    depth_stencil_attachment: Some(depth_attachment(&self.depth, wgpu::LoadOp::Clear(0.0))),
                    timestamp_writes: None,
                    occlusion_query_set: None,
                    multiview_mask: None,
                }));
                opaque.finish()
            },
            &|| {
                // Bevy's main_transparent_pass_2d: the sprites, one draw per texture.
                let mut transparent = encoder("transparent_2d");
                {
                    let mut pass = transparent.begin_render_pass(&wgpu::RenderPassDescriptor {
                        label: Some("transparent_2d"),
                        color_attachments: &[Some(color_attachment(&self.color, wgpu::LoadOp::Load))],
                        depth_stencil_attachment: Some(depth_attachment(&self.depth, wgpu::LoadOp::Load)),
                        timestamp_writes: None,
                        occlusion_query_set: None,
                        multiview_mask: None,
                    });
                    pass.set_pipeline(&gpu.sprite_pipeline);
                    pass.set_bind_group(0, &gpu.screen_group, &[]);
                    pass.set_vertex_buffer(0, self.sprite_quads.slice(..));
                    for (index, sprite) in gpu.sprites.iter().enumerate() {
                        pass.set_bind_group(1, sprite, &[]);
                        pass.draw(0..4, index as u32..index as u32 + 1);
                    }
                }
                transparent.finish()
            },
            &|| {
                // Bevy's ui pass: loads the color target, no depth.
                let mut ui = encoder("ui");
                {
                    let mut pass = ui.begin_render_pass(&wgpu::RenderPassDescriptor {
                        label: Some("ui"),
                        color_attachments: &[Some(color_attachment(&self.color, wgpu::LoadOp::Load))],
                        depth_stencil_attachment: None,
                        timestamp_writes: None,
                        occlusion_query_set: None,
                        multiview_mask: None,
                    });
                    pass.set_pipeline(&gpu.glyph_pipeline);
                    pass.set_bind_group(0, &gpu.screen_group, &[]);
                    pass.set_bind_group(1, &gpu.atlas, &[]);
                    pass.set_vertex_buffer(0, self.glyph_quads.slice(..));
                    pass.draw(0..4, 0..self.glyph_count);
                }
                ui.finish()
            },
            &|| {
                // Bevy's upscaling: the color target onto the swapchain image, blended over the first
                // camera's copy; without that camera, a plain copy onto the cleared image.
                let mut upscaling = encoder("upscaling");
                {
                    let load = if first { wgpu::LoadOp::Load } else { wgpu::LoadOp::Clear(background) };
                    let mut pass = upscaling.begin_render_pass(&wgpu::RenderPassDescriptor {
                        label: Some("upscaling"),
                        color_attachments: &[Some(color_attachment(&output, load))],
                        depth_stencil_attachment: None,
                        timestamp_writes: None,
                        occlusion_query_set: None,
                        multiview_mask: None,
                    });
                    pass.set_pipeline(if first { &gpu.blend_pipeline } else { &gpu.copy_pipeline });
                    pass.set_bind_group(0, &gpu.screen_group, &[]);
                    pass.set_bind_group(1, &self.copy_group, &[]);
                    pass.draw(0..3, 0..1);
                }
                upscaling.finish()
            },
        ];
        let buffers: Vec<wgpu::CommandBuffer> = if threads {
            std::thread::scope(|scope| {
                let running: Vec<_> = record.iter().map(|record| scope.spawn(record)).collect();
                running.into_iter().map(|thread| thread.join().expect("a pass recorded")).collect()
            })
        } else {
            record.iter().map(|record| record()).collect()
        };
        gpu.queue.submit(buffers);
        gpu.queue.present(frame);
    }
}

/// The color target, as Bevy's main texture without HDR, and the depth target, as Bevy's 2D one.
fn targets(gpu: &Gpu, width: u32, height: u32) -> (wgpu::TextureView, wgpu::TextureView, wgpu::BindGroup) {
    let size = wgpu::Extent3d {
        width,
        height,
        depth_or_array_layers: 1,
    };
    let color = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("main_texture_a"),
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: gpu.format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT
            | wgpu::TextureUsages::TEXTURE_BINDING
            | wgpu::TextureUsages::COPY_SRC,
        view_formats: match gpu.format {
            wgpu::TextureFormat::Bgra8Unorm => &[wgpu::TextureFormat::Bgra8UnormSrgb],
            wgpu::TextureFormat::Rgba8Unorm => &[wgpu::TextureFormat::Rgba8UnormSrgb],
            _ => &[],
        },
    });
    let depth = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("view_depth_texture"),
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Depth32Float,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });
    let color = color.create_view(&wgpu::TextureViewDescriptor::default());
    let copy_group = image_group(&gpu.device, &gpu.image_layout, &color, &gpu.nearest);
    (color, depth.create_view(&wgpu::TextureViewDescriptor::default()), copy_group)
}

fn color_attachment(view: &wgpu::TextureView, load: wgpu::LoadOp<wgpu::Color>) -> wgpu::RenderPassColorAttachment<'_> {
    wgpu::RenderPassColorAttachment {
        view,
        depth_slice: None,
        resolve_target: None,
        ops: wgpu::Operations {
            load,
            store: wgpu::StoreOp::Store,
        },
    }
}

fn depth_attachment(view: &wgpu::TextureView, load: wgpu::LoadOp<f32>) -> wgpu::RenderPassDepthStencilAttachment<'_> {
    wgpu::RenderPassDepthStencilAttachment {
        view,
        depth_ops: Some(wgpu::Operations {
            load,
            store: wgpu::StoreOp::Store,
        }),
        stencil_ops: None,
    }
}

#[allow(clippy::too_many_arguments)]
fn pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    shader: &wgpu::ShaderModule,
    (vertex, fragment): (&str, &str),
    quads: Option<wgpu::VertexBufferLayout<'_>>,
    depth_stencil: Option<wgpu::DepthStencilState>,
    format: wgpu::TextureFormat,
    blend: Option<wgpu::BlendState>,
) -> wgpu::RenderPipeline {
    let strip = quads.is_some();
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(fragment),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some(vertex),
            compilation_options: Default::default(),
            buffers: &[quads],
        },
        primitive: wgpu::PrimitiveState {
            topology: if strip {
                wgpu::PrimitiveTopology::TriangleStrip
            } else {
                wgpu::PrimitiveTopology::TriangleList
            },
            ..Default::default()
        },
        depth_stencil,
        multisample: wgpu::MultisampleState::default(),
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some(fragment),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend,
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        multiview_mask: None,
        cache: None,
    })
}

fn image_group(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    view: &wgpu::TextureView,
    sampler: &wgpu::Sampler,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(view),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(sampler),
            },
        ],
    })
}

fn upload(device: &wgpu::Device, queue: &wgpu::Queue, label: &str, width: u32, height: u32, pixels: &[u8]) -> wgpu::TextureView {
    let size = wgpu::Extent3d {
        width,
        height,
        depth_or_array_layers: 1,
    };
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8UnormSrgb,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    queue.write_texture(
        texture.as_image_copy(),
        pixels,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(width * 4),
            rows_per_image: Some(height),
        },
        size,
    );
    texture.create_view(&wgpu::TextureViewDescriptor::default())
}

fn quad_buffer(device: &wgpu::Device, label: &str, size: usize) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size: size.max(16) as u64,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

/// The sprites in a 2 x 2 grid and the text centered above them, placed as in the game at
/// 2400 x 1080 and scaled with the screen's height.
fn layout(width: f32, height: f32, atlas_width: u32) -> (Vec<u8>, Vec<u8>, u32) {
    let side = height * 0.4;
    let (gap_x, gap_y) = (height * 0.03, height * 0.01);
    let left = (width - 2.0 * side - gap_x) * 0.5;
    let top = height * 0.125;
    let mut sprites: Vec<Quad> = Vec::new();
    for (column, row) in [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)] {
        sprites.push([
            left + column * (side + gap_x),
            top + row * (side + gap_y),
            side,
            side,
            0.0,
            0.0,
            1.0,
            1.0,
            1.0,
            1.0,
            1.0,
            1.0,
        ]);
    }
    let mut glyphs: Vec<Quad> = Vec::new();
    let unit = height / 1080.0;
    for (text, y, scale, color) in LINES {
        let texel = scale * unit;
        let advance = 6.0 * texel;
        let line_width = text.len() as f32 * advance;
        let mut x = (width - line_width) * 0.5;
        for character in text.chars() {
            let index = CHARACTERS.find(character).unwrap_or(0) as f32;
            if character != ' ' {
                glyphs.push([
                    x,
                    y * height,
                    CELL as f32 * texel,
                    CELL as f32 * texel,
                    index * CELL as f32 / atlas_width as f32,
                    0.0,
                    CELL as f32 / atlas_width as f32,
                    1.0,
                    color[0],
                    color[1],
                    color[2],
                    color[3],
                ]);
            }
            x += advance;
        }
    }
    let count = glyphs.len() as u32;
    (bytes(&sprites), bytes(&glyphs), count)
}

fn bytes(quads: &[Quad]) -> Vec<u8> {
    quads.iter().flatten().flat_map(|value| value.to_le_bytes()).collect()
}

/// The font's glyphs in a row of 8 x 8 cells, white, coverage in alpha.
fn atlas() -> (u32, Vec<u8>) {
    let width = FONT.len() as u32 * CELL;
    let mut pixels = vec![0u8; (width * CELL * 4) as usize];
    for (index, rows) in FONT.iter().enumerate() {
        for (row, bits) in rows.iter().enumerate() {
            for column in 0..5 {
                let x = index as u32 * CELL + 1 + column;
                let y = row as u32;
                let at = ((y * width + x) * 4) as usize;
                let on = bits & (0x10 >> column) != 0;
                pixels[at..at + 4].copy_from_slice(&[255, 255, 255, if on { 255 } else { 0 }]);
            }
        }
        // The rest of the cell stays white with no coverage, so filtering keeps the color.
        for y in 0..CELL {
            for x in 0..CELL {
                let at = (((y * width) + index as u32 * CELL + x) * 4) as usize;
                pixels[at] = 255;
                pixels[at + 1] = 255;
                pixels[at + 2] = 255;
            }
        }
    }
    (width, pixels)
}

/// A dark picture with soft colored clouds and stars, like the game's.
fn nebula(seed: u32) -> Vec<u8> {
    const COLORS: [[f32; 3]; 7] = [
        [1.0, 0.3, 0.6],
        [0.2, 0.5, 1.0],
        [0.6, 0.3, 1.0],
        [1.0, 0.55, 0.15],
        [0.9, 0.2, 0.2],
        [0.2, 0.9, 0.5],
        [1.0, 0.85, 0.4],
    ];
    let mut random = Random(seed.wrapping_mul(747_796_405).wrapping_add(2_891_336_453));
    let side = IMAGE_SIDE as f32;
    let clouds: Vec<(f32, f32, f32, [f32; 3])> = (0..6)
        .map(|_| {
            (
                random.next() * side,
                random.next() * side,
                side * (0.08 + random.next() * 0.17),
                COLORS[(random.next() * 7.0) as usize % 7],
            )
        })
        .collect();
    let mut pixels = vec![0u8; (IMAGE_SIDE * IMAGE_SIDE * 4) as usize];
    for y in 0..IMAGE_SIDE {
        for x in 0..IMAGE_SIDE {
            let mut color = [0.004, 0.004, 0.012];
            for (cx, cy, radius, tint) in &clouds {
                let (dx, dy) = (x as f32 - cx, y as f32 - cy);
                let weight = (-(dx * dx + dy * dy) / (radius * radius)).exp() * 0.8;
                for channel in 0..3 {
                    color[channel] += tint[channel] * weight;
                }
            }
            let grain = hash(x, y, seed);
            let star = if grain > 0.9994 { 0.7 } else { 0.0 };
            let at = ((y * IMAGE_SIDE + x) * 4) as usize;
            for channel in 0..3 {
                let value = (color[channel] * (0.9 + 0.2 * grain) + star).clamp(0.0, 1.0);
                pixels[at + channel] = (value.powf(1.0 / 2.2) * 255.0) as u8;
            }
            pixels[at + 3] = 255;
        }
    }
    pixels
}

/// An sRGB byte as a linear value, for clear colors.
fn linear(value: u8) -> f32 {
    let value = value as f32 / 255.0;
    if value <= 0.04045 {
        value / 12.92
    } else {
        ((value + 0.055) / 1.055).powf(2.4)
    }
}

fn hash(x: u32, y: u32, seed: u32) -> f32 {
    let mut h = x.wrapping_mul(374_761_393) ^ y.wrapping_mul(668_265_263) ^ seed.wrapping_mul(2_246_822_519);
    h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
    (h ^ (h >> 16)) as f32 / u32::MAX as f32
}

/// A small xorshift generator: the pictures are the same on every run.
struct Random(u32);

impl Random {
    fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0 as f32 / u32::MAX as f32
    }
}
