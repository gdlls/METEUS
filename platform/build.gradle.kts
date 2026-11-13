import java.security.MessageDigest
import java.util.zip.ZipFile

plugins {
    base
    id("io.papermc.paperweight.userdev") version "2.0.0-beta.19" apply false
    id("com.gradleup.shadow") version "9.2.2" apply false
}

allprojects {
    group = "kr.meteus"
    version = "1.0.0"
}

subprojects {
    apply(plugin = "java-library")

    repositories {
        mavenLocal() // the server fork's dev bundle and ASP api
        mavenCentral()
        maven("https://repo.papermc.io/repository/maven-public/")
    }

    extensions.configure<JavaPluginExtension> {
        toolchain.languageVersion.set(JavaLanguageVersion.of(21))
    }

    tasks.withType<JavaCompile>().configureEach {
        options.encoding = "UTF-8"
        options.release.set(21)
        options.compilerArgs.add("-parameters")
    }

    // Gradle's test worker cannot load test classes from this checkout's non-ASCII path (코딩), so
    // tests run through the JUnit console launcher with an explicit classpath (same as ../server).
    tasks.withType<Test>().configureEach { enabled = false }
    dependencies {
        "testImplementation"("org.junit.jupiter:junit-jupiter:5.12.2")
        "testRuntimeOnly"("org.junit.platform:junit-platform-console:1.12.2")
    }
    val sourceSets = extensions.getByType<SourceSetContainer>()
    val unitTest = tasks.register<JavaExec>("unitTest") {
        group = "verification"
        description = "Runs the JUnit tests of this module."
        dependsOn(tasks.named("testClasses"))
        classpath = sourceSets.getByName("test").runtimeClasspath
        mainClass.set("org.junit.platform.console.ConsoleLauncher")
        // Database tests run only with a test database: -Dmeteus.test.db.url=jdbc:postgresql://...
        systemProperty("meteus.test.db.url", System.getProperty("meteus.test.db.url", ""))
        systemProperty("meteus.test.db.user", System.getProperty("meteus.test.db.user", "meteus"))
        args("execute", "--scan-classpath", sourceSets.getByName("test").output.classesDirs.asPath,
            "--disable-banner", "--details=summary", "--fail-if-no-tests")
        onlyIf { sourceSets.getByName("test").allJava.files.isNotEmpty() }
    }
    tasks.named("check") { dependsOn(unitTest) }
}

/** Server module ids: subprojects that build a Paper plugin, in load-catalog order. */
val moduleProjects = listOf("core", "lobby", "pvp", "creper", "bedwars", "skywars", "bridge", "tntrun", "buildbattle", "probe")

val modulesDir = layout.buildDirectory.dir("modules")

fun pluginDescriptor(jar: File): Pair<String, String> = ZipFile(jar).use { zip ->
    val entry = zip.getEntry("paper-plugin.yml") ?: zip.getEntry("plugin.yml")
        ?: error("${jar.name} has no plugin descriptor")
    val text = zip.getInputStream(entry).bufferedReader(Charsets.UTF_8).readText()
    fun field(key: String) = Regex("^$key:\\s*['\"]?([^'\"\\r\\n]+?)['\"]?\\s*$", RegexOption.MULTILINE)
        .find(text)?.groupValues?.get(1) ?: error("${jar.name}: descriptor has no $key")
    field("name") to field("version")
}

val assembleModules by tasks.registering {
    group = "build"
    description = "Collects module jars, vendor jars and the role catalog into build/modules."
    moduleProjects.forEach {
        dependsOn(":$it:jar")
        dependsOn(":$it:shadowJar")
    }
    // The module jars themselves are inputs; without this a changed module leaves the task UP-TO-DATE.
    inputs.files(moduleProjects.map { id -> project(":$id").tasks.named("shadowJar") })
    inputs.file("roles.properties")
    inputs.dir(rootProject.file("../vendor")).optional()
    outputs.dir(modulesDir)
    doLast {
        val out = modulesDir.get().asFile
        out.deleteRecursively()
        out.mkdirs()

        val entries = linkedMapOf<String, File>()
        moduleProjects.forEach { id ->
            entries[id] = project(":$id").tasks.named("shadowJar").get().outputs.files.singleFile
        }
        rootProject.file("../vendor").listFiles { f -> f.isFile && f.name.endsWith(".jar") }
            ?.sortedBy { it.name }
            ?.forEach { entries[it.nameWithoutExtension.lowercase()] = it }

        val lines = mutableListOf("format=1", "modules=" + entries.keys.joinToString(","))
        entries.forEach { (id, source) ->
            val target = out.resolve("$id.jar")
            source.copyTo(target, overwrite = true)
            val (name, version) = pluginDescriptor(target)
            val bytes = target.readBytes()
            val sha = MessageDigest.getInstance("SHA-256").digest(bytes).joinToString("") { "%02x".format(it) }
            lines += listOf("$id.name=$name", "$id.version=$version", "$id.sha256=$sha", "$id.size=${bytes.size}")
        }

        // A release build passes -Pmeteus.strictRoles=true so a role can never silently lose a module.
        val strict = providers.gradleProperty("meteus.strictRoles").orNull == "true"
        file("roles.properties").readLines().map { it.trim() }
            .filter { it.isNotEmpty() && !it.startsWith("#") }
            .forEach { line ->
                val (key, value) = line.split("=", limit = 2)
                val members = value.split(",").map { it.trim().lowercase() }.filter { it.isNotEmpty() }
                val missing = members.filter { it !in entries }
                if (missing.isNotEmpty()) {
                    if (strict) error("$key names modules that were not built: $missing")
                    logger.warn("$key: modules not built yet are left out: $missing")
                }
                val present = members.filter { it in entries }
                if (present.isNotEmpty()) lines += "$key=" + present.joinToString(",")
            }
        out.resolve("modules.properties").writeText(lines.joinToString("\n") + "\n")
        logger.lifecycle("Assembled ${entries.size} modules into $out")
    }
}

tasks.named("build") { dependsOn(assembleModules) }
