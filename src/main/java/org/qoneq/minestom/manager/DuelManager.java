package org.qoneq.minestom.manager;

import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.format.NamedTextColor;
import net.kyori.adventure.text.serializer.legacy.LegacyComponentSerializer;
import net.kyori.adventure.title.Title;
import net.minestom.server.MinecraftServer;
import net.minestom.server.coordinate.Pos;
import net.minestom.server.entity.Player;
import net.minestom.server.entity.metadata.LivingEntityMeta;
import net.minestom.server.instance.InstanceContainer;
import net.minestom.server.instance.block.Block;
import org.qoneq.minestom.duel.DuelArena;
import org.qoneq.minestom.kit.PVPKit;
import org.qoneq.minestom.model.PlayerStats;

import java.util.*;
import java.util.concurrent.ConcurrentHashMap;

import org.qoneq.minestom.manager.KitCustomizationManager;

public class DuelManager {
    private final PlayerDataManager playerDataManager;
    private final WorldManager worldManager;
    private final KitCustomizationManager kitCustomizationManager;
    private final NameTagManager nameTagManager;
    private final InstancePoolManager instancePoolManager;
    private final LobbyManager lobbyManager;
    private MatchResultManager matchResultManager;
    private final Map<UUID, DuelArena> playerArenas = new ConcurrentHashMap<>();
    private final Map<PVPKit, Queue<Player>> matchmakingQueues = new ConcurrentHashMap<>();
    private final Map<PVPKit, java.util.concurrent.atomic.AtomicInteger> kitPlayingCounts = new ConcurrentHashMap<>();
    private final Map<UUID, DuelInvite> pendingInvites = new ConcurrentHashMap<>();

    public DuelManager(PlayerDataManager playerDataManager, WorldManager worldManager,
            KitCustomizationManager kitCustomizationManager, NameTagManager nameTagManager,
            InstancePoolManager instancePoolManager, LobbyManager lobbyManager) {
        this.playerDataManager = playerDataManager;
        this.worldManager = worldManager;
        this.kitCustomizationManager = kitCustomizationManager;
        this.nameTagManager = nameTagManager;
        this.instancePoolManager = instancePoolManager;
        this.lobbyManager = lobbyManager;
        for (PVPKit kit : PVPKit.values()) {
            matchmakingQueues.put(kit, new java.util.concurrent.ConcurrentLinkedQueue<>());
            kitPlayingCounts.put(kit, new java.util.concurrent.atomic.AtomicInteger(0));
        }
    }

    public void setMatchResultManager(MatchResultManager matchResultManager) {
        this.matchResultManager = matchResultManager;
    }

    private Component legacy(String text) {
        return LegacyComponentSerializer.legacySection().deserialize(text);
    }

    public int getPlayingCount(PVPKit kit) {
        return kitPlayingCounts.get(kit).get();
    }

    private final Object matchmakingLock = new Object();

    public int getQueueCount(PVPKit kit) {
        Queue<Player> q = matchmakingQueues.get(kit);
        if (q == null) return 0;
        synchronized (matchmakingLock) {
            return q.size();
        }
    }
    
    public boolean isInQueue(Player player, PVPKit kit) {
        Queue<Player> q = matchmakingQueues.get(kit);
        if (q == null) return false;
        synchronized (matchmakingLock) {
            return q.contains(player);
        }
    }

    public boolean joinQueue(Player player, PVPKit kit) {
        if (playerArenas.containsKey(player.getUuid())) {
            player.sendMessage(legacy("§c이미 듀얼 중입니다."));
            return false;
        }

        synchronized (matchmakingLock) {
            Queue<Player> queue = matchmakingQueues.get(kit);
            if (queue.contains(player)) {
                queue.remove(player);
                player.sendMessage(legacy("§c대기열에서 나갔습니다."));
                player.playSound(net.kyori.adventure.sound.Sound.sound(
                        net.minestom.server.sound.SoundEvent.BLOCK_NOTE_BLOCK_PLING,
                        net.kyori.adventure.sound.Sound.Source.MASTER, 1.0f, 0.5f));
                lobbyManager.updateAllLobbyDuelItems();
                return true;
            }

            // Remove from all queues
            for (Queue<Player> q : matchmakingQueues.values()) {
                q.remove(player);
            }

            queue.add(player);
            player.sendMessage(legacy("§a" + kit.getDisplayName() + " 대기열에 입장했습니다 (현재 대기자: 1명)"));
            player.playSound(net.kyori.adventure.sound.Sound.sound(
                    net.minestom.server.sound.SoundEvent.BLOCK_NOTE_BLOCK_PLING,
                    net.kyori.adventure.sound.Sound.Source.MASTER, 1.0f, 1.0f));

            lobbyManager.updateAllLobbyDuelItems();

            if (queue.size() >= 2) {
                Player p1 = queue.poll();
                Player p2 = queue.poll();

                if (p1 != null && p2 != null && p1.isOnline() && p2.isOnline()) {
                    startDuel(p1, p2, kit, 1, true);
                }
                lobbyManager.updateAllLobbyDuelItems();
            }
        }
        return true;
    }

    public boolean sendInvite(Player sender, Player target, PVPKit kit) {
        return sendInvite(sender, target, kit, 1);
    }

    public boolean sendInvite(Player sender, Player target, PVPKit kit, int winningScore) {
        if (sender.equals(target)) {
            sender.sendMessage(legacy("§c자신을 초대할 수는 없습니다."));
            return false;
        }

        if (playerArenas.containsKey(sender.getUuid()) || playerArenas.containsKey(target.getUuid())) {
            sender.sendMessage(legacy("§c플레이어가 이미 듀얼 중입니다."));
            return false;
        }

        int normalizedWinningScore = Math.max(1, Math.min(10, winningScore));
        DuelInvite invite = new DuelInvite(sender, kit, normalizedWinningScore);
        pendingInvites.put(target.getUuid(), invite);

        sender.sendMessage(legacy("§a" + target.getUsername() + "님에게 듀얼 초대를 보냈습니다."));
        target.sendMessage(legacy("§b----------------------------------------"));
        target.sendMessage(legacy("§e" + sender.getUsername() + "님이 듀얼을 신청했습니다!"));
        target.sendMessage(legacy("§f킷: " + kit.getDisplayName()));
        target.sendMessage(legacy("§f목표 점수: " + normalizedWinningScore));
        
        target.sendMessage(net.kyori.adventure.text.Component.text("§a[여기를 클릭하여 수락]")
                .clickEvent(net.kyori.adventure.text.event.ClickEvent.runCommand("/duel accept " + sender.getUsername()))
                .hoverEvent(net.kyori.adventure.text.event.HoverEvent.showText(net.kyori.adventure.text.Component.text("클릭하여 듀얼 수락"))));
        
        target.sendMessage(legacy("§b----------------------------------------"));

        UUID targetUuid = target.getUuid();
        UUID senderUuid = sender.getUuid();
        String senderName = sender.getUsername();
        String targetName = target.getUsername();
        
        // Timeout after 60s
        MinecraftServer.getSchedulerManager().buildTask(() -> {
            DuelInvite currentInvite = pendingInvites.get(targetUuid);
            if (currentInvite != null && currentInvite == invite) {
                pendingInvites.remove(targetUuid);
                Player onlineSender = MinecraftServer.getConnectionManager().getOnlinePlayerByUuid(senderUuid);
                Player onlineTarget = MinecraftServer.getConnectionManager().getOnlinePlayerByUuid(targetUuid);
                
                if (onlineSender != null) {
                    onlineSender.sendMessage(legacy("§c" + targetName + "님이 응답하지 않아 초대가 만료되었습니다."));
                }
                if (onlineTarget != null) {
                    onlineTarget.sendMessage(legacy("§c" + senderName + "님의 초대가 만료되었습니다."));
                }
            }
        }).delay(java.time.Duration.ofSeconds(60)).schedule();

        return true;
    }

    public boolean acceptInvite(Player player, String senderName) {
        DuelInvite invite = pendingInvites.get(player.getUuid());
        if (invite == null || !invite.sender.getUsername().equalsIgnoreCase(senderName)) {
            player.sendMessage(legacy("§c해당 플레이어로부터 받은 초대가 없습니다."));
            return false;
        }

        if (!invite.sender.isOnline()) {
            player.sendMessage(legacy("§c상대방이 오프라인입니다."));
            pendingInvites.remove(player.getUuid());
            return false;
        }

        pendingInvites.remove(player.getUuid());
        startDuel(invite.sender, player, invite.kit, invite.winningScore, false);
        return true;
    }

    public boolean denyInvite(Player player, String senderName) {
        DuelInvite invite = pendingInvites.get(player.getUuid());
        if (invite == null || !invite.sender.getUsername().equalsIgnoreCase(senderName)) {
            player.sendMessage(legacy("§c해당 플레이어로부터 받은 초대가 없습니다."));
            return false;
        }

        pendingInvites.remove(player.getUuid());
        player.sendMessage(legacy("§c듀얼 초대를 거절했습니다."));
        if (invite.sender.isOnline()) {
            invite.sender.sendMessage(legacy("§c" + player.getUsername() + "님이 듀얼 초대를 거절했습니다."));
        }
        return true;
    }

    public void startDuel(Player p1, Player p2, PVPKit kit) {
        startDuel(p1, p2, kit, 1, true);
    }

    public void startDuel(Player p1, Player p2, PVPKit kit, int winningScore) {
        startDuel(p1, p2, kit, winningScore, false);
    }

    public void startDuel(Player p1, Player p2, PVPKit kit, int winningScore, boolean ranked) {
        closeDuelInventories(p1, p2);
        p1.setInvulnerable(false);
        p2.setInvulnerable(false);
        // Get instance based on kit type
        net.minestom.server.instance.Instance instance;
        boolean isSharedInstance = false;

        boolean usesIndependent = kit != null && kit.usesIndependentInstance();
        boolean needsFlatMap = kit != null && kit.needsFlatMap();

        if (usesIndependent) {
            // UHC/CRYSTAL/MACE: Use an individual instance from the pool.
            instance = instancePoolManager.acquireInstance(kit);
            instance.setTag(net.minestom.server.tag.Tag.Boolean("can_build"), kit.isMapDamaging());
            worldManager.markInstanceAsDuel((InstanceContainer) instance);
        } else if (needsFlatMap) {
            // SUMO: SharedInstance of circular platform
            instance = worldManager.createSumoDuelSharedInstance(kit);
            isSharedInstance = true;
        } else {
            // SWORD/BOW/AXE etc.: Create a new SharedInstance of boxed arena
            instance = worldManager.createDuelSharedInstance(kit);
            isSharedInstance = true;
        }

        Pos spawn1;
        Pos spawn2;
        if (usesIndependent) {
            spawn1 = new Pos(0, 2.0, -20.0, 0, 0);
            spawn2 = new Pos(0, 2.0, 20.0, 180, 0);
        } else if (needsFlatMap) {
            // Sumo arena spawn points (Platform is at Y=64, radius 10)
            spawn1 = new Pos(0, 65.0, -8.0, 0, 0);
            spawn2 = new Pos(0, 65.0, 8.0, 180, 0);
        } else {
            Pos base = worldManager.getPvpArenaSpawn();
            spawn1 = base.add(0, 1.0, -20.0).withYaw(0).withPitch(0);
            spawn2 = base.add(0, 1.0, 20.0).withYaw(180).withPitch(0);
        }

        DuelArena arena = new DuelArena("duel_" + UUID.randomUUID(), instance, spawn1, spawn2);
        arena.setPlayer1(p1);
        arena.setPlayer2(p2);
        arena.setKit(kit);
        arena.setWinningScore(winningScore);
        arena.setState(DuelArena.ArenaState.COUNTDOWN);
        arena.setSharedInstance(isSharedInstance); // Mark if using shared instance
        arena.setRanked(ranked);

        playerArenas.put(p1.getUuid(), arena);
        playerArenas.put(p2.getUuid(), arena);

        org.qoneq.minestom.util.PlayerUtils.teleportOrSetInstance(p1, instance, spawn1);
        org.qoneq.minestom.util.PlayerUtils.teleportOrSetInstance(p2, instance, spawn2);

        lobbyManager.updateAllLobbyDuelItems();

        closeDuelInventories(p1, p2);
        MinecraftServer.getSchedulerManager().buildTask(() -> closeDuelInventories(p1, p2))
                .delay(net.minestom.server.timer.TaskSchedule.tick(1))
                .schedule();

        p1.getInventory().clear();
        p2.getInventory().clear();
        p1.setGameMode(net.minestom.server.entity.GameMode.ADVENTURE);
        p2.setGameMode(net.minestom.server.entity.GameMode.ADVENTURE);

        // Apply kit immediately (before countdown)
        applyKitWithRetry(p1, kit);
        applyKitWithRetry(p2, kit);

        p1.sendMessage(legacy("§e========== §b듀얼 §e=========="));
        p1.sendMessage(legacy("§f상대: §c" + p2.getUsername()));
        p1.sendMessage(legacy("§f킷: §e" + kit.name()));
        p1.sendMessage(legacy("§f목표 점수: §a" + arena.getWinningScore()));
        p1.sendMessage(legacy("§e========================"));

        p2.sendMessage(legacy("§e========== §b듀얼 §e=========="));
        p2.sendMessage(legacy("§f상대: §c" + p1.getUsername()));
        p2.sendMessage(legacy("§f킷: §e" + kit.name()));
        p2.sendMessage(legacy("§f목표 점수: §a" + arena.getWinningScore()));
        p2.sendMessage(legacy("§e========================"));

        beginRoundCountdown(arena, p1, p2);
    }



    private void beginRoundCountdown(DuelArena arena, Player p1, Player p2) {
        arena.setState(DuelArena.ArenaState.COUNTDOWN);
        p1.setGameMode(net.minestom.server.entity.GameMode.ADVENTURE);
        p2.setGameMode(net.minestom.server.entity.GameMode.ADVENTURE);

        CountdownManager.startCountdown(p1.getUuid());
        CountdownManager.startCountdown(p2.getUuid());

        MinecraftServer.getSchedulerManager().submitTask(new java.util.function.Supplier<net.minestom.server.timer.TaskSchedule>() {
            int count = 3;

            @Override
            public net.minestom.server.timer.TaskSchedule get() {
                if (!p1.isOnline() || !p2.isOnline()) {
                    CountdownManager.endCountdown(p1.getUuid());
                    CountdownManager.endCountdown(p2.getUuid());
                    return net.minestom.server.timer.TaskSchedule.stop();
                }

                if (count > 0) {
                    Component titleText = legacy("§c" + count);
                    Title title = Title.title(titleText, Component.empty());
                    p1.showTitle(title);
                    p2.showTitle(title);
                    // 효과음 (카운트다운)
                    p1.playSound(net.kyori.adventure.sound.Sound.sound(
                            net.minestom.server.sound.SoundEvent.BLOCK_NOTE_BLOCK_PLING,
                            net.kyori.adventure.sound.Sound.Source.MASTER, 1.0f, 2.0f));
                    p2.playSound(net.kyori.adventure.sound.Sound.sound(
                            net.minestom.server.sound.SoundEvent.BLOCK_NOTE_BLOCK_PLING,
                            net.kyori.adventure.sound.Sound.Source.MASTER, 1.0f, 2.0f));
                    count--;
                    return net.minestom.server.timer.TaskSchedule.seconds(1);
                } else {
                    Title fightTitle = Title.title(legacy("§c§lFIGHT!"), Component.empty());
                    p1.showTitle(fightTitle);
                    p2.showTitle(fightTitle);

                    // End countdown status
                    CountdownManager.endCountdown(p1.getUuid());
                    CountdownManager.endCountdown(p2.getUuid());
                    if (arena.getState() != DuelArena.ArenaState.FINISHED) {
                        arena.setState(DuelArena.ArenaState.IN_PROGRESS);
                    }

                    p1.setGameMode(net.minestom.server.entity.GameMode.SURVIVAL);
                    p2.setGameMode(net.minestom.server.entity.GameMode.SURVIVAL);

                    return net.minestom.server.timer.TaskSchedule.stop();
                }
            }
        });
    }

    private void applyKitWithRetry(Player player, PVPKit kit) {
        // Apply kit immediately first
        kit.apply(player, playerDataManager.getStats(player.getUuid()), kitCustomizationManager);
        
        // Retry after 1 tick to ensure it's given after teleport
        MinecraftServer.getSchedulerManager().buildTask(() -> {
            if (player.isOnline()) {
                kit.apply(player, playerDataManager.getStats(player.getUuid()), kitCustomizationManager);
            }
        }).delay(net.minestom.server.timer.TaskSchedule.tick(1)).schedule();
    }

    private void closeDuelInventories(Player... players) {
        for (Player player : players) {
            if (player != null && player.isOnline()) {
                player.closeInventory();
            }
        }
    }

    private void restoreLobbyState(Player player) {
        player.getInventory().clear();
        org.qoneq.minestom.util.PlayerUtils.clearEquipment(player);
        player.setHealth((float) player.getAttributeValue(net.minestom.server.entity.attribute.Attribute.MAX_HEALTH));
        org.qoneq.minestom.util.FoodPolicy.lock(player);
        player.clearEffects();
        player.setFireTicks(0);
        player.setInvulnerable(true);
        setInvisible(player, false);


        lobbyManager.sendToLobby(player).thenRun(() -> {
            if (player.isOnline() && player.getInstance() == worldManager.getLobby()) {
                lobbyManager.giveLobbyItems(player);
            }
        });

        MinecraftServer.getSchedulerManager().buildTask(() -> {
            if (!player.isOnline()) return;
            player.setGameMode(net.minestom.server.entity.GameMode.SURVIVAL);
            if (player.getInstance() == worldManager.getLobby()) {
                lobbyManager.giveLobbyItems(player);
            }
        }).delay(net.minestom.server.timer.TaskSchedule.tick(2)).schedule();
    }

    public void endDuel(DuelArena arena, Player winner) {
        synchronized (arena) {
            if (arena.getState() == DuelArena.ArenaState.FINISHED)
                return;
            arena.setState(DuelArena.ArenaState.FINISHED);
        }

        Player p1 = arena.getPlayer1();
        Player p2 = arena.getPlayer2();

        if (winner != null) {
            Player loser = arena.getOpponent(winner);
            int winnerEloGain = 0;
            int loserEloLoss = 0;
            
            if (loser != null) {
                hideDefeatedPlayer(loser);
            }
            
            // Show titles (after a short delay so client respawn doesn't clear them)
            MinecraftServer.getSchedulerManager().buildTask(() -> {
                net.kyori.adventure.title.Title.Times times = net.kyori.adventure.title.Title.Times.times(
                    java.time.Duration.ofMillis(500), java.time.Duration.ofSeconds(2), java.time.Duration.ofMillis(500));
                
                if (winner.isOnline()) {
                    winner.showTitle(Title.title(legacy("§a§lWON"), Component.empty(), times));
                }
                
                if (loser != null && loser.isOnline()) {
                    loser.showTitle(Title.title(legacy("§c§lDEFEAT"), Component.empty(), times));
                }
            }).delay(net.minestom.server.timer.TaskSchedule.tick(5)).schedule();

            PlayerStats winnerStats = playerDataManager.getStats(winner.getUuid());
            PlayerStats loserStats = loser != null ? playerDataManager.getStats(loser.getUuid()) : null;

            PVPKit kit = arena.getKit() != null ? arena.getKit() : PVPKit.SWORD;
            
            if (loserStats != null) {
                // Ranked / Stats calculation
                if (arena.isRanked()) {
                    winnerStats.addKill();
                    winnerStats.addWin();
                    winnerStats.addDuelWin();
                    if (kit != null) {
                        winnerStats.addKitDailyStreak(kit.name());
                    }

                    loserStats.addDeath();
                    loserStats.addDuelLoss();
                    if (kit != null) {
                        loserStats.resetKitDailyStreak(kit.name());
                    }
                    int oldWinnerElo = winnerStats.getKitElo(kit);
                    int oldLoserElo = loserStats.getKitElo(kit);
                    PlayerStats.applyEloChange(winnerStats, loserStats, kit);
                    winnerEloGain = winnerStats.getKitElo(kit) - oldWinnerElo;
                    loserEloLoss = loserStats.getKitElo(kit) - oldLoserElo;

                    // Winner-only coin reward. Tokens and loser coins are intentionally not awarded.
                    winnerStats.addCoins(50);

                    winner.sendMessage(legacy("§e듀얼에서 승리했습니다! §a(+50 코인) §b" + kit.name() + " ELO: " + oldWinnerElo + " -> " + winnerStats.getKitElo(kit) + " (" + (winnerStats.getKitElo(kit) - oldWinnerElo) + ")"));
                    loser.sendMessage(legacy("§c듀얼에서 패배했습니다. §b" + kit.name() + " ELO: " + oldLoserElo + " -> " + loserStats.getKitElo(kit) + " (" + (loserStats.getKitElo(kit) - oldLoserElo) + ")"));
                } else {
                    winner.sendMessage(legacy("§e듀얼에서 승리했습니다! §7(친선전 - ELO 변동 없음)"));
                    loser.sendMessage(legacy("§c듀얼에서 패배했습니다. §7(친선전 - ELO 변동 없음)"));
                }
                
                org.qoneq.minestom.Main.getNameTagManager().updateNameTag(winner);
                org.qoneq.minestom.Main.getNameTagManager().updateNameTag(loser);

                // 4-1: 듀얼 종료 시 scoreboard 즉시 갱신 (KD/Elo/coins 변동 반영)
                var sb = org.qoneq.minestom.Main.getScoreboardManager();
                if (sb != null) {
                    sb.markDirty(winner.getUuid());
                    if (loser != null) sb.markDirty(loser.getUuid());
                }
            }
            if (loser != null && matchResultManager != null) {
                int winnerScore = winner.equals(p1) ? arena.getPlayer1Score() : arena.getPlayer2Score();
                int loserScore = winner.equals(p1) ? arena.getPlayer2Score() : arena.getPlayer1Score();
                double winnerDamage = matchResultManager.getDamageDealt(
                        winner.getUuid(), loser.getUuid());
                double loserDamage = matchResultManager.getDamageDealt(
                        loser.getUuid(), winner.getUuid());
                matchResultManager.recordMatch("듀얼", winner, loser, kit, arena.isRanked(),
                        winnerScore, loserScore, winnerEloGain, loserEloLoss,
                        winnerDamage, loserDamage);
                Component card = org.qoneq.minestom.gui.MatchResultGUI.endCard(winner.getUsername());
                winner.sendMessage(card);
                if (loser.isOnline()) loser.sendMessage(card);
            }
        }

        if (p1 != null) playerArenas.remove(p1.getUuid());
        if (p2 != null) playerArenas.remove(p2.getUuid());

        lobbyManager.updateAllLobbyDuelItems();

        // 3초 후 로비로 TP
        MinecraftServer.getSchedulerManager().buildTask(() -> {
            if (p1 != null && p1.isOnline() && p1.getPlayerConnection() != null && p1.getPlayerConnection().isOnline()) {
                restoreLobbyState(p1);
            }
            if (p2 != null && p2.isOnline() && p2.getPlayerConnection() != null && p2.getPlayerConnection().isOnline()) {
                restoreLobbyState(p2);
            }

            // Cleanup instance
            if (arena.getInstance() instanceof net.minestom.server.instance.SharedInstance shared) {
                net.minestom.server.MinecraftServer.getInstanceManager().unregisterInstance(shared);
            } else if (arena.getInstance() instanceof net.minestom.server.instance.InstanceContainer container) {
                // Individual instance: release back to pool
                worldManager.clearDuelMark(container);
                if (arena.claimInstanceRelease()) {
                    instancePoolManager.releaseInstance(container,
                            arena.getKit() == null || !arena.getKit().isMapDamaging());
                }
            }
        }).delay(java.time.Duration.ofSeconds(3)).schedule();
    }

    public void handleDeath(Player player) {
        DuelArena arena = getPlayerArena(player);
        if (arena == null || arena.getState() == DuelArena.ArenaState.FINISHED) return;

        Pos deathPosition = player.getPosition();
        arena.recordDeath(player);
        MinecraftServer.getSchedulerManager().buildTask(() -> {
            if (player.isOnline()) {
                player.respawn();
                player.setHealth((float) player.getAttributeValue(net.minestom.server.entity.attribute.Attribute.MAX_HEALTH));
                org.qoneq.minestom.util.FoodPolicy.applyForKit(player, arena.getKit());
                player.clearEffects();
                player.setFireTicks(0);
                if (arena.isMultiRound()) {
                    player.setGameMode(net.minestom.server.entity.GameMode.ADVENTURE);
                    setInvisible(player, false);
                    org.qoneq.minestom.util.PlayerUtils.teleportOrSetInstance(player, arena.getInstance(), deathPosition.add(0, 1, 0));
                } else {
                    hideDefeatedPlayer(player);
                    org.qoneq.minestom.util.PlayerUtils.teleportOrSetInstance(player, arena.getInstance(), spectatorPointFor(player, arena, deathPosition))
                            .thenRun(() -> {
                                if (player.isOnline() && arena.getState() != DuelArena.ArenaState.FINISHED) {
                                    hideDefeatedPlayer(player);
                                }
                            });
                }
            }
        }).delay(net.minestom.server.timer.TaskSchedule.tick(1)).schedule();

        if (arena.isDeathResolutionScheduled()) return;
        arena.setDeathResolutionScheduled(true);
        MinecraftServer.getSchedulerManager().buildTask(() -> {
            if (arena.getState() == DuelArena.ArenaState.FINISHED) return;
            Player lastDead = arena.getLastDeadPlayer();
            Player winner = lastDead != null ? arena.getOpponent(lastDead) : null;
            if (winner == null) {
                endDuel(arena, null);
                return;
            }

            arena.addScore(winner);
            if (!arena.isMultiRound() || getScore(arena, winner) >= arena.getWinningScore()) {
                endDuel(arena, winner);
                return;
            }

            startNextRound(arena, winner);
        }).delay(net.minestom.server.timer.TaskSchedule.tick(2)).schedule();
    }

    private void startNextRound(DuelArena arena, Player roundWinner) {
        Player p1 = arena.getPlayer1();
        Player p2 = arena.getPlayer2();
        if (p1 == null || p2 == null || !p1.isOnline() || !p2.isOnline()) {
            endDuel(arena, roundWinner);
            return;
        }

        arena.clearLastDeadPlayer();
        arena.setDeathResolutionScheduled(false);

        p1.sendMessage(legacy("§a라운드 종료! §e" + roundWinner.getUsername() + " §a+1점 ("
                + arena.getPlayer1Score() + " - " + arena.getPlayer2Score() + ")"));
        p2.sendMessage(legacy("§a라운드 종료! §e" + roundWinner.getUsername() + " §a+1점 ("
                + arena.getPlayer1Score() + " - " + arena.getPlayer2Score() + ")"));

        resetForNextRound(p1, arena, arena.getSpawn1());
        resetForNextRound(p2, arena, arena.getSpawn2());
        beginRoundCountdown(arena, p1, p2);
    }

    private void resetForNextRound(Player player, DuelArena arena, Pos spawn) {
        player.setHealth((float) player.getAttributeValue(net.minestom.server.entity.attribute.Attribute.MAX_HEALTH));
        org.qoneq.minestom.util.FoodPolicy.applyForKit(player, arena.getKit());
        player.clearEffects();
        player.setFireTicks(0);
        player.setGameMode(net.minestom.server.entity.GameMode.ADVENTURE);
        player.setInvulnerable(false);
        setInvisible(player, false);
        org.qoneq.minestom.util.PlayerUtils.teleportOrSetInstance(player, arena.getInstance(), spawn);
        applyKitWithRetry(player, arena.getKit());
    }

    private int getScore(DuelArena arena, Player player) {
        if (player == null) return 0;
        if (player.equals(arena.getPlayer1())) return arena.getPlayer1Score();
        if (player.equals(arena.getPlayer2())) return arena.getPlayer2Score();
        return 0;
    }

    /** Player leaves/forfeits the current duel. */
    public void leaveDuel(Player player) {
        DuelArena arena = playerArenas.get(player.getUuid());
        if (arena == null) {
            player.sendMessage(legacy("§c진행 중인 듀얼이 없습니다."));
            return;
        }
        Player opponent = arena.getOpponent(player);
        endDuel(arena, opponent);
    }

    public boolean isInDuel(Player player) {
        return player != null && playerArenas.containsKey(player.getUuid());
    }

    public DuelArena getPlayerArena(Player player) {
        if (player == null) return null;
        return playerArenas.get(player.getUuid());
    }



    private void hideDefeatedPlayer(Player player) {
        player.getInventory().clear();
        org.qoneq.minestom.util.PlayerUtils.clearEquipment(player);
        player.setGameMode(net.minestom.server.entity.GameMode.SPECTATOR);
        player.setInvulnerable(true);
        setInvisible(player, true);
        player.updateViewableRule(viewer -> false);
    }

    private void setInvisible(Player player, boolean invisible) {
        if (player.getEntityMeta() instanceof LivingEntityMeta meta) {
            meta.setInvisible(invisible);
            meta.setEffectParticles(java.util.List.of());
        }
        if (!invisible) {
            player.updateViewableRule();
        }
    }

    private Pos spectatorPointFor(Player player, DuelArena arena, Pos fallback) {
        Pos base = fallback;
        if (player.equals(arena.getPlayer1())) {
            base = arena.getSpawn1();
        } else if (player.equals(arena.getPlayer2())) {
            base = arena.getSpawn2();
        }
        return base.add(0, 4, 0);
    }

    public void emergencyStopAllDuels() {
        for (DuelArena arena : playerArenas.values()) {
            if (arena.getState() != DuelArena.ArenaState.IN_PROGRESS)
                continue;

            Player p1 = arena.getPlayer1();
            Player p2 = arena.getPlayer2();

            boolean stop = false;
            if (p1 != null && playerDataManager.getStats(p1.getUuid()).isEmergencyEnabled())
                stop = true;
            if (p2 != null && playerDataManager.getStats(p2.getUuid()).isEmergencyEnabled())
                stop = true;

            if (stop) {
                endDuel(arena, null);
                if (p1 != null)
                    p1.sendMessage(legacy("§c[Emergency] 비상정지 기능이 켜져 있어 듀얼을 중지합니다."));
                if (p2 != null)
                    p2.sendMessage(legacy("§c[Emergency] 비상정지 기능이 켜져 있어 듀얼을 중지합니다."));
            }
        }
    }

    public void onDisconnect(Player player) {
        leaveQueue(player, false);
        pendingInvites.remove(player.getUuid());
        pendingInvites.values().removeIf(invite -> invite.sender.equals(player));
        leaveDuel(player);
    }

    // 1:1 Parity: Leave all queues on disconnect
    public void leaveQueue(Player player, boolean sendMessage) {
        boolean removed = false;
        synchronized (matchmakingLock) {
            for (Queue<Player> queue : matchmakingQueues.values()) {
                if (queue.remove(player)) {
                    removed = true;
                    if (sendMessage) {
                        player.sendMessage(legacy("§c대기열에서 나갔습니다."));
                    }
                }
            }
        }
        if (removed) {
            lobbyManager.updateAllLobbyDuelItems();
        }
    }

    private static class DuelInvite {
        final Player sender;
        final PVPKit kit;
        final int winningScore;
        final long timestamp;

        DuelInvite(Player sender, PVPKit kit, int winningScore) {
            this.sender = sender;
            this.kit = kit;
            this.winningScore = winningScore;
            this.timestamp = System.currentTimeMillis();
        }
    }
}
