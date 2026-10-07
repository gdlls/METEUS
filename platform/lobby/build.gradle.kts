// The main lobby (role lobby): spawn world, hotbar, launch pads, double jump, NPCs, holograms, menus.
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
}

paperweight.reobfArtifactConfiguration = io.papermc.paperweight.userdev.ReobfArtifactConfiguration.MOJANG_PRODUCTION

tasks.processResources {
    filesMatching("paper-plugin.yml") {
        expand("version" to project.version)
    }
}

tasks.shadowJar {
    archiveClassifier.set("")
}
