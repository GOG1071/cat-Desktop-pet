package com.catcursorpet.app

import java.io.File
import java.lang.reflect.Modifier
import org.junit.Assert.assertEquals
import org.junit.Test

/** The `external` methods of NativeEngine must be exactly the exports in `android/native/jni-exports.txt` (contract A2). */
class JniSurfaceTest {
    @Test fun nativeEngineExternalNamesEqualTheExportList() {
        val listed = File("../native/jni-exports.txt").readLines().map { it.trim() }.filter { it.isNotEmpty() }.toSortedSet()
        val cls = Class.forName("com.catcursorpet.app.engine.NativeEngine", false, javaClass.classLoader)
        val prefix = "Java_com_catcursorpet_app_engine_NativeEngine_"
        val declared = cls.declaredMethods.filter { Modifier.isNative(it.modifiers) }.map { prefix + it.name }.toSortedSet()
        assertEquals(listed, declared)
    }
}
