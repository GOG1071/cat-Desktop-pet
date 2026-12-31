package com.catcursorpet.app

import org.junit.Assert.assertEquals
import org.junit.Assert.assertThrows
import org.junit.Test

class SettingsMappingTest {
    @Test fun emptyPreferencesGiveTheAndroidDefaultsWithOnlyA6Keys() {
        val c = SettingsMapping.toConfig(emptyMap<String, Any>(), maxExtraCats = 0)
        assertEquals(SettingsMapping.KEYS, c.keys.toList())
        assertEquals("kitsune", c["coat"])
        assertEquals(0.5, c["scale"])
        assertEquals("roam", c["mode"])
        assertEquals(30, c["maxFps"])
        assertEquals(0.75, c["soundVolume"])
        assertEquals(true, c["sound"])
        assertEquals(true, c["yarnEnabled"])
        assertEquals(true, c["reactClicks"])
        assertEquals(false, c["showOutline"])
        assertEquals(false, c["showShadow"])
        assertEquals(emptyList<Any>(), c["extraCats"])
    }

    @Test fun storedValuesMapAndExtraCatsAreClampedToTheTuningLimit() {
        val prefs = mapOf("coat" to "siamese", "scale" to "0.85", "soundVolume" to 40, "maxFps" to "60", "mode" to "follow", "extraCats" to 3)
        val c = SettingsMapping.toConfig(prefs, maxExtraCats = 2)
        assertEquals("siamese", c["coat"])
        assertEquals(0.85, c["scale"])
        assertEquals(0.4, c["soundVolume"])
        assertEquals(60, c["maxFps"])
        assertEquals("follow", c["mode"])
        val extras = c["extraCats"] as List<*>
        assertEquals(2, extras.size)
        assertEquals(mapOf("coat" to "kitsune", "mode" to "roam", "scale" to 0.85), extras[0])
    }

    @Test fun aWrongTypedValueThrows() {
        assertThrows(IllegalStateException::class.java) { SettingsMapping.toConfig(mapOf("sound" to "yes"), 0) }
    }
}
