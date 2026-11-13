// The PvP server (role pvp): the PvP plugin 'meteus' from MEPER/weirdhubplugin (lobby, UHC open world,
// POT, practice 1v1 with 14 kits, ranked, party battles, stats, kit editors), on PostgreSQL through
// MeteusCore. Sources under com.meteus follow the upstream plugin file for file (UPSTREAM.md).
plugins {
    `java-library`
    id("io.papermc.paperweight.userdev")
    id("com.gradleup.shadow")
}

dependencies {
    paperweight.devBundle("com.infernalsuite.asp", providers.gradleProperty("meteusDevBundle").get())
    compileOnly(project(":core"))
    compileOnly(project(":common"))
    compileOnly("com.infernalsuite.asp:api:${providers.gradleProperty("aspApi").get()}")
    // HikariCP and the PostgreSQL driver come from MeteusCore at runtime (join-classpath).
    compileOnly("com.zaxxer:HikariCP:6.3.0")

    // The plugin's own test suites (plain main() runners, see verifyPlugin) run on SQLite.
    testImplementation(project(":core"))
    testImplementation(project(":common"))
    testImplementation("com.zaxxer:HikariCP:6.3.0")
    testImplementation("org.xerial:sqlite-jdbc:3.45.1.0")
}

paperweight.reobfArtifactConfiguration = io.papermc.paperweight.userdev.ReobfArtifactConfiguration.MOJANG_PRODUCTION

tasks.processResources {
    filteringCharset = "UTF-8"
    filesMatching("paper-plugin.yml") {
        expand("version" to project.version)
    }
}

tasks.shadowJar {
    archiveClassifier.set("")
}

// The upstream suites are main() programs (the Gradle test worker cannot load classes from this
// checkout's non-ASCII path); each one exits non-zero on a failure.
val suites = mapOf(
    "verifyMatchSpawns" to "com.meteus.game.MatchSpawnsTest",
    "verifyCombatAndDuel" to "com.meteus.CombatAndDuelTest",
    "verifyRanked" to "com.meteus.RankedSystemTest",
    "verifyDataLayer" to "com.meteus.DataLayerTest",
    "verifySocial" to "com.meteus.SocialFeatureTest",
    "verifyRanks" to "com.meteus.RankStaffTest",
    "verifyNpcSkins" to "com.meteus.npc.NpcSkinTest",
    "verifyVanillaKitEditor" to "com.meteus.test.VanillaKitEditorTest",
    "verifyChallengerM1" to "com.meteus.test.ChallengerM1Test",
    "verifyChallengerM2" to "com.meteus.test.ChallengerM2SerializationTest",
    "verifyChallengerM2Combat" to "com.meteus.test.ChallengerM2DatabaseCombatTest",
    "verifyTier5GuiAdversarial" to "com.meteus.test.Tier5GuiAdversarialTest",
    "verifyTier5DataCombat" to "com.meteus.test.Tier5DataCombatAdversarialTest",
    "verifyM2Optimizations" to "com.meteus.test.M2OptimizationTestSuite",
    "verifyChallengerM2Stress" to "com.meteus.test.ChallengerM2OptimizationStressTest",
    "verifyChallengerM2Focus" to "com.meteus.test.ChallengerM2FocusTest",
)
val sourceSets = extensions.getByType<SourceSetContainer>()
// The suites run in a scratch folder laid out like the upstream repository root (the schematics at
// the top, the resources under src/main/resources), so the files they write stay out of the project.
val verifyDir = layout.buildDirectory.dir("verify")
val prepareVerify = tasks.register<Copy>("prepareVerify") {
    from("src/main/resources") { include("*.schem") }
    from("src/main/resources") { into("src/main/resources") }
    into(verifyDir)
}
val verifyTasks = suites.map { (name, main) ->
    tasks.register<JavaExec>(name) {
        group = "verification"
        dependsOn(tasks.named("testClasses"), prepareVerify)
        classpath = sourceSets.getByName("test").runtimeClasspath
        mainClass.set(main)
        workingDir = verifyDir.get().asFile
    }
}
tasks.register("verifyPlugin") {
    group = "verification"
    description = "Runs every PvP plugin suite."
    dependsOn(verifyTasks)
}
// The JUnit console scan of the root build would pick up classes that need a running server.
tasks.named("unitTest") { enabled = false }
tasks.named("check") { dependsOn("verifyPlugin") }
