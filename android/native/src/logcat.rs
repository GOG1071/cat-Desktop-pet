//! One-line logging to logcat (tag `catpet`) on Android, stderr on the host. The GPU path logs why it is or is not used,
//! so a fallback is never silent.

#[cfg(target_os = "android")]
mod sys {
    use std::ffi::{c_char, c_int, CString};
    #[link(name = "log")]
    extern "C" {
        fn __android_log_write(prio: c_int, tag: *const c_char, text: *const c_char) -> c_int;
    }
    pub fn write(prio: c_int, msg: &str) {
        let text = CString::new(msg.replace('\0', " ")).unwrap_or_default();
        // SAFETY: both strings are NUL-terminated and live for the call.
        unsafe { __android_log_write(prio, c"catpet".as_ptr(), text.as_ptr()) };
    }
}

pub fn info(msg: &str) {
    #[cfg(target_os = "android")]
    sys::write(4, msg);
    #[cfg(not(target_os = "android"))]
    eprintln!("catpet: {msg}");
}

pub fn warn(msg: &str) {
    #[cfg(target_os = "android")]
    sys::write(5, msg);
    #[cfg(not(target_os = "android"))]
    eprintln!("catpet: WARN {msg}");
}
