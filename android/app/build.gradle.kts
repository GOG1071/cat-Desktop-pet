// Contract A1 (SDK levels, ABIs, NDK pin), A9 (version properties). Signing is added by phase 6, not here.
plugins {
    id("com.android.application")
}

val ndkVer = providers.gradleProperty("catpet.ndkVersion").get()
val sdkDir = (System.getenv("ANDROID_HOME") ?: System.getenv("ANDROID_SDK_ROOT"))
    ?: throw GradleException("android: set ANDROID_HOME (or ANDROID_SDK_ROOT) to the Android SDK")

android {
    namespace = "com.catcursorpet.app"
    compileSdk = 36
    ndkVersion = ndkVer

    defaultConfig {
        applicationId = "com.catcursorpet.app"
        minSdk = 26
        targetSdk = 36
        // A9: build-release.sh passes both; the defaults are for local builds.
        versionCode = (project.findProperty("catpetVersionCode") as String?)?.toInt() ?: 1
        versionName = (project.findProperty("catpetVersionName") as String?) ?: "0.0.0-dev"
        ndk { abiFilters += listOf("arm64-v8a", "x86_64") }
    }

    buildFeatures { buildConfig = true }

    // R8 is on for release; proguard-rules.pro keeps NativeEngine and its external methods (JNI looks them up by name).
    buildTypes {
        release {
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"), "proguard-rules.pro")
        }
    }

    sourceSets["main"].jniLibs.srcDir(layout.buildDirectory.dir("jniLibs").get().asFile)
}

dependencies {
    implementation("androidx.appcompat:appcompat:1.7.1")
    implementation("androidx.preference:preference:1.2.1")
    testImplementation("junit:junit:4.13.2")
}

// Builds libcat_engine_android.so for both ABIs into build/jniLibs/<abi>/ (A1). Cargo runs through
// `mise x rust@1.100.1` when mise is installed (as rust/cat-engine/tests/accept-render.sh does), else plain cargo.
val cargoNdk by tasks.registering(Exec::class) {
    val manifest = layout.projectDirectory.file("../native/Cargo.toml").asFile
    val outDir = layout.buildDirectory.dir("jniLibs").get().asFile
    inputs.files(fileTree(manifest.parentFile) { include("Cargo.toml", "Cargo.lock", "src/**") })
    inputs.dir(layout.projectDirectory.dir("../../rust/cat-engine/src"))
    outputs.dir(outDir)
    workingDir(manifest.parentFile)
    environment("ANDROID_NDK_HOME", "$sdkDir/ndk/$ndkVer")
    commandLine(
        "bash", "-c",
        "if command -v mise >/dev/null 2>&1 && [ -z \"\${CATPET_NO_MISE:-}\" ]; then " +
            "c='mise x rust@1.100.1 -- cargo'; else c=cargo; fi; " +
            "exec nice \$c ndk --platform 26 -t arm64-v8a -t x86_64 -o \"\$0\" build --release --manifest-path \"\$1\"",
        outDir.absolutePath, manifest.absolutePath,
    )
}

tasks.configureEach {
    if (name.startsWith("merge") && name.endsWith("JniLibFolders")) dependsOn(cargoNdk)
}
