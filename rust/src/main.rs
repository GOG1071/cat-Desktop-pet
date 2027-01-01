#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

mod assets;
mod config;
mod input_hook;
#[cfg(target_os = "linux")]
mod hypr_bind;
#[cfg(target_os = "linux")]
mod kwin_cursor;
mod overlay;
mod platform;
mod story_wire;
mod updater;

use config::{COATS, MODES, Settings};
use input_hook::HookEvent;
use overlay::Overlay;
use platform::RectPx;
use serde_json::{json, Value};
use std::fs::OpenOptions;
use std::io::Write;
use std::path::PathBuf;
use std::time::Instant;
use story_wire::{DigitGate, StoryWire, EXTRA_ADD, EXTRA_CLEAR};

use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy};
use tao::window::{Window, WindowBuilder, WindowId};

#[cfg(target_os = "windows")]
use tao::platform::windows::WindowBuilderExtWindows;
#[cfg(target_os = "linux")]
use tao::platform::unix::WindowBuilderExtUnix;

use tray_icon::menu::{Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use wry::http::{Response, StatusCode};
use wry::{WebContext, WebView, WebViewBuilder};

#[derive(Debug, Clone)]
enum UserEvent {
    Hook(HookEvent),
    PetIpc(String),
    PanelIpc(String),
    /// Updater progress as JSON `{stage,msg,version}`, sent from its worker thread.
    Updater(String),
    TrayClick,
    MenuAction(MenuId),
    /// Once a second: steps the Story model while Story mode runs.
    StoryTick,
}

fn log_line(log_path: &PathBuf, msg: &str) {
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(log_path) {
        let _ = writeln!(f, "{}", msg);
    }
}

fn load_tray_icon(coat: &str) -> Icon {
    let bytes = assets::get_tray_icon_png(coat);
    if let Some((rgba, w, h)) = assets::decode_png_rgba(bytes) {
        if let Ok(ic) = Icon::from_rgba(rgba, w, h) {
            return ic;
        }
    }
    Icon::from_rgba([234u8, 183, 60, 255].repeat(16 * 16), 16, 16).unwrap()
}

struct MenuIds {
    open_panel: MenuId,
    toss_yarn: MenuId,
    next_coat: MenuId,
    next_mode: MenuId,
    toggle_vis: MenuId,
    spawn_extra: MenuId,
    remove_extras: MenuId,
    quit: MenuId,
}

fn build_tray_menu(settings: &Settings, story_on: bool) -> (Menu, MenuIds) {
    let items = story_wire::tray_items(settings, story_on);
    let status_text = if !settings.visible {
        "○  Cat is hidden"
    } else if settings.mode == "roam" {
        "●  Cat is roaming"
    } else if settings.mode == "sleep" {
        "●  Cat is sleeping Zzz"
    } else {
        "●  Cat is awake"
    };
    let mod_key = if settings.hotkey_modifier == "ctrl_alt" {
        "Ctrl+Alt+9"
    } else {
        "Ctrl+9"
    };
    let vis_label = if settings.visible {
        format!("Hide cat ({})", mod_key)
    } else {
        format!("Show cat ({})", mod_key)
    };

    let m_status = MenuItem::new(status_text, false, None);
    let m_panel = MenuItem::new("Open quick panel (1–9)", true, None);
    let m_yarn = MenuItem::new("Toss a new yarn ball", true, None);
    let m_coat = MenuItem::new("Change coat", items.change_coat, None);
    let m_mode = MenuItem::new("Change mode (Follow / Roam / Sleep)", true, None);
    let m_vis = MenuItem::new(&vis_label, true, None);
    let m_extra = MenuItem::new("Add another cat (+1 Pet)", items.add_cat, None);
    let m_remove = MenuItem::new("Remove extra cats", items.remove_cats, None);
    let m_quit = MenuItem::new("Quit Cat Cursor Pet", true, None);

    let ids = MenuIds {
        open_panel: m_panel.id().clone(),
        toss_yarn: m_yarn.id().clone(),
        next_coat: m_coat.id().clone(),
        next_mode: m_mode.id().clone(),
        toggle_vis: m_vis.id().clone(),
        spawn_extra: m_extra.id().clone(),
        remove_extras: m_remove.id().clone(),
        quit: m_quit.id().clone(),
    };

    let menu = Menu::new();
    let _ = menu.append(&m_status);
    let _ = menu.append(&PredefinedMenuItem::separator());
    let _ = menu.append(&m_panel);
    let _ = menu.append(&m_yarn);
    let _ = menu.append(&m_coat);
    let _ = menu.append(&m_mode);
    let _ = menu.append(&PredefinedMenuItem::separator());
    let _ = menu.append(&m_vis);
    let _ = menu.append(&m_extra);
    let _ = menu.append(&m_remove);
    let _ = menu.append(&PredefinedMenuItem::separator());
    let _ = menu.append(&m_quit);

    (menu, ids)
}

fn urlencoding_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Some(v) = std::str::from_utf8(&b[i + 1..i + 3]).ok().and_then(|h| u8::from_str_radix(h, 16).ok()) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn create_protocol_handler(
) -> impl Fn(wry::WebViewId<'_>, wry::http::Request<Vec<u8>>) -> Response<std::borrow::Cow<'static, [u8]>>
{
    |_id, req| {
        let path = req.uri().path();
        // VRM pet models live next to the exe: <data dir>/vrm/*.vrm (user-provided, never embedded).
        if let Some(name) = path.strip_prefix("/vrm/") {
            let decoded = urlencoding_decode(name);
            let ok = decoded.to_lowercase().ends_with(".vrm") && !decoded.contains('/') && !decoded.contains('\\') && !decoded.contains("..");
            if ok {
                let file = config::resolve_data_dir().join("vrm").join(&decoded);
                if let Ok(bytes) = std::fs::read(&file) {
                    return Response::builder()
                        .status(StatusCode::OK)
                        .header("Content-Type", "application/octet-stream")
                        .header("Access-Control-Allow-Origin", "*")
                        .body(std::borrow::Cow::Owned(bytes))
                        .unwrap();
                }
            }
            return Response::builder()
                .status(StatusCode::NOT_FOUND)
                .body(std::borrow::Cow::Borrowed(&b"VRM not found"[..]))
                .unwrap();
        }
        if let Some(asset) = assets::get_web_asset(path) {
            Response::builder()
                .status(StatusCode::OK)
                .header("Content-Type", asset.mime)
                .header("Access-Control-Allow-Origin", "*")
                .body(asset.data)
                .unwrap()
        } else {
            Response::builder()
                .status(StatusCode::NOT_FOUND)
                .body(std::borrow::Cow::Borrowed(&b"Not Found"[..]))
                .unwrap()
        }
    }
}

#[cfg(target_os = "linux")]
fn hypr_bind_available() -> bool { hypr_bind::is_hyprland() }
#[cfg(not(target_os = "linux"))]
fn hypr_bind_available() -> bool { false }

fn push_panel_state(wv: &WebView, settings: &Settings, wire: &StoryWire) {
    let mut st = json!({
        "settings": settings,
        "monitors": platform::monitor_list_json(),
        "autoStart": config::get_autostart_enabled(),
        "vrmModels": config::list_vrm_models(),
        "hyprland": cfg!(target_os = "linux") && hypr_bind_available(),
        "version": updater::VERSION,
    });
    wire.add_panel_state(&mut st);
    if let Ok(s) = serde_json::to_string(&st) {
        let _ = wv.evaluate_script(&format!("window.__panelState&&window.__panelState({})", s));
    }
}

/// wry needs the GTK container on Linux (`build` only supports X11 there); a plain window elsewhere.
fn build_webview<'a>(builder: WebViewBuilder<'a>, win: &'a Window) -> wry::Result<WebView> {
    #[cfg(target_os = "linux")]
    {
        use tao::platform::unix::WindowExtUnix;
        use wry::WebViewBuilderExtUnix;
        return builder.build_gtk(win.default_vbox().expect("tao window has no GTK vbox"));
    }
    #[cfg(not(target_os = "linux"))]
    builder.build(win)
}

/// The tao window + wry web view overlay (Windows, macOS, Linux/X11, and the Linux fallback).
fn build_native_overlay(
    event_loop: &tao::event_loop::EventLoopWindowTarget<UserEvent>,
    web_ctx_pet: &mut WebContext,
    proxy: &EventLoopProxy<UserEvent>,
    current_bounds: RectPx,
    log_path: &PathBuf,
) -> Overlay {
    // 1. Transparent click-through overlay window
    let mut ov_builder = WindowBuilder::new()
        .with_title("Cat Cursor Pet")
        .with_transparent(true)
        .with_decorations(false)
        .with_always_on_top(true)
        .with_resizable(false)
        .with_visible(false);
    // macOS: tao defaults to 800x600 px (400x300 pt) and its async resize never took effect, so start at the target.
    #[cfg(target_os = "macos")]
    {
        ov_builder = ov_builder
            .with_inner_size(tao::dpi::LogicalSize::new(current_bounds.w as f64, current_bounds.h as f64))
            .with_position(tao::dpi::LogicalPosition::new(current_bounds.x as f64, current_bounds.y as f64));
    }
    #[cfg(any(target_os = "windows", target_os = "linux"))]
    {
        ov_builder = ov_builder.with_skip_taskbar(true);
    }
    let overlay_win = ov_builder
        .build(event_loop)
        .expect("Failed to create overlay window");

    platform::set_window_rect(&overlay_win, current_bounds);
    // Linux: apply_overlay_styles sets the input region itself (tao's async request would override it).
    #[cfg(not(target_os = "linux"))]
    let _ = overlay_win.set_ignore_cursor_events(true);
    platform::apply_overlay_styles(&overlay_win);
    log_line(log_path, "Building overlay WebView...");
    let proxy_pet = proxy.clone();
    let overlay_url = format!("{}/index.html", platform::BASE_URL);
    let overlay_b = WebViewBuilder::with_web_context(web_ctx_pet)
        .with_transparent(true)
        .with_background_color((0, 0, 0, 0))
        .with_custom_protocol("pet".into(), create_protocol_handler())
        .with_ipc_handler(move |req| {
            let _ = proxy_pet.send_event(UserEvent::PetIpc(req.body().clone()));
        })
        .with_url(&overlay_url);
    let overlay_wv = build_webview(overlay_b, &overlay_win).expect("Failed to create overlay WebView");
    Overlay::Native { win: overlay_win, wv: overlay_wv }
}

/// The overlay for `settings.renderer`, and the backend that really draws it. Wayland layer-shell:
/// a helper process, native then WebKit then GTK3 (`floor` is the best tier left after a failure this
/// session); X11 and GNOME use the GTK3 overlay. A helper that cannot start falls to the next tier, logged
/// and put in `notice` for the toast. `generation` marks the helper's exit message, so the exit of a
/// replaced helper can be told from the current one's.
#[cfg(target_os = "linux")]
fn build_linux_overlay(
    event_loop: &tao::event_loop::EventLoopWindowTarget<UserEvent>,
    web_ctx_pet: &mut WebContext,
    proxy: &EventLoopProxy<UserEvent>,
    bounds: RectPx,
    data_dir: &PathBuf,
    settings: &Settings,
    floor: overlay::helper::Backend,
    notice: &mut Option<String>,
    generation: u64,
    log_path: &PathBuf,
) -> (Overlay, overlay::helper::Backend) {
    use overlay::helper::Backend;
    let mut tier = Backend::wanted(&settings.renderer, &settings.pet_kind).max(floor);
    while platform::uses_layer_shell() {
        let Some(binary) = tier.binary() else { break };
        let p = proxy.clone();
        let started = overlay::helper::Helper::spawn(binary, data_dir, &settings.renderer, move |line| {
            let msg = line.unwrap_or_else(|| json!({ "t": "overlayExit", "gen": generation }).to_string());
            let _ = p.send_event(UserEvent::PetIpc(msg));
        });
        match started {
            Ok(h) => {
                h.set_rect(bounds);
                log_line(log_path, &format!("Overlay: {} helper ({}) started.", tier.label(), binary));
                return (Overlay::Helper(h), tier);
            }
            Err(e) => {
                let next = tier.next().unwrap_or(Backend::Gtk3);
                log_line(log_path, &format!("Overlay: {} helper ({}) failed to start ({}); falling back to {}", tier.label(), binary, e, next.label()));
                *notice = Some(format!("The {} renderer could not start; using {}", tier.label(), next.label()));
                tier = next;
            }
        }
    }
    (build_native_overlay(event_loop, web_ctx_pet, proxy, bounds, log_path), Backend::Gtk3)
}

fn main() {
    let args: Vec<String> = std::env::args().collect();

    // Linux: `CatCursorPet --action N` drives the running cat (bind it to keys in your compositor).
    #[cfg(target_os = "linux")]
    if let Some(i) = args.iter().position(|a| a == "--action") {
        let digit = args.get(i + 1).and_then(|d| d.parse::<u8>().ok()).filter(|d| *d <= 9);
        let Some(digit) = digit else {
            eprintln!("usage: CatCursorPet --action <0-9>   (0 = quit, 1-9 = Ctrl+1..9 actions)");
            std::process::exit(2);
        };
        if !input_hook::send_action(digit) {
            eprintln!("CatCursorPet is not running");
            std::process::exit(1);
        }
        return;
    }
    let allow_multi = args.iter().any(|a| a == "--multi");
    let show_panel_on_start = args.iter().any(|a| a == "--show-panel");
    // Test aid: N seconds of story time per second, a fresh onboarding at pity 9, and no saves at all (as --multi).
    let story_speed: Option<f64> = args.iter().position(|a| a == "--story-speed")
        .and_then(|i| args.get(i + 1))
        .and_then(|n| n.parse::<f64>().ok())
        .filter(|n| n.is_finite() && *n > 0.0);
    let no_save = allow_multi || story_speed.is_some();

    if !platform::acquire_single_instance(allow_multi) {
        // Already running: `--show-panel` (the launcher entry, or a compositor key) opens its panel.
        #[cfg(target_os = "linux")]
        if show_panel_on_start && !input_hook::send_toggle_panel() {
            eprintln!("CatCursorPet is running but did not answer");
            std::process::exit(1);
        }
        return;
    }

    platform::init_app_env();
    #[cfg(target_os = "windows")]
    updater::cleanup_old();

    let data_dir = config::resolve_data_dir();
    let log_path = data_dir.join("runtime_rust.log");
    let _ = std::fs::write(&log_path, "");

    let mut settings = config::load_settings(&data_dir);
    if allow_multi {
        settings.coat = if settings.coat == "kitsune" {
            "mochi".to_string()
        } else {
            "kitsune".to_string()
        };
        settings.mode = "roam".to_string();
    }

    #[cfg(target_os = "linux")]
    platform::set_follow_cursor_display(settings.mode == "follow");
    let mut current_bounds = platform::compute_target_bounds(settings.monitor_index);
    // "All monitors": start on the monitor the cat was on last time, if it is still connected.
    #[cfg(target_os = "linux")]
    if settings.monitor_index == 0 {
        if let [x, y, w, h] = settings.last_monitor[..] {
            if let Some(m) = platform::get_monitors_sorted().iter().find(|m| m.bounds.x == x && m.bounds.y == y && m.bounds.w == w && m.bounds.h == h) {
                current_bounds = m.bounds;
            }
        }
    }
    log_line(
        &log_path,
        &format!(
            "CatCursorPet Rust starting... monitorIndex={} bounds={:?}",
            settings.monitor_index, current_bounds
        ),
    );

    let event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
    let proxy: EventLoopProxy<UserEvent> = event_loop.create_proxy();

    {
        let p = proxy.clone();
        TrayIconEvent::set_event_handler(Some(move |ev: TrayIconEvent| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = ev
            {
                let _ = p.send_event(UserEvent::TrayClick);
            }
        }));
    }
    {
        let p = proxy.clone();
        MenuEvent::set_event_handler(Some(move |ev: MenuEvent| {
            let _ = p.send_event(UserEvent::MenuAction(ev.id));
        }));
    }

    {
        let p = proxy.clone();
        std::thread::spawn(move || loop {
            std::thread::sleep(std::time::Duration::from_secs(1));
            if p.send_event(UserEvent::StoryTick).is_err() {
                break;
            }
        });
    }

    let wv_data = data_dir.join("webview2");
    let _ = std::fs::create_dir_all(&wv_data);
    let mut web_ctx_pet = WebContext::new(Some(wv_data.clone()));
    let mut web_ctx_panel = WebContext::new(Some(wv_data));

    // 1. Transparent click-through overlay. Linux/Wayland: the GTK4 helper process (see overlay.rs).
    #[cfg(target_os = "linux")]
    let mut overlay_gen: u64 = 0;
    // The renderer to return to if the one just picked dies before its page is ready.
    #[cfg(target_os = "linux")]
    let mut renderer_before_switch: Option<String> = None;
    // The best backend still allowed this session: it drops after a helper fails and returns with a renderer pick.
    #[cfg(target_os = "linux")]
    let mut backend_floor = overlay::helper::Backend::Native;
    // Set when a fallback happened; the next "ready" shows it as the toast.
    #[cfg(target_os = "linux")]
    let mut fallback_notice: Option<String> = None;
    #[cfg(target_os = "linux")]
    let (mut overlay, mut backend) = build_linux_overlay(
        &event_loop, &mut web_ctx_pet, &proxy, current_bounds, &data_dir, &settings, backend_floor, &mut fallback_notice, overlay_gen, &log_path,
    );
    #[cfg(not(target_os = "linux"))]
    let overlay = build_native_overlay(&event_loop, &mut web_ctx_pet, &proxy, current_bounds, &log_path);
    #[cfg_attr(not(target_os = "linux"), allow(unused_mut))]
    let mut overlay_win_id: Option<WindowId> = overlay.window_id();
    let mut target_bounds: RectPx = current_bounds;
    // How many times we re-assert the target rect if the OS moves/shrinks the overlay (DPI hops).
    let mut reapply_budget: u8 = 3;
    // Re-raising a full-screen layered TOPMOST window forces DWM to recomposite the whole desktop;
    // doing it on every mouse move while dragging (60+/s) caused heavy stutter. Throttle it.
    let mut last_raise = Instant::now() - std::time::Duration::from_secs(5);

    // 2. QuickPanel: a popover next to the tray, except on Linux where it is a normal movable window.
    #[cfg_attr(not(target_os = "windows"), allow(unused_mut))]
    let mut pn_builder = WindowBuilder::new()
        .with_title("Cat Cursor Pet — Quick Panel")
        .with_transparent(true)
        .with_decorations(false)
        .with_always_on_top(cfg!(not(target_os = "linux")))
        .with_resizable(false)
        .with_visible(false);
    #[cfg(target_os = "windows")]
    {
        pn_builder = pn_builder.with_skip_taskbar(true);
    }
    let panel_win = pn_builder
        .build(&event_loop)
        .expect("Failed to create QuickPanel window");

    platform::position_quick_panel(&panel_win);
    platform::configure_panel_styles(&panel_win);
    let panel_win_id: WindowId = panel_win.id();

    log_line(&log_path, "Building panel WebView...");

    let proxy_panel = proxy.clone();
    let panel_url = format!("{}/panel.html", platform::BASE_URL);
    let panel_b = WebViewBuilder::with_web_context(&mut web_ctx_panel)
        .with_transparent(true)
        .with_background_color((0, 0, 0, 0))
        .with_custom_protocol("pet".into(), create_protocol_handler())
        .with_ipc_handler(move |req| {
            let _ = proxy_panel.send_event(UserEvent::PanelIpc(req.body().clone()));
        })
        .with_url(&panel_url);
    // A real window gets its frame from the window manager: drop the popover's own rounded card edge.
    #[cfg(target_os = "linux")]
    let panel_b = panel_b.with_initialization_script(
        "addEventListener('DOMContentLoaded',()=>{const s=document.createElement('style');s.textContent='.card{border:0;border-radius:0;box-shadow:none}';document.head.append(s)})",
    );
    let panel_wv = build_webview(panel_b, &panel_win).expect("Failed to create QuickPanel WebView");
    log_line(&log_path, "Panel WebView built OK.");

    // 3. System Tray / macOS Menu Bar Icon
    let mut wire = StoryWire::new(data_dir.clone(), log_path.clone(), !allow_multi, story_speed);
    let (menu, mut menu_ids) = build_tray_menu(&settings, wire.mode_on(&settings));
    let tray: Option<TrayIcon> = TrayIconBuilder::new()
        .with_tooltip("Cat Cursor Pet (Rust) — Click to open the panel")
        .with_icon(load_tray_icon(&settings.coat))
        .with_menu(Box::new(menu))
        .build()
        .ok();

    // 4. Native OS Input Hooks (Win32 / macOS CGEventTap)
    input_hook::set_hotkey_config(settings.hotkeys_enabled, settings.hotkey_modifier == "ctrl_alt");
    input_hook::start(proxy.clone(), UserEvent::Hook);

    let mut pet_ready = false;
    let mut dragging_left = false;
    let mut panel_opened_at = Instant::now();
    // Re-detect resolution / monitor plug / taskbar changes every few seconds (cheap EnumDisplayMonitors).
    let mut last_bounds_check = Instant::now();

    let show_quick_panel = |panel_win: &Window, panel_wv: &WebView, settings: &Settings, wire: &StoryWire, opened_at: &mut Instant| {
        platform::position_quick_panel(panel_win);
        // Make the WebView exactly fill the panel window (otherwise it can overflow right/bottom and get clipped).
        let inner = panel_win.inner_size();
        let _ = panel_wv.set_bounds(wry::Rect {
            position: wry::dpi::PhysicalPosition::new(0, 0).into(),
            size: wry::dpi::PhysicalSize::new(inner.width, inner.height).into(),
        });
        panel_win.set_visible(true);
        panel_win.set_focus();
        push_panel_state(panel_wv, settings, wire);
        *opened_at = Instant::now();
    };

    let apply_bounds = |overlay: &Overlay, settings: &Settings, target_bounds: &mut RectPx, current_bounds: &mut RectPx, pet_ready: bool, log_path: &PathBuf| {
        let target = platform::compute_target_bounds(settings.monitor_index);
        overlay.set_rect(target);
        overlay.apply_styles();
        *target_bounds = target;
        // Never trust the requested rect: mixed DPI (Windows) or AppKit clamping (macOS) may change it.
        let actual = overlay.rect();
        *current_bounds = actual;
        if pet_ready {
            overlay.eval_fast(&format!("b:{},{},{},{}", actual.x, actual.y, actual.w, actual.h));
        }
        log_line(log_path, &format!("Applied overlay bounds: target={:?} actual={:?}", target, actual));
        // macOS placement is synchronous (setFrame:display:), so a mismatch here is a real AppKit clamp: say so.
        #[cfg(target_os = "macos")]
        if (actual.x, actual.y, actual.w, actual.h) != (target.x, target.y, target.w, target.h) {
            log_line(log_path, &format!("WARNING: overlay frame differs from target after synchronous setFrame: target={:?} actual={:?}", target, actual));
        }
    };

    event_loop.run(move |event, _target, control_flow| {
        *control_flow = ControlFlow::Wait;

        // Replace the overlay with one drawn by `settings.renderer`; its page then sends "ready".
        #[cfg(target_os = "linux")]
        macro_rules! restart_overlay {
            () => {{
                pet_ready = false;
                input_hook::set_yarn_hitboxes(&[]);
                wire.on_overlay_restart();
                overlay_gen += 1;
                // A web context accepts the pet:// protocol once, so the next GTK3 web view needs a new
                // one. Only then: every context keeps its own WebKit processes.
                if matches!(overlay, Overlay::Native { .. }) {
                    overlay.end_page();
                    drop(std::mem::replace(&mut web_ctx_pet, WebContext::new(Some(data_dir.join("webview2")))));
                }
                (overlay, backend) = build_linux_overlay(
                    _target, &mut web_ctx_pet, &proxy, target_bounds, &data_dir, &settings, backend_floor, &mut fallback_notice, overlay_gen, &log_path,
                );
                overlay_win_id = overlay.window_id();
            }};
        }

        let apply_patch = |patch: &Value,
                           toast: Option<String>,
                           settings: &mut Settings,
                           tray: &Option<TrayIcon>,
                           menu_ids: &mut MenuIds,
                           overlay: &Overlay,
                           panel_wv: &WebView,
                           wire: &mut StoryWire,
                           pet_ready: bool| {
            let prev_coat = settings.coat.clone();
            let was_story = wire.mode_on(settings);
            settings.apply_patch(patch);
            let mode_fx = wire.on_mode_switch(was_story, settings, story_wire::now_unix_ms());
            #[cfg(target_os = "linux")]
            platform::set_follow_cursor_display(settings.mode == "follow");
            config::save_settings(&data_dir, settings, no_save);

            if !settings.visible || !settings.yarn_enabled {
                // Story pickups stay clickable with yarn off.
                let keep: &[(i32, i32, i32)] = if settings.visible { wire.pickup_boxes() } else { &[] };
                input_hook::set_yarn_hitboxes(keep);
            }
            input_hook::set_hotkey_config(
                settings.hotkeys_enabled,
                settings.hotkey_modifier == "ctrl_alt",
            );

            if let Some(tr) = tray {
                if settings.coat != prev_coat {
                    let _ = tr.set_icon(Some(load_tray_icon(&settings.coat)));
                }
                let (new_menu, new_ids) = build_tray_menu(settings, wire.mode_on(settings));
                tr.set_menu(Some(Box::new(new_menu)));
                *menu_ids = new_ids;
            }
            if pet_ready {
                story_wire::run_effects(mode_fx, overlay, settings, wire, true);
                story_wire::push_overlay_config(overlay, settings, wire, toast.as_deref(), false);
            }
            push_panel_state(panel_wv, settings, wire);
        };

        let trigger_digit = |digit: u8,
                             settings: &mut Settings,
                             tray: &Option<TrayIcon>,
                             menu_ids: &mut MenuIds,
                             overlay: &Overlay,
                             panel_wv: &WebView,
                             wire: &mut StoryWire,
                             pet_ready: bool| {
            // In Story the Story rules own the coat, the mode and the cat list.
            match story_wire::digit_gate(digit, wire.mode_on(settings)) {
                DigitGate::Run => {}
                DigitGate::Toast(text) => {
                    if pet_ready { overlay.eval_action("toast", Some(json!({ "text": text }))); }
                    return;
                }
                DigitGate::Ignore => return,
            }
            match digit {
                // Not hotkeys: the tray and panel use these to add a cat to the overlay or clear the extras.
                EXTRA_ADD => match settings.with_extra_cat() {
                    Some(list) => apply_patch(&json!({ "extraCats": list }), Some("Another cat joined!".to_string()), settings, tray, menu_ids, overlay, panel_wv, wire, pet_ready),
                    None => {}
                },
                EXTRA_CLEAR => apply_patch(&json!({ "extraCats": [] }), Some("Back to one cat".to_string()), settings, tray, menu_ids, overlay, panel_wv, wire, pet_ready),
                1 => { if pet_ready { overlay.eval_action("meow", Some(json!({ "loud": 1 }))); } }
                2 => { if pet_ready { overlay.eval_action("purr", None); } }
                3 => { if pet_ready { overlay.eval_action("spinFall", None); } }
                4 => { if pet_ready { overlay.eval_action("stretch", None); } }
                5 => {
                    apply_patch(&json!({ "yarnEnabled": true }), None, settings, tray, menu_ids, overlay, panel_wv, wire, pet_ready);
                    if pet_ready { overlay.eval_action("tossYarn", None); }
                }
                6 => {
                    let idx = COATS.iter().position(|c| c.key == settings.coat).unwrap_or(0);
                    let next = &COATS[(idx + 1) % COATS.len()];
                    apply_patch(&json!({ "coat": next.key }), Some(format!("Switched to {}", next.label)), settings, tray, menu_ids, overlay, panel_wv, wire, pet_ready);
                }
                7 => {
                    let idx = MODES.iter().position(|&m| m == settings.mode).unwrap_or(0);
                    let next_mode = MODES[(idx + 1) % MODES.len()];
                    let msg = match next_mode {
                        "roam" => "Mode: Free roam",
                        "sleep" => "Mode: Sleep Zzz",
                        _ => "Mode: Follow cursor",
                    };
                    apply_patch(&json!({ "mode": next_mode }), Some(msg.to_string()), settings, tray, menu_ids, overlay, panel_wv, wire, pet_ready);
                }
                8 => { if pet_ready { overlay.eval_action("loading", None); } }
                9 => {
                    let next_vis = !settings.visible;
                    let msg = if next_vis { Some("The cat is back!".to_string()) } else { None };
                    apply_patch(&json!({ "visible": next_vis }), msg, settings, tray, menu_ids, overlay, panel_wv, wire, pet_ready);
                }
                _ => {}
            }
        };

        match event {
            // The window manager's own close (e.g. a close-window key) only hides the panel.
            Event::WindowEvent {
                window_id,
                event: WindowEvent::CloseRequested,
                ..
            } if window_id == panel_win_id => panel_win.set_visible(false),
            // Popover behaviour: clicking away closes it. The Linux panel is a real window and stays.
            #[cfg(not(target_os = "linux"))]
            Event::WindowEvent {
                window_id,
                event: WindowEvent::Focused(false),
                ..
            } if window_id == panel_win_id => {
                if panel_opened_at.elapsed().as_millis() > 400 {
                    panel_win.set_visible(false);
                }
            }
            // Windows mixed-DPI: when the overlay crosses monitors, WM_DPICHANGED would SHRINK it to the
            // "suggested" size — that squeezed the whole playground into one corner. Keep our exact size.
            #[cfg(target_os = "windows")]
            Event::WindowEvent {
                window_id,
                event: WindowEvent::ScaleFactorChanged { new_inner_size, .. },
                ..
            } if Some(window_id) == overlay_win_id => {
                *new_inner_size = tao::dpi::PhysicalSize::new(target_bounds.w.max(1) as u32, target_bounds.h.max(1) as u32);
                log_line(&log_path, &format!("Overlay DPI changed -> forcing size {}x{}", target_bounds.w, target_bounds.h));
            }
            Event::WindowEvent {
                window_id,
                event: WindowEvent::Moved(_) | WindowEvent::Resized(_),
                ..
            } if Some(window_id) == overlay_win_id => {
                let actual = overlay.rect();
                let changed = actual.x != current_bounds.x
                    || actual.y != current_bounds.y
                    || actual.w != current_bounds.w
                    || actual.h != current_bounds.h;
                if changed {
                    current_bounds = actual;
                    if pet_ready {
                        overlay.eval_fast(&format!("b:{},{},{},{}", actual.x, actual.y, actual.w, actual.h));
                    }
                    let off_target = (actual.x - target_bounds.x).abs() > 2
                        || (actual.y - target_bounds.y).abs() > 2
                        || (actual.w - target_bounds.w).abs() > 2
                        || (actual.h - target_bounds.h).abs() > 2;
                    if off_target && reapply_budget > 0 {
                        reapply_budget -= 1;
                        overlay.set_rect(target_bounds);
                    }
                    log_line(&log_path, &format!("Overlay moved/resized by OS: actual={:?} target={:?}", actual, target_bounds));
                }
            }
            Event::UserEvent(UserEvent::Hook(ev)) => match ev {
                HookEvent::MouseMove(x, y) => {
                    // Auto-follow resolution changes, monitor plug/unplug & taskbar changes.
                    if pet_ready && !dragging_left && last_bounds_check.elapsed().as_millis() > 3000 {
                        last_bounds_check = Instant::now();
                        let fresh = platform::compute_target_bounds(settings.monitor_index);
                        if fresh.x != target_bounds.x || fresh.y != target_bounds.y || fresh.w != target_bounds.w || fresh.h != target_bounds.h {
                            log_line(&log_path, &format!("Display layout changed: {:?} -> {:?}", target_bounds, fresh));
                            reapply_budget = 3;
                            apply_bounds(&overlay, &settings, &mut target_bounds, &mut current_bounds, pet_ready, &log_path);
                        }
                    }
                    // macOS (and Linux/Wayland layer surfaces): one window can't span displays, so hop
                    // the playground to whichever display the cursor enters (only in "All monitors" mode).
                    // On X11 the overlay spans every monitor, so the cursor is always inside it.
                    #[cfg(any(target_os = "macos", target_os = "linux"))]
                    {
                        // Linux: only a cat that follows the cursor hops (a roaming one would teleport).
                        let hop_ok = cfg!(target_os = "macos") || settings.mode == "follow";
                        if hop_ok && pet_ready && settings.monitor_index == 0 && !target_bounds.contains(x, y) {
                            reapply_budget = 3;
                            apply_bounds(&overlay, &settings, &mut target_bounds, &mut current_bounds, pet_ready, &log_path);
                        }
                    }
                    #[cfg(target_os = "linux")]
                    {
                        let here = vec![target_bounds.x, target_bounds.y, target_bounds.w, target_bounds.h];
                        if pet_ready && settings.monitor_index == 0 && settings.last_monitor != here {
                            settings.last_monitor = here;
                            config::save_settings(&data_dir, &settings, no_save);
                        }
                    }
                    if pet_ready {
                        if dragging_left && last_raise.elapsed().as_millis() >= 300 {
                            last_raise = Instant::now();
                            overlay.raise_above(&panel_win);
                        }
                        overlay.eval_fast(&format!("m:{},{}", x, y));
                    }
                }
                HookEvent::MouseDown { btn, x, y, flag } => {
                    if btn == 0 {
                        dragging_left = true;
                        overlay.set_drag_level(true);
                    }
                    if pet_ready {
                        // Send the press to the page FIRST so the kick/grab reacts instantly.
                        overlay.eval_fast(&format!("d:{},{},{},{}", btn, x, y, flag));
                        if last_raise.elapsed().as_millis() >= 120 {
                            last_raise = Instant::now();
                            overlay.raise_above(&panel_win);
                        }
                    }
                }
                HookEvent::MouseUp { btn, x, y } => {
                    if btn == 0 {
                        dragging_left = false;
                        overlay.set_drag_level(false);
                    }
                    if pet_ready {
                        overlay.eval_fast(&format!("u:{},{},{}", btn, x, y));
                        if last_raise.elapsed().as_millis() >= 120 {
                            last_raise = Instant::now();
                            overlay.raise_above(&panel_win);
                        }
                    }
                }
                HookEvent::Wheel(dx, dy) => {
                    if pet_ready {
                        if last_raise.elapsed().as_millis() >= 300 {
                            last_raise = Instant::now();
                            overlay.raise_above(&panel_win);
                        }
                        overlay.eval_fast(&format!("w:{},{}", dx, dy));
                    }
                }
                HookEvent::Volume(loud) => {
                    if pet_ready {
                        overlay.eval_fast(&format!("v:{}", loud));
                    }
                }
                HookEvent::Hotkey(0) => {
                    log_line(&log_path, "Emergency quit hotkey (Ctrl+Alt+Shift+Q) pressed. Bye!");
                    input_hook::stop();
                    *control_flow = ControlFlow::Exit;
                }
                #[cfg(target_os = "linux")]
                HookEvent::TogglePanel => {
                    if panel_win.is_visible() && panel_win.is_focused() {
                        panel_win.set_visible(false);
                    } else {
                        show_quick_panel(&panel_win, &panel_wv, &settings, &wire, &mut panel_opened_at);
                    }
                }
                HookEvent::Hotkey(digit) => {
                    trigger_digit(digit, &mut settings, &tray, &mut menu_ids, &overlay, &panel_wv, &mut wire, pet_ready);
                }
            },
            Event::UserEvent(UserEvent::PetIpc(body)) => {
                if let Ok(v) = serde_json::from_str::<Value>(&body) {
                    match v.get("t").and_then(|x| x.as_str()) {
                        Some("ready") => {
                            pet_ready = true;
                            // Every ready line replaces the caps: a restart that fell back to the WebKit helper turns Story off.
                            wire.set_caps(story_model::proto::ready_caps(&body).unwrap_or_default());
                            wire.ensure_loaded(&settings, story_wire::now_unix_ms());
                            if let Some(tr) = &tray {
                                let (new_menu, new_ids) = build_tray_menu(&settings, wire.mode_on(&settings));
                                tr.set_menu(Some(Box::new(new_menu)));
                                menu_ids = new_ids;
                            }
                            overlay.set_visible(true);
                            reapply_budget = 3;
                            apply_bounds(&overlay, &settings, &mut target_bounds, &mut current_bounds, true, &log_path);
                            let mod_txt = if settings.hotkey_modifier == "ctrl_alt" { "Ctrl+Alt" } else { "Ctrl" };
                            #[allow(unused_mut)]
                            let mut toast = format!("Meow! (Rust Native) Use {}+1..9 or click the cat icon", mod_txt);
                            #[allow(unused_mut)]
                            let mut first_start = true;
                            #[cfg(target_os = "linux")]
                            if overlay_gen > 0 {
                                first_start = false;
                                renderer_before_switch = None;
                                let label = config::RENDERERS.iter().find(|(k, _)| *k == settings.renderer).map_or("", |(_, l)| *l);
                                toast = format!("Renderer: {}", label);
                            }
                            #[cfg(target_os = "linux")]
                            if let Some(n) = fallback_notice.take() {
                                toast = n;
                            }
                            story_wire::push_overlay_config(&overlay, &settings, &wire, Some(&toast), false);
                            if let Some((cx, cy)) = platform::get_cursor_pos() {
                                overlay.eval_fast(&format!("m:{},{}", cx, cy));
                            }
                            if show_panel_on_start && first_start {
                                show_quick_panel(&panel_win, &panel_wv, &settings, &wire, &mut panel_opened_at);
                            }
                            log_line(&log_path, "PET READY! Overlay shown & click-through.");
                        }
                        // A helper we replaced, not the current one.
                        #[cfg(target_os = "linux")]
                        Some("overlayExit") if v.get("gen").and_then(|x| x.as_u64()) != Some(overlay_gen) => {}
                        #[cfg(target_os = "linux")]
                        // A helper died before or after its first frame: log why, then the next backend for this session.
                        #[cfg(target_os = "linux")]
                        Some("overlayExit") if backend.next().is_some() && (backend == overlay::helper::Backend::Native || renderer_before_switch.is_none()) => {
                            let reason = overlay.exit_reason();
                            let from = backend;
                            let to = from.next().unwrap_or(overlay::helper::Backend::Gtk3);
                            log_line(&log_path, &format!(
                                "Overlay: {} helper exited {} ready ({}); falling back to {} for this session",
                                from.label(), if pet_ready { "after" } else { "before" }, reason, to.label()
                            ));
                            fallback_notice = Some(format!("The {} renderer stopped ({}); using {}", from.label(), reason, to.label()));
                            backend_floor = to;
                            renderer_before_switch = None;
                            restart_overlay!();
                        }
                        #[cfg(target_os = "linux")]
                        Some("overlayExit") if renderer_before_switch.is_some() => {
                            let failed = std::mem::replace(&mut settings.renderer, renderer_before_switch.take().unwrap_or_default());
                            log_line(&log_path, &format!("Renderer {:?} failed to start; back to {:?}", failed, settings.renderer));
                            config::save_settings(&data_dir, &settings, no_save);
                            restart_overlay!();
                            push_panel_state(&panel_wv, &settings, &wire);
                        }
                        Some("overlayExit") => {
                            log_line(&log_path, "The overlay process exited; quitting.");
                            input_hook::stop();
                            *control_flow = ControlFlow::Exit;
                        }
                        Some("pickup" | "act") => match story_model::proto::decode(&body) {
                            Ok(Some(ev)) => {
                                let fx = wire.on_event(&settings, &ev, story_wire::now_unix_ms());
                                story_wire::run_effects(fx, &overlay, &settings, &wire, pet_ready);
                            }
                            Ok(None) => {}
                            Err(e) => log_line(&log_path, &format!("story: bad helper line ({e}): {}", body.chars().take(200).collect::<String>())),
                        },
                        Some("log") => {
                            let msg = v.get("msg").and_then(|x| x.as_str()).unwrap_or("");
                            log_line(&log_path, &format!("[js] {}", msg.chars().take(400).collect::<String>()));
                        }
                        Some("yarn") => {
                            // One [x, y, r] per yarn ball in overlay CSS px ("balls"); older pages send one x/y/r.
                            let num = |a: &Value, k: usize| a.get(k).and_then(|x| x.as_f64()).unwrap_or(0.0);
                            let mut balls: Vec<(f64, f64, f64)> = match v.get("balls").and_then(|x| x.as_array()) {
                                Some(list) => list.iter().map(|b| (num(b, 0), num(b, 1), num(b, 2))).collect(),
                                None => vec![(
                                    v.get("x").and_then(|x| x.as_f64()).unwrap_or(0.0),
                                    v.get("y").and_then(|x| x.as_f64()).unwrap_or(0.0),
                                    v.get("r").and_then(|x| x.as_f64()).unwrap_or(0.0),
                                )],
                            };
                            balls.retain(|b| b.2 > 0.0);
                            if !settings.visible || !settings.yarn_enabled {
                                balls.clear();
                            }
                            // Story pickups are clickable even with yarn off; they are merged AFTER the yarn-off clear.
                            let yarn_count = balls.len();
                            balls.extend(wire.pickups_from(&v, &settings));
                            let cw = v.get("cw").and_then(|x| x.as_f64()).unwrap_or(1.0).max(1.0);
                            let ch = v.get("ch").and_then(|x| x.as_f64()).unwrap_or(1.0).max(1.0);
                            let sx = (current_bounds.w as f64) / cw;
                            let sy = (current_bounds.h as f64) / ch;
                            let desktop: Vec<(i32, i32, i32)> = balls.iter().map(|&(lx, ly, r)| (
                                current_bounds.x + (lx * sx).round() as i32,
                                current_bounds.y + (ly * sy).round() as i32,
                                (r * sx.max(sy)).round().max(12.0) as i32,
                            )).collect();
                            input_hook::set_yarn_hitboxes(&desktop);
                            wire.set_pickup_boxes(desktop[yarn_count..].to_vec());
                            #[cfg(target_os = "linux")]
                            {
                                let local: Vec<(i32, i32, i32)> = balls.iter()
                                    .map(|&(lx, ly, r)| (lx.round() as i32, ly.round() as i32, r.max(12.0).round() as i32))
                                    .collect();
                                overlay.set_yarn_shape(&local);
                            }
                        }
                        _ => {}
                    }
                }
            }
            Event::UserEvent(UserEvent::PanelIpc(body)) => {
                if let Ok(v) = serde_json::from_str::<Value>(&body) {
                    match v.get("t").and_then(|x| x.as_str()) {
                        Some("getState") => push_panel_state(&panel_wv, &settings, &wire),
                        Some("metrics") => {
                            let r = platform::get_window_rect(&panel_win);
                            log_line(&log_path, &format!("Panel metrics: css={}x{} dpr={} window={:?}",
                                v.get("w").and_then(|x| x.as_f64()).unwrap_or(0.0),
                                v.get("h").and_then(|x| x.as_f64()).unwrap_or(0.0),
                                v.get("dpr").and_then(|x| x.as_f64()).unwrap_or(0.0), r));
                        }
                        Some("digit") => {
                            if let Some(d) = v.get("digit").and_then(|x| x.as_u64()) {
                                trigger_digit(d as u8, &mut settings, &tray, &mut menu_ids, &overlay, &panel_wv, &mut wire, pet_ready);
                            }
                        }
                        Some("story") => {
                            let op = v.get("op").and_then(|x| x.as_str()).unwrap_or("");
                            let args = v.get("args").cloned().unwrap_or(Value::Null);
                            let fx = wire.panel_op(&settings, op, &args, story_wire::now_unix_ms());
                            story_wire::run_effects(fx, &overlay, &settings, &wire, pet_ready);
                            push_panel_state(&panel_wv, &settings, &wire);
                        }
                        Some("update") => {
                            if let Some(patch) = v.get("patch") {
                                let mut toast: Option<String> = None;
                                if let Some(c) = patch.get("coat").and_then(|x| x.as_str()) {
                                    if let Some(found) = COATS.iter().find(|k| k.key == c) {
                                        toast = Some(format!("Switched to {}", found.label));
                                    }
                                } else if let Some(m) = patch.get("mode").and_then(|x| x.as_str()) {
                                    toast = Some(match m {
                                        "roam" => "Mode: Free roam".to_string(),
                                        "sleep" => "Mode: Sleep Zzz".to_string(),
                                        _ => "Mode: Follow cursor".to_string(),
                                    });
                                } else if let Some(sc) = patch.get("scale").and_then(|x| x.as_f64()) {
                                    toast = Some(format!("Size: {}%", (sc * 100.0).round()));
                                }
                                #[cfg(target_os = "linux")]
                                let old_renderer = settings.renderer.clone();
                                #[cfg(target_os = "linux")]
                                let old_wanted = overlay::helper::Backend::wanted(&settings.renderer, &settings.pet_kind);
                                apply_patch(patch, toast, &mut settings, &tray, &mut menu_ids, &overlay, &panel_wv, &mut wire, pet_ready);
                                // X11 always draws with GTK3, so there is nothing to switch there.
                                #[cfg(target_os = "linux")]
                                if settings.renderer != old_renderer && platform::uses_layer_shell() {
                                    log_line(&log_path, &format!("Renderer: {:?} -> {:?}", old_renderer, settings.renderer));
                                    // Picked again before the last pick was ready: keep the one known to work.
                                    renderer_before_switch.get_or_insert(old_renderer);
                                    // A new pick tries the best backend again.
                                    backend_floor = overlay::helper::Backend::Native;
                                    restart_overlay!();
                                } else if platform::uses_layer_shell() {
                                    // petKind crossed the VRM line: the native helper cannot draw a VRM pet.
                                    let wanted = overlay::helper::Backend::wanted(&settings.renderer, &settings.pet_kind);
                                    if wanted != old_wanted && wanted.max(backend_floor) != backend {
                                        log_line(&log_path, &format!("Pet kind {:?}: overlay {} -> {}", settings.pet_kind, backend.label(), wanted.max(backend_floor).label()));
                                        restart_overlay!();
                                    }
                                }
                            }
                        }
                        Some("monitor") => {
                            if let Some(idx) = v.get("index").and_then(|x| x.as_u64()) {
                                settings.monitor_index = idx as usize;
                                config::save_settings(&data_dir, &settings, no_save);
                                reapply_budget = 3;
                                apply_bounds(&overlay, &settings, &mut target_bounds, &mut current_bounds, pet_ready, &log_path);
                                let msg = if idx == 0 {
                                    "Showing on all monitors".to_string()
                                } else {
                                    format!("Moved to monitor {}", idx)
                                };
                                if pet_ready { story_wire::push_overlay_config(&overlay, &settings, &wire, Some(&msg), false); }
                                push_panel_state(&panel_wv, &settings, &wire);
                            }
                        }
                        Some("autostart") => {
                            if let Some(en) = v.get("enabled").and_then(|x| x.as_bool()) {
                                config::set_autostart_enabled(en);
                                if pet_ready {
                                    overlay.eval_action("toast", Some(json!({
                                        "text": if en { "Launch at startup enabled" } else { "Launch at startup disabled" }
                                    })));
                                }
                                push_panel_state(&panel_wv, &settings, &wire);
                            }
                        }
                        #[cfg(target_os = "linux")]
                        Some("hyprBind") => {
                            let (ok, msg) = match hypr_bind::apply() {
                                Ok(m) => (true, m),
                                Err(e) => (false, e),
                            };
                            log_line(&log_path, &format!("hyprBind: ok={} {}", ok, msg));
                            let res = json!({ "ok": ok, "msg": msg });
                            let _ = panel_wv.evaluate_script(&format!("window.__hyprBindResult&&window.__hyprBindResult({})", res));
                        }
                        Some(t @ ("updCheck" | "updInstall")) => {
                            let p = proxy.clone();
                            updater::spawn(t == "updInstall", std::sync::Arc::new(move |stage, msg, version| {
                                let ev = json!({ "stage": stage, "msg": msg, "version": version });
                                let _ = p.send_event(UserEvent::Updater(ev.to_string()));
                            }));
                        }
                        Some("hide") => panel_win.set_visible(false),
                        #[cfg(target_os = "linux")]
                        Some("drag") => {
                            let _ = panel_win.drag_window();
                        }
                        Some("extra") => trigger_digit(EXTRA_ADD, &mut settings, &tray, &mut menu_ids, &overlay, &panel_wv, &mut wire, pet_ready),
                        Some("clearExtra") => trigger_digit(EXTRA_CLEAR, &mut settings, &tray, &mut menu_ids, &overlay, &panel_wv, &mut wire, pet_ready),
                        Some("quit") => {
                            input_hook::stop();
                            *control_flow = ControlFlow::Exit;
                        }
                        _ => {}
                    }
                }
            }
            Event::UserEvent(UserEvent::StoryTick) => {
                let fx = wire.tick(&settings, Instant::now(), story_wire::now_unix_ms());
                let acted = !fx.is_empty();
                story_wire::run_effects(fx, &overlay, &settings, &wire, pet_ready);
                // Keep an open panel's bars moving: at once after a change, else every 5 s.
                if wire.mode_on(&settings) && panel_win.is_visible() && (acted || wire.tick_count % 5 == 0) {
                    push_panel_state(&panel_wv, &settings, &wire);
                }
            }
            Event::UserEvent(UserEvent::Updater(body)) => {
                log_line(&log_path, &format!("updater: {}", body));
                let _ = panel_wv.evaluate_script(&format!("window.__updaterResult&&window.__updaterResult({})", body));
                if serde_json::from_str::<Value>(&body).ok().and_then(|v| v["stage"].as_str().map(|s| s == "restart")) == Some(true) {
                    input_hook::stop();
                    *control_flow = ControlFlow::Exit;
                }
            }
            Event::UserEvent(UserEvent::TrayClick) => {
                if panel_win.is_visible() {
                    panel_win.set_visible(false);
                } else {
                    show_quick_panel(&panel_win, &panel_wv, &settings, &wire, &mut panel_opened_at);
                }
            }
            Event::UserEvent(UserEvent::MenuAction(id)) => {
                if id == menu_ids.open_panel {
                    show_quick_panel(&panel_win, &panel_wv, &settings, &wire, &mut panel_opened_at);
                } else if id == menu_ids.toss_yarn {
                    trigger_digit(5, &mut settings, &tray, &mut menu_ids, &overlay, &panel_wv, &mut wire, pet_ready);
                } else if id == menu_ids.next_coat {
                    trigger_digit(6, &mut settings, &tray, &mut menu_ids, &overlay, &panel_wv, &mut wire, pet_ready);
                } else if id == menu_ids.next_mode {
                    trigger_digit(7, &mut settings, &tray, &mut menu_ids, &overlay, &panel_wv, &mut wire, pet_ready);
                } else if id == menu_ids.toggle_vis {
                    trigger_digit(9, &mut settings, &tray, &mut menu_ids, &overlay, &panel_wv, &mut wire, pet_ready);
                } else if id == menu_ids.spawn_extra {
                    trigger_digit(EXTRA_ADD, &mut settings, &tray, &mut menu_ids, &overlay, &panel_wv, &mut wire, pet_ready);
                } else if id == menu_ids.remove_extras {
                    trigger_digit(EXTRA_CLEAR, &mut settings, &tray, &mut menu_ids, &overlay, &panel_wv, &mut wire, pet_ready);
                } else if id == menu_ids.quit {
                    input_hook::stop();
                    *control_flow = ControlFlow::Exit;
                }
            }
            _ => {}
        }
        // Every quit path sets ControlFlow::Exit: one place to save the story.
        if matches!(*control_flow, ControlFlow::Exit) {
            wire.save_now(story_wire::now_unix_ms());
        }
    });
}
