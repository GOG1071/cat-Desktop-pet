package com.catcursorpet.app.service

import android.content.Context
import android.os.Build
import android.os.PerformanceHintManager
import android.annotation.SuppressLint

/**
 * An ADPF (Android Dynamic Performance Framework) hint session over the render thread and the replay thread: tells the
 * scheduler the frame's target duration and how long the frame really took, so it can raise the CPU clock or move the
 * threads to the big cores (they otherwise sit on the little ones). API 31+; [create] returns null below that or when the
 * device has no hint support. Every call is on the render thread and allocates nothing.
 */
@SuppressLint("NewApi") // an instance exists only after create() checked the SDK level
class PerfHint private constructor(private val session: PerformanceHintManager.Session, private var targetNs: Long) {
    /** Reports one drawn frame's duration (the critical path, ms). */
    fun report(actualMs: Double) {
        session.reportActualWorkDuration((actualMs * NS_PER_MS).toLong().coerceAtLeast(1L))
    }

    /** The frame interval changed (the governor stepped, or the refresh rate / fps cap did); no-op when equal. */
    fun setTarget(targetMs: Double) {
        val ns = (targetMs * NS_PER_MS).toLong().coerceAtLeast(1L)
        if (ns == targetNs) return
        targetNs = ns
        session.updateTargetWorkDuration(ns)
    }

    fun close() = session.close()

    companion object {
        private const val NS_PER_MS = 1_000_000.0

        /** A session for [tids] with a [targetMs] target, or null (logged once) when the device does not support it. */
        fun create(context: Context, tids: IntArray, targetMs: Double): PerfHint? {
            if (Build.VERSION.SDK_INT < Build.VERSION_CODES.S) {
                CatLog.line("perf hint: unsupported (API ${Build.VERSION.SDK_INT} < 31)")
                return null
            }
            val targetNs = (targetMs * NS_PER_MS).toLong().coerceAtLeast(1L)
            val session = try {
                context.getSystemService(PerformanceHintManager::class.java)?.createHintSession(tids, targetNs)
            } catch (e: RuntimeException) {
                CatLog.line("perf hint: createHintSession failed: $e")
                null
            }
            CatLog.line(if (session == null) "perf hint: unsupported (no session)" else "perf hint: session created tids=${tids.joinToString()} target=${"%.1f".format(targetMs)}ms")
            return session?.let { PerfHint(it, targetNs) }
        }
    }
}
