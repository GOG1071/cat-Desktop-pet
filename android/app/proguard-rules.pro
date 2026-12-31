# JNI finds the exports by Java_com_catcursorpet_app_engine_NativeEngine_<method> (contract A2): keep the class and
# every external method under their own names.
-keep class com.catcursorpet.app.engine.NativeEngine { *; }
-keepclasseswithmembernames class * { native <methods>; }
