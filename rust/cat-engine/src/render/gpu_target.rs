//! A headless vello device (cargo feature `gpu`): renders a `Scene` into an RGBA texture and reads it back. The goldens and
//! the bench use it; the overlay builds its own device because it needs one that can present to its layer surface.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use vello::util::RenderContext;
use vello::wgpu;
use vello::{AaConfig, AaSupport, RenderParams, Renderer, RendererOptions, Scene};

pub struct GpuTarget {
    ctx: RenderContext,
    dev_id: usize,
    renderer: Renderer,
    /// `name (backend)` of the adapter, for logs.
    pub adapter: String,
    in_flight: Arc<AtomicUsize>,
}

impl GpuTarget {
    /// `Err` with the reason when there is no Vulkan adapter or vello cannot build its pipelines (the caller falls back to
    /// the CPU renderer and says why).
    pub fn new() -> Result<GpuTarget, String> {
        let mut ctx = RenderContext::new();
        let dev_id = pollster::block_on(ctx.device(None)).ok_or("no wgpu adapter/device (is a Vulkan driver installed?)")?;
        let h = &ctx.devices[dev_id];
        let info = h.adapter().get_info();
        let adapter = format!("{} ({:?}, driver {} {})", info.name, info.backend, info.driver, info.driver_info);
        let renderer = Renderer::new(
            &h.device,
            RendererOptions { antialiasing_support: AaSupport::area_only(), use_cpu: false, num_init_threads: None, pipeline_cache: None },
        )
        .map_err(|e| format!("vello renderer: {e}"))?;
        Ok(GpuTarget { ctx, dev_id, renderer, adapter, in_flight: Arc::new(AtomicUsize::new(0)) })
    }

    fn device(&self) -> &wgpu::Device {
        &self.ctx.devices[self.dev_id].device
    }
    fn queue(&self) -> &wgpu::Queue {
        &self.ctx.devices[self.dev_id].queue
    }

    /// The Rgba8Unorm storage texture vello draws into, usable as a render target and copy source.
    pub fn texture(&self, w: u32, h: u32) -> (wgpu::Texture, wgpu::TextureView) {
        let t = self.device().create_texture(&wgpu::TextureDescriptor {
            label: Some("cat target"),
            size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_SRC,
            format: wgpu::TextureFormat::Rgba8Unorm,
            view_formats: &[],
        });
        let v = t.create_view(&wgpu::TextureViewDescriptor::default());
        (t, v)
    }

    /// Transparent background; vello writes straight (non-premultiplied) alpha.
    pub fn render(&mut self, scene: &Scene, view: &wgpu::TextureView, w: u32, h: u32) -> Result<(), String> {
        let params = RenderParams { base_color: vello::peniko::Color::TRANSPARENT, width: w, height: h, antialiasing_method: AaConfig::Area };
        let (device, queue) = (&self.ctx.devices[self.dev_id].device, &self.ctx.devices[self.dev_id].queue);
        self.renderer.render_to_texture(device, queue, scene, view, &params).map_err(|e| format!("render_to_texture: {e}"))
    }

    /// Call after each `render`: lets at most `max` frames be queued on the GPU, like a swap chain would (the bench has none).
    pub fn throttle(&self, max: usize) {
        self.in_flight.fetch_add(1, Ordering::SeqCst);
        let c = self.in_flight.clone();
        self.queue().on_submitted_work_done(move || {
            c.fetch_sub(1, Ordering::SeqCst);
        });
        let _ = self.device().poll(wgpu::PollType::Poll);
        while self.in_flight.load(Ordering::SeqCst) > max {
            let _ = self.device().poll(wgpu::PollType::wait_indefinitely());
        }
    }

    /// Blocks until the GPU is done with everything submitted so far.
    pub fn wait(&self) {
        let _ = self.device().poll(wgpu::PollType::wait_indefinitely());
    }

    /// Texture to tightly packed straight-alpha RGBA8 bytes.
    pub fn read(&self, tex: &wgpu::Texture, w: u32, h: u32) -> Result<Vec<u8>, String> {
        let row = (w * 4).div_ceil(256) * 256;
        let buf = self.device().create_buffer(&wgpu::BufferDescriptor {
            label: Some("readback"),
            size: (row * h) as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut enc = self.device().create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        enc.copy_texture_to_buffer(
            tex.as_image_copy(),
            wgpu::TexelCopyBufferInfo { buffer: &buf, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: Some(h) } },
            wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        );
        self.queue().submit([enc.finish()]);
        let slice = buf.slice(..);
        slice.map_async(wgpu::MapMode::Read, |_| {});
        self.device().poll(wgpu::PollType::wait_indefinitely()).map_err(|e| format!("poll: {e}"))?;
        let data = slice.get_mapped_range().map_err(|e| format!("mapped range: {e}"))?;
        let mut out = Vec::with_capacity((w * h * 4) as usize);
        for y in 0..h as usize {
            out.extend_from_slice(&data[y * row as usize..y * row as usize + (w * 4) as usize]);
        }
        Ok(out)
    }

    /// One call: render `scene` into a fresh `w` x `h` texture and return its straight-alpha RGBA8 bytes.
    pub fn render_rgba(&mut self, scene: &Scene, w: u32, h: u32) -> Result<Vec<u8>, String> {
        let (tex, view) = self.texture(w, h);
        self.render(scene, &view, w, h)?;
        self.read(&tex, w, h)
    }
}
