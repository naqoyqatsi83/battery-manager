plugins { id("com.android.application") }

// from the release's tag; at home the next one
val version = System.getenv("VERSION") ?: "0.8.0"
// a build between two releases says so, and has the number of the last release: Android refuses to go back to a lower one
val test = System.getenv("TEST_BUILD")?.takeIf { it.isNotEmpty() }?.let { "-test.$it" } ?: ""
val keystore: String? = System.getenv("KEYSTORE_FILE")

android {
    namespace = "app.batterymanager"
    compileSdk { version = release(37) { minorApiLevel = 2 } }
    defaultConfig {
        applicationId = "app.batterymanager"
        minSdk = 33
        targetSdk = 37
        versionCode = version.split(".").fold(0) { n, x -> n * 1000 + x.toInt() }
        versionName = version + test
        ndk { abiFilters += listOf("arm64-v8a", "armeabi-v7a") }
    }
    // always the same key, or Android refuses to install a new version over the old one
    signingConfigs {
        if (keystore != null) create("release") {
            storeFile = file(keystore)
            storePassword = System.getenv("KEYSTORE_PASSWORD")
            keyAlias = "batteries"
            keyPassword = System.getenv("KEYSTORE_PASSWORD")
        }
    }
    buildTypes { release { signingConfig = signingConfigs.findByName("release") } }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
}

dependencies {
    implementation("androidx.activity:activity:1.13.1")
    implementation("androidx.camera:camera-camera2:1.7.0")
    implementation("androidx.camera:camera-view:1.7.0")
    implementation("io.github.zxing-cpp:android:3.2.2")   // reads the codes, on the phone itself
    testImplementation("junit:junit:4.13.2")
    testImplementation("org.json:json:20250517")          // on the phone Android has its own
}
