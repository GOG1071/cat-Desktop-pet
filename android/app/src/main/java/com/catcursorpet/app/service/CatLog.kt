package com.catcursorpet.app.service

import android.util.Log
import com.catcursorpet.app.BuildConfig

/** The `catpet` log lines of contract A5: debug builds only (`device-smoke.sh` reads them). */
object CatLog {
    private const val TAG = "catpet"

    fun line(msg: String) {
        if (BuildConfig.DEBUG) Log.i(TAG, "catpet: $msg")
    }

    fun error(msg: String, t: Throwable? = null) {
        Log.e(TAG, "catpet: $msg", t)
    }
}
