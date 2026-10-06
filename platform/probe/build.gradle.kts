// Feature experiments for P1 (dialog round trip, slime clone leak check, mannequin skin). Role "dev" only.
plugins {
    `java-library`
    id("io.papermc.paperweight.userdev")
    id("com.gradleup.shadow")
}

dependencies {
    paperweight.devBundle("com.infernalsuite.asp", providers.gradleProperty("meteusDevBundle").get())
    compileOnly("com.infernalsuite.asp:api:${providers.gradleProperty("aspApi").get()}")
    implementation("com.infernalsuite.asp:file-loader:${providers.gradleProperty("aspApi").get()}") {
        exclude(group = "com.infernalsuite.asp", module = "api")
    }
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
