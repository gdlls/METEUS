plugins {
    id("asp.base-conventions")
    id("asp.publishing-conventions")
}

dependencies {
    compileOnly(project(":api"))

    // METEUS: slime worlds come from files only (content/maps); the database loaders are not used.
    api(project(":loaders:file-loader"))

    compileOnly(paperApi())
}

publishConfiguration {
    name = "Advanced Slime Paper Loaders"
    description = "File loader for Advanced Slime Paper"
}
