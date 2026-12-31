//! `layer [--secs 15] [--w 640] [--h 400] [--x 200] [--y 200] [--input-full] [--present fifo|mailbox]`: a SMALL wlr-layer-shell
//! overlay (Layer::Overlay, no keyboard, empty input region unless --input-full), wgpu/Vulkan surface with PreMultiplied
//! alpha, vello scene = a half-transparent red rounded rect, a 0.25-alpha white disc and one cat. Prints the surface
//! capabilities, the pointer events the surface receives (the click-through proof) and per-frame times.

use crate::{flag, has};
use gpu_vello_spike::{demo, gpu::{aa_from, Gpu}, render};
use raw_window_handle::{RawDisplayHandle, RawWindowHandle, WaylandDisplayHandle, WaylandWindowHandle};
use smithay_client_toolkit::{
    compositor::{CompositorHandler, CompositorState, Region},
    delegate_registry,
    output::{OutputHandler, OutputState},
    reexports::client::{
        globals::registry_queue_init,
        protocol::{wl_output, wl_pointer, wl_seat, wl_surface},
        Connection, Proxy, QueueHandle,
    },
    registry::{ProvidesRegistryState, RegistryState},
    registry_handlers,
    seat::{
        pointer::{PointerEvent, PointerEventKind, PointerHandler},
        Capability, SeatHandler, SeatState,
    },
    shm::{slot::SlotPool, Shm, ShmHandler},
    shell::{
        wlr_layer::{Anchor, KeyboardInteractivity, Layer, LayerShell, LayerShellHandler, LayerSurface, LayerSurfaceConfigure},
        WaylandSurface,
    },
};
use std::ptr::NonNull;
use std::time::{Duration, Instant};
use vello::kurbo::{Affine, Circle, RoundedRect};
use vello::peniko::{Color, Fill};
use vello::util::RenderContext;
use vello::wgpu;
use vello::Scene;

struct App {
    registry_state: RegistryState,
    output_state: OutputState,
    seat_state: SeatState,
    shm: Shm,
    pointer: Option<wl_pointer::WlPointer>,
    configured: Option<(u32, u32)>,
    closed: bool,
    pointer_events: usize,
}

impl CompositorHandler for App {
    fn scale_factor_changed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: i32) {}
    fn transform_changed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: wl_output::Transform) {}
    fn frame(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: u32) {}
    fn surface_enter(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: &wl_output::WlOutput) {}
    fn surface_leave(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: &wl_output::WlOutput) {}
}
impl OutputHandler for App {
    fn output_state(&mut self) -> &mut OutputState {
        &mut self.output_state
    }
    fn new_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
    fn update_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
    fn output_destroyed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
}
impl LayerShellHandler for App {
    fn closed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &LayerSurface) {
        self.closed = true;
    }
    fn configure(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &LayerSurface, c: LayerSurfaceConfigure, _: u32) {
        self.configured = Some((c.new_size.0, c.new_size.1));
    }
}
impl SeatHandler for App {
    fn seat_state(&mut self) -> &mut SeatState {
        &mut self.seat_state
    }
    fn new_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat) {}
    fn new_capability(&mut self, _: &Connection, qh: &QueueHandle<Self>, seat: wl_seat::WlSeat, cap: Capability) {
        if cap == Capability::Pointer && self.pointer.is_none() {
            self.pointer = self.seat_state.get_pointer(qh, &seat).ok();
            eprintln!("seat: pointer capability, pointer object {}", self.pointer.is_some());
        }
    }
    fn remove_capability(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat, _: Capability) {}
    fn remove_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat) {}
}
impl PointerHandler for App {
    fn pointer_frame(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_pointer::WlPointer, events: &[PointerEvent]) {
        for e in events {
            eprintln!("pointer event {:?}", e.kind);
            if matches!(e.kind, PointerEventKind::Enter { .. } | PointerEventKind::Motion { .. }) {
                self.pointer_events += 1;
            }
        }
    }
}
impl ShmHandler for App {
    fn shm_state(&mut self) -> &mut Shm {
        &mut self.shm
    }
}
impl ProvidesRegistryState for App {
    fn registry(&mut self) -> &mut RegistryState {
        &mut self.registry_state
    }
    registry_handlers![OutputState];
}
delegate_registry!(App);
smithay_client_toolkit::delegate_dispatch2!(App);

const BLIT: &str = r#"
@group(0) @binding(0) var src: texture_2d<f32>;
struct V { @builtin(position) p: vec4<f32>, @location(0) uv: vec2<f32> };
@vertex fn vs(@builtin(vertex_index) i: u32) -> V {
    var o: V;
    let x = f32((i << 1u) & 2u); let y = f32(i & 2u);
    o.p = vec4<f32>(x * 2.0 - 1.0, 1.0 - y * 2.0, 0.0, 1.0);
    o.uv = vec2<f32>(x, y);
    return o;
}
// vello writes straight alpha; the Wayland surface (PreMultiplied) wants premultiplied.
@fragment fn fs(v: V) -> @location(0) vec4<f32> {
    let c = textureLoad(src, vec2<i32>(v.p.xy), 0);
    return vec4<f32>(c.rgb * c.a, c.a);
}
"#;

fn test_scene(scene: &mut Scene, w: f64, h: f64, t: f64, poses: &[cat_engine::Pose], opaque: bool) {
    scene.reset();
    if opaque {
        scene.fill(Fill::NonZero, Affine::IDENTITY, Color::from_rgba8(255, 0, 255, 255), None, &RoundedRect::new(0.0, 0.0, w, h, 0.0));
    }
    scene.fill(Fill::NonZero, Affine::IDENTITY, Color::from_rgba8(220, 40, 40, 128), None, &RoundedRect::new(20.0, 20.0, w - 20.0, 120.0, 24.0));
    scene.fill(Fill::NonZero, Affine::IDENTITY, Color::from_rgba8(255, 255, 255, 64), None, &Circle::new((w - 110.0, h - 110.0), 80.0));
    let mut it = demo::cats(poses, 1, w, h, 1.6, t);
    if let cat_engine::Item::Cat(_, o) = &mut it[0] {
        o.x = w / 2.0;
        o.y = h - 70.0;
    }
    render::draw_item(scene, &it[0], (0.0, 0.0), 1.0);
}

pub fn run(args: &[String]) {
    let secs: f64 = flag(args, "--secs", 15.0);
    let (w, h): (u32, u32) = (flag(args, "--w", 640), flag(args, "--h", 400));
    let (mx, my): (i32, i32) = (flag(args, "--x", 200), flag(args, "--y", 200));
    let present = match flag(args, "--present", "fifo".to_string()).as_str() {
        "mailbox" => wgpu::PresentMode::Mailbox,
        _ => wgpu::PresentMode::Fifo,
    };
    let conn = Connection::connect_to_env().expect("wayland");
    let (globals, mut queue) = registry_queue_init(&conn).expect("registry");
    let qh = queue.handle();
    let compositor = CompositorState::bind(&globals, &qh).expect("wl_compositor");
    let layer_shell = LayerShell::bind(&globals, &qh).expect("zwlr_layer_shell_v1");
    let mut app = App {
        registry_state: RegistryState::new(&globals),
        output_state: OutputState::new(&globals, &qh),
        seat_state: SeatState::new(&globals, &qh),
        shm: Shm::bind(&globals, &qh).expect("wl_shm"),
        pointer: None,
        configured: None,
        closed: false,
        pointer_events: 0,
    };
    let wl = compositor.create_surface(&qh);
    let layer = layer_shell.create_layer_surface(&qh, wl, Layer::Overlay, Some("cat-gpu-spike"), None);
    layer.set_anchor(Anchor::TOP | Anchor::LEFT);
    layer.set_margin(my, 0, 0, mx);
    layer.set_size(w, h);
    layer.set_exclusive_zone(-1);
    layer.set_keyboard_interactivity(KeyboardInteractivity::None);
    let region = Region::new(&compositor).expect("region");
    if has(args, "--input-full") {
        region.add(0, 0, w as i32, h as i32);
    }
    layer.set_input_region(Some(region.wl_region()));
    layer.commit();

    if has(args, "--shm") {
        // CONTROL: the same surface painted with wl_shm (premultiplied ARGB, half-transparent red), no GPU: tells a capture
        // or compositor problem apart from a Vulkan presentation problem.
        while app.configured.is_none() {
            queue.blocking_dispatch(&mut app).expect("dispatch");
        }
        let mut pool = SlotPool::new((w * h * 4) as usize, &app.shm).expect("pool");
        let (buf, canvas) = pool.create_buffer(w as i32, h as i32, (w * 4) as i32, smithay_client_toolkit::reexports::client::protocol::wl_shm::Format::Argb8888).expect("buffer");
        for px in canvas.chunks_exact_mut(4) {
            px.copy_from_slice(if has(args, "--opaque") { &[0xFF, 0x00, 0xFF, 0xFF] } else { &[0x00, 0x00, 0x80, 0x80] }); // B G R A premultiplied
        }
        buf.attach_to(layer.wl_surface()).expect("attach");
        layer.wl_surface().damage_buffer(0, 0, w as i32, h as i32);
        layer.commit();
        let t = Instant::now();
        while t.elapsed().as_secs_f64() < secs {
            queue.blocking_dispatch(&mut app).ok();
            if t.elapsed().as_secs_f64() > secs { break; }
        }
        return;
    }
    // wgpu surface on the layer's wl_surface
    let rd = RawDisplayHandle::Wayland(WaylandDisplayHandle::new(NonNull::new(conn.backend().display_ptr() as *mut _).unwrap()));
    let rw = RawWindowHandle::Wayland(WaylandWindowHandle::new(NonNull::new(layer.wl_surface().id().as_ptr() as *mut _).unwrap()));
    let mut ctx = RenderContext::new();
    let surface = unsafe { ctx.instance.create_surface_unsafe(wgpu::SurfaceTargetUnsafe::RawHandle { raw_display_handle: Some(rd), raw_window_handle: rw }) }.expect("create_surface");
    let mut rs = pollster::block_on(ctx.create_render_surface(surface, w, h, present)).expect("render surface");
    let dev_id = rs.dev_id;
    let caps = rs.surface.get_capabilities(ctx.devices[dev_id].adapter());
    eprintln!("surface caps: formats {:?}, alpha {:?}, present {:?}", caps.formats, caps.alpha_modes, caps.present_modes);
    if !caps.alpha_modes.contains(&wgpu::CompositeAlphaMode::PreMultiplied) {
        eprintln!("RESULT: PreMultiplied alpha NOT offered by this driver/WSI: stop");
        std::process::exit(3);
    }
    rs.config.alpha_mode = wgpu::CompositeAlphaMode::PreMultiplied;
    ctx.configure_surface(&rs);
    let fmt = rs.format;
    eprintln!("configured: format {fmt:?}, alpha PreMultiplied, present {present:?}");
    let mut gpu = Gpu::new(ctx, Some(dev_id), aa_from("area"));
    let (_tex, view) = gpu.target(w, h);
    let module = gpu.device().create_shader_module(wgpu::ShaderModuleDescriptor { label: None, source: wgpu::ShaderSource::Wgsl(BLIT.into()) });
    let bgl = gpu.device().create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: None,
        entries: &[wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: false }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false },
            count: None,
        }],
    });
    let bg = gpu.device().create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout: &bgl, entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&view) }] });
    let pl = gpu.device().create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: None, bind_group_layouts: &[Some(&bgl)], immediate_size: 0 });
    let pipe = gpu.device().create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: None,
        layout: Some(&pl),
        vertex: wgpu::VertexState { module: &module, entry_point: Some("vs"), compilation_options: Default::default(), buffers: &[] },
        fragment: Some(wgpu::FragmentState { module: &module, entry_point: Some("fs"), compilation_options: Default::default(), targets: &[Some(fmt.into())] }),
        primitive: Default::default(),
        depth_stencil: None,
        multisample: Default::default(),
        multiview_mask: None,
        cache: None,
    });

    while app.configured.is_none() && !app.closed {
        queue.blocking_dispatch(&mut app).expect("dispatch");
    }
    eprintln!("configured size {:?}, running {secs}s", app.configured);
    let m = demo::manifest();
    let poses = demo::poses(&m);
    let mut scene = Scene::new();
    let start = Instant::now();
    let mut frames = 0u32;
    let mut cpu0 = 0u64;
    let mut ms = Vec::new();
    while start.elapsed().as_secs_f64() < secs && !app.closed {
        let _ = queue.flush();
        if let Some(g) = queue.prepare_read() {
            let _ = g.read();
        }
        queue.dispatch_pending(&mut app).expect("dispatch");
        let f0 = Instant::now();
        test_scene(&mut scene, w as f64, h as f64, start.elapsed().as_secs_f64(), &poses, has(args, "--opaque"));
        gpu.render(&scene, &view, w, h);
        let st = match rs.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(t) | wgpu::CurrentSurfaceTexture::Suboptimal(t) => t,
            o => {
                eprintln!("surface texture: {}", match o { wgpu::CurrentSurfaceTexture::Timeout => "timeout", wgpu::CurrentSurfaceTexture::Occluded => "occluded", _ => "other" });
                std::thread::sleep(Duration::from_millis(16));
                continue;
            }
        };
        let tv = st.texture.create_view(&wgpu::TextureViewDescriptor::default());
        let mut enc = gpu.device().create_command_encoder(&Default::default());
        {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: None,
                color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: &tv, depth_slice: None, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Store }, })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&pipe);
            pass.set_bind_group(0, &bg, &[]);
            pass.draw(0..3, 0..1);
        }
        gpu.queue().submit([enc.finish()]);
        gpu.queue().present(st);
        let _ = gpu.device().poll(wgpu::PollType::Poll);
        ms.push(f0.elapsed().as_secs_f64() * 1e3);
        frames += 1;
        if frames == 30 {
            println!("FIRST-FRAMES-PRESENTED at {:.2}s", start.elapsed().as_secs_f64());
            cpu0 = 1;
        }
    }
    let _ = cpu0;
    ms.sort_by(|a, b| a.partial_cmp(b).unwrap());
    println!("layer: {frames} frames in {:.1}s ({:.1} fps), frame p50 {:.2} ms p95 {:.2} ms; pointer events received by the surface: {} (input region {})",
        start.elapsed().as_secs_f64(), frames as f64 / start.elapsed().as_secs_f64(), ms[ms.len() / 2], ms[(ms.len() as f64 * 0.95) as usize], app.pointer_events, if has(args, "--input-full") { "FULL" } else { "EMPTY" });
    drop(rs);
    drop(layer);
}
