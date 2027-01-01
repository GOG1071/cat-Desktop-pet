//! Contract C1: every stdin command, the stdout envelopes, and the exit-code mapping from a fake globals list.
#![cfg(target_os = "linux")]

use overlay_native::compose::PixFmt;
use overlay_native::protocol::*;
use serde_json::json;
use smithay_client_toolkit::reexports::client::protocol::wl_shm::Format;

fn parse(l: &str) -> Cmd {
    parse_line(l).expect("parses").expect("not empty")
}

#[test]
fn fast_lines_are_forwarded_verbatim_including_d_flags() {
    // flag bit 1 = Alt held, bit 2 = direct yarn hit: the host does not interpret them, the engine does
    for f in ["m:100,200", "d:0,10,20,0", "d:0,10,20,1", "d:1,10,20,2", "d:0,10,20,3", "u:0,10,20", "w:0,-3", "v:1", "v:0", "b:0,0,3840,2160"] {
        assert_eq!(parse(&format!("f {f}")), Cmd::Fast(f.to_string()));
    }
}

#[test]
fn config_action_output_yarn_visible_quit() {
    assert_eq!(
        parse(r#"c {"silent":true,"config":{"coat":"orange","scale":1.6,"toast":"Hi"}}"#),
        Cmd::Config { silent: true, config: json!({"coat":"orange","scale":1.6,"toast":"Hi"}) }
    );
    assert_eq!(parse(r#"c {"config":{}}"#), Cmd::Config { silent: false, config: json!({}) });
    assert_eq!(parse(r#"a {"action":"meow","payload":null}"#), Cmd::Action { action: "meow".into(), payload: json!(null) });
    assert_eq!(parse(r#"a {"action":"toast","payload":{"text":"x"}}"#), Cmd::Action { action: "toast".into(), payload: json!({"text":"x"}) });
    assert_eq!(parse(r#"a {"action":"sleep"}"#), Cmd::Action { action: "sleep".into(), payload: json!(null) });
    assert_eq!(parse("r 1920 0 2560 1440"), Cmd::Output { x: 1920, y: 0, w: 2560, h: 1440 });
    assert_eq!(parse("r -1080 -200 1080 1920"), Cmd::Output { x: -1080, y: -200, w: 1080, h: 1920 });
    assert_eq!(parse("y 100 200 30"), Cmd::Yarn(vec![(100, 200, 30)]));
    assert_eq!(parse("y 1 2 3 4 5 6"), Cmd::Yarn(vec![(1, 2, 3), (4, 5, 6)]));
    assert_eq!(parse("y -"), Cmd::Yarn(vec![]));
    assert_eq!(parse("v 1"), Cmd::Visible(true));
    assert_eq!(parse("v 0"), Cmd::Visible(false));
    assert_eq!(parse("q"), Cmd::Quit);
    assert_eq!(parse("q\n"), Cmd::Quit);
    assert_eq!(parse_line("").unwrap(), None);
}

#[test]
fn bad_lines_are_errors_not_panics() {
    for l in ["c {not json", r#"c {"silent":true}"#, r#"a {"payload":1}"#, "r 1 2 3", "z what", "a"] {
        assert!(parse_line(l).is_err(), "{l:?} should be an error");
    }
}

#[test]
fn yarn_circle_becomes_two_px_strips_like_overlay_gtk4() {
    let s = yarn_strips(&[(100, 50, 4)]);
    // dy = -4, -2, 0, 2, 4
    assert_eq!(s, vec![(100, 46, 1, 2), (97, 48, 7, 2), (96, 50, 9, 2), (97, 52, 7, 2), (100, 54, 1, 2)]);
    assert!(yarn_strips(&[]).is_empty());
}

#[test]
fn envelopes_are_one_json_object_per_line() {
    assert_eq!(READY_LINE, r#"{"t":"ready","caps":["story"]}"#);
    let l = log_line("a \"quoted\"\nline");
    assert!(!l.contains('\n'));
    let v: serde_json::Value = serde_json::from_str(&l).unwrap();
    assert_eq!((v["t"].as_str(), v["msg"].as_str()), (Some("log"), Some("a \"quoted\"\nline")));
}

#[test]
fn exit_codes_from_a_fake_globals_list() {
    let all = ["wl_compositor", "wl_shm", "zwlr_layer_shell_v1", "wl_output"];
    let fmts = [Format::Argb8888, Format::Xrgb8888];
    assert_eq!(check_globals(&all, &fmts), Ok(PixFmt::Argb8888));
    assert_eq!(check_globals(&all, &[Format::Xrgb8888, Format::Abgr8888, Format::Argb8888]), Ok(PixFmt::Abgr8888), "Abgr8888 preferred");
    let no_layer = ["wl_compositor", "wl_shm", "xdg_wm_base"];
    assert_eq!(check_globals(&no_layer, &fmts).unwrap_err().code, EXIT_NO_LAYER_SHELL);
    assert_eq!(check_globals(&all, &[Format::Xrgb8888]).unwrap_err().code, EXIT_NO_SHM_FORMAT);
    assert_eq!(check_globals(&["wl_compositor", "zwlr_layer_shell_v1"], &fmts).unwrap_err().code, EXIT_NO_SHM_FORMAT);
    assert_eq!(check_globals(&["wl_shm", "zwlr_layer_shell_v1"], &fmts).unwrap_err().code, EXIT_NO_CONNECT);
    assert_eq!((EXIT_NO_LAYER_SHELL, EXIT_NO_CONNECT, EXIT_NO_SHM_FORMAT), (10, 11, 12));
}

#[test]
fn pointer_events_on_the_yarn_become_the_web_shims_fast_messages() {
    // same wire format as LINUX_INPUT_SHIM_TAG in rust/src/assets.rs: flag 2 = direct hit, desktop px = surface px + bounds
    assert_eq!(bounds_origin("b:3840,0,1920,1080"), Some((3840, 0)));
    assert_eq!(bounds_origin("m:1,2"), None);
    assert_eq!(bounds_origin("b:1,2"), None);
    assert_eq!(pointer_msg(PointerMsg::Down, 0, (10.4, 20.6), (3840, 5)), "d:0,3850,26,2");
    assert_eq!(pointer_msg(PointerMsg::Up, 1, (10.0, 20.0), (0, 0)), "u:1,10,20");
    assert_eq!(pointer_msg(PointerMsg::Move, 0, (1.5, 2.5), (100, 100)), "m:102,103");
    assert_eq!([0x110, 0x111, 0x112, 0x113].map(pointer_button), [Some(0), Some(1), Some(2), None]);
}
