plugins { id("com.android.application") }

android {
    namespace = "app.batterymanager"
    compileSdk { version = release(37) { minorApiLevel = 2 } }
    defaultConfig {
        applicationId = "app.batterymanager"
        minSdk = 33
        targetSdk = 37
        versionCode = 5
        versionName = "0.3.2"
        ndk { abiFilters += listOf("arm64-v8a", "armeabi-v7a") }
    }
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
}
