plugins {
    `java-library`
    id("io.papermc.paperweight.userdev")
    id("com.gradleup.shadow")
}

dependencies {
    paperweight.devBundle("com.infernalsuite.asp", providers.gradleProperty("meteusDevBundle").get())
    compileOnly("com.infernalsuite.asp:api:${providers.gradleProperty("aspApi").get()}")
    implementation(project(":common"))
    // Reads the slime map templates from content/maps (the api itself is part of the server).
    implementation("com.infernalsuite.asp:file-loader:${providers.gradleProperty("aspApi").get()}") {
        exclude(group = "com.infernalsuite.asp", module = "api")
    }
}

// Modules run on a Mojang-mapped server: ship them unobfuscated.
paperweight.reobfArtifactConfiguration = io.papermc.paperweight.userdev.ReobfArtifactConfiguration.MOJANG_PRODUCTION

tasks.processResources {
    filesMatching("paper-plugin.yml") {
        expand("version" to project.version)
    }
}

tasks.shadowJar {
    archiveClassifier.set("")
    // Paper provides SLF4J (HikariCP logs through it).
    dependencies {
        exclude(dependency("org.slf4j:.*"))
    }
}
