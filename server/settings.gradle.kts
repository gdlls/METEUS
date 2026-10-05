pluginManagement {
    repositories {
        mavenLocal()
        mavenCentral()
        gradlePluginPortal()
        maven("https://repo.papermc.io/repository/maven-public/")
    }
}

plugins {
    id("org.gradle.toolchains.foojay-resolver-convention") version "1.0.0"
}

rootProject.name = "meteus-server"

include(":api")
include(":core")
include(":importer")
include(":loaders")
include(":aspaper-api")
include(":aspaper-server")
include(":module-runtime")

include("loaders:file-loader")
findProject(":loaders:file-loader")?.name = "file-loader"
