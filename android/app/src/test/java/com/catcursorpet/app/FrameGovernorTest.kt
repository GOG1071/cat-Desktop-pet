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
        repeat(45) { changed = g.record(8.0) }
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
        repeat(45) { g.record(8.0) }
        assertFalse(g.configure(60f, 60)); assertEquals(30.0, g.fps, 0.01)
        assertTrue(g.configure(60f, 30)); assertEquals(30.0, g.fps, 0.01)
    }

    @Test fun aShortSpikeDoesNotStepDownButASustainedOverrunDoes() {
        val g = governor(60f, 60)
        repeat(44) { assertFalse(g.record(30.0)) }
        assertEquals(60.0, g.fps, 0.01)
        assertTrue(g.record(30.0)); assertEquals(30.0, g.fps, 0.01)
    }

    @Test fun theRenderScaleStepsDownBeforeTheFrameRateAndTheLogKeepsTheCost() {
        val g = FrameGovernor(10.0, 1.5).also { it.configure(60f, 30) }
        assertEquals(1.5, g.scaleCap, 1e-9); assertEquals(30.0, g.fps, 0.01)
        repeat(45) { g.record(30.0) }
        assertEquals(1.25, g.scaleCap, 1e-9); assertEquals(30.0, g.fps, 0.01); assertEquals(30.0, g.lastStepCostMs, 0.01)
        repeat(45) { g.record(30.0) }
        assertEquals(1.0, g.scaleCap, 1e-9); assertEquals(30.0, g.fps, 0.01)
        repeat(45) { g.record(30.0) }
        assertEquals(1.0, g.scaleCap, 1e-9); assertEquals(20.0, g.fps, 0.01)
        // Plenty of headroom: the frame rate comes back first, then the scale, each after a long run.
        repeat(90) { g.record(2.0) }
        assertEquals(30.0, g.fps, 0.01); assertEquals(1.0, g.scaleCap, 1e-9)
        repeat(90) { g.record(2.0) }
        assertEquals(1.25, g.scaleCap, 1e-9)
    }

    @Test fun aCapAtOrUnderTheFloorHasNoScaleSteps() {
        val g = FrameGovernor(10.0, 1.0).also { it.configure(60f, 30) }
        repeat(45) { g.record(30.0) }
        assertEquals(1.0, g.scaleCap, 1e-9); assertEquals(20.0, g.fps, 0.01)
    }
}
