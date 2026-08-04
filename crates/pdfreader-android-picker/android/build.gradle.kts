plugins {
    id("com.android.library")
    id("org.jetbrains.kotlin.android")
}

android {
    namespace = "com.pdfreader.picker"
    compileSdk = 36

    defaultConfig {
        minSdk = 24
        consumerProguardFiles("consumer-rules.pro")
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_1_8
        targetCompatibility = JavaVersion.VERSION_1_8
    }
    kotlinOptions {
        jvmTarget = "1.8"
    }
}

dependencies {
    // The Tauri Android runtime provides Plugin / Invoke / annotations.
    implementation(project(":tauri-android"))
    // ActivityResult contracts for the SAF picker launcher.
    implementation("androidx.activity:activity-ktx:1.10.1")
}
