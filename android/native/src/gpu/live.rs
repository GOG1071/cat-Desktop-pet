//! The wgpu half of `gpu`: one Vulkan device for every window, vello's renderer and a premultiply blit pipeline.

use super::Target;
use cat_engine::Item;
use raw_window_handle::{AndroidDisplayHandle, AndroidNdkWindowHandle, RawDisplayHandle, RawWindowHandle};
use std::collections::HashMap;
use std::ffi::c_void;
use std::ptr::NonNull;
use vello::util::RenderContext;
use vello::wgpu;
use vello::{AaConfig, AaSupport, RenderParams, Renderer, RendererOptions, Scene};

/// vello writes straight alpha into an Rgba8Unorm texture; the window composites premultiplied.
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

/// One window: its swap chain and the texture vello draws into. Field order is drop order: the wgpu surface goes before the
/// native window it was made from.
struct Win {
    key: usize,
    size: (u32, u32),
    config: wgpu::SurfaceConfiguration,
    target: wgpu::TextureView,
    bg: wgpu::BindGroup,
    surface: wgpu::Surface<'static>,
    _hold: Box<dyn std::any::Any>,
}

/// Field order is drop order: windows, then GPU objects, then the context that owns the device and the instance.
pub struct Live {
    wins: HashMap<i32, Win>,
    pipes: HashMap<wgpu::TextureFormat, wgpu::RenderPipeline>,
    bgl: wgpu::BindGroupLayout,
    renderer: Renderer,
    scene: Scene,
    dev_id: usize,
    pub adapter: String,
    ctx: RenderContext,
}

fn surface_of(ctx: &RenderContext, window: NonNull<c_void>) -> Result<wgpu::Surface<'static>, String> {
    let rd = RawDisplayHandle::Android(AndroidDisplayHandle::new());
    let rw = RawWindowHandle::AndroidNdk(AndroidNdkWindowHandle::new(window));
    // SAFETY: `window` is an `ANativeWindow*` the caller keeps alive (`Target::hold`) for as long as the surface lives
    // (`Win` drops the surface before the hold).
    unsafe { ctx.instance.create_surface_unsafe(wgpu::SurfaceTargetUnsafe::RawHandle { raw_display_handle: Some(rd), raw_window_handle: rw }) }
        .map_err(|e| format!("create_surface: {e}"))
}

fn texture(dev: &wgpu::Device, (w, h): (u32, u32)) -> wgpu::TextureView {
    dev.create_texture(&wgpu::TextureDescriptor {
        label: Some("cat target"),
        size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::TEXTURE_BINDING,
        format: wgpu::TextureFormat::Rgba8Unorm,
        view_formats: &[],
    })
    .create_view(&wgpu::TextureViewDescriptor::default())
}

fn bind(dev: &wgpu::Device, bgl: &wgpu::BindGroupLayout, view: &wgpu::TextureView) -> wgpu::BindGroup {
    dev.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout: bgl, entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(view) }] })
}

fn pipeline(dev: &wgpu::Device, bgl: &wgpu::BindGroupLayout, format: wgpu::TextureFormat) -> wgpu::RenderPipeline {
    let module = dev.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("premultiply blit"), source: wgpu::ShaderSource::Wgsl(BLIT.into()) });
    let layout = dev.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: None, bind_group_layouts: &[Some(bgl)], immediate_size: 0 });
    dev.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("premultiply blit"),
        layout: Some(&layout),
        vertex: wgpu::VertexState { module: &module, entry_point: Some("vs"), compilation_options: Default::default(), buffers: &[] },
        fragment: Some(wgpu::FragmentState { module: &module, entry_point: Some("fs"), compilation_options: Default::default(), targets: &[Some(format.into())] }),
        primitive: Default::default(),
        depth_stencil: None,
        multisample: Default::default(),
        multiview_mask: None,
        cache: None,
    })
}

impl Live {
    /// A Vulkan-only instance, the one device that can present to `first`'s window, vello's pipelines. `Err` carries the
    /// reason (no Vulkan driver, a software rasteriser, vello's pipelines failing to build, ...).
    pub fn new(first: &Target) -> Result<Live, String> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor { backends: wgpu::Backends::VULKAN, ..wgpu::InstanceDescriptor::new_without_display_handle() });
        let mut ctx = RenderContext { instance, devices: Vec::new() };
        let dev_id = {
            let probe = surface_of(&ctx, first.window)?;
            pollster::block_on(ctx.device(Some(&probe))).ok_or("no Vulkan device can present to the window (is a Vulkan driver installed?)")?
        };
        let h = &ctx.devices[dev_id];
        let info = h.adapter().get_info();
        let adapter = format!("{} ({:?}, {:?}, driver {} {})", info.name, info.backend, info.device_type, info.driver, info.driver_info);
        if info.device_type == wgpu::DeviceType::Cpu {
            return Err(format!("only a software Vulkan device is available ({adapter})"));
        }
        let renderer = Renderer::new(
            &h.device,
            RendererOptions { antialiasing_support: AaSupport::area_only(), use_cpu: false, num_init_threads: None, pipeline_cache: None },
        )
        .map_err(|e| format!("vello renderer: {e}"))?;
        let bgl = h.device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: None,
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: false }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false },
                count: None,
            }],
        });
        Ok(Live { wins: HashMap::new(), pipes: HashMap::new(), bgl, renderer, scene: Scene::new(), dev_id, adapter, ctx })
    }

    /// The swap chain of a new window: format Rgba8/Bgra8 Unorm, alpha PreMultiplied (or Inherit, which Android composites
    /// as premultiplied), Fifo.
    fn win(&mut self, target: Target) -> Result<Win, String> {
        let (w, h) = target.size;
        if w == 0 || h == 0 {
            return Err(format!("the window buffer is {w}x{h}"));
        }
        let key = target.window.as_ptr() as usize;
        let surface = surface_of(&self.ctx, target.window)?;
        let dh = &self.ctx.devices[self.dev_id];
        let caps = surface.get_capabilities(dh.adapter());
        let format = caps
            .formats
            .iter()
            .copied()
            .find(|f| matches!(f, wgpu::TextureFormat::Rgba8Unorm | wgpu::TextureFormat::Bgra8Unorm))
            .ok_or_else(|| format!("the surface offers no Rgba8/Bgra8 Unorm format ({:?}; {})", caps.formats, self.adapter))?;
        let alpha_mode = [wgpu::CompositeAlphaMode::PreMultiplied, wgpu::CompositeAlphaMode::Inherit]
            .into_iter()
            .find(|m| caps.alpha_modes.contains(m))
            .ok_or_else(|| format!("the surface offers neither PreMultiplied nor Inherit alpha ({:?}); a transparent overlay needs one ({})", caps.alpha_modes, self.adapter))?;
        // Choreographer already paces frames; a Fifo acquire per window adds one
        // vsync wait per cat window each frame.
        let present_mode = [wgpu::PresentMode::Mailbox, wgpu::PresentMode::Immediate]
            .into_iter()
            .find(|m| caps.present_modes.contains(m))
            .unwrap_or(wgpu::PresentMode::Fifo);
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            width: w,
            height: h,
            present_mode,
            color_space: wgpu::SurfaceColorSpace::Auto,
            desired_maximum_frame_latency: 2,
            alpha_mode,
            view_formats: vec![],
        };
        surface.configure(&dh.device, &config);
        crate::logcat::info(&format!("gpu window {key:#x}: {w}x{h} {format:?} alpha {alpha_mode:?} (offered {:?}) present {present_mode:?} (offered {:?})", caps.alpha_modes, caps.present_modes));
        self.pipes.entry(format).or_insert_with(|| pipeline(&dh.device, &self.bgl, format));
        let view = texture(&dh.device, (w, h));
        let bg = bind(&dh.device, &self.bgl, &view);
        Ok(Win { key, size: (w, h), config, target: view, bg, surface, _hold: target.hold })
    }

    fn resize(&mut self, id: i32, size: (u32, u32)) -> Result<(), String> {
        if size.0 == 0 || size.1 == 0 {
            return Err(format!("the window buffer is {}x{}", size.0, size.1));
        }
        let dh = &self.ctx.devices[self.dev_id];
        let win = self.wins.get_mut(&id).ok_or("no window")?;
        win.config.width = size.0;
        win.config.height = size.1;
        win.surface.configure(&dh.device, &win.config);
        win.target = texture(&dh.device, size);
        win.bg = bind(&dh.device, &self.bgl, &win.target);
        win.size = size;
        crate::logcat::info(&format!("gpu window {:#x} resized to {}x{}", win.key, size.0, size.1));
        Ok(())
    }

    pub fn retain(&mut self, ids: &[i32]) {
        self.wins.retain(|id, _| ids.contains(id));
    }

    /// Records `item`, renders it with vello and presents. `Ok(false)` = no swap-chain image now.
    pub fn draw(&mut self, id: i32, target: Target, item: &Item, origin: (f64, f64), dpr: f64) -> Result<bool, String> {
        let key = target.window.as_ptr() as usize;
        if self.wins.get(&id).is_some_and(|w| w.key != key) {
            self.wins.remove(&id); // a new Surface: the old swap chain goes first
        }
        let size = target.size;
        if !self.wins.contains_key(&id) {
            let w = self.win(target)?;
            self.wins.insert(id, w);
        } else if self.wins.get(&id).is_some_and(|w| w.size != size) {
            self.resize(id, size)?;
        }
        let dh = &self.ctx.devices[self.dev_id];
        let win = self.wins.get_mut(&id).ok_or("no window")?;
        let t0 = std::time::Instant::now();
        let st = match win.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(t) => t,
            wgpu::CurrentSurfaceTexture::Suboptimal(t) => {
                win.surface.configure(&dh.device, &win.config);
                t
            }
            wgpu::CurrentSurfaceTexture::Timeout | wgpu::CurrentSurfaceTexture::Occluded => return Ok(false),
            wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
                win.surface.configure(&dh.device, &win.config);
                return Ok(false);
            }
            wgpu::CurrentSurfaceTexture::Validation => return Err("surface texture unusable: validation error".into()),
        };
        let t1 = std::time::Instant::now();
        self.scene.reset();
        cat_engine::render::gpu::draw_item(&mut self.scene, item, origin, dpr);
        let params = RenderParams { base_color: vello::peniko::Color::TRANSPARENT, width: win.size.0, height: win.size.1, antialiasing_method: AaConfig::Area };
        self.renderer.render_to_texture(&dh.device, &dh.queue, &self.scene, &win.target, &params).map_err(|e| format!("vello render: {e}"))?;
        let view = st.texture.create_view(&wgpu::TextureViewDescriptor::default());
        let pipe = self.pipes.get(&win.config.format).ok_or("no blit pipeline for the surface format")?;
        let mut enc = dh.device.create_command_encoder(&Default::default());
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
            pass.set_pipeline(pipe);
            pass.set_bind_group(0, &win.bg, &[]);
            pass.draw(0..3, 0..1);
        }
        dh.queue.submit([enc.finish()]);
        dh.queue.present(st);
        let _ = dh.device.poll(wgpu::PollType::Poll);
        timing(t1 - t0, t1.elapsed());
        Ok(true)
    }
}

/// Logs the average swap-chain acquire and render+present time every 240 draws.
fn timing(acquire: std::time::Duration, render: std::time::Duration) {
    use std::cell::Cell;
    thread_local!(static ACC: Cell<(u32, f64, f64)> = const { Cell::new((0, 0.0, 0.0)) });
    ACC.with(|c| {
        let (n, a, r) = c.get();
        let (n, a, r) = (n + 1, a + acquire.as_secs_f64(), r + render.as_secs_f64());
        if n < 240 {
            c.set((n, a, r));
            return;
        }
        crate::logcat::info(&format!("gpu timing: acquire {:.2}ms render+present {:.2}ms (avg of {n} draws)", a * 1e3 / n as f64, r * 1e3 / n as f64));
        c.set((0, 0.0, 0.0));
    });
}
