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
import android.os.Handler
import android.os.HandlerThread
import android.os.Process
import android.os.SystemClock
import android.util.Log
import android.view.Surface
import com.catcursorpet.app.engine.NativeEngine
import java.util.concurrent.ArrayBlockingQueue
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicInteger
import java.util.concurrent.atomic.AtomicLong

/** `Surface.lockHardwareCanvas()` or `unlockCanvasAndPost` failed: the caller falls back to the CPU renderer. */
class CanvasUnavailable(message: String, cause: Throwable) : Exception(message, cause)

/**
 * The hardware-canvas renderer (tuning `renderer` = `auto` / `canvas`). Rust records each window's drawing as a flat float
 * list ([NativeEngine.nativeRecord]; the format is documented in `rust/cat-engine/src/render/canvas_dl.rs`), this class
 * replays it on `Surface.lockHardwareCanvas()` and posts it. One path, three paints and the float array are reused every
 * frame; only gradients allocate (a shader must not be mutated once a recorded frame may still draw with it).
 *
 * Two stages on two threads: [draw] (render thread: the only one that calls Rust, the engine is not thread-safe) records
 * into one of two float arrays while the "catpet-replay" thread replays and posts the other, so a frame costs the larger
 * of the two instead of their sum. The picture shows one frame later than it was recorded.
 *
 * Gaps against the tiny-skia / vello canvases (everything else is the same calls with the same numbers):
 *  - Gradients are two-point radials. API 31+ has them (`RadialGradient` with start and end circles); below API 31 the
 *    start circle is dropped: one circle at the end centre and radius, so the off-centre fur highlight sits a little off.
 *  - Anti-aliasing and gradient dithering are Skia's (HWUI), not tiny-skia's: edges can differ by a fraction of a pixel.
 *  - Clips are anti-aliased paths through HWUI's clip stack, as the other two canvases do.
 */
class CanvasReplayer(private val engine: Long) {
    /** One recorded window: the float list, how much of it is valid, and where it goes. Doubles as its own replay job. */
    private inner class Slot : Runnable {
        var list = FloatArray(INITIAL_FLOATS)
        var n = 0
        var surface: Surface? = null
        override fun run() = replayJob(this)
    }

    // Replay thread only: the path, the matrix and the paints.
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

    /** Free slots. Two: the render thread records into one while the replay thread draws the other (one frame of latency). */
    private val free = ArrayBlockingQueue<Slot>(SLOTS).also { q -> repeat(SLOTS) { q.add(Slot()) } }
    private val replayThread = HandlerThread("catpet-replay", Process.THREAD_PRIORITY_DISPLAY).also { it.start() }
    private val replayHandler = Handler(replayThread.looper)

    /** The replay thread's tid (valid once its looper exists, which the line above waited for): for the ADPF hint session. */
    val replayTid: Int get() = replayThread.threadId

    /** Set by the replay thread, thrown by the next [draw] on the render thread. */
    @Volatile private var failure: Throwable? = null
    @Volatile private var closed = false

    // Replay thread adds, the render thread takes (and zeroes) them once per frame in [criticalPathMs].
    private val replayNs = AtomicLong()
    private val replayJobs = AtomicInteger()

    // Render thread only: the average over TIMING_FRAMES frames.
    private var frames = 0
    private var wallSum = 0.0
    private var criticalSum = 0.0
    private var replaySum = 0.0

    /**
     * Records window [id] on the calling (render) thread and queues its replay + post on the replay thread; returns false
     * when nothing changed (nothing was recorded or drawn). [gen] changes when the window's Surface is a new one (the Rust
     * redraw cache is keyed on it). Blocks only while both slots are still being replayed. Throws [CanvasUnavailable] when
     * the Surface cannot give a hardware canvas (found by the replay thread, so it surfaces one frame late; in-flight
     * frames are finished first so the CPU path can take the Surface over).
     */
    fun draw(surface: Surface, id: Int, left: Int, top: Int, gen: Int): Boolean {
        failure?.let { drain(); throw it }
        val slot = free.poll(STALL_MS, TimeUnit.MILLISECONDS) ?: error("catpet-replay thread stalled for ${STALL_MS}ms")
        var queued = false
        try {
            var n = NativeEngine.nativeRecord(engine, id, left, top, gen, slot.list)
            if (n < 0) {
                slot.list = FloatArray(-n + (-n shr 2))
                n = NativeEngine.nativeRecord(engine, id, left, top, gen, slot.list)
                check(n > 0) { "nativeRecord returned $n after growing the list to ${slot.list.size} floats" }
            }
            if (n == 0) return false
            slot.n = n
            slot.surface = surface
            queued = replayHandler.post(slot)
            check(queued) { "catpet-replay thread is gone" }
            return true
        } finally {
            if (!queued) free.offer(slot)
        }
    }

    /**
     * The frame's cost on the critical path: the two stages overlap, so it is the larger of the render thread's [wallMs]
     * (step + record + any wait for a free slot) and the replay thread's time since the last call. Feed this to the
     * governor, not the sum. Call once per drawn frame, on the render thread.
     */
    fun criticalPathMs(wallMs: Double): Double {
        val jobs = replayJobs.getAndSet(0)
        val replayMs = replayNs.getAndSet(0) / 1e6
        val critical = if (jobs == 0) wallMs else maxOf(wallMs, replayMs)
        wallSum += wallMs; criticalSum += critical; replaySum += replayMs
        if (++frames == TIMING_FRAMES) {
            Log.i(TAG, "catpet: canvas timing: critical path ${"%.2f".format(criticalSum / frames)}ms = max(render thread ${"%.2f".format(wallSum / frames)}ms, replay+post ${"%.2f".format(replaySum / frames)}ms) (avg of $frames frames)")
            frames = 0; wallSum = 0.0; criticalSum = 0.0; replaySum = 0.0
        }
        return critical
    }

    /** Waits for the queued frames to finish and stops the replay thread. Render thread; call before the Surfaces go away. */
    fun close() {
        if (closed) return
        drain()
        replayThread.quitSafely()
    }

    private fun drain() {
        closed = true
        repeat(SLOTS) { free.poll(STALL_MS, TimeUnit.MILLISECONDS) }
    }

    /** Replay thread: draws one recorded window and returns its slot. */
    private fun replayJob(s: Slot) {
        val surface = s.surface
        try {
            if (surface == null || failure != null || !surface.isValid) return // a dead Surface: its replacement redraws (new gen)
            val t0 = SystemClock.elapsedRealtimeNanos()
            val canvas = try {
                surface.lockHardwareCanvas()
            } catch (e: RuntimeException) {
                lost(surface, "lockHardwareCanvas", e)
                return
            }
            try {
                canvas.drawColor(Color.TRANSPARENT, PorterDuff.Mode.CLEAR)
                val saved = canvas.save()
                replay(canvas, s.list, s.n)
                canvas.restoreToCount(saved)
            } finally {
                try {
                    surface.unlockCanvasAndPost(canvas)
                } catch (e: RuntimeException) {
                    lost(surface, "unlockCanvasAndPost", e)
                }
            }
            replayNs.addAndGet(SystemClock.elapsedRealtimeNanos() - t0)
            replayJobs.incrementAndGet()
        } catch (t: Throwable) {
            failure = t
        } finally {
            s.surface = null
            free.offer(s)
        }
    }

    /** A lock/post failure: harmless when the Surface was destroyed under us (a resize), else the renderer is unusable. */
    private fun lost(surface: Surface, what: String, e: RuntimeException) {
        if (surface.isValid) failure = CanvasUnavailable("$what: $e", e)
        else Log.i(TAG, "catpet: $what on a Surface that was destroyed, frame dropped: $e")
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
        const val SLOTS = 2
        /** A slot is back within a frame or two; this long means the replay thread is wedged. */
        const val STALL_MS = 2000L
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
