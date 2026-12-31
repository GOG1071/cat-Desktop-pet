//! wgpu + vello plumbing shared by the modes: device (from vello's RenderContext), an offscreen target and a read-back.

use vello::util::RenderContext;
use vello::wgpu;
use vello::{AaConfig, AaSupport, RenderParams, Renderer, RendererOptions, Scene};

pub struct Gpu {
    pub ctx: RenderContext,
    pub dev_id: usize,
    pub renderer: Renderer,
    pub aa: AaConfig,
}

pub fn aa_from(s: &str) -> AaConfig {
    match s {
        "area" => AaConfig::Area,
        "msaa8" => AaConfig::Msaa8,
        "msaa16" => AaConfig::Msaa16,
        o => panic!("aa: area|msaa8|msaa16, not {o}"),
    }
}

pub fn aa_support(aa: AaConfig) -> AaSupport {
    match aa {
        AaConfig::Area => AaSupport::area_only(),
        AaConfig::Msaa8 => AaSupport { area: false, msaa8: true, msaa16: false },
        AaConfig::Msaa16 => AaSupport { area: false, msaa8: false, msaa16: true },
    }
}

impl Gpu {
    /// A device on the default adapter. `compatible` is a surface the adapter must present to (layer mode).
    pub fn new(mut ctx: RenderContext, dev_id: Option<usize>, aa: AaConfig) -> Gpu {
        let dev_id = dev_id.unwrap_or_else(|| pollster::block_on(ctx.device(None)).expect("no wgpu device"));
        let h = &ctx.devices[dev_id];
        let info = h.adapter().get_info();
        eprintln!("adapter: {} ({:?}), driver {} {}", info.name, info.backend, info.driver, info.driver_info);
        let renderer = Renderer::new(
            &h.device,
            RendererOptions { antialiasing_support: aa_support(aa), use_cpu: false, num_init_threads: None, pipeline_cache: None },
        )
        .expect("vello renderer");
        Gpu { ctx, dev_id, renderer, aa }
    }
    pub fn device(&self) -> &wgpu::Device {
        &self.ctx.devices[self.dev_id].device
    }
    pub fn queue(&self) -> &wgpu::Queue {
        &self.ctx.devices[self.dev_id].queue
    }
    /// The Rgba8Unorm storage texture vello draws into.
    pub fn target(&self, w: u32, h: u32) -> (wgpu::Texture, wgpu::TextureView) {
        let t = self.device().create_texture(&wgpu::TextureDescriptor {
            label: Some("vello target"),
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
    /// Transparent background: the result is premultiplied alpha.
    pub fn render(&mut self, scene: &Scene, view: &wgpu::TextureView, w: u32, h: u32) {
        let params = RenderParams { base_color: vello::peniko::Color::TRANSPARENT, width: w, height: h, antialiasing_method: self.aa };
        let (device, queue) = (&self.ctx.devices[self.dev_id].device, &self.ctx.devices[self.dev_id].queue);
        self.renderer.render_to_texture(device, queue, scene, view, &params).expect("render_to_texture");
    }
    /// Texture to tightly packed RGBA8 bytes.
    pub fn read(&self, tex: &wgpu::Texture, w: u32, h: u32) -> Vec<u8> {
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
        slice.map_async(wgpu::MapMode::Read, |r| r.expect("map"));
        self.device().poll(wgpu::PollType::wait_indefinitely()).expect("poll");
        let data = slice.get_mapped_range().expect("mapped range");
        let mut out = Vec::with_capacity((w * h * 4) as usize);
        for y in 0..h as usize {
            out.extend_from_slice(&data[y * row as usize..y * row as usize + (w * 4) as usize]);
        }
        out
    }
}
