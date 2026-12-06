import org.jetbrains.compose.desktop.application.dsl.TargetFormat

plugins {
    alias(libs.plugins.kotlin.jvm)
    alias(libs.plugins.kotlin.compose)
    alias(libs.plugins.compose.multiplatform)
}

kotlin {
    jvmToolchain(21)
    sourceSets["main"].kotlin.srcDirs("src/main/kotlin", "../shared/kotlin", "../shared/gen")
}

dependencies {
    implementation(compose.desktop.currentOs)
    implementation(libs.cmp.material3)
    implementation(libs.coroutines.core)
    implementation(libs.coroutines.swing)
    implementation(libs.jna)
}

compose.desktop {
    application {
        mainClass = "org.kfil.desktop.MainKt"
        jvmArgs += listOf("-Xmx1g")
        buildTypes.release.proguard {
            isEnabled.set(false)
        }
        nativeDistributions {
            targetFormats(TargetFormat.Msi, TargetFormat.Deb, TargetFormat.Dmg)
            packageName = "Kfil"
            packageVersion = "1.2.2"
            description = "Find duplicate photos, songs and videos"
            vendor = "Kfil"
            licenseFile.set(project.file("../../LICENSE"))
            appResourcesRootDir.set(project.layout.projectDirectory.dir("resources"))
            modules("java.desktop", "java.instrument", "java.logging", "jdk.unsupported")
            windows {
                menuGroup = "Kfil"
                upgradeUuid = "5b7a3f2e-1c44-4f0e-9d58-0c3b8e2a7f11"
                perUserInstall = true
                dirChooser = true
                shortcut = true
            }
            linux {
                packageName = "kfil"
            }
        }
    }
}
