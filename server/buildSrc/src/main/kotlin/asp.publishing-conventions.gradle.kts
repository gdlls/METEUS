import com.infernalsuite.asp.conventions.PublishConfiguration.Companion.publishConfiguration

// METEUS: these artifacts are only consumed by our own platform build through mavenLocal,
// so there is no remote repository and no signing (upstream's release profile needed both).
plugins {
    `maven-publish`
}

val publishConfiguration = publishConfiguration()

extensions.configure<PublishingExtension>("publishing") {
    publications {
        create<MavenPublication>("maven") {
            groupId = "${project.group}"
            artifactId = project.name
            version = "${project.version}"

            from(components["java"])

            pom {
                name.set(publishConfiguration.name)
                description.set(publishConfiguration.description)
            }

            versionMapping {
                usage("java-api") {
                    fromResolutionOf("runtimeClasspath")
                }
                usage("java-runtime") {
                    fromResolutionResult()
                }
            }
        }
    }
}
