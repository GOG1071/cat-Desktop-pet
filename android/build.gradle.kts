// AGP 9.5.0 needs Gradle 9.6.0 (gradle/wrapper/gradle-wrapper.properties), SDK Build Tools 36.0.0+ and JDK 17+
// (developer.android.com/build/releases/agp-9-5-0-release-notes, retrieved 2026-12-31). Bump both together.
plugins {
    id("com.android.application") version "9.5.0" apply false
}
