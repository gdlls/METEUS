plugins {
    `java-library`
}

dependencies {
    // Both runtimes (Paper and Velocity) ship Adventure and Gson; the database driver and pool are
    // shaded by each runtime module (core, proxy) from here.
    compileOnly("net.kyori:adventure-api:4.26.1")
    compileOnly("net.kyori:adventure-text-minimessage:4.26.1")
    compileOnly("com.google.code.gson:gson:2.11.0")
    implementation("com.zaxxer:HikariCP:6.3.0")
    implementation("org.postgresql:postgresql:42.7.7")

    testImplementation("net.kyori:adventure-api:4.26.1")
    testImplementation("net.kyori:adventure-text-minimessage:4.26.1")
    testImplementation("net.kyori:adventure-text-serializer-plain:4.26.1")
    testImplementation("com.google.code.gson:gson:2.11.0")
}

