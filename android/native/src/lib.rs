//! Cat Cursor Pet engine for Android (contract A1). Phase 2 ships the frozen surface as stubs: the JNI exports (A2)
//! and the touch mapper (A3) all fail with "not implemented" until phase 3 fills them in.
//! `jni-exports.txt` lists the A2 export names; `tests/contract_test.rs` holds the A3 table.

use jni::objects::JObject;
use jni::sys::{jboolean, jdouble, jfloat, jint, jlong, jstring};
use jni::EnvUnowned;
use std::ptr::null_mut;

/// Touch mapping (contract A3). Plain data in, plain commands out, so it is testable on the host.
pub mod touch {
    pub const DOWN: i32 = 0;
    pub const MOVE: i32 = 1;
    pub const UP: i32 = 2;
    pub const CANCEL: i32 = 3;
    pub const LONG: i32 = 4;
    pub const CAT: i32 = 1;
    pub const YARN: i32 = 2;
    pub const PLAY: i32 = 3;

    /// One command for the engine, in order.
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub enum Out {
        /// `HostCmd::Fast` string (desktop C1 grammar), e.g. `d:0,10,20,2`.
        Fast(String),
        /// `HostCmd::Action` with a null payload, e.g. `purr`.
        Action(String),
        /// `HostCmd::Config{silent:true}` carrying only `mode` (the follow-mode override and its release).
        Mode(String),
    }

    /// Per-gesture state: the user's `mode`, `followReleaseMs` (A8) and the pending release.
    pub struct Mapper {
        _user_mode: String,
        _follow_release_ms: f64,
    }

    impl Mapper {
        pub fn new(user_mode: &str, follow_release_ms: f64) -> Self {
            Mapper { _user_mode: user_mode.to_string(), _follow_release_ms: follow_release_ms }
        }

        /// One gesture event (`kind` and `target` as in A3; x, y are `rawX/rawY` physical px).
        pub fn touch(&mut self, kind: i32, target: i32, x: f32, y: f32, now_ms: f64) -> Vec<Out> {
            let _ = (kind, target, x, y, now_ms);
            unimplemented!("A3 touch mapping is phase 3")
        }

        /// Clock tick: `followReleaseMs` after the last UP this returns the user's mode again.
        pub fn tick(&mut self, now_ms: f64) -> Vec<Out> {
            let _ = now_ms;
            unimplemented!("A3 follow release is phase 3")
        }
    }
}

/// Every A2 export throws `IllegalStateException("not implemented")` and returns the type's zero (phase 3 replaces
/// the bodies; the names and signatures are frozen by the contract and `jni-exports.txt`).
macro_rules! stub_export {
    ($name:ident ( $($arg:ident : $ty:ty),* ) -> $ret:ty = $zero:expr) => {
        #[no_mangle]
        pub extern "system" fn $name<'l>(
            mut env: EnvUnowned<'l>,
            _this: JObject<'l>,
            $($arg: $ty),*
        ) -> $ret {
            $(let _ = &$arg;)*
            env.with_env_no_catch(|env| -> jni::errors::Result<$ret> {
                env.throw_new(jni::jni_str!("java/lang/IllegalStateException"), jni::jni_str!("not implemented"))?;
                Ok($zero)
            })
            .resolve::<jni::errors::ThrowRuntimeExAndDefault>()
        }
    };
}

stub_export!(Java_com_catcursorpet_app_engine_NativeEngine_nativeCreate(
    seed: jlong, config_json: JObject<'l>, w_px: jint, h_px: jint, density: jfloat) -> jlong = 0);
stub_export!(Java_com_catcursorpet_app_engine_NativeEngine_nativeConfig(
    h: jlong, config_json: JObject<'l>) -> () = ());
stub_export!(Java_com_catcursorpet_app_engine_NativeEngine_nativeResize(
    h: jlong, w_px: jint, h_px: jint, density: jfloat) -> () = ());
stub_export!(Java_com_catcursorpet_app_engine_NativeEngine_nativeTouch(
    h: jlong, kind: jint, x_px: jfloat, y_px: jfloat, target: jint, now_ms: jdouble) -> () = ());
stub_export!(Java_com_catcursorpet_app_engine_NativeEngine_nativeAction(
    h: jlong, action_json: JObject<'l>) -> () = ());
stub_export!(Java_com_catcursorpet_app_engine_NativeEngine_nativeVisible(h: jlong, on: jboolean) -> () = ());
stub_export!(Java_com_catcursorpet_app_engine_NativeEngine_nativeStep(
    h: jlong, dt_ms: jdouble, now_ms: jdouble, out: JObject<'l>) -> jint = 0);
stub_export!(Java_com_catcursorpet_app_engine_NativeEngine_nativeRender(
    h: jlong, id: jint, surface: JObject<'l>, left_px: jint, top_px: jint) -> jboolean = false);
stub_export!(Java_com_catcursorpet_app_engine_NativeEngine_nativeProbe(h: jlong) -> jstring = null_mut());
stub_export!(Java_com_catcursorpet_app_engine_NativeEngine_nativeAudioCreate(sample_rate: jint) -> jlong = 0);
stub_export!(Java_com_catcursorpet_app_engine_NativeEngine_nativeAudioRender(
    a: jlong, out: JObject<'l>) -> () = ());
stub_export!(Java_com_catcursorpet_app_engine_NativeEngine_nativeAudioDestroy(a: jlong) -> () = ());
stub_export!(Java_com_catcursorpet_app_engine_NativeEngine_nativeDestroy(h: jlong) -> () = ());
