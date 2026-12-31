package com.catcursorpet.app.service

import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Matrix
import android.graphics.Paint
import android.graphics.Path
import android.graphics.PorterDuff
import android.graphics.RadialGradient
import android.graphics.Shader
import android.os.Build
import android.os.SystemClock
import android.util.Log
import android.view.Surface
import com.catcursorpet.app.engine.NativeEngine

/** `Surface.lockHardwareCanvas()` or `unlockCanvasAndPost` failed: the caller falls back to the CPU renderer. */
class CanvasUnavailable(message: String, cause: Throwable) : Exception(message, cause)

/**
 * The hardware-canvas renderer (tuning `renderer` = `auto` / `canvas`). Rust records each window's drawing as a flat float
 * list ([NativeEngine.nativeRecord]; the format is documented in `rust/cat-engine/src/render/canvas_dl.rs`), this class
 * replays it on `Surface.lockHardwareCanvas()` and posts it. One path, three paints and the float array are reused every
 * frame; only gradients allocate (a shader must not be mutated once a recorded frame may still draw with it).
 * All calls come from the render thread.
 *
 * Gaps against the tiny-skia / vello canvases (everything else is the same calls with the same numbers):
 *  - Gradients are two-point radials. API 31+ has them (`RadialGradient` with start and end circles); below API 31 the
 *    start circle is dropped: one circle at the end centre and radius, so the off-centre fur highlight sits a little off.
 *  - Anti-aliasing and gradient dithering are Skia's (HWUI), not tiny-skia's: edges can differ by a fraction of a pixel.
 *  - Clips are anti-aliased paths through HWUI's clip stack, as the other two canvases do.
 */
class CanvasReplayer(private val engine: Long) {
    private var list = FloatArray(INITIAL_FLOATS)
    private val path = Path()
    private val matrix = Matrix()
    private val m9 = FloatArray(9).also { it[8] = 1f }
    private val fill = Paint(Paint.ANTI_ALIAS_FLAG).apply { style = Paint.Style.FILL }
    private val gradient = Paint(Paint.ANTI_ALIAS_FLAG).apply { style = Paint.Style.FILL }
    private val stroke = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.STROKE
        strokeCap = Paint.Cap.ROUND
        strokeJoin = Paint.Join.ROUND
    }
    private var frames = 0
    private var replayNs = 0L

    /**
     * Records window [id] and draws it on [surface]. Returns false when nothing changed (nothing was drawn). [gen] changes
     * when the window's Surface is a new one (the Rust redraw cache is keyed on it). Throws [CanvasUnavailable] when the
     * Surface cannot give a hardware canvas.
     */
    fun draw(surface: Surface, id: Int, left: Int, top: Int, gen: Int): Boolean {
        var n = NativeEngine.nativeRecord(engine, id, left, top, gen, list)
        if (n < 0) {
            list = FloatArray(-n + (-n shr 2))
            n = NativeEngine.nativeRecord(engine, id, left, top, gen, list)
            check(n > 0) { "nativeRecord returned $n after growing the list to ${list.size} floats" }
        }
        if (n == 0) return false
        val t0 = SystemClock.elapsedRealtimeNanos()
        val canvas = try {
            surface.lockHardwareCanvas()
        } catch (e: RuntimeException) {
            throw CanvasUnavailable("lockHardwareCanvas: $e", e)
        }
        try {
            canvas.drawColor(Color.TRANSPARENT, PorterDuff.Mode.CLEAR)
            val saved = canvas.save()
            replay(canvas, list, n)
            canvas.restoreToCount(saved)
        } finally {
            try {
                surface.unlockCanvasAndPost(canvas)
            } catch (e: RuntimeException) {
                throw CanvasUnavailable("unlockCanvasAndPost: $e", e)
            }
        }
        replayNs += SystemClock.elapsedRealtimeNanos() - t0
        if (++frames == TIMING_FRAMES) {
            Log.i(TAG, "catpet: canvas timing: replay+post ${"%.2f".format(replayNs / 1e6 / frames)}ms (avg of $frames frames)")
            frames = 0
            replayNs = 0L
        }
        return true
    }

    private fun replay(c: Canvas, d: FloatArray, n: Int) {
        check(d[0].toInt() == VERSION) { "display list version ${d[0]}, expected $VERSION" }
        var i = 1
        while (i < n) {
            when (val op = d[i++].toInt()) {
                OP_SAVE -> c.save()
                OP_RESTORE -> c.restore()
                OP_PATH -> {
                    val len = d[i++].toInt()
                    buildPath(d, i, i + len)
                    i += len
                }
                OP_FILL -> {
                    if (d[i + 3] >= 0.5f) {
                        fill.color = argb(d, i)
                        c.drawPath(path, fill)
                    }
                    i += 4
                }
                OP_STROKE -> {
                    if (d[i + 3] >= 0.5f && d[i + 4] > 0f) {
                        stroke.color = argb(d, i)
                        stroke.strokeWidth = d[i + 4]
                        c.drawPath(path, stroke)
                    }
                    i += 5
                }
                OP_FILL_GRAD -> i = fillGradient(c, d, i)
                OP_CLIP -> c.clipPath(path)
                OP_CLIP_NONE -> c.clipRect(0f, 0f, 0f, 0f)
                else -> error("unknown display list op $op at ${i - 1}")
            }
        }
    }

    private fun buildPath(d: FloatArray, from: Int, to: Int) {
        path.rewind()
        var i = from
        while (i < to) {
            when (val verb = d[i++].toInt()) {
                V_MOVE -> { path.moveTo(d[i], d[i + 1]); i += 2 }
                V_LINE -> { path.lineTo(d[i], d[i + 1]); i += 2 }
                V_QUAD -> { path.quadTo(d[i], d[i + 1], d[i + 2], d[i + 3]); i += 4 }
                V_CUBIC -> { path.cubicTo(d[i], d[i + 1], d[i + 2], d[i + 3], d[i + 4], d[i + 5]); i += 6 }
                V_CLOSE -> path.close()
                else -> error("unknown path verb $verb")
            }
        }
    }

    /** `x0 y0 r0 x1 y1 r1, a b c d e f, n, n x (t r g b a)`; returns the index after the op. */
    private fun fillGradient(c: Canvas, d: FloatArray, start: Int): Int {
        var i = start
        val x0 = d[i]; val y0 = d[i + 1]; val r0 = d[i + 2]
        val x1 = d[i + 3]; val y1 = d[i + 4]; val r1 = d[i + 5]
        // a b c d e f -> android.graphics.Matrix row-major [scaleX skewX transX; skewY scaleY transY; 0 0 1]
        m9[0] = d[i + 6]; m9[1] = d[i + 8]; m9[2] = d[i + 10]
        m9[3] = d[i + 7]; m9[4] = d[i + 9]; m9[5] = d[i + 11]
        i += 12
        val count = d[i++].toInt()
        val colors = IntArray(count)
        val positions = FloatArray(count)
        for (k in 0 until count) {
            positions[k] = d[i]
            colors[k] = argb(d, i + 1)
            i += 5
        }
        val shader = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            // the two-point constructor takes packed color longs
            val packed = LongArray(count) { android.graphics.Color.pack(colors[it]) }
            RadialGradient(x0, y0, r0, x1, y1, r1, packed, positions, Shader.TileMode.CLAMP)
        } else {
            RadialGradient(x1, y1, r1, colors, positions, Shader.TileMode.CLAMP)
        }
        matrix.setValues(m9)
        shader.setLocalMatrix(matrix)
        gradient.shader = shader
        c.drawPath(path, gradient)
        gradient.shader = null
        return i
    }

    /** `r g b a` as 0..255 floats (straight alpha) to a packed ARGB int. */
    private fun argb(d: FloatArray, i: Int): Int = Color.argb(byte(d[i + 3]), byte(d[i]), byte(d[i + 1]), byte(d[i + 2]))

    private fun byte(v: Float) = (v + 0.5f).toInt().coerceIn(0, 255)

    private companion object {
        const val TAG = "catpet"
        const val TIMING_FRAMES = 240
        /** A cat frame is about 20k floats; this holds it and the array only ever grows. */
        const val INITIAL_FLOATS = 32768

        // Must equal `canvas_dl.rs`.
        const val VERSION = 1
        const val OP_SAVE = 1
        const val OP_RESTORE = 2
        const val OP_PATH = 3
        const val OP_FILL = 4
        const val OP_STROKE = 5
        const val OP_FILL_GRAD = 6
        const val OP_CLIP = 7
        const val OP_CLIP_NONE = 8
        const val V_MOVE = 0
        const val V_LINE = 1
        const val V_QUAD = 2
        const val V_CUBIC = 3
        const val V_CLOSE = 4
    }
}
