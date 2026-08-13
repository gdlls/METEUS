package org.qoneq.minestom.game;

import net.kyori.adventure.text.Component;
import net.kyori.adventure.title.Title;
import net.minestom.server.MinecraftServer;
import net.minestom.server.coordinate.Pos;
import net.minestom.server.entity.GameMode;
import net.minestom.server.entity.Player;
import net.minestom.server.entity.attribute.Attribute;
import net.minestom.server.timer.TaskSchedule;
import org.qoneq.minestom.kit.PVPKit;
import org.qoneq.minestom.manager.PlayerDataManager;
import org.qoneq.minestom.model.PlayerStats;
import org.qoneq.minestom.manager.KitCustomizationManager;
import org.qoneq.minestom.manager.WorldManager;
import org.qoneq.minestom.manager.NameTagManager;

import java.time.Duration;
import java.util.*;
import java.util.concurrent.ConcurrentHashMap;
import static org.qoneq.minestom.util.MessageUtils.legacy;

public class FFAMode extends AbstractGameMode {
    private org.qoneq.minestom.manager.MatchResultManager matchResultManager;
    private final PlayerDataManager playerDataManager;
    private final WorldManager worldManager;
    private final KitCustomizationManager kitCustomizationManager;
    private final org.qoneq.minestom.manager.NameTagManager nameTagManager;
    private final org.qoneq.minestom.manager.DuelManager duelManager;
    private org.qoneq.minestom.manager.LobbyManager lobbyManager;
    private final Map<UUID, PVPKit> playerKits = new ConcurrentHashMap<>();
    private final Set<UUID> waitingPlayers = Collections.newSetFromMap(new ConcurrentHashMap<>());
    private final Map<UUID, UUID> activeCombat = new ConcurrentHashMap<>();
    private final Map<UUID, UUID> pendingHits = new ConcurrentHashMap<>();
    private final Map<PVPKit, java.util.concurrent.atomic.AtomicInteger> kitPlayerCount = new ConcurrentHashMap<>();

    private org.qoneq.minestom.manager.InstancePoolManager instancePoolManager;
    private final Map<UUID, org.qoneq.minestom.duel.DuelArena> playerArenas = new ConcurrentHashMap<>();
    private GameManager gameManager;

    public FFAMode(PlayerDataManager playerDataManager, WorldManager worldManager,
            KitCustomizationManager kitCustomizationManager, NameTagManager nameTagManager,
            org.qoneq.minestom.manager.DuelManager duelManager) {
        super("FFA");
        this.playerDataManager = playerDataManager;
        this.worldManager = worldManager;
        this.kitCustomizationManager = kitCustomizationManager;
        this.nameTagManager = nameTagManager;
        this.duelManager = duelManager;
    }

    public void setGameManager(GameManager gameManager) {
        this.gameManager = gameManager;
    }

    public void setInstancePoolManager(org.qoneq.minestom.manager.InstancePoolManager instancePoolManager) {
        this.instancePoolManager = instancePoolManager;
    }

    public void setLobbyManager(org.qoneq.minestom.manager.LobbyManager lobbyManager) {
        this.lobbyManager = lobbyManager;
    }

    public void setMatchResultManager(org.qoneq.minestom.manager.MatchResultManager matchResultManager) {
        this.matchResultManager = matchResultManager;
    }

    @Override
    public void joinGame(Player player) {
        joinGame(player, false);
    }

    public void joinGame(Player player, boolean isFirstSpawn) {
        if (isFirstSpawn) {
            return;
        }

        players.add(player.getUuid());
        waitingPlayers.add(player.getUuid());

        player.setGameMode(GameMode.SURVIVAL);
        player.setInvulnerable(false);

        if (gameManager != null) {
            gameManager.refreshVisibility(player);
            gameManager.setPlayerGame(player, this);
        }

        nameTagManager.updateNameTag(player);
        
        // Give lobby items
        if (lobbyManager != null) {
            lobbyManager.giveLobbyItems(player);
        }

        PVPKit currentKit = playerKits.get(player.getUuid());
        net.minestom.server.instance.Instance ffaInstance = worldManager.getFfaInstance(currentKit != null ? currentKit : PVPKit.SWORD);
        
        // Safety: Ensure instance is registered, fallback to SWORD instance
        if (ffaInstance == null || !MinecraftServer.getInstanceManager().getInstances().contains(ffaInstance)) {
            ffaInstance = worldManager.getFfaInstance(PVPKit.SWORD);
        }

        if (player.getInstance() != ffaInstance) {
            player.setInstance(ffaInstance, worldManager.getKitArenaSpawn());
        } else {
            player.teleport(worldManager.getKitArenaSpawn());
        }
    }

    @Override
    public void leaveGame(Player player) {
        UUID uuid = player.getUuid();

        if (activeCombat.containsKey(uuid)) {
            UUID opponentUuid = activeCombat.get(uuid);
            Player opponent = MinecraftServer.getConnectionManager().getOnlinePlayerByUuid(opponentUuid);
            if (opponent != null && opponent.isOnline()) {
                endCombat(opponent, player);
            } else {
                cleanupCombat(uuid, opponentUuid);
            }
        }

        players.remove(uuid);
        waitingPlayers.remove(uuid);
        PVPKit oldKit = playerKits.remove(uuid);
        if (oldKit != null) {
            java.util.concurrent.atomic.AtomicInteger count = kitPlayerCount.get(oldKit);
            if (count != null) count.decrementAndGet();
        }
        activeCombat.remove(uuid);
        playerArenas.remove(uuid);

        if (gameManager != null) {
            gameManager.setPlayerGame(player, null);
        }

        if (player.isOnline()) {
            resetPlayer(player);
            // Re-join FFA since it's the default game mode (give lobby items)
            // The player stays on the FFA instance in waiting state
            if (lobbyManager != null) {
                lobbyManager.giveLobbyItems(player);
            }
        }
    }

    /**
     * Called when a player uses /leave while in active FFA combat.
     * The opponent wins and the leaving player resets to waiting state.
     */
    public void handleLeaveInCombat(Player leaver, Player winner) {
        UUID leaverUuid = leaver.getUuid();
        UUID winnerUuid = winner.getUuid();

        // Give win to opponent
        org.qoneq.minestom.model.PlayerStats winnerStats = playerDataManager.getStats(winnerUuid);
        org.qoneq.minestom.model.PlayerStats leaverStats = playerDataManager.getStats(leaverUuid);
        if (winnerStats != null) {
            winnerStats.addKill();
            org.qoneq.minestom.listener.DeathMessageListener.checkKillstreakMilestone(winner, winnerStats.getCurrentKillstreak());
            if (org.qoneq.minestom.Main.getQuestManager() != null) {
                org.qoneq.minestom.Main.getQuestManager().checkKillQuests(winner);
            }
            playerDataManager.saveImmediate(winnerStats.getUuid());
        }
        if (leaverStats != null) {
            int previousKillstreak = leaverStats.getCurrentKillstreak();
            leaverStats.addDeath();
            org.qoneq.minestom.listener.DeathMessageListener.checkKillstreakLoss(leaver, previousKillstreak);
            playerDataManager.saveImmediate(leaverStats.getUuid());
        }

        int winnerEloGain = 0;
        int loserEloLoss = 0;
        PVPKit resultKit = playerKits.getOrDefault(winnerUuid, PVPKit.SWORD);

        if (winnerStats != null && leaverStats != null) {
            int ffaReward = 1;
            winnerStats.addCoins(ffaReward);
            winner.sendMessage(legacy("§a[!] FFA 킬 보상 " + ffaReward + " 코인을 획득했습니다!"));

            PVPKit kit = playerKits.getOrDefault(winnerUuid, PVPKit.SWORD);
            int oldWinnerElo = winnerStats.getKitElo(kit);
            int oldLeaverElo = leaverStats.getKitElo(kit);
            PlayerStats.applyEloChange(winnerStats, leaverStats, kit);
            winnerEloGain = winnerStats.getKitElo(kit) - oldWinnerElo;
            loserEloLoss = leaverStats.getKitElo(kit) - oldLeaverElo;
            
            winner.sendMessage(legacy("§a[!] 듀얼에서 승리했습니다! " + kit.name() + " ELO: " + oldWinnerElo + " -> " + winnerStats.getKitElo(kit) + " (" + winnerEloGain + ")"));
            leaver.sendMessage(legacy("§c[!] 듀얼에서 패배했습니다! " + kit.name() + " ELO: " + oldLeaverElo + " -> " + leaverStats.getKitElo(kit) + " (" + loserEloLoss + ")"));
            
            playerDataManager.saveImmediate(winnerStats.getUuid());
            playerDataManager.saveImmediate(leaverStats.getUuid());
            
            org.qoneq.minestom.Main.getNameTagManager().updateNameTag(winner);
            org.qoneq.minestom.Main.getNameTagManager().updateNameTag(leaver);
        }

        if (matchResultManager != null) {
            double winnerDamage = matchResultManager.getDamageDealt(
                    winner.getUuid(), leaver.getUuid());
            double loserDamage = matchResultManager.getDamageDealt(
                    leaver.getUuid(), winner.getUuid());
            matchResultManager.recordMatch("FFA", winner, leaver, resultKit, true,
                    1, 0, winnerEloGain, loserEloLoss, winnerDamage, loserDamage);
            Component card = org.qoneq.minestom.gui.MatchResultGUI.endCard(winner.getUsername());
            winner.sendMessage(card);
            if (leaver.isOnline()) leaver.sendMessage(card);
        }


        if (gameManager != null) {
            gameManager.endCombat(winner, leaver);
        }

        // Reset both players to waiting state
        MinecraftServer.getSchedulerManager().buildTask(() -> {
            cleanupCombat(leaverUuid, winnerUuid);
        }).delay(net.minestom.server.timer.TaskSchedule.tick(2)).schedule();

        resetPlayer(winner);
        resetPlayer(leaver);

        PVPKit winnerKit = playerKits.getOrDefault(winnerUuid, PVPKit.SWORD);
        PVPKit leaverKit = playerKits.getOrDefault(leaverUuid, PVPKit.SWORD);

        org.qoneq.minestom.util.PlayerUtils.teleportOrSetInstance(winner, worldManager.getFfaInstance(winnerKit), worldManager.getKitArenaSpawn());
        org.qoneq.minestom.util.PlayerUtils.teleportOrSetInstance(leaver, worldManager.getFfaInstance(leaverKit), worldManager.getKitArenaSpawn());
    }

    /**
     * Forces a player back to the FFA waiting state without a combat result.
     */
    public void forceResetToWaiting(Player player) {
        UUID uuid = player.getUuid();
        cleanupCombat(uuid, activeCombat.get(uuid));
        resetPlayer(player);
        PVPKit kit = playerKits.getOrDefault(uuid, PVPKit.SWORD);
        org.qoneq.minestom.util.PlayerUtils.teleportOrSetInstance(player, worldManager.getFfaInstance(kit), worldManager.getKitArenaSpawn());
    }

    private void resetPlayer(Player player) {
        if (!player.isOnline())
            return;
        player.getInventory().clear();
        org.qoneq.minestom.util.PlayerUtils.clearEquipment(player);
        player.setInvulnerable(false);
        player.setHealth((float) player.getAttributeValue(Attribute.MAX_HEALTH));
        applyFoodPolicy(player, playerKits.get(player.getUuid()));
        player.setFireTicks(0);
        player.clearEffects();
        player.setExp(0f);
        if (lobbyManager != null) {
            lobbyManager.giveLobbyItems(player);
        }
    }

    public boolean hasSameKit(Player p1, Player p2) {
        PVPKit k1 = playerKits.get(p1.getUuid());
        PVPKit k2 = playerKits.get(p2.getUuid());
        return k1 != null && k2 != null && k1 == k2;
    }

    public boolean isInCombat(Player player) {
        return activeCombat.containsKey(player.getUuid());
    }

    public PVPKit getKit(Player player) {
        return playerKits.get(player.getUuid());
    }

    public int getFFAPlayerCount(PVPKit kit) {
        java.util.concurrent.atomic.AtomicInteger count = kitPlayerCount.get(kit);
        return count != null ? Math.max(0, count.get()) : 0;
    }

    public boolean isFighting(Player p1, Player p2) {
        UUID opponent = activeCombat.get(p1.getUuid());
        return opponent != null && opponent.equals(p2.getUuid());
    }

    public boolean canStartCombat(Player p1, Player p2) {
        if (isInCombat(p1) || isInCombat(p2)) return false;

        PVPKit kit1 = playerKits.get(p1.getUuid());
        PVPKit kit2 = playerKits.get(p2.getUuid());

        if (kit1 == null || kit2 == null) {
            p1.sendMessage(legacy("§c먼저 FFA 킷을 선택해야 합니다."));
            return false;
        }

        if (kit1 != kit2) {
            p1.sendMessage(legacy("§c같은 킷을 사용 중인 플레이어와만 싸울 수 있습니다."));
            return false;
        }
        return true;
    }

    public void startCombat(Player p1, Player p2) {
        if (!canStartCombat(p1, p2))
            return;

        activeCombat.put(p1.getUuid(), p2.getUuid());
        activeCombat.put(p2.getUuid(), p1.getUuid());

        waitingPlayers.remove(p1.getUuid());
        waitingPlayers.remove(p2.getUuid());

        if (gameManager != null) {
            gameManager.startCombat(p1, p2);
        }

        prepareFight(p1, p2);
        giveKit(p1);
        giveKit(p2);

        org.qoneq.minestom.manager.CountdownManager.startCountdown(p1.getUuid());
        org.qoneq.minestom.manager.CountdownManager.startCountdown(p2.getUuid());

        MinecraftServer.getSchedulerManager().submitTask(new java.util.function.Supplier<TaskSchedule>() {
            int count = 3;

            @Override
            public TaskSchedule get() {
                if (!p1.isOnline() || !p2.isOnline()) {
                    org.qoneq.minestom.manager.CountdownManager.endCountdown(p1.getUuid());
                    org.qoneq.minestom.manager.CountdownManager.endCountdown(p2.getUuid());
                    cleanupCombat(p1.getUuid(), p2.getUuid());
                    return TaskSchedule.stop();
                }

                if (count > 0) {
                    Component titleText = legacy("§c" + count);
                    Title title = Title.title(titleText, Component.empty(),
                            Title.Times.times(Duration.ZERO, Duration.ofMillis(1000), Duration.ZERO));
                    p1.showTitle(title);
                    p2.showTitle(title);
                    // 띵 소리 (카운트다운)
                    p1.playSound(net.kyori.adventure.sound.Sound.sound(
                            net.minestom.server.sound.SoundEvent.BLOCK_NOTE_BLOCK_PLING,
                            net.kyori.adventure.sound.Sound.Source.MASTER, 1.0f, 2.0f));
                    p2.playSound(net.kyori.adventure.sound.Sound.sound(
                            net.minestom.server.sound.SoundEvent.BLOCK_NOTE_BLOCK_PLING,
                            net.kyori.adventure.sound.Sound.Source.MASTER, 1.0f, 2.0f));
                    count--;
                    return TaskSchedule.seconds(1);
                } else {
                    Component fightTitleText = legacy("§c§lFIGHT!");
                    Title title = Title.title(fightTitleText, Component.empty(),
                            Title.Times.times(Duration.ZERO, Duration.ofMillis(1000), Duration.ofMillis(500)));
                    p1.showTitle(title);
                    p2.showTitle(title);

                    // End countdown status
                    org.qoneq.minestom.manager.CountdownManager.endCountdown(p1.getUuid());
                    org.qoneq.minestom.manager.CountdownManager.endCountdown(p2.getUuid());

                    return TaskSchedule.stop();
                }
            }
        });
    }

    private void prepareFight(Player p1, Player p2) {
        resetPlayer(p1);
        resetPlayer(p2);
        p1.setInvulnerable(false);
        p2.setInvulnerable(false);

        PVPKit kit = playerKits.get(p1.getUuid());
        if (kit != null && kit.usesIndependentInstance() && instancePoolManager != null) {
            // UHC/CRYSTAL/MACE/SUMO 킷은 전투마다 개별 인스턴스 사용
            net.minestom.server.instance.InstanceContainer instance = instancePoolManager.acquireInstance(kit);
            instance.setTag(net.minestom.server.tag.Tag.Boolean("can_build"), kit.isMapDamaging());

            Pos spawn1;
            Pos spawn2;
            if (kit == PVPKit.SUMO) {
                spawn1 = new Pos(0, 65.0, -8.0, 0, 0);
                spawn2 = new Pos(0, 65.0, 8.0, 180, 0);
            } else {
                spawn1 = new Pos(0.5, 2.0, -10.5, 0, 0);
                spawn2 = new Pos(0.5, 2.0, 10.5, 180, 0);
            }

            org.qoneq.minestom.duel.DuelArena arena = new org.qoneq.minestom.duel.DuelArena("ffa_" + kit.name().toLowerCase() + "_" + UUID.randomUUID(),
                    instance, spawn1, spawn2);
            arena.setPlayer1(p1);
            arena.setPlayer2(p2);
            arena.setKit(kit);
            arena.setState(org.qoneq.minestom.duel.DuelArena.ArenaState.IN_PROGRESS);

            playerArenas.put(p1.getUuid(), arena);
            playerArenas.put(p2.getUuid(), arena);

            org.qoneq.minestom.util.PlayerUtils.teleportOrSetInstance(p1, instance, spawn1);
            org.qoneq.minestom.util.PlayerUtils.teleportOrSetInstance(p2, instance, spawn2);
        } else {
            // 일반 킷은 별도의 가상 인스턴스 분리 없이 동일한 FFA 인스턴스에서 전투 진행
            // 가시성 규칙(GameManager)을 통해 전투 중인 유저는 상대방만 보이게 격리 처리됨
            net.minestom.server.instance.Instance ffaInstance = worldManager.getFfaInstance(kit);

            Pos center = worldManager.getKitArenaSpawn();
            Pos spawn1 = center.add(0, 0, -10).withYaw(0).withPitch(0);
            Pos spawn2 = center.add(0, 0, 10).withYaw(180).withPitch(0);
            
            org.qoneq.minestom.util.PlayerUtils.teleportOrSetInstance(p1, ffaInstance, spawn1);
            org.qoneq.minestom.util.PlayerUtils.teleportOrSetInstance(p2, ffaInstance, spawn2);
        }
    }

    public void endCombat(Player winner, Player loser) {
        // Component broadcastMsg = legacy("§bFFA §f" + winner.getUsername() + "님이 " + loser.getUsername() + "님을 제압했습니다!");
        // MinecraftServer.getConnectionManager().getOnlinePlayers().forEach(p -> p.sendMessage(broadcastMsg));

        PlayerStats winnerStats = playerDataManager.getStats(winner.getUuid());
        PlayerStats loserStats = playerDataManager.getStats(loser.getUuid());

        PVPKit resultKit = playerKits.getOrDefault(winner.getUuid(), PVPKit.SWORD);
        int winnerEloGain = 0;
        int loserEloLoss = 0;
        if (winnerStats != null && loserStats != null) {
            int previousKillstreak = loserStats.getCurrentKillstreak();
            winnerStats.addKill();
            loserStats.addDeath();
            // FFA 킬 보상 1코인 (어드민 부스트 활성 시 ×5)
            int ffaReward = 1;
            winnerStats.addCoins(ffaReward);
            winner.sendMessage(legacy("§a[!] FFA 킬 보상 " + ffaReward + " 코인을 획득했습니다!"));
            
            org.qoneq.minestom.listener.DeathMessageListener.checkKillstreakMilestone(winner, winnerStats.getCurrentKillstreak());
            org.qoneq.minestom.listener.DeathMessageListener.checkKillstreakLoss(loser, previousKillstreak);
            if (org.qoneq.minestom.Main.getQuestManager() != null) {
                org.qoneq.minestom.Main.getQuestManager().checkKillQuests(winner);
            }

            // Apply kit-specific ELO calculation. The displayed tier uses the average of all kit ELOs.
            PVPKit kit = playerKits.getOrDefault(winner.getUuid(), PVPKit.SWORD);
            int oldWinnerElo = winnerStats.getKitElo(kit);
            int oldLoserElo = loserStats.getKitElo(kit);
            PlayerStats.applyEloChange(winnerStats, loserStats, kit);
            winnerEloGain = winnerStats.getKitElo(kit) - oldWinnerElo;
            loserEloLoss = loserStats.getKitElo(kit) - oldLoserElo;
            
            winner.sendMessage(legacy("§a[!] 듀얼에서 승리했습니다! " + kit.name() + " ELO: " + oldWinnerElo + " -> " + winnerStats.getKitElo(kit) + " (" + (winnerStats.getKitElo(kit) - oldWinnerElo) + ")"));
            loser.sendMessage(legacy("§c[!] 듀얼에서 패배했습니다! " + kit.name() + " ELO: " + oldLoserElo + " -> " + loserStats.getKitElo(kit) + " (" + (loserStats.getKitElo(kit) - oldLoserElo) + ")"));

            playerDataManager.saveImmediate(winnerStats.getUuid());
            playerDataManager.saveImmediate(loserStats.getUuid());
            
            org.qoneq.minestom.Main.getNameTagManager().updateNameTag(winner);
            org.qoneq.minestom.Main.getNameTagManager().updateNameTag(loser);
        } else {
            if (winnerStats != null) {
                winnerStats.addKill();
                org.qoneq.minestom.listener.DeathMessageListener.checkKillstreakMilestone(winner, winnerStats.getCurrentKillstreak());
                if (org.qoneq.minestom.Main.getQuestManager() != null) {
                    org.qoneq.minestom.Main.getQuestManager().checkKillQuests(winner);
                }
                playerDataManager.saveImmediate(winnerStats.getUuid());
            }
            if (loserStats != null) {
                int previousKillstreak = loserStats.getCurrentKillstreak();
                loserStats.addDeath();
                org.qoneq.minestom.listener.DeathMessageListener.checkKillstreakLoss(loser, previousKillstreak);
                playerDataManager.saveImmediate(loserStats.getUuid());
            }
        }

        if (matchResultManager != null) {
            double winnerDamage = matchResultManager.getDamageDealt(
                    winner.getUuid(), loser.getUuid());
            double loserDamage = matchResultManager.getDamageDealt(
                    loser.getUuid(), winner.getUuid());
            matchResultManager.recordMatch("FFA", winner, loser, resultKit, true,
                    1, 0, winnerEloGain, loserEloLoss, winnerDamage, loserDamage);
            Component card = org.qoneq.minestom.gui.MatchResultGUI.endCard(winner.getUsername());
            winner.sendMessage(card);
            if (loser.isOnline()) loser.sendMessage(card);
        }

        if (gameManager != null) {
            gameManager.endCombat(winner, loser);
        }

        resetPlayer(winner);
        returnToLobby(loser);

        PVPKit winnerKit = playerKits.getOrDefault(winner.getUuid(), PVPKit.SWORD);
        
        net.minestom.server.instance.Instance winnerInstance = worldManager.getFfaInstance(winnerKit);

        // Winner returns to the kit FFA waiting state; dead player leaves to the main lobby.
        org.qoneq.minestom.util.PlayerUtils.teleportOrSetInstance(winner, winnerInstance, worldManager.getKitArenaSpawn());

        // DELAYED CLEANUP to prevent "hole" and "unregistered instance"
        MinecraftServer.getSchedulerManager().buildTask(() -> {
            cleanupCombat(winner.getUuid(), loser.getUuid());
        }).delay(TaskSchedule.tick(2)).schedule();

        // No lobby items - players return to their kit's FFA instance waiting state
    }

    private void cleanupCombat(UUID p1, UUID p2) {
        activeCombat.remove(p1, p2);
        activeCombat.remove(p2, p1);


        org.qoneq.minestom.duel.DuelArena arena1 = playerArenas.remove(p1);
        org.qoneq.minestom.duel.DuelArena arena2 = playerArenas.remove(p2);
        org.qoneq.minestom.duel.DuelArena arenaToRelease = arena1 != null ? arena1 : arena2;

        if (arenaToRelease != null && arenaToRelease.getInstance() != null && instancePoolManager != null
                && arenaToRelease.claimInstanceRelease()) {
            boolean recycle = !arenaToRelease.getKit().isMapDamaging();
            instancePoolManager.releaseInstance((net.minestom.server.instance.InstanceContainer) arenaToRelease.getInstance(), recycle);
        }

        if (players.contains(p1)) waitingPlayers.add(p1);
        if (players.contains(p2)) waitingPlayers.add(p2);

        Player pl1 = MinecraftServer.getConnectionManager().getOnlinePlayerByUuid(p1);
        Player pl2 = MinecraftServer.getConnectionManager().getOnlinePlayerByUuid(p2);

        if (pl1 != null && pl1.isOnline()) {
            if (gameManager != null) gameManager.refreshVisibility(pl1);
            if (lobbyManager != null && (waitingPlayers.contains(p1) || pl1.getInstance() == worldManager.getLobby())) {
                lobbyManager.giveLobbyItems(pl1);
            }
        }
        if (pl2 != null && pl2.isOnline()) {
            if (gameManager != null) gameManager.refreshVisibility(pl2);
            if (lobbyManager != null && (waitingPlayers.contains(p2) || pl2.getInstance() == worldManager.getLobby())) {
                lobbyManager.giveLobbyItems(pl2);
            }
        }
    }

    @Override
    public void giveKit(Player player) {
        PVPKit kit = playerKits.get(player.getUuid());
        if (kit != null) {
            kit.apply(player, playerDataManager.getStats(player.getUuid()), kitCustomizationManager);
        } else {
            player.sendMessage(legacy("§c선택된 킷이 없습니다."));
        }
    }

    @Override
    public void handleDeath(Player player) {
        // Immediate respawn to prevent respawn screen
        // Added 1-tick delay to ensure state processing
        MinecraftServer.getSchedulerManager().buildTask(player::respawn)
                .delay(net.minestom.server.timer.TaskSchedule.tick(1))
                .schedule();
        
        if (activeCombat.containsKey(player.getUuid())) {
            UUID opponentUuid = activeCombat.get(player.getUuid());
            Player opponent = MinecraftServer.getConnectionManager().getOnlinePlayerByUuid(opponentUuid);
            if (opponent != null) {
                endCombat(opponent, player);
            } else {
                cleanupCombat(player.getUuid(), opponentUuid);
                returnToLobby(player);
            }
        } else {
            returnToLobby(player);
        }
    }

    private void returnToLobby(Player player) {
        UUID uuid = player.getUuid();
        players.remove(uuid);
        waitingPlayers.remove(uuid);
        activeCombat.remove(uuid);
        playerArenas.remove(uuid);
        pendingHits.remove(uuid);
        PVPKit oldKit = playerKits.remove(uuid);
        if (oldKit != null) {
            java.util.concurrent.atomic.AtomicInteger count = kitPlayerCount.get(oldKit);
            if (count != null) count.decrementAndGet();
        }

        if (gameManager != null) {
            gameManager.setPlayerGame(player, null);
        }

        player.getInventory().clear();
        org.qoneq.minestom.util.PlayerUtils.clearEquipment(player);
        player.setHealth((float) player.getAttributeValue(Attribute.MAX_HEALTH));
        org.qoneq.minestom.util.FoodPolicy.lock(player);
        player.clearEffects();
        player.setFireTicks(0);
        player.setGameMode(GameMode.SURVIVAL);

        if (lobbyManager != null) {
            lobbyManager.sendToLobby(player).thenRun(() -> {
                if (player.isOnline() && player.getInstance() == worldManager.getLobby()) {
                    lobbyManager.giveLobbyItems(player);
                }
            });
        }
    }

    @Override
    public void handleKill(Player killer, Player victim) {
    }

    @Override
    public boolean isInGame(Player player) {
        return players.contains(player.getUuid());
    }

    @Override
    public boolean canAttack(Player attacker, Player victim) {
        if (activeCombat.containsKey(attacker.getUuid())) {
            return activeCombat.get(attacker.getUuid()).equals(victim.getUuid());
        }
        return false;
    }

    @Override
    public void onCombatStart(Player attacker, Player victim) {
    }

    @Override
    public long getCombatCooldown() {
        return 0;
    }

    @Override
    public boolean shouldLeaveOnDeath() {
        return false;
    }

    public void startFFA(Player player, PVPKit kit) {
        joinGame(player);
        if (kit != null) {
            setKit(player, kit);
        } else {
            player.sendMessage(legacy("§c킷 선택에 실패했습니다."));
        }
    }

    public void setKit(Player player, PVPKit kit) {
        UUID uuid = player.getUuid();
        PVPKit oldKit = playerKits.put(uuid, kit);
        if (oldKit != null) {
            java.util.concurrent.atomic.AtomicInteger oldCount = kitPlayerCount.get(oldKit);
            if (oldCount != null) oldCount.decrementAndGet();
        }
        java.util.concurrent.atomic.AtomicInteger newCount = kitPlayerCount.get(kit);
        if (newCount == null) {
            kitPlayerCount.putIfAbsent(kit, new java.util.concurrent.atomic.AtomicInteger(0));
            newCount = kitPlayerCount.get(kit);
        }
        newCount.incrementAndGet();
        players.add(uuid);
        waitingPlayers.add(uuid);
        player.setInvulnerable(false);
        player.setGameMode(GameMode.SURVIVAL);
        if (gameManager != null) {
            gameManager.setPlayerGame(player, this);
        }
        nameTagManager.updateNameTag(player);

        net.minestom.server.instance.Instance kitInstance = worldManager.getFfaInstance(kit);
        if (player.getInstance() != kitInstance) {
            org.qoneq.minestom.util.PlayerUtils.teleportOrSetInstance(player, kitInstance, worldManager.getKitArenaSpawn()).thenRun(() -> {
                resetPlayer(player);
                if (lobbyManager != null) {
                    lobbyManager.giveLobbyItems(player);
                }
                if (gameManager != null) gameManager.refreshVisibility(player);
            });
        } else {
            player.teleport(worldManager.getKitArenaSpawn());
            resetPlayer(player);
            if (lobbyManager != null) {
                lobbyManager.giveLobbyItems(player);
            }
            if (gameManager != null) gameManager.refreshVisibility(player);
        }
    }

    public UUID getPendingHit(UUID victimId) {
        return pendingHits.get(victimId);
    }

    public void setPendingHit(UUID attackerId, UUID victimId) {
        pendingHits.put(attackerId, victimId);
        // Clear after 10 seconds
        MinecraftServer.getSchedulerManager().buildTask(() -> {
            if (pendingHits.get(attackerId) != null && pendingHits.get(attackerId).equals(victimId)) {
                pendingHits.remove(attackerId);
            }
        }).delay(Duration.ofSeconds(10)).schedule();
    }

    public void clearPendingHit(UUID playerId) {
        pendingHits.remove(playerId);
    }

    private void applyFoodPolicy(Player player, PVPKit kit) {
        org.qoneq.minestom.util.FoodPolicy.applyForKit(player, kit);
    }
}
