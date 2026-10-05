package kr.meteus.server.modules;

import org.junit.jupiter.api.Test;
import org.junit.jupiter.api.io.TempDir;

import java.io.ByteArrayInputStream;
import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.security.MessageDigest;
import java.util.ArrayList;
import java.util.HexFormat;
import java.util.List;
import java.util.Set;
import java.util.concurrent.Executors;
import java.util.concurrent.Future;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.atomic.AtomicInteger;

import static org.junit.jupiter.api.Assertions.assertArrayEquals;
import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertFalse;
import static org.junit.jupiter.api.Assertions.assertThrows;
import static org.junit.jupiter.api.Assertions.assertTrue;

class ModuleRuntimeTest {
    @TempDir
    Path directory;
    private static final byte[] PAYLOAD = "complete module fixture".getBytes(StandardCharsets.UTF_8);

    @Test
    void rolesSelectTheirModulesInCatalogOrder() throws Exception {
        var catalog = catalog("role.lobby=core, lobby\nrole.pvp=core\n");
        assertEquals(List.of("core", "lobby"), catalog.selectRole("LOBBY").stream().map(ModuleCatalog.Module::id).toList());
        assertEquals(List.of("core"), catalog.selectRole("pvp").stream().map(ModuleCatalog.Module::id).toList());
        assertThrows(IllegalArgumentException.class, () -> catalog.selectRole("bedwars"));
    }

    @Test
    void rolesNamingUnknownModulesAreRejected() {
        assertThrows(IOException.class, () -> catalog("role.lobby=core,missing\n"));
    }

    @Test
    void explicitSelectionRejectsUnknownAndDuplicates() throws Exception {
        var catalog = catalog("");
        assertTrue(catalog.select(null).isEmpty());
        assertEquals("MeteusCore", catalog.select(" core ").getFirst().name());
        assertThrows(IllegalArgumentException.class, () -> catalog.select("missing"));
        assertThrows(IllegalArgumentException.class, () -> catalog.select("core,CORE"));
    }

    @Test
    void invalidIdsAndSizesAreRejected() {
        assertThrows(IllegalArgumentException.class, () -> new ModuleCatalog.Module("../outside", "Bad", "1", "0".repeat(64), 1));
        assertThrows(IllegalArgumentException.class,
            () -> new ModuleCatalog.Module("valid", "Bad", "1", "0".repeat(64), ModuleCatalog.MAX_MODULE_BYTES + 1));
    }

    @Test
    void extractionIsVerifiedAndCachedOnce() throws Exception {
        var module = module("core");
        Path cache = directory.resolve("cache");
        AtomicInteger opens = new AtomicInteger();
        ModuleCache.ResourceOpener opener = resource -> {
            assertEquals("META-INF/meteus/modules/core.jar", resource);
            opens.incrementAndGet();
            return new ByteArrayInputStream(PAYLOAD);
        };
        Path first = ModuleCache.materialize(module, cache, opener);
        Path second = ModuleCache.materialize(module, cache, opener);
        assertEquals(first, second);
        assertArrayEquals(PAYLOAD, Files.readAllBytes(first));
        assertEquals(1, opens.get());
    }

    @Test
    void tamperedCacheIsRejected() throws Exception {
        var module = module("core");
        Path cache = directory.resolve("cache");
        Path file = ModuleCache.materialize(module, cache, ignored -> new ByteArrayInputStream(PAYLOAD));
        byte[] changed = PAYLOAD.clone();
        changed[0] ^= 1;
        Files.write(file, changed);
        assertThrows(IOException.class, () -> ModuleCache.materialize(module, cache, ignored -> new ByteArrayInputStream(PAYLOAD)));
        assertThrows(IOException.class, () -> ModuleCache.verify(module, file));
    }

    @Test
    void wrongPayloadsNeverPublishAFile() throws Exception {
        var module = module("core");
        for (int length : new int[] {PAYLOAD.length - 1, PAYLOAD.length, PAYLOAD.length + 1}) {
            Path cache = directory.resolve("cache-" + length);
            assertThrows(IOException.class, () -> ModuleCache.materialize(module, cache, ignored -> new ByteArrayInputStream(new byte[length])));
            assertFalse(Files.exists(cache.resolve(module.sha256()).resolve(module.fileName())));
        }
    }

    @Test
    void pruneRemovesOnlyStaleHashes() throws Exception {
        var module = module("core");
        Path cache = directory.resolve("cache");
        ModuleCache.materialize(module, cache, ignored -> new ByteArrayInputStream(PAYLOAD));
        Path stale = Files.createDirectories(cache.resolve("f".repeat(64)));
        Files.writeString(stale.resolve("old.jar"), "old");
        ModuleCache.prune(cache, Set.of(module.sha256()));
        assertFalse(Files.exists(stale));
        assertTrue(Files.exists(cache.resolve(module.sha256()).resolve(module.fileName())));
    }

    @Test
    void concurrentMaterializationPublishesOneArtifact() throws Exception {
        var module = module("core");
        Path cache = directory.resolve("cache");
        AtomicInteger opens = new AtomicInteger();
        try (var executor = Executors.newFixedThreadPool(4)) {
            List<Future<Path>> results = new ArrayList<>();
            for (int i = 0; i < 8; i++) {
                results.add(executor.submit(() -> ModuleCache.materialize(module, cache, ignored -> {
                    opens.incrementAndGet();
                    return new ByteArrayInputStream(PAYLOAD);
                })));
            }
            for (var future : results) assertArrayEquals(PAYLOAD, Files.readAllBytes(future.get(5, TimeUnit.SECONDS)));
        }
        assertEquals(1, opens.get());
    }

    private ModuleCatalog catalog(String extra) throws Exception {
        var core = module("core");
        var lobby = module("lobby");
        String content = "format=1\nmodules=core,lobby\n"
            + "core.name=MeteusCore\ncore.version=1.0.0\ncore.size=" + core.size() + "\ncore.sha256=" + core.sha256() + "\n"
            + "lobby.name=MeteusLobby\nlobby.version=1.0.0\nlobby.size=" + lobby.size() + "\nlobby.sha256=" + lobby.sha256() + "\n"
            + extra;
        return ModuleCatalog.read(new ByteArrayInputStream(content.getBytes(StandardCharsets.UTF_8)));
    }

    private ModuleCatalog.Module module(String id) throws Exception {
        return new ModuleCatalog.Module(id, "Meteus" + id, "1.0.0",
            HexFormat.of().formatHex(MessageDigest.getInstance("SHA-256").digest(PAYLOAD)), PAYLOAD.length);
    }
}
