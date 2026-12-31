//! The A2 JNI surface. Names and signatures are frozen by `contract.md` and `jni-exports.txt`. Every export runs its body
//! through `EnvUnowned::with_env` (a `catch_unwind`) and an error policy that throws `IllegalStateException(<reason>)`
//! for an `Err` or a panic and returns the type's zero. All engine calls happen on ONE thread (the render thread).

use crate::audio::{self, Audio};
use crate::{Engine, Recorded};
use jni::errors::ErrorPolicy;
use jni::objects::{JFloatArray, JObject, JString};
use jni::strings::JNIString;
use jni::sys::{jboolean, jdouble, jfloat, jint, jlong};
use jni::{Env, EnvUnowned};
use std::any::Any;
use std::fmt;

/// Any failure of an export: a message for Kotlin's `IllegalStateException`.
#[derive(Debug)]
pub struct Fail(pub String);

impl fmt::Display for Fail {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for Fail {}
impl From<String> for Fail {
    fn from(s: String) -> Self {
        Fail(s)
    }
}
impl From<&str> for Fail {
    fn from(s: &str) -> Self {
        Fail(s.to_string())
    }
}
impl From<jni::errors::Error> for Fail {
    fn from(e: jni::errors::Error) -> Self {
        Fail(format!("jni: {e}"))
    }
}

/// Throws `java.lang.IllegalStateException(reason)` and returns the zero value (A2: no silent fallback).
pub struct ThrowIllegalState;

fn throw(env: &mut Env<'_>, reason: &str) -> jni::errors::Result<()> {
    if env.exception_check() {
        return Ok(()); // an exception is already on its way to Kotlin
    }
    let _ = env.throw_new(jni::jni_str!("java/lang/IllegalStateException"), JNIString::from(reason));
    Ok(())
}

impl<T: Default> ErrorPolicy<T, Fail> for ThrowIllegalState {
    type Captures<'unowned_env_local: 'native_method, 'native_method> = ();

    fn on_error<'a: 'b, 'b>(env: &mut Env<'a>, _cap: &mut (), err: Fail) -> jni::errors::Result<T> {
        throw(env, &err.0)?;
        Ok(T::default())
    }

    fn on_panic<'a: 'b, 'b>(env: &mut Env<'a>, _cap: &mut (), payload: Box<dyn Any + Send + 'static>) -> jni::errors::Result<T> {
        let why = payload
            .downcast_ref::<String>()
            .map(String::as_str)
            .or_else(|| payload.downcast_ref::<&str>().copied())
            .unwrap_or("non-string panic payload");
        throw(env, &format!("native panic: {why}"))?;
        Ok(T::default())
    }
}

/// Runs `f` under `catch_unwind` and the throwing policy.
fn guard<'l, T: Default>(mut env: EnvUnowned<'l>, f: impl FnOnce(&mut Env<'l>) -> Result<T, Fail>) -> T {
    env.with_env(f).resolve::<ThrowIllegalState>()
}

/// `h` is a `Box<Engine>` made by `nativeCreate`; Kotlin calls it from one thread and never after `nativeDestroy`.
fn engine<'e>(h: jlong) -> Result<&'e mut Engine, Fail> {
    // SAFETY: see above; a zero handle is rejected, anything else was produced by `nativeCreate`.
    unsafe { (h as *mut Engine).as_mut() }.ok_or_else(|| Fail::from("engine handle is 0 (never created or already destroyed)"))
}

fn text(env: &Env<'_>, s: &JString<'_>) -> Result<String, Fail> {
    Ok(s.try_to_string(env)?)
}

fn json(env: &Env<'_>, s: &JString<'_>, what: &str) -> Result<serde_json::Value, Fail> {
    serde_json::from_str(&text(env, s)?).map_err(|e| Fail(format!("{what}: {e}")))
}

#[no_mangle]
pub extern "system" fn Java_com_catcursorpet_app_engine_NativeEngine_nativeCreate<'l>(
    env: EnvUnowned<'l>,
    _this: JObject<'l>,
    seed: jlong,
    config_json: JString<'l>,
    w_px: jint,
    h_px: jint,
    density: jfloat,
) -> jlong {
    guard(env, |env| {
        let cfg = json(env, &config_json, "config json")?;
        let e = Engine::new(seed, cfg, w_px, h_px, density)?;
        Ok(Box::into_raw(Box::new(e)) as jlong)
    })
}

#[no_mangle]
pub extern "system" fn Java_com_catcursorpet_app_engine_NativeEngine_nativeConfig<'l>(
    env: EnvUnowned<'l>,
    _this: JObject<'l>,
    h: jlong,
    config_json: JString<'l>,
) {
    guard(env, |env| {
        let cfg = json(env, &config_json, "config json")?;
        Ok(engine(h)?.config(cfg)?)
    })
}

#[no_mangle]
pub extern "system" fn Java_com_catcursorpet_app_engine_NativeEngine_nativeResize<'l>(
    env: EnvUnowned<'l>,
    _this: JObject<'l>,
    h: jlong,
    w_px: jint,
    h_px: jint,
    density: jfloat,
) {
    guard(env, |_| Ok(engine(h)?.resize(w_px, h_px, density)?))
}

#[no_mangle]
pub extern "system" fn Java_com_catcursorpet_app_engine_NativeEngine_nativeTouch<'l>(
    env: EnvUnowned<'l>,
    _this: JObject<'l>,
    h: jlong,
    kind: jint,
    x_px: jfloat,
    y_px: jfloat,
    target: jint,
    now_ms: jdouble,
) {
    guard(env, |_| {
        engine(h)?.touch(kind, x_px, y_px, target, now_ms);
        Ok(())
    })
}

#[no_mangle]
pub extern "system" fn Java_com_catcursorpet_app_engine_NativeEngine_nativeAction<'l>(
    env: EnvUnowned<'l>,
    _this: JObject<'l>,
    h: jlong,
    action_json: JString<'l>,
) {
    guard(env, |env| Ok(engine(h)?.action(&text(env, &action_json)?)?))
}

#[no_mangle]
pub extern "system" fn Java_com_catcursorpet_app_engine_NativeEngine_nativeVisible<'l>(
    env: EnvUnowned<'l>,
    _this: JObject<'l>,
    h: jlong,
    on: jboolean,
) {
    guard(env, |_| {
        engine(h)?.visible(on);
        Ok(())
    })
}

#[no_mangle]
pub extern "system" fn Java_com_catcursorpet_app_engine_NativeEngine_nativeStep<'l>(
    env: EnvUnowned<'l>,
    _this: JObject<'l>,
    h: jlong,
    dt_ms: jdouble,
    now_ms: jdouble,
    out: JFloatArray<'l>,
) -> jint {
    guard(env, |env| {
        let e = engine(h)?;
        let audio = e.step(dt_ms, now_ms)?;
        audio::forward(&audio)?;
        let recs = e.recs();
        let cap = out.len(env)?;
        if cap < recs.len() * 5 {
            return Err(Fail(format!("step out array holds {cap} floats, {} windows need {}", recs.len(), recs.len() * 5)));
        }
        let flat: Vec<f32> = recs.iter().flat_map(|r| [r.id as f32, r.rect[0] as f32, r.rect[1] as f32, r.rect[2] as f32, r.rect[3] as f32]).collect();
        out.set_region(env, 0, &flat)?;
        Ok(recs.len() as jint)
    })
}

#[no_mangle]
pub extern "system" fn Java_com_catcursorpet_app_engine_NativeEngine_nativeRender<'l>(
    env: EnvUnowned<'l>,
    _this: JObject<'l>,
    h: jlong,
    id: jint,
    surface: JObject<'l>,
    left_px: jint,
    top_px: jint,
) -> jboolean {
    guard(env, |env| {
        let e = engine(h)?;
        Ok(render(env, e, id, &surface, left_px, top_px)?)
    })
}

/// Fills `out` with the display list of window `id` for the hardware-canvas path (`Engine::record`). Returns the number of
/// floats written; `0` = nothing changed since the last frame of this window and `surface_key` (draw nothing); a negative
/// `-n` = `out` is too small, `n` floats are needed (nothing was marked drawn: grow the array and call again).
#[no_mangle]
pub extern "system" fn Java_com_catcursorpet_app_engine_NativeEngine_nativeRecord<'l>(
    env: EnvUnowned<'l>,
    _this: JObject<'l>,
    h: jlong,
    id: jint,
    left_px: jint,
    top_px: jint,
    surface_key: jint,
    out: JFloatArray<'l>,
) -> jint {
    guard(env, |env| {
        let e = engine(h)?;
        let cap = out.len(env)?;
        // The key is only compared for equality: the Kotlin generation counter of the window's Surface.
        match e.record(id, left_px, top_px, surface_key as u32 as usize, cap)? {
            Recorded::Same => Ok(0),
            Recorded::TooSmall(n) => Ok(-(n as jint)),
            Recorded::Wrote(n) => {
                out.set_region(env, 0, &e.display_list()[..n])?;
                Ok(n as jint)
            }
        }
    })
}

#[cfg(target_os = "android")]
fn render(env: &mut Env<'_>, e: &mut Engine, id: jint, surface: &JObject<'_>, left: jint, top: jint) -> Result<bool, Fail> {
    use ndk::native_window::NativeWindow;
    // SAFETY: `env` is this call's live JNIEnv and `surface` a live `android.view.Surface` local reference.
    let win = unsafe { NativeWindow::from_surface(env.get_raw().cast(), surface.as_raw().cast()) }
        .ok_or("ANativeWindow_fromSurface returned null (is the Surface valid?)")?;
    let key = win.ptr().as_ptr() as usize;
    if e.gpu_wanted() {
        let gpu = e.render(id, left, top, key, Box::new(win.clone()), |item, _, gpu, density, k| {
            let target = crate::gpu::Target {
                window: win.ptr().cast(),
                size: (win.width().max(0) as u32, win.height().max(0) as u32),
                hold: Box::new(win.clone()),
            };
            gpu.present(id, target, item, left, top, density, k)
        });
        match gpu {
            Ok(drew) => return Ok(drew),
            Err(why) => e.gpu_failed(why)?, // `gpu` mode: the error goes to Kotlin; `auto`: logged, then the CPU path below
        }
    }
    Ok(e.render(id, left, top, key, Box::new(win.clone()), |item, scratch, _, density, k| {
        crate::surface::present(&win, scratch, item, left, top, density, k).map(|()| true)
    })?)
}

#[cfg(not(target_os = "android"))]
fn render(_: &mut Env<'_>, _: &mut Engine, _: jint, _: &JObject<'_>, _: jint, _: jint) -> Result<bool, Fail> {
    Err(Fail::from("nativeRender needs an Android Surface"))
}

#[no_mangle]
pub extern "system" fn Java_com_catcursorpet_app_engine_NativeEngine_nativeProbe<'l>(
    env: EnvUnowned<'l>,
    _this: JObject<'l>,
    h: jlong,
) -> JString<'l> {
    guard(env, |env| Ok(JString::from_str(env, engine(h)?.probe_json())?))
}

#[no_mangle]
pub extern "system" fn Java_com_catcursorpet_app_engine_NativeEngine_nativeAudioCreate<'l>(
    env: EnvUnowned<'l>,
    _this: JObject<'l>,
    sample_rate: jint,
) -> jlong {
    guard(env, |_| Ok(Box::into_raw(Box::new(Audio::create(sample_rate)?)) as jlong))
}

#[no_mangle]
pub extern "system" fn Java_com_catcursorpet_app_engine_NativeEngine_nativeAudioRender<'l>(
    env: EnvUnowned<'l>,
    _this: JObject<'l>,
    a: jlong,
    out: JFloatArray<'l>,
) {
    guard(env, |env| {
        // SAFETY: `a` is a `Box<Audio>` from `nativeAudioCreate`, used by Kotlin's one audio thread until destroyed.
        let audio = unsafe { (a as *const Audio).as_ref() }.ok_or("audio handle is 0")?;
        let mut buf = vec![0f32; out.len(env)?];
        audio.render(&mut buf)?;
        Ok(out.set_region(env, 0, &buf)?)
    })
}

#[no_mangle]
pub extern "system" fn Java_com_catcursorpet_app_engine_NativeEngine_nativeAudioDestroy<'l>(
    env: EnvUnowned<'l>,
    _this: JObject<'l>,
    a: jlong,
) {
    guard(env, |_| {
        if a != 0 {
            // SAFETY: made by `nativeAudioCreate`; Kotlin stops the audio thread before destroying.
            drop(unsafe { Box::from_raw(a as *mut Audio) });
        }
        Ok(())
    })
}

#[no_mangle]
pub extern "system" fn Java_com_catcursorpet_app_engine_NativeEngine_nativeDestroy<'l>(env: EnvUnowned<'l>, _this: JObject<'l>, h: jlong) {
    guard(env, |_| {
        if h != 0 {
            // SAFETY: made by `nativeCreate`; Kotlin calls nothing on `h` afterwards.
            drop(unsafe { Box::from_raw(h as *mut Engine) });
        }
        Ok(())
    })
}
