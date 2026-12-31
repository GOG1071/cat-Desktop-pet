package com.catcursorpet.app

import com.catcursorpet.app.gesture.GestureClassifier
import com.catcursorpet.app.gesture.GestureOut
import com.catcursorpet.app.gesture.Kind
import com.catcursorpet.app.gesture.Target
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class GestureClassifierTest {
    private val slop = 8f
    private fun cat(target: Target = Target.CAT) = GestureClassifier(target, slop, 100f, 300, 500)
    private fun kinds(o: List<GestureOut>) = o.map { (it as? GestureOut.Touch)?.kind ?: "double" }

    @Test fun tapIsDownThenUpWithNoLong() {
        val g = cat()
        assertEquals(listOf(Kind.DOWN), kinds(g.onDown(10f, 10f, 0)))
        assertEquals(listOf(Kind.UP), kinds(g.onUp(10f, 10f, 80)))
        assertNull(g.longPressDueAt)
    }

    @Test fun longPressFiresAtTheThresholdNotBefore() {
        val g = cat()
        g.onDown(10f, 10f, 1000)
        assertEquals(1500L, g.longPressDueAt)
        assertEquals(emptyList<GestureOut>(), g.onTimer(10f, 10f, 1499))
        assertEquals(listOf(Kind.LONG), kinds(g.onTimer(10f, 10f, 1500)))
        assertNull(g.longPressDueAt)
    }

    @Test fun moveWithinSlopKeepsTheLongPressMoveBeyondCancelsIt() {
        val g = cat()
        g.onDown(0f, 0f, 0)
        g.onMove(8f, 0f)
        assertEquals(500L, g.longPressDueAt)
        g.onMove(8.1f, 0f)
        assertNull(g.longPressDueAt)
        assertEquals(emptyList<GestureOut>(), g.onTimer(8.1f, 0f, 600))
    }

    @Test fun everyMoveGoesToTheEngine() {
        val g = cat(Target.YARN)
        g.onDown(0f, 0f, 0)
        assertEquals(listOf(Kind.MOVE), kinds(g.onMove(50f, 0f)))
        assertEquals(listOf(Kind.MOVE), kinds(g.onMove(60f, 0f)))
    }

    @Test fun secondTapOnACatWithinTimeoutIsADoubleTapAndSendsNothingElse() {
        val g = cat()
        g.onDown(10f, 10f, 0); g.onUp(10f, 10f, 50)
        assertEquals(listOf("double"), kinds(g.onDown(12f, 10f, 350)))   // 300 ms after the first UP: inclusive
        assertEquals(emptyList<GestureOut>(), g.onMove(12f, 30f))
        assertEquals(emptyList<GestureOut>(), g.onUp(12f, 30f, 400))
    }

    @Test fun secondTapAfterTheTimeoutIsAnOrdinaryDown() {
        val g = cat()
        g.onDown(10f, 10f, 0); g.onUp(10f, 10f, 50)
        assertEquals(listOf(Kind.DOWN), kinds(g.onDown(10f, 10f, 351)))
    }

    @Test fun dragIsNotATapSoNoDoubleTapFollows() {
        val g = cat()
        g.onDown(0f, 0f, 0); g.onMove(50f, 0f); g.onUp(50f, 0f, 50)
        assertEquals(listOf(Kind.DOWN), kinds(g.onDown(50f, 0f, 100)))
    }

    @Test fun doubleTapIsForCatsOnly() {
        val g = cat(Target.YARN)
        g.onDown(10f, 10f, 0); g.onUp(10f, 10f, 50)
        assertEquals(listOf(Kind.DOWN), kinds(g.onDown(10f, 10f, 100)))
    }
}
