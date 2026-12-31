package com.catcursorpet.app

import com.catcursorpet.app.service.FrameGovernor
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class FrameGovernorTest {
    private fun governor(hz: Float, cap: Int) = FrameGovernor(10.0).also { it.configure(hz, cap) }

    @Test fun theLadderIsExactDivisorsOfTheDisplayRateDownToTheFloor() {
        assertEquals(listOf(1, 2, 3), FrameGovernor.buildLadder(60, 60).toList())
        assertEquals(listOf(2, 3), FrameGovernor.buildLadder(60, 30).toList())
        assertEquals(listOf(4), FrameGovernor.buildLadder(60, 15).toList())
        assertEquals(listOf(2, 3), FrameGovernor.buildLadder(90, 60).toList())
        assertEquals(listOf(2, 3, 4, 5, 6), FrameGovernor.buildLadder(120, 60).toList())
    }

    @Test fun overBudgetFramesStepDownAndHeadroomStepsBackUpOnlyAfterALongRun() {
        val g = governor(60f, 60)
        assertEquals(60.0, g.fps, 0.01)
        // 60 fps budget = 10 ms * 16.7 / 33.3 = 5 ms; 8 ms frames are over it.
        var changed = false
        repeat(12) { changed = g.record(8.0) }
        assertTrue(changed); assertEquals(30.0, g.fps, 0.01)
        // At 30 fps the budget is 10 ms: 8 ms is fine and must not step down again.
        repeat(100) { assertFalse(g.record(8.0)) }
        assertEquals(30.0, g.fps, 0.01)
        // 3 ms is under 70% of the 60 fps budget (3.5 ms): back up after 90 frames, not before.
        g.resetSamples()
        repeat(89) { assertFalse(g.record(3.0)) }
        assertTrue(g.record(3.0)); assertEquals(60.0, g.fps, 0.01)
    }

    @Test fun reconfiguringWithTheSameRateAndCapKeepsTheLevel() {
        val g = governor(60f, 60)
        repeat(12) { g.record(8.0) }
        assertFalse(g.configure(60f, 60)); assertEquals(30.0, g.fps, 0.01)
        assertTrue(g.configure(60f, 30)); assertEquals(30.0, g.fps, 0.01)
    }
}
