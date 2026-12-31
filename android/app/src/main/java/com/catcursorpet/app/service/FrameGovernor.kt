package com.catcursorpet.app.service

import kotlin.math.ceil
import kotlin.math.roundToInt

/**
 * Picks how many display refreshes ([skip]) each delivered frame spans, so the cadence stays an exact divisor of the
 * display rate (60 Hz: 60, 30, 20 fps) and frames land on a steady vsync multiple. Pure Kotlin so a JVM test can pin it.
 *
 * The user's `maxFps` is the fastest allowed rate. When the smoothed cost of a DRAWN frame stays above [budgetMs]
 * (tuning.json `frameBudgetMs`, defined at 30 fps and scaled to the current frame interval) for [DOWN_FRAMES] frames,
 * the governor first lowers the render scale ([scaleCap], the buffer px per CSS px: 1.5 -> 1.25 -> 1.0, which the
 * compositor upscales) and only when that is exhausted steps to the next slower divisor. It steps back up (fps first,
 * then scale) only after the cost has stayed under [UP_RATIO] of the faster budget for [UP_FRAMES] frames (hysteresis,
 * so it does not flap).
 *
 * @param renderScaleCap the full-quality cap (tuning.json `renderScaleCap`); the lower steps are [SCALE_STEPS] of it,
 * never under [MIN_SCALE_CAP] (or the cap itself when that is smaller).
 */
class FrameGovernor(private val budgetMs: Double, renderScaleCap: Double = 1.0, scaleSteps: Boolean = true) {
    /** The render-scale caps, best first. No lower steps when the cost does not follow the pixel count (hardware canvas). */
    private val scales = doubleArrayOf(renderScaleCap) +
        if (scaleSteps) SCALE_STEPS.map { renderScaleCap * it }.filter { it >= MIN_SCALE_CAP - 1e-9 } else emptyList()
    private var scaleLevel = 0
    val scaleCap get() = scales[scaleLevel]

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

    /** What the smoothed cost was when the last step happened (the live one is reset by then), for the log. */
    var lastStepCostMs = 0.0
        private set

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

    /**
     * Feeds one DRAWN frame's cost in ms (frames that reused the last picture say nothing about the draw cost); returns
     * true when [skip] or [scaleCap] changed.
     */
    fun record(costMs: Double): Boolean {
        ewmaMs = if (samples == 0) costMs else ewmaMs + ALPHA * (costMs - ewmaMs)
        samples++
        if (samples >= DOWN_FRAMES && ewmaMs > budgetFor(skip)) {
            if (scaleLevel < scales.size - 1) { step { scaleLevel++ }; return true }
            if (level < ladder.size - 1) { step { level++ }; return true }
        }
        // Headroom is judged against the next faster fps step, or at the current fps for the next better scale
        // (its cost scales with the pixel count, so the estimate is the cost times the pixel ratio).
        val upCost = when {
            level > 0 -> ewmaMs < UP_RATIO * budgetFor(ladder[level - 1])
            scaleLevel > 0 -> ewmaMs * (scales[scaleLevel - 1] / scales[scaleLevel]).let { it * it } < UP_RATIO * budgetFor(skip)
            else -> false
        }
        if (upCost) fastFrames++ else fastFrames = 0
        if (fastFrames >= UP_FRAMES) {
            step { if (level > 0) level-- else scaleLevel-- }
            return true
        }
        return false
    }

    private inline fun step(change: () -> Unit) {
        lastStepCostMs = ewmaMs
        change()
        resetSamples()
    }

    val smoothedCostMs get() = ewmaMs

    private fun budgetFor(skip: Int) = budgetMs * (1000.0 * skip / refreshHz) / REFERENCE_INTERVAL_MS

    companion object {
        const val FLOOR_FPS = 20
        private const val REFERENCE_INTERVAL_MS = 1000.0 / 30
        private const val ALPHA = 0.15
        /** Drawn frames of sustained over-budget cost before a step down (~1.5 s at 30 fps). */
        private const val DOWN_FRAMES = 45
        /** Render-scale steps as a fraction of the cap (1.5 -> 1.25 -> 1.0), and the lowest cap worth using. */
        private val SCALE_STEPS = doubleArrayOf(5.0 / 6, 2.0 / 3)
        const val MIN_SCALE_CAP = 1.0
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
