import java.util.Properties

plugins { id("com.android.application") }

val gecko = "162.0.20261218144139"

// The signing key is kept outside the repository (docs/MOBILE.md). Without it a release is built unsigned.
val keyFolder = File(System.getenv("CONSTELLATIONS_ANDROID_KEY") ?: "${System.getProperty("user.home")}/constellations-android-key")
val keyNotes = Properties().apply { File(keyFolder, "key.properties").takeIf { it.isFile }?.inputStream()?.use(::load) }

android {
    namespace = "browser.constellations"
    compileSdk { version = release(37) { minorApiLevel = 2 } }
    buildToolsVersion = "37.0.0"
    defaultConfig {
        applicationId = "browser.constellations.android"
        minSdk = 30
        targetSdk = 35
        versionCode = 2
        versionName = "0.0.2"
    }
    // Phones are arm64. x64 is only for the simulated phone on a computer.
    flavorDimensions += "cpu"
    productFlavors {
        create("arm64") { dimension = "cpu"; ndk { abiFilters += "arm64-v8a" } }
        create("x64") { dimension = "cpu"; ndk { abiFilters += "x86_64" } }
    }
    signingConfigs {
        if (keyNotes.containsKey("password")) create("owner") {
            storeFile = File(keyFolder, "constellations.keystore")
            storePassword = keyNotes.getProperty("password")
            keyAlias = "constellations"
            keyPassword = keyNotes.getProperty("password")
        }
    }
    buildTypes {
        configureEach { if (name != "beside") resValue("string", "app_name", "Constellations") }
        release { isMinifyEnabled = false; signingConfig = signingConfigs.findByName("owner") }
        // The released app under another name, to measure on a phone without touching the owner's own tabs.
        create("beside") { initWith(getByName("release")); applicationIdSuffix = ".beside"; matchingFallbacks += "release"; resValue("string", "app_name", "Constellations test") }
    }
    buildFeatures { buildConfig = true; resValues = true }
    compileOptions { sourceCompatibility = JavaVersion.VERSION_17; targetCompatibility = JavaVersion.VERSION_17 }
    lint { warningsAsErrors = true; abortOnError = true; disable += setOf("OldTargetApi", "GradleDependency", "AndroidGradlePluginVersion", "NewerVersionAvailable", "UseKtx", "ChromeOsAbiSupport") }
    packaging { jniLibs { useLegacyPackaging = true } } // a smaller file to download
}

dependencies {
    "arm64Implementation"("org.mozilla.geckoview:geckoview-arm64-v8a:$gecko")
    "x64Implementation"("org.mozilla.geckoview:geckoview-x86_64:$gecko")
    implementation("androidx.core:core:1.19.1") // the engine brings it along; named here to use its path reader
    testImplementation("junit:junit:4.13.2")
}

// The calculator of the address bar is the desktop's own file.
val calculator = tasks.register<Copy>("calculator") { from("../../ui/calc.js"); into("src/main/assets/shields") }
tasks.named("preBuild") { dependsOn(calculator) }
