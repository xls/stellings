// Stellings APK: a NativeActivity subclass plus the Rust library built with cargo-ndk.

plugins {
    id("com.android.application")
}

// Repository root (the Cargo workspace) and the shared asset folder.
val repoRoot: File = rootProject.projectDir.resolve("../..").canonicalFile
val assetsRoot: File = repoRoot.resolve("assets")
val minSdkLevel = 26
val abis: List<String> = (findProperty("stellings.abis") as String? ?: "arm64-v8a")
    .split(",").map { it.trim() }.filter { it.isNotEmpty() }

val generatedAssets = layout.buildDirectory.dir("generated/stellingsAssets")
val rustJniLibs = layout.buildDirectory.dir("generated/rustJniLibs")

android {
    namespace = "com.example.stellings"
    compileSdk = 35
    buildToolsVersion = "35.0.0"
    // Set ndkVersion to the NDK installed in the SDK (sdkmanager "ndk;27.2.12479018").
    ndkVersion = "27.2.12479018"

    defaultConfig {
        applicationId = "com.example.stellings"
        minSdk = minSdkLevel
        targetSdk = 35
        versionCode = 1
        versionName = "0.1.0"
        ndk { abiFilters += abis }
    }

    buildTypes {
        release {
            isMinifyEnabled = false
            // Placeholder: debug key so that the release APK installs. Use a real key to publish.
            signingConfig = signingConfigs.getByName("debug")
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    sourceSets["main"].assets.srcDir(generatedAssets)
    sourceSets["main"].jniLibs.srcDir(rustJniLibs)

    packaging {
        jniLibs.useLegacyPackaging = false
    }
}

// Copies the game assets into the APK assets folder. Levels and atlas pages are listed at run
// time with AAssetManager_openDir and sorted by file name, so no manifest file is needed.
val syncGameAssets = tasks.register<Sync>("syncGameAssets") {
    from(assetsRoot) {
        include("fonts/Fredoka.ttf", "fonts/Fredoka-Bold.ttf", "fonts/OFL.txt")
        include("full/*.json", "full/*.png")
        include("levels/*.json")
        include("terrain/*.png")
        include("ambient/ambient.json", "ambient/ambient.png")
        // No meta.image: not an atlas page.
        exclude("full/stardust.json")
    }
    into(generatedAssets)
}

// Builds libstellings_android.so for each ABI with cargo-ndk (always release: debug Rust is too slow).
val cargoNdkBuild = tasks.register<Exec>("cargoNdkBuild") {
    workingDir = repoRoot
    val args = mutableListOf("cargo", "ndk", "--platform", minSdkLevel.toString())
    abis.forEach { args += listOf("-t", it) }
    args += listOf("-o", rustJniLibs.get().asFile.absolutePath, "build", "--release", "-p", "android")
    commandLine(args)
    // cargo-ndk finds the NDK through ANDROID_NDK_HOME. Use the NDK that ndkVersion selects.
    doFirst {
        if (System.getenv("ANDROID_NDK_HOME") == null) {
            environment("ANDROID_NDK_HOME", android.ndkDirectory.absolutePath)
        }
    }
    inputs.dir(repoRoot.resolve("crates"))
    inputs.dir(repoRoot.resolve("shells/android/src"))
    inputs.file(repoRoot.resolve("Cargo.toml"))
    inputs.file(repoRoot.resolve("shells/android/Cargo.toml"))
    outputs.dir(rustJniLibs)
}

tasks.named("preBuild") {
    dependsOn(syncGameAssets, cargoNdkBuild)
}
