plugins {
    id("asp.base-conventions")
    id("asp.publishing-conventions")
}

dependencies {
    compileOnly(project(":api"))
    compileOnly(paperApi())

    testImplementation(project(":api"))
    testRuntimeOnly("org.slf4j:slf4j-api:2.0.17")
}

tasks.test { enabled = false }

tasks.register<JavaExec>("contractTest") {
    group = "verification"
    description = "Checks atomic replacement and failed-commit cleanup for the file loader."
    dependsOn(tasks.testClasses)
    classpath = sourceSets.test.get().runtimeClasspath
    mainClass.set("com.infernalsuite.asp.loaders.file.FileLoaderContractMain")
}

publishConfiguration {
    name = "Advanced Slime Paper File Loader"
    description = "File loader for Advanced Slime Paper"
}
