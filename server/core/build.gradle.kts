plugins {
    id("asp.base-conventions")
    id("asp.internal-conventions")
    id("asp.publishing-conventions")
}

dependencies {
    compileOnly(project(":api"))
    compileOnly(paperApi())
    implementation(libs.zstd)
    testImplementation(project(":api"))
    testImplementation(project(":aspaper-api"))
    testImplementation("org.junit.jupiter:junit-jupiter:5.12.2")
    testRuntimeOnly("org.junit.platform:junit-platform-launcher:1.12.2")
    testRuntimeOnly("org.junit.platform:junit-platform-console:1.12.2")
}

// Paperweight's aggregate test wiring drops this subproject's test classes at execution time,
// so the tests run through an explicit classpath (same as module-runtime and file-loader).
tasks.test { enabled = false }

tasks.register<JavaExec>("contractTest") {
    group = "verification"
    description = "Slime serializer parity with upstream bytes and skeleton cloning contracts."
    dependsOn(tasks.testClasses)
    classpath = sourceSets.test.get().runtimeClasspath
    mainClass.set("org.junit.platform.console.ConsoleLauncher")
    // METEUS: the parity test reads the real maps from content/maps (falls back to the old tree before import)
    val maps = rootProject.file("../content/maps")
    systemProperty("agc.referenceWorlds", (if (maps.isDirectory) maps else rootProject.file("../../minigame/slime_worlds")).absolutePath)
    args("execute", "--select-package", "com.infernalsuite.asp", "--disable-banner", "--details=summary")
}

publishConfiguration {
    name = "Advanced Slime Paper Core"
    description = "Core logic for Advanced Slime Paper"
}
