package com.catcursorpet.app

import org.json.JSONObject

/**
 * SharedPreferences -> engine config JSON (contract A6). Only the A6 "shown" keys go to the engine; every other
 * engine setting keeps `Settings::default()` on the Rust side. Pure Kotlin so a JVM test can pin it.
 */
object SettingsMapping {
    /** Coat keys and the words of the desktop panel (`electron/panel.html:235-256`), in the panel's order. */
    val COATS: List<Pair<String, String>> = listOf(
        "kitsune" to "Kitsune", "mochi" to "Fold Mochi", "calico" to "Bobtail Calico", "ragdoll" to "Ragdoll",
        "shorthair" to "Shorthair", "galaxy" to "Galaxy", "siamese" to "Siamese", "mainecoon" to "Maine Coon",
        "russianblue" to "Russian Blue", "tortie" to "Tortie", "sakura" to "Sakura", "aurora" to "Aurora",
        "goldkitsune" to "Golden Kitsune", "gingertux" to "Ginger Tux",
        "black" to "Black", "orange" to "Orange", "white" to "White", "grey" to "Grey", "cream" to "Cream",
        "tuxedo" to "Tux", "silvertabby" to "Silver", "chocolate" to "Choc",
    )

    const val COAT = "coat"
    const val SCALE = "scale"
    const val SOUND = "sound"
    const val SOUND_VOLUME = "soundVolume"
    const val YARN_ENABLED = "yarnEnabled"
    const val MODE = "mode"
    const val REACT_CLICKS = "reactClicks"
    const val SHOW_OUTLINE = "showOutline"
    const val SHOW_SHADOW = "showShadow"
    const val MAX_FPS = "maxFps"
    const val EXTRA_CATS = "extraCats"

    /** Every key the engine config carries, in order. */
    val KEYS = listOf(COAT, SCALE, SOUND, SOUND_VOLUME, YARN_ENABLED, MODE, REACT_CLICKS, SHOW_OUTLINE, SHOW_SHADOW, MAX_FPS, EXTRA_CATS)

    // Android defaults (A6): scale 0.5, mode roam, maxFps 30; the rest = desktop `Settings::default()` (rust/src/config.rs:164).
    const val DEFAULT_COAT = "kitsune"
    const val DEFAULT_SCALE = "0.5"
    const val DEFAULT_SOUND = true
    const val DEFAULT_VOLUME_PERCENT = 75
    const val DEFAULT_YARN = true
    const val DEFAULT_MODE = "roam"
    const val DEFAULT_REACT_CLICKS = true
    const val DEFAULT_OUTLINE = false
    const val DEFAULT_SHADOW = false
    const val DEFAULT_FPS = "30"
    const val DEFAULT_EXTRA_CATS = 0

    /**
     * Builds the config from the raw preference values. An absent key takes its default; a value of the wrong type
     * throws (no silent fallback). `extraCats` holds a count (Int), clamped to [maxExtraCats].
     */
    fun toConfig(prefs: Map<String, *>, maxExtraCats: Int): Map<String, Any> {
        val coat = str(prefs, COAT, DEFAULT_COAT)
        check(COATS.any { it.first == coat }) { "settings: unknown coat '$coat'" }
        val scale = str(prefs, SCALE, DEFAULT_SCALE).toDouble()
        val fps = str(prefs, MAX_FPS, DEFAULT_FPS).toInt()
        val count = int(prefs, EXTRA_CATS, DEFAULT_EXTRA_CATS).coerceIn(0, maxExtraCats)
        val taken = mutableSetOf(coat)
        val extras = (0 until count).map {
            val pick = COATS.map { c -> c.first }.firstOrNull { k -> k !in taken } ?: COATS[it % COATS.size].first
            taken += pick
            mapOf("coat" to pick, "mode" to "roam", "scale" to scale)
        }
        return linkedMapOf(
            COAT to coat,
            SCALE to scale,
            SOUND to bool(prefs, SOUND, DEFAULT_SOUND),
            SOUND_VOLUME to int(prefs, SOUND_VOLUME, DEFAULT_VOLUME_PERCENT).coerceIn(0, 100) / 100.0,
            YARN_ENABLED to bool(prefs, YARN_ENABLED, DEFAULT_YARN),
            MODE to str(prefs, MODE, DEFAULT_MODE),
            REACT_CLICKS to bool(prefs, REACT_CLICKS, DEFAULT_REACT_CLICKS),
            SHOW_OUTLINE to bool(prefs, SHOW_OUTLINE, DEFAULT_OUTLINE),
            SHOW_SHADOW to bool(prefs, SHOW_SHADOW, DEFAULT_SHADOW),
            MAX_FPS to fps,
            EXTRA_CATS to extras,
        )
    }

    /**
     * The JSON for `nativeCreate` / `nativeConfig`: the A6 keys plus [tuning] (`renderScaleCap` and `followReleaseMs`
     * from tuning.json, which the engine requires; `nativeCreate` throws without them).
     */
    fun toJson(prefs: Map<String, *>, maxExtraCats: Int, tuning: Map<String, Any>): String =
        JSONObject(toConfig(prefs, maxExtraCats) + tuning).toString()

    private fun str(p: Map<String, *>, k: String, d: String): String = when (val v = p[k]) {
        null -> d
        is String -> v
        else -> error("settings: '$k' must be a string, got ${v::class.simpleName}")
    }

    private fun bool(p: Map<String, *>, k: String, d: Boolean): Boolean = when (val v = p[k]) {
        null -> d
        is Boolean -> v
        else -> error("settings: '$k' must be a boolean, got ${v::class.simpleName}")
    }

    private fun int(p: Map<String, *>, k: String, d: Int): Int = when (val v = p[k]) {
        null -> d
        is Int -> v
        else -> error("settings: '$k' must be an int, got ${v::class.simpleName}")
    }
}
