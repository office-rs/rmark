//! WebGPU render target for browser rendering.
//!
//! Manages wgpu Device/Queue, Vello Renderer, surface, and a blit pipeline
//! to render Vello output to the browser canvas. Ported from rword's
//! `webgpu_render_target.rs` with three deltas: the device label, the
//! theme base color coming in through the constructor / `set_base_color`
//! (rword hard-coded its desk color), and the replay-time scale branch
//! (appendix C-2 — the dpr reaches the adapter, not the kernel).

use imaging::record::Scene;
use imaging_vello::VelloSceneSink;
use kurbo::Affine;
use rmark_component::RenderTarget;

/// Render target that draws to an HTML canvas via WebGPU + Vello.
pub struct WebGpuRenderTarget {
    device: wgpu::Device,
    queue: wgpu::Queue,
    renderer: vello::Renderer,
    surface: wgpu::Surface<'static>,
    surface_config: wgpu::SurfaceConfiguration,
    blit_pipeline: wgpu::RenderPipeline,
    width: u32,
    height: u32,
    /// Replay scale (device px ÷ CSS px, the dpr). The scene is composed
    /// in CSS px; replay applies this transform.
    scale: f32,
    /// Theme background color every frame clears to.
    base_color: peniko::Color,
}

impl WebGpuRenderTarget {
    /// Initialize WebGPU and create the render target.
    ///
    /// This is async because `request_adapter` and `request_device` are
    /// async on wasm32 (they call browser WebGPU Promises).
    ///
    /// Ordering contract (appendix C-4): probe the adapter FIRST and keep
    /// the canvas context virgin until WebGPU is known-good.
    /// `create_surface` permanently binds the canvas to a webgpu context
    /// (a canvas accepts exactly ONE context type for its entire
    /// lifetime) — binding before probing means an adapter failure would
    /// leave the SDK's CPU fallback unable to ever obtain a 2d context on
    /// the SAME canvas. Failures BEFORE `create_surface` reject cleanly
    /// and the SDK falls back to CPU on the same canvas; a failure AFTER
    /// it (device/pipeline/renderer) also rejects, but the canvas is then
    /// bound — the SDK's catch removes it and falls back on a fresh
    /// element. The web backend has a single adapter source
    /// (`navigator.gpu`), so `compatible_surface: None` does not change
    /// which adapter is selected; it only decouples the ordering.
    pub async fn new(
        canvas: web_sys::HtmlCanvasElement,
        width: u32,
        height: u32,
        base_color: peniko::Color,
    ) -> Result<Self, String> {
        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor {
            backends: wgpu::Backends::BROWSER_WEBGPU,
            ..Default::default()
        });

        // 1) Adapter first — must not touch the canvas before WebGPU is
        //    known-good (see the ordering contract above). power_preference
        //    stays None: the web backend has a single adapter source, the
        //    hint changes nothing, and Chrome on Windows logs a warning for
        //    every non-default powerPreference requestAdapter
        //    (crbug.com/369219127).
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::None,
                compatible_surface: None,
                force_fallback_adapter: false,
            })
            .await
            .map_err(|e| format!("Failed to request WebGPU adapter: {e:?}"))?;

        // 2) Only now bind the canvas to a webgpu context (irreversible).
        let surface = instance
            .create_surface(wgpu::SurfaceTarget::Canvas(canvas))
            .map_err(|e| format!("Failed to create surface: {e:?}"))?;

        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor {
                label: Some("rmark-device"),
                required_features: wgpu::Features::empty(),
                required_limits: wgpu::Limits::downlevel_defaults(),
                experimental_features: wgpu::ExperimentalFeatures::default(),
                memory_hints: wgpu::MemoryHints::default(),
                trace: wgpu::Trace::default(),
            })
            .await
            .map_err(|e| format!("Failed to request device: {e:?}"))?;

        let surface_caps = surface.get_capabilities(&adapter);
        let surface_format = surface_caps
            .formats
            .iter()
            .find(|f| {
                matches!(
                    f,
                    wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Rgba8Unorm
                )
            })
            .copied()
            .unwrap_or(surface_caps.formats[0]);

        let surface_config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format: surface_format,
            width,
            height,
            present_mode: wgpu::PresentMode::AutoVsync,
            alpha_mode: wgpu::CompositeAlphaMode::Opaque,
            view_formats: vec![],
            desired_maximum_frame_latency: 2,
        };
        surface.configure(&device, &surface_config);

        let blit_pipeline = create_blit_pipeline(&device, surface_format);

        let renderer = vello::Renderer::new(
            &device,
            vello::RendererOptions {
                use_cpu: false,
                antialiasing_support: vello::AaSupport::area_only(),
                num_init_threads: None,
                pipeline_cache: None,
            },
        )
        .map_err(|e| format!("Failed to create Vello renderer: {e:?}"))?;

        Ok(Self {
            device,
            queue,
            renderer,
            surface,
            surface_config,
            blit_pipeline,
            width,
            height,
            scale: 1.0,
            base_color,
        })
    }

    /// Resize the surface and internal dimensions. Zero either way (hidden
    /// tab, `display:none`) keeps the last good size — a 0×0 surface must
    /// never be configured; the next non-zero resize corrects it.
    pub fn resize(&mut self, width: u32, height: u32) {
        if width == 0 || height == 0 {
            return;
        }
        self.width = width;
        self.height = height;
        self.surface_config.width = width;
        self.surface_config.height = height;
        self.surface.configure(&self.device, &self.surface_config);
    }

    /// Do a warmup render to force shader compilation.
    pub fn warmup(&mut self) {
        let mut vello_scene = vello::Scene::new();
        vello_scene.fill(
            vello::peniko::Fill::NonZero,
            vello::kurbo::Affine::IDENTITY,
            vello::peniko::Color::TRANSPARENT,
            None,
            &vello::kurbo::Rect::ZERO,
        );
        let _ = self.render_vello_scene(&vello_scene);
    }

    /// Render a vello::Scene to the surface via Vello + blit. Returns false
    /// (with a console message) when the frame never reached the screen —
    /// the component then keeps `scene_needs_paint` set and retries.
    fn render_vello_scene(&mut self, vello_scene: &vello::Scene) -> bool {
        let output = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("vello-output"),
            size: wgpu::Extent3d {
                width: self.width,
                height: self.height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let output_view = output.create_view(&wgpu::TextureViewDescriptor::default());

        let render_params = vello::RenderParams {
            base_color: self.base_color,
            width: self.width,
            height: self.height,
            antialiasing_method: vello::AaConfig::Area,
        };

        if let Err(e) = self.renderer.render_to_texture(
            &self.device,
            &self.queue,
            vello_scene,
            &output_view,
            &render_params,
        ) {
            web_sys::console::error_1(&format!("Vello render error: {e:?}").into());
            return false;
        }

        // Blit from Vello output texture to surface
        let surface_texture = match self.surface.get_current_texture() {
            Ok(t) => t,
            Err(e) => {
                web_sys::console::warn_1(&format!("Surface texture error: {e:?}").into());
                return false;
            }
        };
        let surface_view = surface_texture
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("blit-encoder"),
            });

        {
            let bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("blit-bind-group"),
                layout: &self.blit_pipeline.get_bind_group_layout(0),
                entries: &[wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&output_view),
                }],
            });

            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("blit-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &surface_view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.blit_pipeline);
            pass.set_bind_group(0, &bind_group, &[]);
            pass.draw(0..3, 0..1);
        }

        self.queue.submit(std::iter::once(encoder.finish()));
        surface_texture.present();
        true
    }
}

impl RenderTarget for WebGpuRenderTarget {
    /// Replay the Scene (CSS px) into a vello::Scene, applying the replay
    /// scale (device px ÷ CSS px) as a prefix transform when it is not 1 —
    /// the kernel never sees the dpr (appendix C-2). The sink's `finish`
    /// result is discarded as in rword: an unbalanced scene is a kernel
    /// bug that surfaces as a wrong frame, and the component retry logic
    /// keys on the bool below, not on replay validity.
    fn draw_scene(&mut self, scene: &Scene) -> bool {
        let mut vello_scene = vello::Scene::new();
        let bounds = vello::kurbo::Rect::new(0.0, 0.0, self.width as f64, self.height as f64);
        let mut sink = VelloSceneSink::new(&mut vello_scene, bounds);
        if self.scale != 1.0 {
            imaging::record::replay_transformed(
                scene,
                &mut sink,
                Affine::scale(f64::from(self.scale)),
            );
        } else {
            imaging::record::replay(scene, &mut sink);
        }
        let _ = sink.finish();
        self.render_vello_scene(&vello_scene)
    }
}

impl crate::dual_target::RenderTargetSurface for WebGpuRenderTarget {
    fn resize(&mut self, width: u32, height: u32) {
        // Method syntax resolves to the inherent `resize` (surface
        // reconfigure + 0 guard) — inherent impls take priority over trait
        // methods.
        self.resize(width, height);
    }

    fn set_scale(&mut self, scale: f32) {
        self.scale = scale;
    }

    // First caller is `setTheme` (input/query API task) via the enum
    // dispatch; until then wasm32 sees no user.
    #[allow(dead_code)]
    fn set_base_color(&mut self, color: peniko::Color) {
        self.base_color = color;
    }
}

/// Create a full-screen triangle blit pipeline.
fn create_blit_pipeline(
    device: &wgpu::Device,
    format: wgpu::TextureFormat,
) -> wgpu::RenderPipeline {
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("blit-shader"),
        source: wgpu::ShaderSource::Wgsl(include_str!("blit.wgsl").into()),
    });

    let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("blit-bind-group-layout"),
        entries: &[wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        }],
    });

    let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("blit-pipeline-layout"),
        bind_group_layouts: &[&bind_group_layout],
        immediate_size: 0,
    });

    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("blit-pipeline"),
        layout: Some(&pipeline_layout),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("vs_main"),
            buffers: &[],
            compilation_options: wgpu::PipelineCompilationOptions::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some("fs_main"),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: None,
                write_mask: wgpu::ColorWrites::ALL,
            })],
            compilation_options: wgpu::PipelineCompilationOptions::default(),
        }),
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            strip_index_format: None,
            front_face: wgpu::FrontFace::Ccw,
            cull_mode: None,
            polygon_mode: wgpu::PolygonMode::Fill,
            unclipped_depth: false,
            conservative: false,
        },
        depth_stencil: None,
        multisample: wgpu::MultisampleState {
            count: 1,
            mask: !0,
            alpha_to_coverage_enabled: false,
        },
        multiview_mask: None,
        cache: None,
    })
}
