//! The GPU draw path (cargo feature `gpu`): `cat_engine::render::gpu` records the frame into a vello scene, vello renders it
//! into an Rgba8Unorm texture (straight alpha), and a three-line shader premultiplies it into a wgpu surface on the layer's
//! `wl_surface` (alpha mode PreMultiplied). Nothing here touches `wl_shm`. Every failure is returned as text; the host logs it
//! and falls back to the tiny-skia path (`state.rs`), never silently.
//!
//! Without the feature `GpuPath` is a stub whose `new` always errs, so the host code has one shape.

use cat_engine::Frame;
use smithay_client_toolkit::reexports::client::{protocol::wl_surface::WlSurface, Connection};

/// What one `draw` did.
#[derive(Debug, PartialEq, Eq)]
#[cfg_attr(not(feature = "gpu"), allow(dead_code))]
pub enum Drawn {
    /// A frame was presented.
    Presented,
    /// The compositor is not taking frames now (occluded, timeout): try again soon; nothing was stepped.
    Skipped,
}

#[cfg(not(feature = "gpu"))]
pub struct GpuPath {
    pub adapter: String,
}

#[cfg(not(feature = "gpu"))]
impl GpuPath {
    pub fn new(_: &Connection, _: &WlSurface, _: u32, _: u32) -> Result<GpuPath, String> {
        Err("built without the gpu feature".into())
    }
    pub fn resize(&mut self, _: u32, _: u32) {}
    pub fn acquire(&mut self) -> Result<bool, String> {
        Ok(false)
    }
    pub fn draw(&mut self, _: &Frame, _: f64, _: (f64, f64), _: f64) -> Result<Drawn, String> {
        Err("built without the gpu feature".into())
    }
}

#[cfg(feature = "gpu")]
pub use real::GpuPath;

#[cfg(feature = "gpu")]
mod real {
    use super::{Connection, Drawn, Frame, WlSurface};
    use raw_window_handle::{RawDisplayHandle, RawWindowHandle, WaylandDisplayHandle, WaylandWindowHandle};
    use smithay_client_toolkit::reexports::client::Proxy;
    use std::ptr::NonNull;
    use vello::util::{RenderContext, RenderSurface};
    use vello::wgpu;
    use vello::{AaConfig, AaSupport, RenderParams, Renderer, RendererOptions, Scene};

    /// vello writes straight alpha; the surface is PreMultiplied.
    const BLIT: &str = r#"
@group(0) @binding(0) var src: texture_2d<f32>;
struct V { @builtin(position) p: vec4<f32> };
@vertex fn vs(@builtin(vertex_index) i: u32) -> V {
    var o: V;
    let x = f32((i << 1u) & 2u); let y = f32(i & 2u);
    o.p = vec4<f32>(x * 2.0 - 1.0, 1.0 - y * 2.0, 0.0, 1.0);
    return o;
}
@fragment fn fs(v: V) -> @location(0) vec4<f32> {
    let c = textureLoad(src, vec2<i32>(v.p.xy), 0);
    return vec4<f32>(c.rgb * c.a, c.a);
}
"#;

    /// Field order is drop order: the wgpu surface and GPU objects go before the context that owns the device. The host drops
    /// the whole value before the layer surface (see `Host::destroy_surface`).
    pub struct GpuPath {
        rs: RenderSurface<'static>,
        renderer: Renderer,
        pipe: wgpu::RenderPipeline,
        bgl: wgpu::BindGroupLayout,
        bg: wgpu::BindGroup,
        scene: Scene,
        size: (u32, u32),
        /// The surface texture `acquire` got, consumed by `draw`.
        pending: Option<wgpu::SurfaceTexture>,
        /// The swap chain was reported suboptimal: reconfigure after the held texture is presented (wgpu panics when a
        /// surface is configured while a `SurfaceTexture` is still alive; seen after an `r` hop between outputs).
        stale: bool,
        pub adapter: String,
        ctx: RenderContext,
    }

    impl GpuPath {
        /// A Vulkan device that can present to `wl`, vello's pipelines and the blit pipeline, for a `w` x `h` (device px)
        /// surface. `Err` carries the reason (no Vulkan, no PreMultiplied alpha, a software rasteriser, ...).
        pub fn new(conn: &Connection, wl: &WlSurface, w: u32, h: u32) -> Result<GpuPath, String> {
            let display = NonNull::new(conn.backend().display_ptr() as *mut _).ok_or("no wl_display pointer")?;
            let surface_ptr = NonNull::new(wl.id().as_ptr() as *mut _).ok_or("no wl_surface pointer")?;
            let rd = RawDisplayHandle::Wayland(WaylandDisplayHandle::new(display));
            let rw = RawWindowHandle::Wayland(WaylandWindowHandle::new(surface_ptr));
            let mut ctx = RenderContext::new();
            // SAFETY: the display and surface outlive this value: the host drops `GpuPath` before the layer surface and the
            // connection (see `Host::destroy_surface` and the declaration order in `host::run`).
            let surface = unsafe { ctx.instance.create_surface_unsafe(wgpu::SurfaceTargetUnsafe::RawHandle { raw_display_handle: Some(rd), raw_window_handle: rw }) }
                .map_err(|e| format!("create_surface: {e}"))?;
            let mut rs = pollster::block_on(ctx.create_render_surface(surface, w, h, wgpu::PresentMode::Fifo)).map_err(|e| format!("no usable Vulkan device for the surface: {e}"))?;
            let info = ctx.devices[rs.dev_id].adapter().get_info();
            let adapter = format!("{} ({:?}, {:?}, driver {} {})", info.name, info.backend, info.device_type, info.driver, info.driver_info);
            if info.device_type == wgpu::DeviceType::Cpu {
                // llvmpipe/lavapipe would rasterise 4K frames on the CPU: far slower than the tiny-skia path.
                return Err(format!("only a software Vulkan device is available ({adapter})"));
            }
            let caps = rs.surface.get_capabilities(ctx.devices[rs.dev_id].adapter());
            if !caps.alpha_modes.contains(&wgpu::CompositeAlphaMode::PreMultiplied) {
                return Err(format!("the surface offers no PreMultiplied alpha ({:?}); a transparent overlay needs it ({adapter})", caps.alpha_modes));
            }
            rs.config.alpha_mode = wgpu::CompositeAlphaMode::PreMultiplied;
            ctx.configure_surface(&rs);
            let dev = &ctx.devices[rs.dev_id].device;
            let renderer = Renderer::new(
                dev,
                RendererOptions { antialiasing_support: AaSupport::area_only(), use_cpu: false, num_init_threads: None, pipeline_cache: None },
            )
            .map_err(|e| format!("vello renderer: {e}"))?;
            let module = dev.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("premultiply blit"), source: wgpu::ShaderSource::Wgsl(BLIT.into()) });
            let bgl = dev.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: None,
                entries: &[wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: false }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false },
                    count: None,
                }],
            });
            let layout = dev.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: None, bind_group_layouts: &[Some(&bgl)], immediate_size: 0 });
            let pipe = dev.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("premultiply blit"),
                layout: Some(&layout),
                vertex: wgpu::VertexState { module: &module, entry_point: Some("vs"), compilation_options: Default::default(), buffers: &[] },
                fragment: Some(wgpu::FragmentState { module: &module, entry_point: Some("fs"), compilation_options: Default::default(), targets: &[Some(rs.format.into())] }),
                primitive: Default::default(),
                depth_stencil: None,
                multisample: Default::default(),
                multiview_mask: None,
                cache: None,
            });
            let bg = Self::bind(dev, &bgl, &rs);
            Ok(GpuPath { rs, renderer, pipe, bgl, bg, scene: Scene::new(), size: (w, h), pending: None, stale: false, adapter, ctx })
        }

        fn bind(dev: &wgpu::Device, bgl: &wgpu::BindGroupLayout, rs: &RenderSurface<'static>) -> wgpu::BindGroup {
            dev.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout: bgl, entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&rs.target_view) }] })
        }

        /// New surface size in device px.
        pub fn resize(&mut self, w: u32, h: u32) {
            if (w, h) == self.size || w == 0 || h == 0 {
                return;
            }
            self.pending = None;
            self.stale = false;
            self.ctx.resize_surface(&mut self.rs, w, h);
            self.bg = Self::bind(&self.ctx.devices[self.rs.dev_id].device, &self.bgl, &self.rs);
            self.size = (w, h);
        }

        /// Takes the next swap-chain image (blocks to the compositor's pace with Fifo). `Ok(false)` = none now (occluded,
        /// timeout, outdated: retry soon); `Err` = the surface or device is gone.
        pub fn acquire(&mut self) -> Result<bool, String> {
            if self.pending.is_some() {
                return Ok(true);
            }
            match self.rs.surface.get_current_texture() {
                wgpu::CurrentSurfaceTexture::Success(t) => {
                    self.pending = Some(t);
                    Ok(true)
                }
                wgpu::CurrentSurfaceTexture::Suboptimal(t) => {
                    self.pending = Some(t);
                    self.stale = true;
                    Ok(true)
                }
                wgpu::CurrentSurfaceTexture::Timeout | wgpu::CurrentSurfaceTexture::Occluded => Ok(false),
                wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
                    self.ctx.configure_surface(&self.rs);
                    Ok(false)
                }
                other => Err(format!("surface texture unusable: {}", match other { wgpu::CurrentSurfaceTexture::Validation => "validation error", _ => "other" })),
            }
        }

        /// Records `frame` (surface CSS px, `dpr` device px per CSS px) into the scene, renders it and presents. Call `acquire`
        /// first and only when it returned `true`.
        pub fn draw(&mut self, frame: &Frame, now_ms: f64, surface: (f64, f64), dpr: f64) -> Result<Drawn, String> {
            let Some(st) = self.pending.take() else { return Ok(Drawn::Skipped) };
            self.scene.reset();
            for item in &frame.items {
                cat_engine::render::gpu::draw_item(&mut self.scene, item, (0.0, 0.0), dpr);
            }
            if let Some(t) = &frame.toast {
                cat_engine::render::gpu::draw_toast(&mut self.scene, t, now_ms, surface.0, surface.1, (0.0, 0.0), dpr);
            }
            let (w, h) = self.size;
            let dev_id = self.rs.dev_id;
            let (device, queue) = (&self.ctx.devices[dev_id].device, &self.ctx.devices[dev_id].queue);
            let params = RenderParams { base_color: vello::peniko::Color::TRANSPARENT, width: w, height: h, antialiasing_method: AaConfig::Area };
            self.renderer.render_to_texture(device, queue, &self.scene, &self.rs.target_view, &params).map_err(|e| format!("vello render: {e}"))?;
            let view = st.texture.create_view(&wgpu::TextureViewDescriptor::default());
            let mut enc = device.create_command_encoder(&Default::default());
            {
                let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: None,
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &view,
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Store },
                    })],
                    depth_stencil_attachment: None,
                    timestamp_writes: None,
                    occlusion_query_set: None,
                    multiview_mask: None,
                });
                pass.set_pipeline(&self.pipe);
                pass.set_bind_group(0, &self.bg, &[]);
                pass.draw(0..3, 0..1);
            }
            queue.submit([enc.finish()]);
            queue.present(st);
            let _ = device.poll(wgpu::PollType::Poll);
            if std::mem::take(&mut self.stale) {
                self.ctx.configure_surface(&self.rs);
            }
            Ok(Drawn::Presented)
        }
    }
}
