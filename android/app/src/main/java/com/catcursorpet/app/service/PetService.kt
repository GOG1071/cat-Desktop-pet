package com.catcursorpet.app.service

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.SharedPreferences
import android.content.pm.ServiceInfo
import android.content.res.Configuration
import android.hardware.display.DisplayManager
import android.os.Build
import android.os.Handler
import android.os.HandlerThread
import android.os.IBinder
import android.os.PowerManager
import android.os.Process
import android.os.SystemClock
import android.provider.Settings
import android.util.DisplayMetrics
import android.util.Log
import android.view.Display
import android.view.Surface
import androidx.core.app.NotificationCompat
import androidx.core.content.ContextCompat
import androidx.preference.PreferenceManager
import com.catcursorpet.app.R
import com.catcursorpet.app.SettingsMapping
import com.catcursorpet.app.Tuning
import com.catcursorpet.app.engine.NativeEngine
import com.catcursorpet.app.gesture.Kind
import com.catcursorpet.app.gesture.Target
import com.catcursorpet.app.ui.MainActivity

/**
 * The `specialUse` foreground service that owns the engine, the windows, the frame loop and the sound (contract A5).
 * Intents arrive on the main thread and are forwarded to ONE render thread: every engine call (`h`), every window
 * and every Choreographer callback lives there (contract A2).
 */
class PetService : Service() {
    private lateinit var thread: HandlerThread
    private lateinit var handler: Handler
    private lateinit var prefs: SharedPreferences
    private lateinit var tuning: Tuning

    // Render-thread state.
    private var engine = 0L
    private var audio = 0L
    private var sound: SoundOut? = null
    private var windows: OverlayWindows? = null
    /** The draw path in force: tuning `renderer`, or `cpu` after the hardware canvas failed. */
    private var renderer = ""
    private var canvas: CanvasReplayer? = null
    private var loop: FrameLoop? = null
    private var governor: FrameGovernor? = null
    /** ADPF session over the render and replay threads (API 31+); null where unsupported. */
    private var hint: PerfHint? = null
    private var density = 1f
    private var hidden = false
    private var screenOn = true
    private var frames = 0L
    private var lastProbeMs = 0L
    private val records = FloatArray(MAX_WINDOWS * NativeEngine.RECORD_FLOATS)
    private val playIdle = Runnable { windows?.stopPlay(notify = true) }

    @Volatile private var hiddenForNotification = false

    private val prefsListener = SharedPreferences.OnSharedPreferenceChangeListener { _, _ ->
        handler.post { applyConfig() }
    }

    /** Adaptive refresh rates change the display rate at run time; the loop re-fits its divisors. */
    private val displayListener = object : DisplayManager.DisplayListener {
        override fun onDisplayAdded(displayId: Int) {}
        override fun onDisplayRemoved(displayId: Int) {}
        override fun onDisplayChanged(displayId: Int) {
            if (displayId == Display.DEFAULT_DISPLAY && engine != 0L) applyFps()
        }
    }

    private val receiver = object : BroadcastReceiver() {
        override fun onReceive(context: Context, intent: Intent) {
            when (intent.action) {
                Intent.ACTION_SCREEN_OFF -> { screenOn = false; updateActive() }
                Intent.ACTION_SCREEN_ON, Intent.ACTION_USER_PRESENT -> { screenOn = true; updateActive() }
                PowerManager.ACTION_POWER_SAVE_MODE_CHANGED -> applyFps()
            }
        }
    }

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onCreate() {
        super.onCreate()
        thread = HandlerThread("catpet-render", Process.THREAD_PRIORITY_DISPLAY).also { it.start() }
        handler = Handler(thread.looper)
        prefs = PreferenceManager.getDefaultSharedPreferences(this)
        val channel = NotificationChannel(CHANNEL, getString(R.string.notif_title), NotificationManager.IMPORTANCE_LOW)
        getSystemService(NotificationManager::class.java).createNotificationChannel(channel)
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        val action = intent?.action ?: ACTION_START
        if (action == ACTION_START) {
            // startForegroundService() demands startForeground() within seconds, so it comes before the engine starts.
            enterForeground(notification(hiddenForNotification))
        }
        handler.post { handle(action) }
        return START_NOT_STICKY
    }

    override fun onConfigurationChanged(newConfig: Configuration) {
        super.onConfigurationChanged(newConfig)
        handler.post { resize() }
    }

    override fun onDestroy() {
        handler.post { shutdown() }
        thread.quitSafely()
        super.onDestroy()
    }

    // ---- render thread --------------------------------------------------------------------------------------------

    private fun handle(action: String) {
        try {
            when (action) {
                ACTION_START -> start()
                ACTION_PLAY -> if (engine != 0L && !hidden) startPlay()
                ACTION_TOGGLE_HIDE -> if (engine != 0L) setHidden(!hidden)
                ACTION_STOP -> stop()
                else -> error("unknown action '$action'")
            }
        } catch (t: Throwable) {
            fail(t)
        }
    }

    private fun start() {
        if (engine != 0L) return
        check(Settings.canDrawOverlays(this)) { "the overlay permission is off" }
        tuning = assets.open(Tuning.ASSET).use { Tuning.parse(it.reader().readText()) }
        renderer = tuning.renderer
        val (w, h, d) = screen()
        density = d
        audio = runCatching { NativeEngine.nativeAudioCreate(SoundOut.SAMPLE_RATE) }
            .onFailure { CatLog.error("audio: nativeAudioCreate failed", it) }.getOrDefault(0L)
        engine = NativeEngine.nativeCreate(SystemClock.elapsedRealtime(), configJson(), w, h, d)
        canvas = if (renderer == "auto" || renderer == "canvas") CanvasReplayer(engine) else null
        windows = OverlayWindows(
            this, handler, tuning, d,
            touch = ::onTouch, onDoubleTap = ::startPlay, onPlayTouch = ::resetPlayIdle, onPlayStopped = ::playStopped,
        )
        governor = FrameGovernor(tuning.frameBudgetMs.toDouble(), tuning.renderScaleCap.toDouble(), scaleSteps = canvas == null)
        loop = FrameLoop(governor!!, onStep = ::applyRenderScale, critical = ::criticalPathMs, onFrame = ::onFrame)
        openHint()
        val filter = IntentFilter().apply {
            addAction(Intent.ACTION_SCREEN_OFF); addAction(Intent.ACTION_SCREEN_ON); addAction(Intent.ACTION_USER_PRESENT)
            addAction(PowerManager.ACTION_POWER_SAVE_MODE_CHANGED)
        }
        ContextCompat.registerReceiver(this, receiver, filter, null, handler, ContextCompat.RECEIVER_NOT_EXPORTED)
        prefs.registerOnSharedPreferenceChangeListener(prefsListener)
        getSystemService(DisplayManager::class.java).registerDisplayListener(displayListener, handler)
        screenOn = getSystemService(PowerManager::class.java).isInteractive
        hidden = false; hiddenForNotification = false
        PetState.set(running = true, soundUnavailable = false)
        CatLog.line("resize w=$w h=$h")
        applyFps()
        updateActive()
    }

    private fun stop() {
        shutdown()
        stopForeground(STOP_FOREGROUND_REMOVE)
        stopSelf()
    }

    /** An engine error (A2): remove the windows, show the PACK step 14 notification, stop. */
    private fun fail(t: Throwable) {
        CatLog.error("engine failed", t)
        shutdown()
        val reason = t.message ?: t.javaClass.simpleName
        val n = NotificationCompat.Builder(this, CHANNEL)
            .setSmallIcon(R.drawable.ic_cat)
            .setContentTitle(getString(R.string.app_name))
            .setContentText(getString(R.string.notif_error, reason))
            .setStyle(NotificationCompat.BigTextStyle().bigText(getString(R.string.notif_error, reason)))
            .setContentIntent(openApp())
            .setAutoCancel(true)
            .build()
        stopForeground(STOP_FOREGROUND_DETACH)
        getSystemService(NotificationManager::class.java).notify(NOTIFICATION_ID, n)
        stopSelf()
    }

    private fun shutdown() {
        loop?.stop(); loop = null; governor = null
        handler.removeCallbacks(playIdle)
        closeHint()
        canvas?.close(); canvas = null // finishes the queued replay before the Surfaces go
        windows?.removeAll(); windows = null
        sound?.stop(); sound = null
        if (engine != 0L) runCatching { NativeEngine.nativeDestroy(engine) }.onFailure { CatLog.error("destroy failed", it) }
        if (audio != 0L) runCatching { NativeEngine.nativeAudioDestroy(audio) }.onFailure { CatLog.error("audio destroy failed", it) }
        engine = 0L; audio = 0L
        prefs.unregisterOnSharedPreferenceChangeListener(prefsListener)
        runCatching { getSystemService(DisplayManager::class.java).unregisterDisplayListener(displayListener) }
        runCatching { unregisterReceiver(receiver) }
        PetState.set(running = false)
    }

    /** One frame; true when at least one window was drawn (the governor times only those). */
    private fun onFrame(nowMs: Double, dtMs: Double): Boolean {
        try {
            val e = engine
            val ws = windows ?: return false
            val n = NativeEngine.nativeStep(e, dtMs, nowMs, records)
            check(n in 0..MAX_WINDOWS) { "nativeStep returned $n window records" }
            ws.sync(records, n)
            var drew = false
            ws.forEachReady { id, surface, left, top, gen -> if (drawWindow(e, id, surface, left, top, gen)) drew = true }
            frames++
            if (frames % 30L == 0L) CatLog.line("frame n=$frames")
            if (com.catcursorpet.app.BuildConfig.DEBUG && nowMs - lastProbeMs >= 1000) {
                lastProbeMs = nowMs.toLong()
                CatLog.line("probe ${NativeEngine.nativeProbe(e)}")
            }
            return drew
        } catch (t: Throwable) {
            fail(t)
            return false
        }
    }

    /** Draws one window on the hardware canvas, or through the engine's own CPU/GPU path; true when it drew. */
    private fun drawWindow(e: Long, id: Int, surface: Surface, left: Int, top: Int, gen: Int): Boolean {
        val c = canvas ?: return NativeEngine.nativeRender(e, id, surface, left, top)
        return try {
            c.draw(surface, id, left, top, gen)
        } catch (u: CanvasUnavailable) {
            // Not silent: the reason is in logcat in release builds too. The engine redraws every window on the CPU path.
            Log.w("catpet", "catpet: hardware canvas unavailable, drawing with the CPU path: ${u.message}", u)
            closeHint() // its replay thread is about to end
            c.close() // the queued frames end before the CPU path draws on the same Surface
            canvas = null
            openHint()
            renderer = "cpu"
            NativeEngine.nativeConfig(e, """{"renderer":"cpu"}""")
            NativeEngine.nativeRender(e, id, surface, left, top)
        }
    }

    /**
     * The governor lowered or raised the render scale: the engine's `renderScaleCap` (the cat's px, its redraw cache) and
     * the windows' buffer size change together, on this thread, so the next frame draws at the new scale.
     */
    private fun applyRenderScale() {
        hint?.setTarget(governor?.frameIntervalMs ?: return)
        val cap = governor?.scaleCap ?: return
        try {
            NativeEngine.nativeConfig(engine, """{"renderScaleCap":$cap}""")
            windows?.setRenderScaleCap(cap.toFloat())
        } catch (t: Throwable) {
            fail(t)
        }
    }

    private fun onTouch(kind: Kind, x: Float, y: Float, target: Target) {
        if (kind != Kind.MOVE) CatLog.line("touch kind=${kind.name} target=${target.name}")
        NativeEngine.nativeTouch(engine, kind.code, x, y, target.code, SystemClock.uptimeMillis().toDouble())
    }

    private fun startPlay() {
        val ws = windows ?: return
        if (hidden) return
        ws.startPlay()
        CatLog.line("mode play=1")
        resetPlayIdle()
    }

    private fun resetPlayIdle() {
        handler.removeCallbacks(playIdle)
        if (windows?.playing == true) handler.postDelayed(playIdle, tuning.playIdleMs)
    }

    private fun playStopped() {
        handler.removeCallbacks(playIdle)
        CatLog.line("mode play=0")
    }

    private fun setHidden(on: Boolean) {
        hidden = on
        hiddenForNotification = on
        getSystemService(NotificationManager::class.java).notify(NOTIFICATION_ID, notification(on))
        if (on) windows?.removeAll()
        handler.removeCallbacks(playIdle)
        updateActive()
    }

    /** Frame loop and visibility follow "not hidden and screen on" (A5). */
    private fun updateActive() {
        val active = !hidden && screenOn
        NativeEngine.nativeVisible(engine, active)
        if (active) {
            loop?.start()
            if (sound == null && audio != 0L) startSound()
        } else {
            loop?.stop()
            sound?.stop(); sound = null
            if (hidden) windows?.removeAll()
        }
    }

    private fun startSound() {
        val s = SoundOut(audio)
        if (s.start()) sound = s else PetState.set(soundUnavailable = true)
    }

    private fun applyConfig() {
        if (engine == 0L) return
        try {
            NativeEngine.nativeConfig(engine, configJson())
            applyFps()
        } catch (t: Throwable) {
            fail(t)
        }
    }

    private fun applyFps() {
        val user = (prefs.getString(SettingsMapping.MAX_FPS, SettingsMapping.DEFAULT_FPS) ?: SettingsMapping.DEFAULT_FPS).toInt()
        val saver = getSystemService(PowerManager::class.java).isPowerSaveMode
        loop?.configure(refreshRate(), if (saver) minOf(user, tuning.batterySaverFps) else user)
        governor?.let { hint?.setTarget(it.frameIntervalMs) }
    }

    /** The governor's cost for a drawn frame (the pipeline's critical path); also the ADPF actual work duration. */
    private fun criticalPathMs(wallMs: Double): Double {
        val ms = canvas?.criticalPathMs(wallMs) ?: wallMs
        hint?.report(ms)
        return ms
    }

    /** Opens the hint session over this (render) thread and the replay thread, if there is one. Render thread. */
    private fun openHint() {
        val g = governor ?: return
        val tids = canvas?.let { intArrayOf(Process.myTid(), it.replayTid) } ?: intArrayOf(Process.myTid())
        hint = PerfHint.create(this, tids, g.frameIntervalMs)
    }

    private fun closeHint() {
        hint?.close(); hint = null
    }

    private fun refreshRate(): Float =
        getSystemService(DisplayManager::class.java).getDisplay(Display.DEFAULT_DISPLAY).refreshRate

    private fun resize() {
        if (engine == 0L) return
        try {
            val (w, h, d) = screen()
            density = d
            NativeEngine.nativeResize(engine, w, h, d)
            CatLog.line("resize w=$w h=$h")
        } catch (t: Throwable) {
            fail(t)
        }
    }

    private fun configJson() = SettingsMapping.toJson(
        prefs.all, tuning.maxExtraCats,
        mapOf("renderScaleCap" to (governor?.scaleCap ?: tuning.renderScaleCap.toDouble()), "followReleaseMs" to tuning.followReleaseMs, "renderer" to renderer),
    )

    @Suppress("DEPRECATION")
    private fun screen(): Triple<Int, Int, Float> {
        val dm = DisplayMetrics()
        getSystemService(DisplayManager::class.java).getDisplay(Display.DEFAULT_DISPLAY).getRealMetrics(dm)
        return Triple(dm.widthPixels, dm.heightPixels, dm.density)
    }

    // ---- notification ---------------------------------------------------------------------------------------------

    private fun enterForeground(n: Notification) {
        if (Build.VERSION.SDK_INT >= 34) startForeground(NOTIFICATION_ID, n, ServiceInfo.FOREGROUND_SERVICE_TYPE_SPECIAL_USE)
        else startForeground(NOTIFICATION_ID, n)
    }

    private fun notification(isHidden: Boolean): Notification = NotificationCompat.Builder(this, CHANNEL)
        .setSmallIcon(R.drawable.ic_cat)
        .setContentTitle(getString(R.string.notif_title))
        .setOngoing(true)
        .setOnlyAlertOnce(true)
        .setContentIntent(openApp())
        .addAction(0, getString(R.string.notif_play), actionIntent(ACTION_PLAY))
        .addAction(0, getString(if (isHidden) R.string.notif_show else R.string.notif_hide), actionIntent(ACTION_TOGGLE_HIDE))
        .addAction(0, getString(R.string.notif_stop), actionIntent(ACTION_STOP))
        .build()

    private fun actionIntent(action: String): PendingIntent = PendingIntent.getService(
        this, action.hashCode(), Intent(this, PetService::class.java).setAction(action),
        PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
    )

    private fun openApp(): PendingIntent = PendingIntent.getActivity(
        this, 0, Intent(this, MainActivity::class.java), PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
    )

    companion object {
        const val ACTION_START = "com.catcursorpet.app.action.START"
        const val ACTION_PLAY = "com.catcursorpet.app.action.PLAY"
        const val ACTION_TOGGLE_HIDE = "com.catcursorpet.app.action.TOGGLE_HIDE"
        const val ACTION_STOP = "com.catcursorpet.app.action.STOP"

        private const val CHANNEL = "pet"
        private const val NOTIFICATION_ID = 1
        /** 4 cats (main + 3 extras at most, A8) x (cat window + yarn window). */
        private const val MAX_WINDOWS = 8
    }
}
