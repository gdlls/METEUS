package com.meteus.pot;

import com.meteus.kit.Kit;
import com.meteus.kit.KitRegistry;
import com.meteus.lobby.LobbyChunkGenerator;
import com.meteus.schematic.Schematic;
import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.format.NamedTextColor;
import org.bukkit.Bukkit;
import org.bukkit.Difficulty;
import org.bukkit.GameMode;
import org.bukkit.GameRules;
import org.bukkit.Location;
import org.bukkit.World;
import org.bukkit.WorldCreator;
import org.bukkit.entity.Player;
import org.bukkit.event.EventHandler;
import org.bukkit.event.EventPriority;
import org.bukkit.event.Listener;
import org.bukkit.event.player.PlayerRespawnEvent;
import org.bukkit.plugin.Plugin;

import java.io.File;
import java.io.IOException;

/**
 * POT 아레나 서비스.
 * - POT 전용 월드 로드 (POT.schem 스케매틱 기반 청크 생성)
 * - DPOT 킷 자동 지급
 * - 무한 리스폰 & 즉시 전투
 */
public final class POTService implements Listener {

    public static final String WORLD_NAME = "POT";

    private final Plugin plugin;
    private final KitRegistry kitRegistry;
    private World potWorld;
    private Location potSpawn;
    private LobbyChunkGenerator generator;
    private Schematic schematic;

    public POTService(Plugin plugin, KitRegistry kitRegistry) {
        this.plugin = plugin;
        this.kitRegistry = kitRegistry;
    }

    public void init() {
        loadPotWorld();
        startSpawnScan();
    }

    private Schematic loadPotSchematic() {
        File file = findPotSchematic();
        if (file != null && file.exists()) {
            try {
                plugin.getLogger().info("[POT] 파일에서 POT.schem 로딩 시작: " + file.getAbsolutePath());
                return Schematic.load(file);
            } catch (Throwable t) {
                plugin.getLogger().warning("[POT] POT.schem 파일 로드 실패: " + t.getMessage());
            }
        }

        // JAR 내부 리소스에서 탐색
        try {
            java.io.InputStream res = plugin.getResource("POT.schem");
            if (res != null) {
                try (java.io.InputStream in = res) {
                    plugin.getLogger().info("[POT] JAR 리소스에서 POT.schem 로딩 중...");
                    Schematic s = Schematic.load(in);
                    try {
                        plugin.saveResource("POT.schem", false);
                    } catch (Throwable ignored) {}
                    return s;
                }
            }
        } catch (Throwable t) {
            plugin.getLogger().warning("[POT] JAR 리소스 POT.schem 로드 실패: " + t.getMessage());
        }

        return null;
    }

    private File findPotSchematic() {
        // 1. plugin data folder
        File f1 = new File(plugin.getDataFolder(), "POT.schem");
        if (f1.exists()) return f1;
        // 2. server root folder
        File f2 = new File("POT.schem");
        if (f2.exists()) return f2;
        // 3. run folder
        File f3 = new File("run", "POT.schem");
        if (f3.exists()) return f3;
        return null;
    }

    private void loadPotWorld() {
        schematic = loadPotSchematic();
        if (schematic != null) {
            generator = new LobbyChunkGenerator(schematic, 64);
            plugin.getLogger().info("[POT] POT.schem 로드 성공 (" + schematic.width() + "x"
                    + schematic.height() + "x" + schematic.length() + ")");
        } else {
            plugin.getLogger().warning("[POT] POT.schem 파일을 찾을 수 없습니다.");
        }

        WorldCreator creator = new WorldCreator(WORLD_NAME);
        if (generator != null) {
            creator.generator(generator);
        }
        creator.environment(World.Environment.NORMAL);
        creator.generateStructures(false);

        // 플러그인 리로드 시에는 이미 로드된 월드를 먼저 찾는다.
        // Paper 는 월드를 소문자 키로 등록하므로 "POT" 이름 조회는 null 이 되고,
        // 그 상태로 createWorld 를 호출하면 "이미 존재하는 월드" IllegalArgumentException 으로
        // onEnable 전체가 실패한다.
        potWorld = Bukkit.getWorld(WORLD_NAME);
        if (potWorld == null) {
            potWorld = Bukkit.getWorld(WORLD_NAME.toLowerCase(java.util.Locale.ROOT));
        }
        if (potWorld == null) {
            try {
                potWorld = creator.createWorld();
            } catch (Throwable t) {
                plugin.getLogger().warning("[POT] POT 월드 생성 실패: " + t.getMessage());
                potWorld = Bukkit.getWorld(WORLD_NAME.toLowerCase(java.util.Locale.ROOT));
            }
        }

        if (potWorld != null) {
            applyWorldSettings(potWorld);
            if (generator != null) {
                potSpawn = generator.findSafeSpawn(potWorld);
            } else {
                potSpawn = potWorld.getSpawnLocation();
                if (potSpawn.getY() <= 0) {
                    potSpawn = new Location(potWorld, 0.5, 65, 0.5, 0f, 0f);
                }
            }
            potWorld.setSpawnLocation(potSpawn.getBlockX(), potSpawn.getBlockY(), potSpawn.getBlockZ());
            plugin.getLogger().info("[POT] POT 월드 로드 완료! 스폰 지점: " + potSpawn);
        } else {
            plugin.getLogger().severe("[POT] POT 월드를 로드할 수 없습니다!");
        }
    }

    private void applyWorldSettings(World w) {
        w.setDifficulty(Difficulty.HARD);
        w.setGameRule(GameRules.IMMEDIATE_RESPAWN, true);
        w.setGameRule(GameRules.NATURAL_HEALTH_REGENERATION, true);
        w.setGameRule(GameRules.ADVANCE_TIME, false);
        w.setGameRule(GameRules.ADVANCE_WEATHER, false);
        w.setGameRule(GameRules.KEEP_INVENTORY, true);
        w.setGameRule(GameRules.SHOW_DEATH_MESSAGES, true);
        // 발전 과제 토스트/달성 채팅 알림 금지.
        w.setGameRule(GameRules.SHOW_ADVANCEMENT_MESSAGES, false);
        w.setGameRule(GameRules.SPAWN_MOBS, false);
        w.setGameRule(GameRules.RANDOM_TICK_SPEED, 0);
        w.setTime(6000);
        w.setStorm(false);
        w.setThundering(false);
    }

    public World potWorld() {
        return potWorld;
    }

    public Location potSpawn() {
        return potSpawn != null ? potSpawn.clone() : null;
    }

    /** POT 아레나 고정 스폰 후보 (x, y, z). 입장·낙하 복귀 시 이 중 한 곳이 무작위로 선택된다. */
    private static final double[][] SPAWN_POINTS = {
            {19.5, 68, -6.5}, {36.5, 68, -3.5}, {46.5, 71, 15.5}, {-7.5, 68, -9.5},
            {-35.5, 72, 0}, {-26.5, 68, 9.5}, {-21.5, 69, -5.5}, {8.5, 74, -14.5},
            {-17.5, 74, -2.5}, {3.5, 74, 4.5}, {20.5, 69, 10.5}, {23.5, 68, 18.5},
            {34.5, 68, -13.5}, {9.5, 69, 15.5}, {9.5, 68, 5.5}
    };

    /** 고정 스폰 후보 중 하나를 무작위로 골라 반환한다. 월드가 없으면 null. */
    public Location randomSpawn() {
        if (potWorld == null) return null;
        double[] p = SPAWN_POINTS[java.util.concurrent.ThreadLocalRandom.current().nextInt(SPAWN_POINTS.length)];
        return new Location(potWorld, p[0], p[1], p[2], 0f, 0f);
    }

    public boolean isPotWorld(World world) {
        return world != null && potWorld != null && world.equals(potWorld);
    }

    private final java.util.List<Location> cobblestoneSpawns = new java.util.concurrent.CopyOnWriteArrayList<>();
    private final java.util.Random random = new java.util.Random();

    private static final int SCAN_RADIUS = 80;
    private static final int SCAN_MIN_Y = 40;
    private static final int SCAN_MAX_Y = 110;
    private volatile boolean spawnScanStarted;

    public Location findSafeCobblestoneSpawn() {
        java.util.List<Location> spawns = cobblestoneSpawns;
        if (!spawns.isEmpty()) {
            return spawns.get(java.util.concurrent.ThreadLocalRandom.current().nextInt(spawns.size())).clone();
        }
        // 아직 스캔 전/중이면 기본 스폰을 쓰고, 스캔은 백그라운드에서 한 번만 진행한다.
        // (예전: 첫 호출에서 메인 스레드가 약 47만 블록 + 청크 100여 개를 동기 조회했고,
        //  조약돌이 없는 맵이면 호출될 때마다 그 스캔을 반복했다.)
        startSpawnScan();
        return potSpawn();
    }

    /**
     * 조약돌 스폰 후보를 비동기로 찾는다: 청크는 비동기 로드 → 메인 스레드에서 스냅샷만 뜨고
     * → 블록 순회는 워커 스레드에서 수행.
     */
    private void startSpawnScan() {
        if (potWorld == null || spawnScanStarted) return;
        spawnScanStarted = true;
        World world = potWorld;
        int minC = -SCAN_RADIUS >> 4, maxC = SCAN_RADIUS >> 4;
        java.util.List<Location> found = new java.util.ArrayList<>();
        // 청크 스냅샷은 한 번에 하나만 살아 있도록 순차 체인으로 처리한다.
        // (예전에는 121개 스냅샷을 동시에 만들어 ~20MB 가 한 틱에 복사됐다)
        java.util.concurrent.CompletableFuture<Void> chain = java.util.concurrent.CompletableFuture.completedFuture(null);
        for (int cx = minC; cx <= maxC; cx++) {
            for (int cz = minC; cz <= maxC; cz++) {
                final int fcx = cx, fcz = cz;
                chain = chain.thenCompose(v -> world.getChunkAtAsync(fcx, fcz, true)
                        // Chunk#getChunkSnapshot 은 스레드 안전하지 않다. 청크 future 가 완료되는
                        // 메인 스레드에서 스냅샷을 만들고(thenApply), 스냅샷 순회만 워커에서 한다.
                        // 예전에는 thenApplyAsync 안에서 스냅샷을 떠 청크 내부 구조를 워커 스레드가
                        // 읽었다 — 청크 로드/언로드와 겹치면 CME/손상된 스냅샷이 발생할 수 있다.
                        .thenApply(chunk -> chunk.getChunkSnapshot(false, false, false))
                        .thenApplyAsync(snapshot -> {
                            scanSnapshot(world, snapshot, found);
                            return null;
                        }));
            }
        }
        chain.whenComplete((v, err) -> {
            if (err != null) {
                plugin.getLogger().warning("[POT] 조약돌 스폰 스캔 실패: " + err);
                // 한 번 실패로 영구 비활성화되지 않도록 래치를 되돌린다.
                spawnScanStarted = false;
                return;
            }
            if (found.isEmpty()) {
                // 스캔을 다시 켜면 입장/리스폰마다 121개 청크를 재스캔하게 된다. 결과가
                // "없음"인 것도 완료된 스캔이므로 래치를 유지한다(월드는 고정 아레나).
                plugin.getLogger().info("[POT] 조약돌 스폰 후보가 없어 기본 스폰을 사용합니다.");
                return;
            }
            cobblestoneSpawns.addAll(found);
            plugin.getLogger().info("[POT] 조약돌 스폰 후보 " + found.size() + "곳 준비 완료.");
        });
    }

    private static void scanSnapshot(World world, org.bukkit.ChunkSnapshot snap, java.util.List<Location> out) {
        int baseX = snap.getX() << 4, baseZ = snap.getZ() << 4;
        for (int lx = 0; lx < 16; lx++) {
            int x = baseX + lx;
            // 예전 탐색과 같은 표본: 반경 80 안의 짝수 좌표만.
            if (x < -SCAN_RADIUS || x > SCAN_RADIUS || (x & 1) != 0) continue;
            for (int lz = 0; lz < 16; lz++) {
                int z = baseZ + lz;
                if (z < -SCAN_RADIUS || z > SCAN_RADIUS || (z & 1) != 0) continue;
                for (int y = SCAN_MIN_Y; y <= SCAN_MAX_Y; y++) {
                    org.bukkit.Material mat = snap.getBlockType(lx, y, lz);
                    if (mat != org.bukkit.Material.COBBLESTONE && mat != org.bukkit.Material.MOSSY_COBBLESTONE) continue;
                    org.bukkit.block.data.BlockData above1 = snap.getBlockData(lx, y + 1, lz);
                    org.bukkit.block.data.BlockData above2 = snap.getBlockData(lx, y + 2, lz);
                    // 발과 머리 두 칸 모두 액체가 아니어야 한다(위 칸만 보면 머리가 물에 잠긴다).
                    if (isPassable(above1) && isPassable(above2)
                            && !isLiquid(above1.getMaterial()) && !isLiquid(above2.getMaterial())) {
                        out.add(new Location(world, x + 0.5, y + 1.0, z + 0.5));
                    }
                }
            }
        }
    }

    /** 스냅샷용 Block#isPassable 근사: 통과 가능한(고체가 아닌) 블록 — 공기, 풀, 꽃, 액체 등. */
    private static boolean isPassable(org.bukkit.block.data.BlockData data) {
        org.bukkit.Material m = data.getMaterial();
        return m.isAir() || !m.isSolid();
    }

    private static boolean isLiquid(org.bukkit.Material m) {
        return m == org.bukkit.Material.WATER || m == org.bukkit.Material.LAVA
                || m == org.bukkit.Material.BUBBLE_COLUMN;
    }

    /** 빨간 안내. 레거시 색 문자를 붙이지 않는다. */
    public static Component alert(String text) {
        return Component.text(text == null ? "" : text, NamedTextColor.RED);
    }

    public void joinPot(Player player) {
        if (potWorld == null) {
            player.sendMessage(alert("현재 POT 월드가 준비되지 않았습니다."));
            return;
        }
        var wp = com.meteus.MeteusPlugin.getInstance();
        if (wp != null && wp.ffaManager() != null && wp.ffaManager().isInFight(player)) {
            player.sendMessage(alert("전투 중에는 POT 아레나로 이동할 수 없습니다."));
            return;
        }
        Location spawn = randomSpawn();
        if (spawn == null) {
            player.sendMessage(alert("POT 아레나 스폰 지점을 찾지 못했습니다. 잠시 후 다시 시도해주세요."));
            return;
        }
        // 스폰이 있고 텔레포트가 시작된 뒤에만 랭크 큐를 뺀다. 좌표가 없으면 대기열에 남긴다.
        if (wp != null && wp.rankedService() != null) wp.rankedService().leaveQueue(player);
        // 텔레포트가 취소/실패했는데 킷을 지급하면 다른 월드(로비/아레나)에서 인벤토리가
        // 통째로 지워진다. 반드시 이동 성공을 확인한 뒤에만 상태를 바꾼다.
        // 또한 동기 teleport 는 목적지 청크가 없을 때 메인 스레드가 로드까지 기다리므로,
        // 비동기 텔레포트로 바꿔 입장 순간의 틱 프리즈를 없앤다.
        player.teleportAsync(spawn).thenAccept(ok -> {
            if (!ok || !player.isOnline() || !isPotWorld(player.getWorld())) {
                if (player.isOnline()) {
                    player.sendMessage(alert("POT 아레나로 이동할 수 없습니다."));
                }
                return;
            }
            player.setGameMode(GameMode.SURVIVAL);
            com.meteus.util.Players.heal(player);
            player.setFoodLevel(20);
            player.setFireTicks(0);
            player.setFallDistance(0);

            giveDpotKit(player);
            // 이동 시 안내 메시지 출력 생략 (요청 사항 반영)
        });
    }

    public void giveDpotKit(Player player) {
        Kit dpot = kitRegistry.getKit("DPOT");
        if (dpot != null) {
            dpot.apply(player);
        }
    }

    @EventHandler(priority = EventPriority.HIGH)
    public void onRespawn(PlayerRespawnEvent event) {
        Player player = event.getPlayer();
        if (true) return; // 사망 시 로비 복귀는 ConnectionListener 가 처리

        Location spawn = findSafeCobblestoneSpawn();
        if (spawn != null) {
            event.setRespawnLocation(spawn);
            Bukkit.getScheduler().runTask(plugin, () -> {
                if (player.isOnline() && isPotWorld(player.getWorld())) {
                    com.meteus.util.Players.heal(player);
                    player.setFoodLevel(20);
                    player.setFireTicks(0);
                    giveDpotKit(player);
                }
            });
        }
    }
}
