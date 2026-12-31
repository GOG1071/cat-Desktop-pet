package com.catcursorpet.app

import org.json.JSONObject

/** The numbers of `assets/tuning.json` (contract A8). Every key is required: a missing one throws, no literal fallback. */
data class Tuning(
    val windowMarginDp: Float,
    val followReleaseMs: Long,
    val playIdleMs: Long,
    val longPressMs: Long,
    val batterySaverFps: Int,
    val frameBudgetMs: Float,
    val renderScaleCap: Float,
    /** `auto` (= `canvas`), `canvas` (Android hardware canvas, CPU fallback if it cannot lock), `gpu` (vello on Vulkan) or `cpu` (tiny-skia). */
    val renderer: String,
    val maxExtraCats: Int,
) {
    companion object {
        const val ASSET = "tuning.json"

        fun parse(json: String): Tuning {
            val o = JSONObject(json)
            return Tuning(
                windowMarginDp = o.getDouble("windowMarginDp").toFloat(),
                followReleaseMs = o.getLong("followReleaseMs"),
                playIdleMs = o.getLong("playIdleMs"),
                longPressMs = o.getLong("longPressMs"),
                batterySaverFps = o.getInt("batterySaverFps"),
                frameBudgetMs = o.getDouble("frameBudgetMs").toFloat(),
                renderScaleCap = o.getDouble("renderScaleCap").toFloat(),
                renderer = o.getString("renderer"),
                maxExtraCats = o.getInt("maxExtraCats"),
            )
        }
    }
}
