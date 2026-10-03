package org.qoneq.minestom.bootstrap;

import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.format.NamedTextColor;
import net.minestom.server.MinecraftServer;
import net.minestom.server.Auth;
import net.minestom.server.coordinate.Pos;
import net.minestom.server.entity.Player;
import net.minestom.server.event.GlobalEventHandler;
import net.minestom.server.event.player.AsyncPlayerConfigurationEvent;
import net.minestom.server.event.player.PlayerSpawnEvent;
import net.minestom.server.event.player.PlayerChatEvent;
import net.minestom.server.event.player.PlayerMoveEvent;
import net.minestom.server.event.player.PlayerDeathEvent;
import net.minestom.server.event.player.AsyncPlayerPreLoginEvent;
import java.util.concurrent.TimeUnit;
import net.minestom.server.event.server.ServerListPingEvent;
import net.minestom.server.instance.InstanceContainer;
import net.minestom.server.instance.InstanceManager;
import net.minestom.server.instance.block.Block;
import net.minestom.server.timer.TaskSchedule;
import net.minestom.server.command.builder.Command;
import io.github.togar2.pvp.MinestomPvP;
import io.github.togar2.pvp.feature.CombatFeatures;
import java.util.UUID;
import java.util.concurrent.atomic.AtomicInteger;
import org.qoneq.minestom.database.DatabaseManager;
import org.qoneq.minestom.listener.CombatListener;
import org.qoneq.minestom.manager.DuelManager;
import org.qoneq.minestom.manager.EconomyManager;
import org.qoneq.minestom.manager.PlayerDataManager;
import org.qoneq.minestom.gui.RankShopGUI;
import org.qoneq.minestom.command.*;
import org.qoneq.minestom.gui.KitSelectorGUI;
import org.qoneq.minestom.manager.*;
import org.qoneq.minestom.guild.GuildManager;
import org.qoneq.minestom.game.GameManager;
import org.qoneq.minestom.listener.*;
import org.qoneq.minestom.party.PartyManager;
import org.qoneq.minestom.manager.PartyBattleManager;
import org.qoneq.minestom.manager.RankingManager;
import org.qoneq.minestom.manager.ScoreboardManager;
import org.qoneq.minestom.manager.NameTagManager;
import org.qoneq.minestom.model.PlayerStats;
import org.qoneq.minestom.proxy.ProxyAuthFactory;
import org.qoneq.minestom.proxy.ProxySettings;

import org.qoneq.minestom.gui.*;
import org.qoneq.minestom.ServerServices;
import org.qoneq.minestom.ServerGuis;

/** Login, spawn, chat, death and disconnect handling. */
public final class PlayerLifecycleListeners {
    private PlayerLifecycleListeners() {
    }

    public static void register(GlobalEventHandler globalEventHandler, ServerServices s) {
        var config = s.config();
        var databaseManager = s.databaseManager();
        var banManager = s.banManager();
        var playerDataManager = s.playerDataManager();
        var positionHistoryManager = s.positionHistoryManager();
        var worldManager = s.worldManager();
        var lobbyManager = s.lobbyManager();
        var partyManager = s.partyManager();
        var regionManager = s.regionManager();
        var instancePoolManager = s.instancePoolManager();
        var kitCustomizationManager = s.kitCustomizationManager();
        var cosmeticManager = s.cosmeticManager();
        var guildManager = s.guildManager();
        var nameTagManager = s.nameTagManager();
        var duelManager = s.duelManager();
        var gameManager = s.gameManager();
        var matchResultManager = s.matchResultManager();
        var partyBattleManager = s.partyBattleManager();
        var playTimeManager = s.playTimeManager();
        var skinManager = s.skinManager();
        var rankingManager = s.rankingManager();
        var scoreboardManager = s.scoreboardManager();
        var opManager = s.opManager();
        var nickManager = s.nickManager();
        var economyManager = s.economyManager();
        var blockManager = s.blockManager();
        var friendManager = s.friendManager();
        var motdManager = s.motdManager();
        var rankManager = s.rankManager();
        var questManager = s.questManager();
        var combatListener = s.combatListener();
        var afkManager = s.afkManager();
        var stealthManager = s.stealthManager();
        var muteManager = s.muteManager();
        var chatManager = s.chatManager();
        var killMessageManager = s.killMessageManager();
        var replayManager = s.replayManager();
        var reportManager = s.reportManager();
        var emergencyManager = s.emergencyManager();
        var deathMessageListener = s.deathMessageListener();
        globalEventHandler.addListener(AsyncPlayerPreLoginEvent.class, event -> {
            UUID uuid = event.getPlayerUuid();
            if (banManager.isBanned(uuid)) {
                String reason = banManager.getBanReason(uuid);
                java.util.Date expiry = banManager.getBanExpiry(uuid);
                event.getConnection().kick(banManager.formatBanMessage(reason, expiry));
                return;
            }
            // username 형식 검증. proxy 우회로 비정상 username이 들어오면 차단.
            String username = event.getUsername();
            if (!org.qoneq.minestom.security.SecurityManager.isValidUsername(username)) {
                event.getConnection().kick(Component.text(
                        "§c유효하지 않은 사용자명입니다. 마인크래프트 클라이언트를 다시 시작해주세요.",
                        NamedTextColor.RED));
            }
        });

        globalEventHandler.addListener(AsyncPlayerConfigurationEvent.class, event -> {
            Player player = event.getPlayer();
            if (!DuplicateLoginGuard.handle(player)) {
                return;
            }

            java.util.concurrent.CompletableFuture<net.minestom.server.entity.PlayerSkin> skinFuture =
                    skinManager.fetchSkin(player.getUsername());
            try {
                java.util.concurrent.CompletableFuture.allOf(
                        playerDataManager.preloadStats(player.getUuid()),
                        kitCustomizationManager.preloadLayouts(player.getUuid()),
                        friendManager.preloadFriends(player.getUuid()),
                        blockManager.preloadBlocks(player.getUuid())
                ).orTimeout(2, TimeUnit.SECONDS).join();
            } catch (java.util.concurrent.CompletionException failure) {
                if (failure.getCause() instanceof java.util.concurrent.TimeoutException) {
                    org.qoneq.minestom.util.SafeLog.warn(
                            "Timed out while preloading login data for " + player.getUsername(),
                            failure.getCause());
                } else {
                    org.qoneq.minestom.util.SafeLog.warn("Failed to preload login data", failure);
                }
                player.kick(Component.text(
                        "플레이어 데이터를 불러오지 못했습니다. 잠시 후 다시 시도해 주세요.",
                        NamedTextColor.RED));
                return;
            }

            skinFuture.thenAccept(skin -> {
                if (skin != null && player.isOnline()) {
                    MinecraftServer.getSchedulerManager().scheduleNextTick(() -> player.setSkin(skin));
                }
            }).exceptionally(failure -> {
                org.qoneq.minestom.util.SafeLog.warn("Failed to load skin for " + player.getUsername(), failure);
                return null;
            });

            event.setSpawningInstance(worldManager.getLobby());
            player.setRespawnPoint(worldManager.getLobbySpawn());
            // Respawn mode is handled manually in listeners via player.respawn()
        });

        // Previous-instance map used to reset item cooldowns when a player changes instances.
        java.util.Map<UUID, net.minestom.server.instance.Instance> playerPreviousInstance = new java.util.concurrent.ConcurrentHashMap<>();

        globalEventHandler.addListener(PlayerSpawnEvent.class, event -> {
            final Player player = event.getPlayer();
            // NPC(리플레이 재생용) 는 실제 접속 플레이어가 아니므로 모든 로그인 처리 스킵
            if (player instanceof org.qoneq.minestom.replay.ReplayNPCPlayer) return;

            if (event.isFirstSpawn()) {
                // PlayerIndex 갱신 (O(1) username → Player lookup)
                org.qoneq.minestom.util.PlayerIndex.onJoin(player);
                PlayerStats stats = playerDataManager.getStats(player.getUuid());
                stats.setName(player.getUsername());
                playTimeManager.onLogin(player);
                
                java.time.ZoneId kst = java.time.ZoneId.of("Asia/Seoul");
                java.time.ZonedDateTime now = java.time.ZonedDateTime.now(kst);
                java.time.ZonedDateTime lastResetTime = java.time.Instant.ofEpochMilli(stats.getLastPeriodicReset()).atZone(kst);

                if (stats.getLastPeriodicReset() == 0 || now.toLocalDate().isAfter(lastResetTime.toLocalDate())) {
                    if (stats.getLastPeriodicReset() > 0) {
                        player.sendMessage(Component.text("§b[알림] §f일일 퀘스트가 초기화되었습니다!"));
                    }
                    stats.resetPeriodicStats();
                }

                if (stats.isFirstJoin()) {
                    stats.setFirstJoin(false);
                    playerDataManager.save(player.getUuid());
                }

                player.getInventory().clear();
                player.setHealth(20f);
                org.qoneq.minestom.util.FoodPolicy.lock(player);
                player.setLevel(0);
                player.setExp(0f);
                player.clearEffects();
                player.setFireTicks(0);

                MinecraftServer.getSchedulerManager().buildTask(() -> {
                    if (player.isOnline()) {
                        nameTagManager.initPlayerNameTags(player);
                        scoreboardManager.initPlayer(player);
                    }
                }).delay(net.minestom.server.timer.TaskSchedule.tick(20)).schedule();

                if (stats.getRank().isAtLeast(org.qoneq.minestom.rank.Rank.MASTER)) {
                    player.playSound(net.kyori.adventure.sound.Sound.sound(
                            net.minestom.server.sound.SoundEvent.ENTITY_PLAYER_LEVELUP,
                            net.kyori.adventure.sound.Sound.Source.MASTER, 1.0f, 1.0f));
                }

                // 랭크 기반 permission level (OWNER=4, ADMIN=3, MOD=2). ops.json OP 가 최우선.
                int permissionLevel = stats.getRank().getPermissionLevel();
                if (opManager.isOp(player)) permissionLevel = 4;
                player.setPermissionLevel(permissionLevel);
                player.refreshCommands();

                player.setInvulnerable(true);
                lobbyManager.giveLobbyItems(player);

                gameManager.refreshVisibility(player);
                afkManager.updateActivity(player);
            } else {
                player.setHealth(20f);
                org.qoneq.minestom.util.FoodPolicy.lock(player);
                player.clearEffects();
                player.setFireTicks(0);
                player.setInvulnerable(player.getInstance() == worldManager.getLobby());
                nameTagManager.updateNameTag(player);
            }

            boolean inLobby = player.getInstance() == worldManager.getLobby();
            PlayerStats currentStats = playerDataManager.getStats(player.getUuid());
            if (currentStats != null) {
                // 닉네임 사용 중에는 선택 랭크의 비행 혜택만 적용
                org.qoneq.minestom.rank.Rank effectiveRank =
                        NickManager.getEffectiveRank(player.getUuid(), currentStats.getRank());
                player.setAllowFlying(inLobby && effectiveRank.canFly() && currentStats.isLobbyFlyEnabled());
            } else {
                player.setAllowFlying(false);
            }
            if (!inLobby) {
                player.setFlying(false);
            }

            // Clear item cooldowns when changing instances/worlds
            net.minestom.server.instance.Instance currentInstance = player.getInstance();
            net.minestom.server.instance.Instance previousInstance = playerPreviousInstance.get(player.getUuid());
            if (previousInstance != null && previousInstance != currentInstance) {
                java.util.Map<String, Long> cooldownMap = player.getTag(
                    io.github.togar2.pvp.feature.cooldown.VanillaItemCooldownFeature.COOLDOWN_END);
                if (cooldownMap != null && !cooldownMap.isEmpty()) {
                    cooldownMap.clear();
                }
            }
            playerPreviousInstance.put(player.getUuid(), currentInstance);
        });



        globalEventHandler.addListener(PlayerChatEvent.class, event -> {
            Player player = event.getPlayer();
            if (muteManager.isMuted(player.getUuid())) {
                MuteManager.MuteInfo info = muteManager.getMuteInfo(player.getUuid());
                player.sendMessage(Component.text("§c현재 채팅 금지 상태입니다. §7(남은 시간: " + muteManager.formatTimeLeft(info.getExpiry()) + ")"));
                player.sendMessage(Component.text("§c사유: §f" + info.getReason()));
                event.setCancelled(true);
                return;
            }
            System.out.println("[CHAT] " + player.getUsername() + ": " + event.getRawMessage());
            afkManager.updateActivity(player);
            event.setCancelled(true);
            chatManager.handleChat(player, event.getRawMessage());
        });

        globalEventHandler.addListener(net.minestom.server.event.entity.EntitySpawnEvent.class, event -> {
            // 리플레이 재생 엔티티는 화살 자동 제거에서 제외
            if (Boolean.TRUE.equals(event.getEntity().getTag(
                    net.minestom.server.tag.Tag.Boolean("replay_entity")))) return;
            if (event.getEntity().getEntityType() == net.minestom.server.entity.EntityType.ARROW || 
                event.getEntity().getEntityType() == net.minestom.server.entity.EntityType.SPECTRAL_ARROW) {
                MinecraftServer.getSchedulerManager().buildTask(event.getEntity()::remove)
                        .delay(java.time.Duration.ofSeconds(10))
                        .schedule();
            }
        });

        globalEventHandler.addListener(PlayerDeathEvent.class, event -> {
            Player player = event.getPlayer();
            if (duelManager.isInDuel(player) || gameManager.isInCombat(player)) {
                matchResultManager.snapshotOnDeath(player);
            }

            deathMessageListener.handleDeath(event);

            if (duelManager.isInDuel(player)) {
                duelManager.handleDeath(player);
                return;
            }
            if (partyBattleManager.isInBattle(player)) {
                return; // DeathMessageListener handles internal party-battle flow.
            }

            // 1-tick delay keeps the death screen from showing and ensures
            // dependent state (e.g. matchResult snapshot) is fully written
            // before the respawn event fires.
            MinecraftServer.getSchedulerManager().buildTask(player::respawn)
                    .delay(net.minestom.server.timer.TaskSchedule.tick(1))
                    .schedule();
            
            if (gameManager.isInGame(player)) {
                gameManager.getPlayerGame(player).handleDeath(player);
                return;
            }

        });

        globalEventHandler.addListener(net.minestom.server.event.player.PlayerDisconnectEvent.class, event -> {
            Player player = event.getPlayer();
            // PlayerIndex 갱신
            org.qoneq.minestom.util.PlayerIndex.onQuit(player);
            if (gameManager.isInCombat(player)) {
                Player opponent = gameManager.getCombatOpponent(player);
                if (opponent != null) {
                    gameManager.endCombat(player, opponent);
                }
            }
            if (duelManager.isInDuel(player)) {
                duelManager.leaveDuel(player);
            }
            if (partyBattleManager.isInBattle(player)) {
                partyBattleManager.leaveBattle(player);
            }
            if (gameManager.isInGame(player)) {
                gameManager.leaveGame(player);
            }
            duelManager.leaveQueue(player, false);
            org.qoneq.minestom.manager.CountdownManager.endCountdown(player.getUuid());
            org.qoneq.minestom.gui.DuelInviteGUI.removeDraft(player.getUuid());
            emergencyManager.onDisconnect(player);
            afkManager.onDisconnect(player);
            positionHistoryManager.removePlayer(player);
            playTimeManager.onDisconnect(player);
            scoreboardManager.removePlayer(player);
            nameTagManager.removeSelfNameTag(player);
            friendManager.unloadPlayerData(player.getUuid());
            blockManager.unloadPlayerData(player.getUuid());
            combatListener.onDisconnect(player);
            killMessageManager.onDisconnect(player);
            chatManager.onDisconnect(player);
            kitCustomizationManager.onDisconnect(player);
            nickManager.onDisconnect(player);
            matchResultManager.onDisconnect(player.getUuid());
            MiningAuthorityListener.clear(player.getUuid());
            WoodAxeBuilderTool.clearPlayerData(player.getUuid());
            playerPreviousInstance.remove(player.getUuid());
            partyManager.onDisconnect(player);
            guildManager.onDisconnect(player);
        // Use immediate async save to avoid losing data on disconnect
        org.qoneq.minestom.security.SecurityManager.clearPlayer(player.getUuid());
            playerDataManager.saveImmediate(player.getUuid());
            playerDataManager.unload(player.getUuid());
        });

    }
}
