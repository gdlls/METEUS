// The Velocity plugin (not a server module): coordinator for routing, social features and moderation.
plugins {
    `java-library`
    id("com.gradleup.shadow")
}

dependencies {
    // Compiled against the exact proxy we run (its jar carries the API, Adventure, Gson and Guice).
    compileOnly(files(rootProject.file("../vendor/proxy/velocity.jar")))
    implementation(project(":common"))
    testImplementation(files(rootProject.file("../vendor/proxy/velocity.jar")))
}

tasks.processResources {
    filesMatching("velocity-plugin.json") {
        expand("version" to project.version)
    }
}

tasks.shadowJar {
    archiveClassifier.set("")
    // Provided by Velocity.
    dependencies {
        exclude(dependency("com.google.code.gson:gson"))
        exclude(dependency("net.kyori:.*"))
        exclude(dependency("org.slf4j:.*"))
    }
}

// Velocity 4.1.1 is built for Java 25 (and the proxy runs on it), so this module compiles for 25.
extensions.configure<JavaPluginExtension> {
    toolchain.languageVersion.set(JavaLanguageVersion.of(25))
}
tasks.withType<JavaCompile>().configureEach {
    options.release.set(25)
}
