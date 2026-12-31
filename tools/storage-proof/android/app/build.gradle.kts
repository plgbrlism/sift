plugins {
    id("com.android.application")
}

android {
    namespace = "app.sift.storageprobe"
    compileSdk = 36

    defaultConfig {
        applicationId = "app.sift.storageprobe"
        minSdk = 30
        targetSdk = 36
        versionCode = 1
        versionName = "1"
        ndk {
            abiFilters += "arm64-v8a"
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
}
