// Creper (MEPER/creper/autoignite-plugin): the creeper kit's auto-ignite — a placed TNT becomes one
// primed TNT and a creeper spawned from a kit egg ignites, only for players tagged cpvp_kit by the PvP
// plugin's CreeperKitTag. Built from source, file for file (UPSTREAM.md). Role "pvp".
plugins {
    `java-library`
    id("io.papermc.paperweight.userdev")
    id("com.gradleup.shadow")
}

dependencies {
    paperweight.devBundle("com.infernalsuite.asp", providers.gradleProperty("meteusDevBundle").get())
}

paperweight.reobfArtifactConfiguration = io.papermc.paperweight.userdev.ReobfArtifactConfiguration.MOJANG_PRODUCTION

tasks.processResources {
    filteringCharset = "UTF-8"
}

tasks.shadowJar {
    archiveClassifier.set("")
}
