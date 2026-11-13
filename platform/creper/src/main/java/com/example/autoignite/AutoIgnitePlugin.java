package com.example.autoignite;

import org.bukkit.Location;
import org.bukkit.Material;
import org.bukkit.event.block.Action;
import org.bukkit.event.player.PlayerInteractEvent;
import org.bukkit.block.Block;
import org.bukkit.command.Command;
import org.bukkit.command.CommandSender;
import org.bukkit.entity.Creeper;
import org.bukkit.entity.Player;
import org.bukkit.entity.TNTPrimed;
import org.bukkit.event.EventHandler;
import org.bukkit.event.EventPriority;
import org.bukkit.event.Listener;
import org.bukkit.event.block.BlockPlaceEvent;
import org.bukkit.event.entity.CreatureSpawnEvent;
import org.bukkit.inventory.EquipmentSlot;
import org.bukkit.inventory.ItemStack;
import org.bukkit.inventory.PlayerInventory;
import org.bukkit.plugin.java.JavaPlugin;
import org.bukkit.scoreboard.Objective;
import org.bukkit.scoreboard.Scoreboard;
import org.bukkit.util.Vector;

import java.util.SplittableRandom;

/**
 * Creeper PvP auto-ignite, Paper edition. This is a port of the two blocks in
 * the cpvp data pack that the vanilla game cannot express:
 *
 *   cpvp:tnt/prime          placed TNT becomes a primed TNT right away
 *   cpvp:ignite_creeper     creepers from the kit lit the moment they exist
 *
 * Scope: only players holding the creeper kit (scoreboard tag cpvp_kit, set by
 * the data pack when a kit is handed out) get this. Their TNT placements are
 * primed, and creepers spawned from their creeper spawn egg are lit. Everyone
 * else's TNT and creepers stay vanilla.
 *
 * Both systems are active if this plugin and the data pack are installed at the
 * same time, so every entry point here also stamps the tag the data pack keys
 * off (cpvp_ign / autoignite) and pushes the fuses into cpvp.cfg, and the
 * plugin turns the data pack's block-scan primer off. One TNT placed, one
 * explosion - whichever system gets there first wins.
 */
public final class AutoIgnitePlugin extends JavaPlugin implements Listener {

    /** 설치 직후 TNT가 위로 뛰어오르는 초기 속도 (데이터팩 prime.mcfunction의 0.2d) */
    private static final double TNT_JUMP_MOTION = 0.2;
    /** 데이터팩 prime_pre.mcfunction의 좌우 드리프트 범위: random -20..20 결과 x 0.001 = +/-0.02 */
    private static final int TNT_DRIFT_RANGE = 20;
    /** 데이터팩이 크리퍼 점화 때 붙이는 태그 - 이걸 안 붙이면 datapack이 같은 크리퍼를 또 점화한다 */
    private static final String DATAPACK_IGNITE_TAG = "cpvp_ign";
    /** 데이터팩이 크리퍼 킷을 받은 플레이어에게 붙이는 태그. 이 태그가 있어야 자동 점화 대상이다. */
    private static final String KIT_TAG = "cpvp_kit";
    /** 킷 플레이어의 크리퍼 알로 소환된 크리퍼임을 표시하는 태그 */
    private static final String KIT_EGG_TAG = "cpvp_kitegg";

    private final SplittableRandom random = new SplittableRandom();
    /** 킷 플레이어가 크리퍼 알을 쓴 서버 틱. 같은 틱의 SPAWNER_EGG 소환만 점화한다. */
    private int kitEggTick = -1;
    /** 위 틱에 알을 쓴 킷 플레이어. 같은 틱에 다른 사람이 만든 크리퍼를 점화하지 않기 위한 기준. */
    private java.util.UUID kitEggPlayer;

    private int tntFuseTicks;
    private boolean tntJump;
    private double tntRise;
    private int tntDriftRange;
    private boolean tntAutoPrime;
    private int creeperFuseTicks;
    private boolean creeperPaperFuseOffset;
    private int creeperFuseOffsetTicks;

    @Override
    public void onEnable() {
        saveDefaultConfig();
        loadSettings();
        getServer().getPluginManager().registerEvents(this, this);
        // 데이터팩이 플러그인보다 나중에 로드될 수 있으므로 몇 번에 나눠 동기화한다.
        for (long delay : new long[] {0L, 20L, 100L, 200L}) {
            getServer().getScheduler().runTaskLater(this, this::syncDatapackConfig, delay);
        }
        getLogger().info("Creper enabled: TNT fuse " + tntFuseTicks + "t ("
                + (tntFuseTicks / 20.0) + "s), creeper fuse " + creeperFuseTicks + "t");
    }

    private void loadSettings() {
        reloadConfig();
        tntFuseTicks = Math.max(1, getConfig().getInt("tnt.fuse-ticks", 20));
        tntJump = getConfig().getBoolean("tnt.jump", true);
        tntRise = getConfig().getDouble("tnt.rise", 0.5);
        tntDriftRange = Math.max(0, getConfig().getInt("tnt.drift-range", TNT_DRIFT_RANGE));
        tntAutoPrime = getConfig().getBoolean("tnt.auto-prime", true);
        creeperFuseTicks = Math.max(1, getConfig().getInt("creeper.fuse-ticks", 20));
        creeperPaperFuseOffset = getConfig().getBoolean("creeper.paper-fuse-offset", true);
        creeperFuseOffsetTicks = Math.max(0, getConfig().getInt("creeper.fuse-offset-ticks", 4));
    }

    /** 이 플레이어가 크리퍼 킷을 받은 상태인지 (킷 전용 자동 점화의 기준) */
    private static boolean isKitPlayer(Player player) {
        return player != null && player.getScoreboardTags().contains(KIT_TAG);
    }

    // ------------------------------------------------------------------
    // TNT: 설치하자마자 바로 점화, fuse-ticks 틱 뒤에 폭발
    // ------------------------------------------------------------------
    // Paper는 버전에 따라 Level.setBlock을 BlockPlaceEvent 앞으로 두기도 하고
    // 뒤로 두기도 한다. 이벤트를 안에서 setType(AIR)로 지우면, 이벤트를 먼저
    // 쏘는 빌드에서는 바닐라가 곧바로 TNT 블록을 다시 심어버린다. 그게 남아서
    // 데이터팩의 스캔이 두 번째 TNT를 점화했고 "TNT 2개가 붙는" 원인이었다.
    //
    // 그래서 버전에 의존하지 않는 방법만 쓴다: 이벤트를 취소해서 블록 자체가
    // 생기지 않게 하고, 취소된 이벤트는 아이템을 안 먹으므로 그걸 직접 처리한
    // 뒤 점화 엔티티 딱 하나를 소환한다.
    // ------------------------------------------------------------------

    // MONITOR: 다른 플러그인(아레나 보호, 월드 보호 등)이 먼저 설치를 허용/거부한 뒤에만
    // 점화한다. LOWEST 에서 취소하면 보호 플러그인의 검사를 건너뛰어, 설치가 막힌 자리
    // (허브, 경계 밖)에도 점화된 TNT가 생겼다.
    @EventHandler(priority = EventPriority.MONITOR, ignoreCancelled = true)
    public void onTntPlace(BlockPlaceEvent event) {
        if (!tntAutoPrime || !event.canBuild()) {
            return;
        }
        Block block = event.getBlockPlaced();
        if (block.getType() != Material.TNT) {
            return;
        }
        // 킷을 받지 않은 플레이어의 TNT는 건드리지 않는다 (바닐라 설치)
        if (!isKitPlayer(event.getPlayer())) {
            return;
        }
        Location at = block.getLocation();

        // 1. 설치 자체를 막는다. 취소하면 바닐라가 블록을 되돌리거나 아예 심지
        //    않으므로, 어느 빌드에서도 TNT 블록이 남지 않는다.
        event.setCancelled(true);

        // 2. 취소된 설치는 아이템을 소모하지 않는다. 안 빼면 TNT가 무한 생성된다.
        consumeOneTnt(event);

        // 3. 데이터팩과 같은 자리에 딱 하나만 점화시킨다.
        prime(at, event.getPlayer(), "place");

        // 4. 이 빌드가 그래도 블록을 심었으면, 엔티티를 더 만들지 않고 블록만 지운다.
        Block leftover = at.getBlock();
        if (leftover.getType() == Material.TNT) {
            leftover.setType(Material.AIR, false);
        }
    }

    /**
     * 취소된 BlockPlaceEvent는 손에 든 TNT를 줄이지 않는다. 실제로 사용된 손의
     * 슬롯에서 1개만 줄여야 vanilla 설치와 같은 인벤토리 결과가 된다.
     */
    private void consumeOneTnt(BlockPlaceEvent event) {
        Player player = event.getPlayer();
        PlayerInventory inv = player.getInventory();
        EquipmentSlot slot = event.getHand() == EquipmentSlot.OFF_HAND
                ? EquipmentSlot.OFF_HAND
                : EquipmentSlot.HAND;
        ItemStack stack = inv.getItem(slot);
        if (stack == null || stack.getType().isAir()) {
            return;
        }
        if (stack.getAmount() <= 1) {
            inv.setItem(slot, null);
        } else {
            ItemStack smaller = stack.clone();
            smaller.setAmount(stack.getAmount() - 1);
            inv.setItem(slot, smaller);
        }
    }

    /** 데이터팩 prime_pre + prime: 점화 엔티티 소환 (상승 오프셋 + 점프 + 드리프트) */
    private TNTPrimed prime(Location center, Player source, String debugTag) {
        var world = center.getWorld();
        if (world == null) {
            return null;
        }
        Location spawnAt = center.clone().add(0.5, tntRise, 0.5);
        TNTPrimed tnt = world.spawn(spawnAt, TNTPrimed.class, entity -> {
            entity.setFuseTicks(tntFuseTicks);
            if (source != null) {
                entity.setSource(source);
            }
            if (tntJump) {
                entity.setVelocity(new Vector(drift(), TNT_JUMP_MOTION, drift()));
            }
        });
        tnt.addScoreboardTag("autoignite");
        tnt.addScoreboardTag("autoignite_" + debugTag);
        return tnt;
    }

    private double drift() {
        if (tntDriftRange == 0) {
            return 0.0;
        }
        return (random.nextInt(tntDriftRange * 2 + 1) - tntDriftRange) * 0.001;
    }

    // ------------------------------------------------------------------
    // Creeper: 소환되자마자 점화
    // ------------------------------------------------------------------

    /**
     * 킷 플레이어가 크리퍼 알을 쓰는 순간을 기록한다. 알 사용은 같은 틱 안에서
     * 소환 이벤트로 이어지므로, 이 틱에 SPAWNER_EGG로 생긴 크리퍼만 킷 크리퍼다.
     */
    @EventHandler(priority = EventPriority.NORMAL, ignoreCancelled = true)
    public void onKitEggUse(PlayerInteractEvent event) {
        if (event.getAction() != Action.RIGHT_CLICK_BLOCK && event.getAction() != Action.RIGHT_CLICK_AIR) {
            return;
        }
        ItemStack item = event.getItem();
        if (item == null || item.getType() != Material.CREEPER_SPAWN_EGG) {
            return;
        }
        if (!isKitPlayer(event.getPlayer())) {
            return;
        }
        kitEggTick = getServer().getCurrentTick();
        kitEggPlayer = event.getPlayer().getUniqueId();
    }

    @EventHandler(priority = EventPriority.MONITOR, ignoreCancelled = true)
    public void onCreeperSpawn(CreatureSpawnEvent event) {
        if (!(event.getEntity() instanceof Creeper creeper)) {
            return;
        }
        // 킷 플레이어의 크리퍼 알로 나온 것만 점화. 자연 스폰/명령어 소환은 바닐라 그대로.
        if (event.getSpawnReason() != CreatureSpawnEvent.SpawnReason.SPAWNER_EGG
                || kitEggTick != getServer().getCurrentTick()) {
            return;
        }
        // 알을 쓴 킷 플레이어 근처에서 생긴 크리퍼만 인정한다(같은 틱의 다른 사람 알 제외).
        Player user = kitEggPlayer == null ? null : getServer().getPlayer(kitEggPlayer);
        if (user == null || !user.isOnline() || !isKitPlayer(user)
                || user.getWorld() != creeper.getWorld()
                || user.getLocation().distanceSquared(creeper.getLocation()) > 8.0 * 8.0) {
            return;
        }
        ignite(creeper);
    }

    private void ignite(Creeper creeper) {
        // 데이터팩 ignite_creeper.mcfunction과 동일: 소환 즉시 점화
        // setFuseTicks는 "이미 경과한 틱"이므로 0에서 시작해야 max까지 카운트됨
        // Paper 1.21.4 실측: 실제 폭발까지 틱 = max - 4 (swell 진입에 4틱 소모).
        // paper-fuse-offset: true면 보정치를 더해 설정한 틱 그대로 폭발.
        int offset = creeperPaperFuseOffset ? creeperFuseOffsetTicks : 0;
        creeper.setMaxFuseTicks(creeperFuseTicks + offset);
        creeper.setFuseTicks(0);
        creeper.setIgnited(true);
        creeper.addScoreboardTag("autoignite");
        creeper.addScoreboardTag(KIT_EGG_TAG);
        // 데이터팩 ignite_creeper는 tag=!cpvp_ign만 보고 건너뛴다. 이 태그가
        // 없으면 데이터팩이 같은 크리퍼의 Fuse를 덮어써서插件 설정이 통째로
        // 무시되고, fuse 값이 잘못되면 즉시 폭발한다.
        creeper.addScoreboardTag(DATAPACK_IGNITE_TAG);
    }

    // ------------------------------------------------------------------
    // 데이터팩과의 정합화: 같은 값을 양쪽에 쓰고, 블록 스캔 점화는 끈다
    // ------------------------------------------------------------------

    /**
     * cpvp.cfg에 점화 수치를 맞추고 #tntprime을 0으로 둔다. 0이면 데이터팩은
     * 인벤토리 개수 변화를 감시하다 주변 TNT 블록을 스캔해서 점화하는 과정을
     * 통째로 건너뛴다. 이 플러그인이 설치 이벤트에서 정확히 한 번만 처리하므로
     * TNT가 두 번 붙을 여지가 사라진다.
     */
    private void syncDatapackConfig() {
        Scoreboard board = getServer().getScoreboardManager().getMainScoreboard();
        Objective cfg = board.getObjective("cpvp.cfg");
        if (cfg == null) {
            return; // 바닐라 서버 또는 데이터팩 미설치
        }
        cfg.getScore("#fuse").setScore(creeperFuseTicks);
        cfg.getScore("#tntfuse").setScore(tntFuseTicks);
        cfg.getScore("#tntrise").setScore((int) Math.round(tntRise * 1000.0));
        cfg.getScore("#tntdrift").setScore(tntDriftRange > 0 ? 1 : 0);
        if (tntAutoPrime) {
            cfg.getScore("#tntprime").setScore(0);
        }
    }

    // ------------------------------------------------------------------
    // 테스트/운영 명령어: /creper tnt [ticks] [x y z]
    // ------------------------------------------------------------------

    @Override
    public boolean onCommand(CommandSender sender, Command command, String label, String[] args) {
        if (args.length >= 1 && args[0].equalsIgnoreCase("tnt")) {
            int ticks = tntFuseTicks;
            int first = 1;
            // "tnt [ticks] x y z" 또는 "tnt x y z" 둘 다 받는다
            if (args.length >= 5) {
                try {
                    ticks = Math.max(1, Integer.parseInt(args[1]));
                } catch (NumberFormatException e) {
                    sender.sendMessage("유효하지 않은 틱: " + args[1]);
                    return true;
                }
                first = 2;
            }
            Location loc;
            if (args.length >= first + 3) {
                var world = sender instanceof Player p ? p.getWorld() : getServer().getWorlds().get(0);
                try {
                    loc = new Location(world,
                            Double.parseDouble(args[first]),
                            Double.parseDouble(args[first + 1]),
                            Double.parseDouble(args[first + 2]));
                } catch (NumberFormatException e) {
                    sender.sendMessage("좌표가 올바르지 않습니다: " + e.getMessage());
                    return true;
                }
            } else if (sender instanceof Player p) {
                loc = p.getLocation();
            } else {
                loc = getServer().getWorlds().get(0).getSpawnLocation();
            }
            TNTPrimed tnt = prime(loc, sender instanceof Player p ? p : null, "cmd");
            if (tnt != null) {
                tnt.setFuseTicks(ticks);
                sender.sendMessage("[Creper] TNT primed at " + loc.getBlockX() + " " + loc.getBlockY() + " "
                        + loc.getBlockZ() + " fuse=" + tnt.getFuseTicks() + "t");
            } else {
                sender.sendMessage("[Creper] 해당 월드를 찾을 수 없어 점화하지 못했습니다.");
            }
            return true;
        }
        if (args.length >= 1 && args[0].equalsIgnoreCase("reload")) {
            loadSettings();
            syncDatapackConfig();
            sender.sendMessage("[Creper] reloaded: tnt=" + tntFuseTicks + "t rise=" + tntRise
                    + " auto-prime=" + tntAutoPrime + " creeper=" + creeperFuseTicks + "t"
                    + (creeperPaperFuseOffset ? " (+offset " + creeperFuseOffsetTicks + ")" : "")
                    + " kit-only=true");
            return true;
        }
        sender.sendMessage("사용법: /creper tnt [ticks] [x y z] | /creper reload");
        return true;
    }
}
