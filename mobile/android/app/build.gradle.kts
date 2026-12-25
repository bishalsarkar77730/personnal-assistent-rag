import java.util.Properties

plugins {
    id("com.android.application")
    id("dev.flutter.flutter-gradle-plugin")
}

val signingFile = rootProject.file("key.properties")
val signingValues = Properties().apply {
    if (signingFile.isFile) signingFile.inputStream().use { load(it) }
}
val canSign = listOf("storeFile", "storePassword", "keyAlias", "keyPassword")
    .all { !signingValues.getProperty(it).isNullOrBlank() } &&
    rootProject.file(signingValues.getProperty("storeFile")).isFile

android {
    namespace = "com.bishalsarkar.nova"
    compileSdk = 37
    ndkVersion = flutter.ndkVersion

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    defaultConfig {
        applicationId = "com.bishalsarkar.nova"
        minSdk = 26
        targetSdk = 37
        versionCode = flutter.versionCode
        versionName = flutter.versionName
    }

    signingConfigs {
        if (canSign) {
            create("release") {
                storeFile = rootProject.file(signingValues.getProperty("storeFile"))
                storePassword = signingValues.getProperty("storePassword")
                keyAlias = signingValues.getProperty("keyAlias")
                keyPassword = signingValues.getProperty("keyPassword")
            }
        }
    }

    buildTypes {
        release {
            isMinifyEnabled = true
            isShrinkResources = true
            signingConfig = signingConfigs.findByName("release")
        }
    }

    dependenciesInfo {
        includeInApk = false
        includeInBundle = false
    }
}

kotlin {
    compilerOptions {
        jvmTarget = org.jetbrains.kotlin.gradle.dsl.JvmTarget.JVM_17
    }
}

if (!canSign) {
    tasks.matching { it.name == "assembleRelease" }.configureEach {
        doLast {
            logger.error("This release APK is NOT SIGNED and cannot be installed: android/key.properties or its keystore is missing.")
        }
    }
}

flutter {
    source = "../.."
}
