package com.catcursorpet.app.service

import android.view.Choreographer

/**
 * Choreographer-driven frame loop throttled to [fps] (contract A5). Create, start and stop it on the render thread
 * (the thread whose Looper owns the Choreographer). [onFrame] gets the frame time and the time since the last
 * delivered frame, both in ms.
 */
class FrameLoop(private val onFrame: (nowMs: Double, dtMs: Double) -> Unit) {
    private val choreographer = Choreographer.getInstance()
    private var running = false
    private var lastNs = 0L

    @Volatile var fps = 30

    private val callback = object : Choreographer.FrameCallback {
        override fun doFrame(frameTimeNanos: Long) {
            if (!running) return
            val interval = 1_000_000_000L / fps.coerceAtLeast(1)
            // 10% slack so a 60 Hz display delivers 30 fps instead of skipping to 20.
            if (lastNs == 0L || frameTimeNanos - lastNs >= interval - interval / 10) {
                val dt = if (lastNs == 0L) interval else frameTimeNanos - lastNs
                lastNs = frameTimeNanos
                onFrame(frameTimeNanos / 1_000_000.0, minOf(dt / 1_000_000.0, MAX_DT_MS))
            }
            if (running) choreographer.postFrameCallback(this)
        }
    }

    fun start() {
        if (running) return
        running = true
        lastNs = 0L
        choreographer.postFrameCallback(callback)
    }

    fun stop() {
        running = false
        choreographer.removeFrameCallback(callback)
    }

    private companion object {
        const val MAX_DT_MS = 100.0
    }
}
