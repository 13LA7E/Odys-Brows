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
        versionCode = 10
        versionName = "0.0.10"
        buildConfigField("String", "RELEASES", "\"https://api.github.com/repos/13LA7E/Odys-Brows/releases?per_page=60\"")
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
        // To try an update on a simulated phone: -Preleases=<address of a list like GitHub's>.
        debug { (findProperty("releases") as String?)?.let { buildConfigField("String", "RELEASES", "\"$it\"") } }
        release { isMinifyEnabled = false; signingConfig = signingConfigs.findByName("owner") }
        // The released app under another name, to measure on a phone without touching the owner's own tabs.
        create("beside") { initWith(getByName("release")); applicationIdSuffix = ".beside"; matchingFallbacks += "release"; resValue("string", "app_name", "Constellations test") }
    }
    buildFeatures { buildConfig = true; resValues = true }
    compileOptions { sourceCompatibility = JavaVersion.VERSION_17; targetCompatibility = JavaVersion.VERSION_17 }
    // SetTextI18n: the app is in English only, as the desktop.
    lint { warningsAsErrors = true; abortOnError = true; disable += setOf("OldTargetApi", "GradleDependency", "AndroidGradlePluginVersion", "NewerVersionAvailable", "UseKtx", "ChromeOsAbiSupport", "SetTextI18n") }
    packaging { jniLibs { useLegacyPackaging = true } } // a smaller file to download
}

// Also for trying an update: -Pas=0.0.10 builds the test version under that number.
androidComponents.onVariants(androidComponents.selector().withBuildType("debug")) { v -> (findProperty("as") as String?)?.let { n -> v.outputs.forEach { it.versionName.set(n); it.versionCode.set(n.split('.').last().toInt()) } } }

dependencies {
    "arm64Implementation"("org.mozilla.geckoview:geckoview-arm64-v8a:$gecko")
    "x64Implementation"("org.mozilla.geckoview:geckoview-x86_64:$gecko")
    implementation("androidx.core:core:1.19.1") // the engine brings it along; named here to use its path reader
    implementation("com.google.zxing:core:3.6.0") // reads the code a computer shows to connect with it (M-03); no Google services
    testImplementation("junit:junit:4.13.2")
}

// The calculator of the address bar is the desktop's own file.
val calculator = tasks.register<Copy>("calculator") { from("../../ui/calc.js"); into("src/main/assets/shields") }
// So is the reading view, with what it is called with here.
val reading = tasks.register("reading") {
    val from = layout.projectDirectory.file("../../app/shell/src/reading.js"); val to = layout.projectDirectory.file("src/main/assets/shields/reading.js")
    inputs.file(from); outputs.file(to)
    doLast { to.asFile.writeText(from.asFile.readText().trimEnd() + """(
  window.__constellationsLook || { size: 1, light: false },
  (look) => document.dispatchEvent(new CustomEvent('constellations-look', { detail: JSON.stringify(look) })),
  'There is no voice on this phone yet. Android has them under Settings > Text-to-speech.');
""") }
}
// And the pages that work on pictures and PDF files, with `src/work` in the place of the desktop's window.
val work = tasks.register<Sync>("work") {
    from("../../ui") { include("pictures.js", "picturefile.js", "pdfpage.js", "pdfengine.js", "pdfmarks.js", "workparts.js", "interface.js", "tokens.css", "pdfjs/**", "fonts/familjen-grotesk-latin-*") }
    from("src/work")
    into("src/main/assets/work")
}
tasks.named("preBuild") { dependsOn(calculator, reading, work) }
