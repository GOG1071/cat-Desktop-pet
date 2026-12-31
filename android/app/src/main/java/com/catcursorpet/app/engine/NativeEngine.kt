package com.catcursorpet.app.engine

import android.view.Surface

/**
 * The JNI surface of `libcat_engine_android.so` (contract A2). Names and order follow `android/native/jni-exports.txt`;
 * `JniSurfaceTest` checks the two stay equal. Every call on one engine handle `h` must come from ONE thread (the
 * service's render thread). A Rust panic or error arrives here as an `IllegalStateException`.
 */
object NativeEngine {
    init {
        System.loadLibrary("cat_engine_android")
    }

    /** Window record layout written by [nativeStep]: `[id, x0, y0, x1, y1]`. */
    const val RECORD_FLOATS = 5

    external fun nativeCreate(seed: Long, configJson: String, wPx: Int, hPx: Int, density: Float): Long
    external fun nativeConfig(h: Long, configJson: String)
    external fun nativeResize(h: Long, wPx: Int, hPx: Int, density: Float)
    external fun nativeTouch(h: Long, kind: Int, xPx: Float, yPx: Float, target: Int, nowMs: Double)
    external fun nativeAction(h: Long, actionJson: String)
    external fun nativeVisible(h: Long, on: Boolean)
    external fun nativeStep(h: Long, dtMs: Double, nowMs: Double, out: FloatArray): Int
    external fun nativeRender(h: Long, id: Int, surface: Surface, leftPx: Int, topPx: Int): Boolean
    /**
     * The hardware-canvas path: fills [out] with the display list of window [id] (`canvas_dl.rs`). Returns the floats written,
     * 0 when nothing changed since the last frame of this window and [surfaceKey], or `-n` when [out] is too small (`n` needed).
     */
    external fun nativeRecord(h: Long, id: Int, leftPx: Int, topPx: Int, surfaceKey: Int, out: FloatArray): Int
    external fun nativeProbe(h: Long): String
    external fun nativeAudioCreate(sampleRate: Int): Long
    external fun nativeAudioRender(a: Long, out: FloatArray)
    external fun nativeAudioDestroy(a: Long)
    external fun nativeDestroy(h: Long)
}
