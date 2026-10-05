plugins {
    `java-library`
    `maven-publish`
}

dependencies {
    testImplementation("org.junit.jupiter:junit-jupiter:5.12.2")
    testRuntimeOnly("org.junit.platform:junit-platform-launcher:1.12.2")
    testRuntimeOnly("org.junit.platform:junit-platform-console:1.12.2")
}

// Paperweight's aggregate test wiring omits this subproject's compiled test
// output at execution time. Keep IDE compilation, but run the contract through
// an explicit classpath.
tasks.test { enabled = false }

tasks.register<JavaExec>("contractTest") {
    group = "verification"
    description = "Runs module catalog/cache validation and concurrency contracts."
    dependsOn(tasks.testClasses)
    classpath = sourceSets.test.get().runtimeClasspath
    mainClass.set("org.junit.platform.console.ConsoleLauncher")
    args("execute", "--select-class", "kr.meteus.server.modules.ModuleRuntimeTest", "--disable-banner")
}

// The server dev bundle lists this as a dependency, so the platform build resolves it from mavenLocal.
publishing {
    publications {
        create<MavenPublication>("maven") {
            groupId = "${project.group}"
            artifactId = project.name
            version = "${project.version}"
            from(components["java"])
        }
    }
}
