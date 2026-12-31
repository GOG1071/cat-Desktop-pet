package com.catcursorpet.app.service

import android.content.Context
import android.graphics.PixelFormat
import android.os.Handler
import android.os.SystemClock
import android.view.Gravity
import android.view.MotionEvent
import android.view.Surface
import android.view.SurfaceHolder
import android.view.SurfaceView
import android.view.ViewConfiguration
import android.view.WindowManager
import android.widget.FrameLayout
import android.widget.TextView
import com.catcursorpet.app.R
import com.catcursorpet.app.Tuning
import com.catcursorpet.app.engine.NativeEngine
import com.catcursorpet.app.gesture.GestureClassifier
import com.catcursorpet.app.gesture.GestureOut
import com.catcursorpet.app.gesture.Kind
import com.catcursorpet.app.gesture.Target
import kotlin.math.abs
import kotlin.math.ceil
import kotlin.math.floor
import kotlin.math.min

/**
 * The window model of contract A4: one small touchable `TYPE_APPLICATION_OVERLAY` window per cat and per yarn ball
 * (window id = [NativeEngine.nativeStep] record id: cat `i` is `2*i`, its yarn `2*i + 1`), plus the play-mode layer.
 * Everything here runs on the render thread, which therefore owns the views (their touch events arrive on it too).
 *
 * @param touch called for every classified touch: (kind, rawX, rawY, target)
 * @param onDoubleTap a second tap on a cat (A3): the service starts play mode
 * @param onPlayStopped the play layer was removed (chip tap)
 */
class OverlayWindows(
    private val context: Context,
    private val handler: Handler,
    private val tuning: Tuning,
    private val density: Float,
    private val touch: (Kind, Float, Float, Target) -> Unit,
    private val onDoubleTap: () -> Unit,
    private val onPlayTouch: () -> Unit,
    private val onPlayStopped: () -> Unit,
) {
    private val wm = context.getSystemService(Context.WINDOW_SERVICE) as WindowManager
    private val vc = ViewConfiguration.get(context)
    private val marginPx = tuning.windowMarginDp * density
    private var bufferScale = min(1f, tuning.renderScaleCap / density)
    private val windows = linkedMapOf<Int, Win>()
    private var play: PlayLayer? = null

    private class Win(
        val id: Int,
        val root: FrameLayout,
        val surfaceView: SurfaceView,
        val lp: WindowManager.LayoutParams,
        val classifier: GestureClassifier,
    ) {
        @Volatile var ready = false
        /** Bumped on every new or changed Surface; the engine redraws a window whose value differs. */
        @Volatile var gen = 0
        var longPress: Runnable? = null
        var lastX = 0f
        var lastY = 0f
    }

    private class PlayLayer(val root: FrameLayout, val classifier: GestureClassifier) {
        var longPress: Runnable? = null
        var lastX = 0f
        var lastY = 0f
    }

    val windowCount get() = windows.size + (if (play != null) 1 else 0)
    val playing get() = play != null

    /** Adds, removes and (with hysteresis) moves the windows to match the records `[id, x0, y0, x1, y1] * count`. */
    fun sync(records: FloatArray, count: Int) {
        val before = windowCount
        val seen = HashSet<Int>()
        for (i in 0 until count) {
            val o = i * NativeEngine.RECORD_FLOATS
            val id = records[o].toInt()
            seen += id
            place(id, records[o + 1], records[o + 2], records[o + 3], records[o + 4])
        }
        windows.keys.filter { it !in seen }.forEach { remove(it) }
        if (windowCount != before) CatLog.line("windows n=$windowCount")
    }

    /** Calls [draw] for every window whose surface exists, with the window's left/top in screen px and its surface generation. */
    fun forEachReady(draw: (id: Int, surface: Surface, left: Int, top: Int, gen: Int) -> Unit) {
        for (w in windows.values) {
            if (w.ready && w.surfaceView.holder.surface.isValid) draw(w.id, w.surfaceView.holder.surface, w.lp.x, w.lp.y, w.gen)
        }
    }

    fun removeAll() {
        val before = windowCount
        stopPlay(notify = false)
        windows.keys.toList().forEach { remove(it) }
        if (windowCount != before) CatLog.line("windows n=$windowCount")
    }

    /** Full-screen transparent layer under the cats that takes every touch, plus the "Stop playing" chip (A4). */
    fun startPlay() {
        if (play != null) return
        val root = FrameLayout(context)
        val chip = TextView(context).apply {
            setText(R.string.stop_playing)
            setTextColor(context.getColor(R.color.chip_text))
            setBackgroundResource(R.drawable.chip_bg)
            val h = (16 * density).toInt(); val v = (10 * density).toInt()
            setPadding(h, v, h, v)
            setOnClickListener { stopPlay(notify = true) }
        }
        root.addView(chip, FrameLayout.LayoutParams(
            FrameLayout.LayoutParams.WRAP_CONTENT, FrameLayout.LayoutParams.WRAP_CONTENT,
            Gravity.BOTTOM or Gravity.CENTER_HORIZONTAL,
        ).apply { bottomMargin = (48 * density).toInt() })
        val layer = PlayLayer(root, classifier(Target.PLAY))
        root.setOnTouchListener { _, e -> onPlayEvent(layer, e); true }
        val lp = baseParams(WindowManager.LayoutParams.MATCH_PARENT, WindowManager.LayoutParams.MATCH_PARENT)
        lp.gravity = Gravity.TOP or Gravity.START
        wm.addView(root, lp)
        play = layer
        // A later-added window sits above, so the cats are re-added over the layer (the crate redraws on a new surface).
        val ids = windows.keys.toList()
        ids.forEach { id -> windows[id]?.let { w -> wm.removeView(w.root); w.ready = false; wm.addView(w.root, w.lp) } }
        CatLog.line("windows n=$windowCount")
    }

    fun stopPlay(notify: Boolean) {
        val layer = play ?: return
        play = null
        layer.longPress?.let { handler.removeCallbacks(it) }
        wm.removeView(layer.root)
        CatLog.line("windows n=$windowCount")
        if (notify) onPlayStopped()
    }

    /** The governor's render-scale cap (A4): every buffer is re-fixed at the new size, the compositor scales it to the window. */
    fun setRenderScaleCap(cap: Float) {
        val scale = min(1f, cap / density)
        if (scale == bufferScale) return
        bufferScale = scale
        for (w in windows.values) w.surfaceView.holder.setFixedSize(bufferSize(w.lp.width), bufferSize(w.lp.height))
    }

    private fun place(id: Int, x0: Float, y0: Float, x1: Float, y1: Float) {
        val boxW = ceil(x1 - x0 + 2 * marginPx).toInt()
        val boxH = ceil(y1 - y0 + 2 * marginPx).toInt()
        val win = windows[id]
        if (win == null) {
            val (w, h) = if (id % 2 == 0) boxW to boxH else growYarn(boxW) to growYarn(boxH)
            val created = create(id, w, h)
            created.lp.x = floor(x0 - marginPx).toInt()
            created.lp.y = floor(y0 - marginPx).toInt()
            windows[id] = created
            wm.addView(created.root, created.lp)
            return
        }
        val lp = win.lp
        val (w, h) = stableSize(id, boxW, boxH, lp.width, lp.height)
        val slack = marginPx / 2
        val inside = x0 >= lp.x + slack && x1 <= lp.x + lp.width - slack && y0 >= lp.y + slack && y1 <= lp.y + lp.height - slack
        if (inside && lp.width == w && lp.height == h) return
        lp.x = floor(x0 - marginPx).toInt(); lp.y = floor(y0 - marginPx).toInt()
        if (lp.width != w || lp.height != h) {
            lp.width = w; lp.height = h
            win.surfaceView.holder.setFixedSize(bufferSize(w), bufferSize(h))
        }
        wm.updateViewLayout(win.root, lp)
    }

    /**
     * The window size to use for a record box of [boxW] x [boxH]. A cat's box is constant (CAT_BOX x scale x density),
     * so only a rounding flip of a pixel or two is absorbed; a real change (scale, density) passes. The yarn box
     * follows the ball and its tail, so the window only grows (with headroom) and never shrinks while it exists.
     */
    private fun stableSize(id: Int, boxW: Int, boxH: Int, curW: Int, curH: Int): Pair<Int, Int> =
        if (id % 2 == 0) {
            if (abs(boxW - curW) <= SIZE_TOLERANCE_PX && abs(boxH - curH) <= SIZE_TOLERANCE_PX) curW to curH else boxW to boxH
        } else {
            (if (boxW <= curW) curW else growYarn(boxW)) to (if (boxH <= curH) curH else growYarn(boxH))
        }

    private fun growYarn(needed: Int) = ceil(needed * YARN_HEADROOM).toInt()

    private fun bufferSize(px: Int) = ceil(px * bufferScale).toInt().coerceAtLeast(1)

    private fun create(id: Int, w: Int, h: Int): Win {
        val sv = SurfaceView(context).apply {
            setZOrderOnTop(true)
            holder.setFormat(PixelFormat.RGBA_8888)
            holder.setFixedSize(bufferSize(w), bufferSize(h))
        }
        val root = FrameLayout(context).apply { addView(sv, FrameLayout.LayoutParams(-1, -1)) }
        val target = if (id % 2 == 0) Target.CAT else Target.YARN
        val win = Win(id, root, sv, baseParams(w, h).apply { gravity = Gravity.TOP or Gravity.START }, classifier(target))
        sv.holder.addCallback(object : SurfaceHolder.Callback {
            override fun surfaceCreated(holder: SurfaceHolder) { win.gen++; win.ready = true }
            override fun surfaceChanged(holder: SurfaceHolder, format: Int, width: Int, height: Int) { win.gen++; win.ready = true }
            override fun surfaceDestroyed(holder: SurfaceHolder) { win.ready = false }
        })
        root.setOnTouchListener { _, e -> onWindowEvent(win, e); true }
        return win
    }

    private fun remove(id: Int) {
        val win = windows.remove(id) ?: return
        win.longPress?.let { handler.removeCallbacks(it) }
        win.ready = false
        wm.removeView(win.root)
    }

    private fun baseParams(w: Int, h: Int) = WindowManager.LayoutParams(
        w, h, WindowManager.LayoutParams.TYPE_APPLICATION_OVERLAY,
        WindowManager.LayoutParams.FLAG_NOT_FOCUSABLE or WindowManager.LayoutParams.FLAG_LAYOUT_NO_LIMITS,
        PixelFormat.TRANSLUCENT,
    )

    private fun classifier(target: Target) = GestureClassifier(
        target, vc.scaledTouchSlop.toFloat(), vc.scaledDoubleTapSlop.toFloat(),
        ViewConfiguration.getDoubleTapTimeout().toLong(), tuning.longPressMs,
    )

    // rawX/rawY, never view-relative: a window may move during the gesture (A3).
    private fun onWindowEvent(win: Win, e: MotionEvent) {
        win.lastX = e.rawX; win.lastY = e.rawY
        val outs = feed(win.classifier, e)
        dispatch(outs)
        armLongPress(win.classifier, { win.longPress }, { win.longPress = it }) { win.lastX to win.lastY }
    }

    private fun onPlayEvent(layer: PlayLayer, e: MotionEvent) {
        layer.lastX = e.rawX; layer.lastY = e.rawY
        dispatch(feed(layer.classifier, e))
        armLongPress(layer.classifier, { layer.longPress }, { layer.longPress = it }) { layer.lastX to layer.lastY }
    }

    private fun feed(c: GestureClassifier, e: MotionEvent): List<GestureOut> {
        val t = e.eventTime
        return when (e.actionMasked) {
            MotionEvent.ACTION_DOWN -> c.onDown(e.rawX, e.rawY, t)
            MotionEvent.ACTION_MOVE -> c.onMove(e.rawX, e.rawY)
            MotionEvent.ACTION_UP -> c.onUp(e.rawX, e.rawY, t)
            MotionEvent.ACTION_CANCEL -> c.onCancel(e.rawX, e.rawY)
            else -> emptyList()
        }
    }

    private fun armLongPress(
        c: GestureClassifier, get: () -> Runnable?, set: (Runnable?) -> Unit, pos: () -> Pair<Float, Float>,
    ) {
        get()?.let { handler.removeCallbacks(it) }
        set(null)
        val due = c.longPressDueAt ?: return
        val r = Runnable {
            set(null)
            val (x, y) = pos()
            dispatch(c.onTimer(x, y, SystemClock.uptimeMillis()))
        }
        set(r)
        handler.postAtTime(r, due)
    }

    private fun dispatch(outs: List<GestureOut>) {
        for (o in outs) {
            onPlayTouch()
            when (o) {
                is GestureOut.Touch -> touch(o.kind, o.x, o.y, o.target)
                is GestureOut.DoubleTap -> { CatLog.line("touch kind=DOUBLE target=CAT"); onDoubleTap() }
            }
        }
    }

    private companion object {
        /** A cat window ignores a size change of this many px or fewer (float rounding of the same box). */
        const val SIZE_TOLERANCE_PX = 2
        /** The yarn window grows to this multiple of the box it needs, so a bouncing ball rarely resizes it. */
        const val YARN_HEADROOM = 1.25f
    }
}
