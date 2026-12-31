plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.android")
}

android {
    namespace = "app.sift.storageprobe"
    compileSdk = 35

    defaultConfig {
        applicationId = "app.sift.storageprobe"
        minSdk = 30
        targetSdk = 35
        versionCode = 1
        versionName = "1"
    }

    buildTypes {
        release {
            isMinifyEnabled = false
        }
    }
}
