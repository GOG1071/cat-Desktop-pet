package com.catcursorpet.app.service

import android.os.Handler
import android.os.Looper

/** What the service tells the settings screen (same process). Listeners always run on the main thread. */
object PetState {
    @Volatile var running = false
        private set
    @Volatile var soundUnavailable = false
        private set

    private val main = Handler(Looper.getMainLooper())
    private val listeners = mutableSetOf<() -> Unit>()

    fun set(running: Boolean = this.running, soundUnavailable: Boolean = this.soundUnavailable) {
        this.running = running
        this.soundUnavailable = soundUnavailable
        main.post { listeners.toList().forEach { it() } }
    }

    fun addListener(l: () -> Unit) { listeners += l }
    fun removeListener(l: () -> Unit) { listeners -= l }
}
