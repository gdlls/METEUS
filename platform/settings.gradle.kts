pluginManagement {
    repositories {
        gradlePluginPortal()
        maven("https://repo.papermc.io/repository/maven-public/")
    }
}

plugins {
    id("org.gradle.toolchains.foojay-resolver-convention") version "1.0.0"
}

rootProject.name = "meteus-platform"

// Plain Java shared by the proxy and the server modules.
include("common")
// Paper modules (one plugin each, loaded by the server's role catalog).
include("core")
// P1 experiments, dev role only.
include("probe")
// Game and hub modules.
include("lobby")
include("pvp")
include("creper")
include("bedwars")
include("skywars")
include("bridge")
include("tntrun")
include("buildbattle")
// The Velocity plugin.
include("proxy")
