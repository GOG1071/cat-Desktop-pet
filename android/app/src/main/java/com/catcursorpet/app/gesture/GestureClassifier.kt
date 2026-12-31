package com.catcursorpet.app.gesture

/** Touch kinds sent to `nativeTouch` (contract A3). */
enum class Kind(val code: Int) { DOWN(0), MOVE(1), UP(2), CANCEL(3), LONG(4) }

/** Touch targets sent to `nativeTouch` (contract A3). */
enum class Target(val code: Int) { CAT(1), YARN(2), PLAY(3) }

sealed interface GestureOut {
    /** One call for `nativeTouch`; x, y are `rawX/rawY` in physical px. */
    data class Touch(val kind: Kind, val x: Float, val y: Float, val target: Target) : GestureOut

    /** A second tap on a cat within the double-tap timeout: nothing goes to the engine, the service starts play mode. */
    data class DoubleTap(val x: Float, val y: Float) : GestureOut
}

/**
 * Classifies one window's finger events into DOWN / MOVE / UP / CANCEL / LONG and double taps (contract A3). One
 * instance per window (it remembers the last tap). Pure Kotlin: times come from the caller (any monotonic ms clock),
 * and the caller calls [onTimer] at [longPressDueAt].
 *
 * A move counts once the finger is farther than [touchSlopPx] from the DOWN point (strictly). A long press fires when
 * the finger is still within the slop [longPressMs] after the DOWN. A tap is an UP with neither; a second DOWN on a
 * CAT within [doubleTapTimeoutMs] (inclusive) and [doubleTapSlopPx] of the first tap's UP is a double tap.
 */
class GestureClassifier(
    private val target: Target,
    private val touchSlopPx: Float,
    private val doubleTapSlopPx: Float,
    private val doubleTapTimeoutMs: Long,
    private val longPressMs: Long,
) {
    private var down = false
    private var downX = 0f
    private var downY = 0f
    private var downAt = 0L
    private var moved = false
    private var longFired = false
    private var swallowed = false
    private var lastTapAt = NONE
    private var lastTapX = 0f
    private var lastTapY = 0f

    /** When to call [onTimer] for the pending long press, or null when none is pending. */
    val longPressDueAt: Long?
        get() = if (down && !moved && !longFired && !swallowed) downAt + longPressMs else null

    fun onDown(x: Float, y: Float, t: Long): List<GestureOut> {
        down = true; downX = x; downY = y; downAt = t; moved = false; longFired = false; swallowed = false
        if (target == Target.CAT && lastTapAt != NONE && t - lastTapAt <= doubleTapTimeoutMs &&
            dist(x, y, lastTapX, lastTapY) <= doubleTapSlopPx
        ) {
            swallowed = true
            lastTapAt = NONE
            return listOf(GestureOut.DoubleTap(x, y))
        }
        lastTapAt = NONE
        return listOf(GestureOut.Touch(Kind.DOWN, x, y, target))
    }

    fun onMove(x: Float, y: Float): List<GestureOut> {
        if (!down || swallowed) return emptyList()
        if (!moved && dist(x, y, downX, downY) > touchSlopPx) moved = true
        return listOf(GestureOut.Touch(Kind.MOVE, x, y, target))
    }

    fun onUp(x: Float, y: Float, t: Long): List<GestureOut> {
        if (!down) return emptyList()
        down = false
        if (swallowed) return emptyList()
        if (!moved && !longFired) { lastTapAt = t; lastTapX = x; lastTapY = y }
        return listOf(GestureOut.Touch(Kind.UP, x, y, target))
    }

    fun onCancel(x: Float, y: Float): List<GestureOut> {
        if (!down) return emptyList()
        down = false
        lastTapAt = NONE
        if (swallowed) return emptyList()
        return listOf(GestureOut.Touch(Kind.CANCEL, x, y, target))
    }

    /** The long-press timer fired at time [t]; [x], [y] is where the finger is now. */
    fun onTimer(x: Float, y: Float, t: Long): List<GestureOut> {
        val due = longPressDueAt ?: return emptyList()
        if (t < due) return emptyList()
        longFired = true
        return listOf(GestureOut.Touch(Kind.LONG, x, y, target))
    }

    private fun dist(ax: Float, ay: Float, bx: Float, by: Float): Float = kotlin.math.hypot(ax - bx, ay - by)

    private companion object {
        const val NONE = Long.MIN_VALUE
    }
}
