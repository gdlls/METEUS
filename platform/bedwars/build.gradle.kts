// BedWars (role bedwars): BedWars1058 25.2 ported to 1.21.11 on the shared systems (GPL-3.0, see LICENSE).
plugins {
    `java-library`
    id("io.papermc.paperweight.userdev")
    id("com.gradleup.shadow")
}

dependencies {
    paperweight.devBundle("com.infernalsuite.asp", providers.gradleProperty("meteusDevBundle").get())
    compileOnly(project(":core"))
    compileOnly(project(":common"))
    compileOnly("com.infernalsuite.asp:api:${providers.gradleProperty("aspApi").get()}")
    implementation("commons-io:commons-io:2.13.0")
}

paperweight.reobfArtifactConfiguration = io.papermc.paperweight.userdev.ReobfArtifactConfiguration.MOJANG_PRODUCTION

tasks.withType<JavaCompile>().configureEach {
    // Upstream code: keep the build readable, warnings are not this module's signal.
    options.compilerArgs.add("-Xlint:none")
    options.compilerArgs.add("-nowarn")
    options.compilerArgs.addAll(listOf("-Xmaxerrs", "5000"))
}

tasks.processResources {
    filesMatching("paper-plugin.yml") {
        expand("version" to project.version)
    }
}

tasks.shadowJar {
    archiveClassifier.set("")
    relocate("org.apache.commons.io", "com.andrei1058.bedwars.libs.commons.io")
}
