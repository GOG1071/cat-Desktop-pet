package com.catcursorpet.app.service

import android.os.SystemClock
import android.view.Choreographer

/**
 * Choreographer-driven frame loop (contract A5). It wakes on every vsync and delivers a frame on every
 * [FrameGovernor.skip]-th one, so the cadence is an exact divisor of the display rate. The governor steps the rate down
 * when a frame costs more than the tuning budget and back up when there is headroom. Create, start and stop it on the
 * render thread (the thread whose Looper owns the Choreographer). [onFrame] gets the frame time and the time since the
 * last delivered frame, both in ms, does the whole frame (step, windows, render) and returns whether it drew anything:
 * the governor is fed the cost of that whole call, and only for frames that drew (a reused picture costs nothing and
 * would pull the average down, so the loop would climb back up and flap). [critical] maps that wall time to the cost the
 * governor sees (default: itself); a pipelined renderer returns the larger of its stages. [onStep] runs after the
 * governor changed the fps or the render scale.
 */
class FrameLoop(
    private val governor: FrameGovernor,
    private val onStep: () -> Unit = {},
    private val critical: (wallMs: Double) -> Double = { it },
    private val onFrame: (nowMs: Double, dtMs: Double) -> Boolean,
) {
    private val choreographer = Choreographer.getInstance()
    private var running = false
    private var lastNs = 0L

    /** The user's `maxFps` (already capped by battery saver) and the display refresh rate; call on the render thread. */
    fun configure(refreshHz: Float, capFps: Int) {
        if (governor.configure(refreshHz, capFps)) {
            CatLog.line("fps=${fmt(governor.fps)} refresh=${governor.refreshHz} cap=$capFps (configured)")
        }
    }

    private val callback = object : Choreographer.FrameCallback {
        override fun doFrame(frameTimeNanos: Long) {
            if (!running) return
            val vsyncNs = 1_000_000_000L / governor.refreshHz
            val interval = vsyncNs * governor.skip
            // Half a vsync of slack: the frame lands on the skip-th vsync, a late callback still delivers.
            if (lastNs == 0L || frameTimeNanos - lastNs >= interval - vsyncNs / 2) {
                val dt = if (lastNs == 0L) interval else frameTimeNanos - lastNs
                lastNs = frameTimeNanos
                val t0 = SystemClock.elapsedRealtimeNanos()
                val drew = onFrame(frameTimeNanos / 1_000_000.0, minOf(dt / 1_000_000.0, MAX_DT_MS))
                val cost = (SystemClock.elapsedRealtimeNanos() - t0) / 1_000_000.0
                if (running && drew && governor.record(critical(cost))) {
                    CatLog.line("fps=${fmt(governor.fps)} scale=${fmt(governor.scaleCap)} cost=${fmt(governor.lastStepCostMs)}ms (governor)")
                    onStep()
                }
            }
            if (running) choreographer.postFrameCallback(this)
        }
    }

    fun start() {
        if (running) return
        running = true
        lastNs = 0L
        governor.resetSamples()
        choreographer.postFrameCallback(callback)
    }

    fun stop() {
        running = false
        choreographer.removeFrameCallback(callback)
    }

    private fun fmt(v: Double) = "%.1f".format(v)

    private companion object {
        const val MAX_DT_MS = 100.0
    }
}
