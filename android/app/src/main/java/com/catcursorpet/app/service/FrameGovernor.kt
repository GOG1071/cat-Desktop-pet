package com.catcursorpet.app.service

import kotlin.math.ceil
import kotlin.math.roundToInt

/**
 * Picks how many display refreshes ([skip]) each delivered frame spans, so the cadence stays an exact divisor of the
 * display rate (60 Hz: 60, 30, 20 fps) and frames land on a steady vsync multiple. Pure Kotlin so a JVM test can pin it.
 *
 * The user's `maxFps` is the fastest allowed rate. When the smoothed cost of a frame exceeds [budgetMs] (tuning.json
 * `frameBudgetMs`, defined at 30 fps and scaled to the current frame interval) the governor steps to the next slower
 * divisor; it steps back up only after the cost has stayed under [UP_RATIO] of the faster interval's budget for
 * [UP_FRAMES] frames (hysteresis, so it does not flap).
 */
class FrameGovernor(private val budgetMs: Double) {
    var refreshHz = 60
        private set
    var capFps = 60
        private set

    /** Vsync counts per frame, ascending, all exact divisors of [refreshHz]. */
    private var ladder = intArrayOf(1)
    private var level = 0
    private var ewmaMs = 0.0
    private var samples = 0
    private var fastFrames = 0

    val skip get() = ladder[level]
    val fps get() = refreshHz.toDouble() / skip
    val frameIntervalMs get() = 1000.0 * skip / refreshHz

    /** Returns true when [hz] or [cap] changed the ladder (the level restarts at the fastest step). */
    fun configure(hz: Float, cap: Int): Boolean {
        val h = hz.roundToInt().coerceAtLeast(1)
        val c = cap.coerceAtLeast(1)
        if (h == refreshHz && c == capFps && configured) return false
        refreshHz = h; capFps = c
        ladder = buildLadder(refreshHz, capFps); level = 0
        configured = true
        resetSamples()
        return true
    }

    private var configured = false

    fun resetSamples() {
        ewmaMs = 0.0; samples = 0; fastFrames = 0
    }

    /** Feeds one frame's cost in ms; returns true when [skip] changed. */
    fun record(costMs: Double): Boolean {
        ewmaMs = if (samples == 0) costMs else ewmaMs + ALPHA * (costMs - ewmaMs)
        samples++
        if (level < ladder.size - 1 && samples >= DOWN_FRAMES && ewmaMs > budgetFor(skip)) {
            level++; resetSamples(); return true
        }
        if (level > 0 && ewmaMs < UP_RATIO * budgetFor(ladder[level - 1])) fastFrames++ else fastFrames = 0
        if (level > 0 && fastFrames >= UP_FRAMES) {
            level--; resetSamples(); return true
        }
        return false
    }

    val smoothedCostMs get() = ewmaMs

    private fun budgetFor(skip: Int) = budgetMs * (1000.0 * skip / refreshHz) / REFERENCE_INTERVAL_MS

    companion object {
        const val FLOOR_FPS = 20
        private const val REFERENCE_INTERVAL_MS = 1000.0 / 30
        private const val ALPHA = 0.15
        private const val DOWN_FRAMES = 12
        private const val UP_FRAMES = 90
        private const val UP_RATIO = 0.7
        private const val CAP_SLACK = 1.05

        /** Skip counts whose rate is at most [cap] (5% slack) and at least min([FLOOR_FPS], cap); never empty. */
        fun buildLadder(hz: Int, cap: Int): IntArray {
            val top = ceil(hz / (cap * CAP_SLACK)).toInt().coerceAtLeast(1)
            val floor = minOf(FLOOR_FPS, cap) - 0.5
            val steps = (top..hz).filter { hz % it == 0 && hz.toDouble() / it >= floor }
            // An odd refresh rate with no exact divisor in range: the nearest step under the cap, not exact.
            return (steps.ifEmpty { listOf(top) }).toIntArray()
        }
    }
}
