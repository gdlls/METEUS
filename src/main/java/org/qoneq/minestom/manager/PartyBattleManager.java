package org.qoneq.minestom.manager;

import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.format.NamedTextColor;
import net.kyori.adventure.title.Title;
import net.minestom.server.MinecraftServer;
import net.minestom.server.coordinate.Pos;
import net.minestom.server.entity.GameMode;
import net.minestom.server.entity.Player;
import net.minestom.server.entity.attribute.Attribute;
import net.minestom.server.instance.InstanceContainer;
import net.minestom.server.tag.Tag;
import net.minestom.server.timer.TaskSchedule;
import org.qoneq.minestom.game.GameManager;
import org.qoneq.minestom.kit.PVPKit;
import org.qoneq.minestom.party.Party;
import org.qoneq.minestom.party.PartyManager;
import org.qoneq.minestom.util.PlayerUtils;

import java.time.Duration;
import java.util.ArrayList;
import java.util.Collections;
import java.util.HashSet;
import java.util.LinkedHashSet;
import java.util.List;
import java.util.Objects;
import java.util.Set;
import java.util.UUID;
import java.util.concurrent.CompletableFuture;
import java.util.concurrent.ConcurrentHashMap;
import java.util.concurrent.atomic.AtomicBoolean;

public class PartyBattleManager {
    private static final Duration INVITE_LIFETIME = Duration.ofSeconds(60);
    private static final Tag<Boolean> CAN_BUILD = Tag.Boolean("can_build");

    private final PartyManager partyManager;
    private final PlayerDataManager playerDataManager;
    private final WorldManager worldManager;
    private final KitCustomizationManager kitCustomizationManager;
    private final InstancePoolManager instancePoolManager;
    private final DuelManager duelManager;
    private final LobbyManager lobbyManager;
    private final GameManager gameManager;

    private final Object lifecycleLock = new Object();
    private final java.util.Map<UUID, PartyBattle> playerBattles = new ConcurrentHashMap<>();
    private final java.util.Map<UUID, PartyBattleInvite> pendingInvites = new ConcurrentHashMap<>();

    public PartyBattleManager(PartyManager partyManager, PlayerDataManager playerDataManager,
                              WorldManager worldManager, KitCustomizationManager kitCustomizationManager,
                              InstancePoolManager instancePoolManager, DuelManager duelManager,
                              LobbyManager lobbyManager, GameManager gameManager) {
        this.partyManager = partyManager;
        this.playerDataManager = playerDataManager;
        this.worldManager = worldManager;
        this.kitCustomizationManager = kitCustomizationManager;
        this.instancePoolManager = instancePoolManager;
        this.duelManager = duelManager;
        this.lobbyManager = lobbyManager;
        this.gameManager = gameManager;
    }

    public boolean startRandomSplit(Player leader, PVPKit kit) {
        Party party = partyManager.getPlayerParty(leader.getUuid());
        if (party == null || !party.isLeader(leader.getUuid())) {
            leader.sendMessage(Component.text("파티장만 팀전을 시작할 수 있습니다.", NamedTextColor.RED));
            return false;
        }

        List<Player> members = getOnlineMembers(party);
        if (members.size() < 2) {
            leader.sendMessage(Component.text("최소 2명의 온라인 파티원이 필요합니다.", NamedTextColor.RED));
            return false;
        }

        Collections.shuffle(members);
        int half = members.size() / 2;
        return startTeamBattle(
                new ArrayList<>(members.subList(0, half)),
                new ArrayList<>(members.subList(half, members.size())),
                kit, "파티 랜덤 팀전");
    }

    public boolean sendPartyVsPartyInvite(Player leader, String targetLeaderName, PVPKit kit) {
        Party myParty = partyManager.getPlayerParty(leader.getUuid());
        if (myParty == null || !myParty.isLeader(leader.getUuid())) {
            leader.sendMessage(Component.text("파티장만 신청할 수 있습니다.", NamedTextColor.RED));
            return false;
        }
        if (kit == null) {
            leader.sendMessage(Component.text("올바른 킷을 선택해주세요.", NamedTextColor.RED));
            return false;
        }

        Player targetLeader = PlayerUtils.getOnlinePlayerByUsername(targetLeaderName);
        if (targetLeader == null) {
            leader.sendMessage(Component.text("플레이어를 찾을 수 없습니다.", NamedTextColor.RED));
            return false;
        }
        if (targetLeader.getUuid().equals(leader.getUuid())) {
            leader.sendMessage(Component.text("자기 파티에는 신청할 수 없습니다.", NamedTextColor.RED));
            return false;
        }

        Party targetParty = partyManager.getPlayerParty(targetLeader.getUuid());
        if (targetParty == null || !targetParty.isLeader(targetLeader.getUuid())) {
            leader.sendMessage(Component.text("상대방이 파티장이 아닙니다.", NamedTextColor.RED));
            return false;
        }
        if (targetParty == myParty) {
            leader.sendMessage(Component.text("같은 파티에는 신청할 수 없습니다.", NamedTextColor.RED));
            return false;
        }
        if (!partyAvailable(myParty) || !partyAvailable(targetParty)) {
            leader.sendMessage(Component.text("참가자 중 이미 다른 게임을 진행 중인 플레이어가 있습니다.", NamedTextColor.RED));
            return false;
        }

        PartyBattleInvite invite = new PartyBattleInvite(
                leader.getUuid(), targetLeader.getUuid(), myParty, targetParty, kit,
                System.currentTimeMillis() + INVITE_LIFETIME.toMillis());
        pendingInvites.put(targetLeader.getUuid(), invite);
        MinecraftServer.getSchedulerManager().buildTask(() ->
                pendingInvites.remove(targetLeader.getUuid(), invite))
                .delay(INVITE_LIFETIME).schedule();

        leader.sendMessage(Component.text(targetLeader.getUsername() + " 파티에 파티전을 신청했습니다.",
                NamedTextColor.GREEN));
        targetLeader.sendMessage(Component.text("----------------------------------------", NamedTextColor.GOLD));
        targetLeader.sendMessage(Component.text(leader.getUsername() + " 파티가 파티전을 신청했습니다!",
                NamedTextColor.YELLOW));
        targetLeader.sendMessage(Component.text("모드: " + kit.getDisplayName(), NamedTextColor.YELLOW));
        targetLeader.sendMessage(Component.text("[수락: /party battle accept " + leader.getUsername() + "]",
                NamedTextColor.GREEN));
        targetLeader.sendMessage(Component.text("----------------------------------------", NamedTextColor.GOLD));
        return true;
    }

    public boolean acceptPartyVsParty(Player leader, String senderName) {
        PartyBattleInvite invite = pendingInvites.get(leader.getUuid());
        if (invite == null || invite.expiresAtMillis < System.currentTimeMillis()) {
            if (invite != null) pendingInvites.remove(leader.getUuid(), invite);
            leader.sendMessage(Component.text("받은 파티전 초대가 없습니다.", NamedTextColor.RED));
            return false;
        }

        Player inviter = MinecraftServer.getConnectionManager().getOnlinePlayerByUuid(invite.inviter);
        if (inviter == null || senderName == null
                || !inviter.getUsername().equalsIgnoreCase(senderName)) {
            leader.sendMessage(Component.text("해당 파티장으로부터 받은 초대가 없습니다.", NamedTextColor.RED));
            return false;
        }
        if (!pendingInvites.remove(leader.getUuid(), invite)) {
            leader.sendMessage(Component.text("이미 처리된 초대입니다.", NamedTextColor.RED));
            return false;
        }

        Party party1 = partyManager.getPlayerParty(invite.inviter);
        Party party2 = partyManager.getPlayerParty(leader.getUuid());
        if (party1 != invite.inviterParty || party2 != invite.invitedParty
                || !party1.isLeader(invite.inviter) || !party2.isLeader(leader.getUuid())) {
            leader.sendMessage(Component.text("초대 이후 파티 구성이 변경되어 시작할 수 없습니다.", NamedTextColor.RED));
            return false;
        }
        return startTeamBattle(getOnlineMembers(party1), getOnlineMembers(party2),
                invite.kit, "파티 vs 파티");
    }

    public boolean denyPartyVsParty(Player leader) {
        PartyBattleInvite invite = pendingInvites.remove(leader.getUuid());
        if (invite == null) {
            leader.sendMessage(Component.text("받은 파티전 초대가 없습니다.", NamedTextColor.RED));
            return false;
        }
        leader.sendMessage(Component.text("파티전 초대를 거절했습니다.", NamedTextColor.YELLOW));
        Player inviter = MinecraftServer.getConnectionManager().getOnlinePlayerByUuid(invite.inviter);
        if (inviter != null) {
            inviter.sendMessage(Component.text(leader.getUsername() + " 파티가 초대를 거절했습니다.",
                    NamedTextColor.YELLOW));
        }
        return true;
    }

    public boolean startTeamBattle(List<Player> firstTeam, List<Player> secondTeam,
                                   PVPKit kit, String type) {
        return startMultiTeamBattle(List.of(firstTeam, secondTeam), kit, type, BattleMode.ALL_OUT);
    }
    
    public boolean startMultiTeamBattle(List<List<Player>> rawTeams, PVPKit kit, String type, BattleMode mode) {
        if (kit == null || rawTeams == null || rawTeams.size() < 2) return false;
        
        List<List<Player>> teams = new ArrayList<>();
        Set<UUID> allIds = new HashSet<>();
        for (List<Player> rawTeam : rawTeams) {
            List<Player> team = distinctPlayers(rawTeam);
            if (team.isEmpty()) return false;
            for (Player p : team) {
                if (!allIds.add(p.getUuid())) return false; // Duplicate player in different teams
            }
            teams.add(List.copyOf(team));
        }

        List<Player> all = new ArrayList<>();
        teams.forEach(all::addAll);
        
        PartyBattle battle;
        synchronized (lifecycleLock) {
            if (all.stream().anyMatch(player -> !isEligible(player))) {
                all.forEach(player -> player.sendMessage(Component.text(
                        "참가자 중 오프라인이거나 이미 다른 게임을 진행 중인 플레이어가 있습니다.",
                        NamedTextColor.RED)));
                return false;
            }

            net.minestom.server.instance.Instance instance;
            if (kit.usesIndependentInstance()) {
                instance = instancePoolManager.acquireInstance(kit);
                instance.setTag(CAN_BUILD, kit.isMapDamaging());
            } else if (kit.needsFlatMap()) {
                instance = worldManager.createSumoDuelSharedInstance(kit);
            } else {
                instance = worldManager.createDuelSharedInstance(kit);
            }
            
            battle = new PartyBattle(instance, teams, kit,
                    type == null ? "파티전" : type, mode);
            all.forEach(player -> {
                playerBattles.put(player.getUuid(), battle);
                duelManager.leaveQueue(player, false);
            });
        }

        List<CompletableFuture<Void>> moves = new ArrayList<>();
        
        for (int t = 0; t < teams.size(); t++) {
            List<Player> team = teams.get(t);
            double angle = t * (2 * Math.PI / teams.size());
            double radius = 10.5;
            double x = radius * Math.cos(angle);
            double z = radius * Math.sin(angle);
            float yaw = (float) Math.toDegrees(angle) + 90; // Face center
            double yOffset = kit.needsFlatMap() ? 65.0 : 1.0;
            Pos baseSpawn = new Pos(x, yOffset, z, yaw, 0);

            for (int i = 0; i < team.size(); i++) {
                Player player = team.get(i);
                preparePlayer(player);
                if (mode == BattleMode.RELAY && i > 0) {
                    player.setGameMode(GameMode.SPECTATOR);
                }
                
                Pos spawnPos = (mode == BattleMode.RELAY) ? baseSpawn : baseSpawn.add(0, 0, (i - team.size()/2) * 2.0);
                moves.add(PlayerUtils.teleportOrSetInstance(player, battle.instance, spawnPos));
            }
        }

        CompletableFuture.allOf(moves.toArray(CompletableFuture[]::new))
                .whenComplete((ignored, failure) ->
                        MinecraftServer.getSchedulerManager().scheduleNextTick(() -> {
                            if (failure != null || !battlePlayersReady(battle)) {
                                abortBattle(battle, "파티전 준비 중 이동에 실패해 경기를 취소했습니다.");
                            } else {
                                startCountdown(battle);
                            }
                        }));
        return true;
    }

    private void startCountdown(PartyBattle battle) {
        if (!battle.transition(PartyBattle.State.WAITING, PartyBattle.State.COUNTDOWN)) return;
        battle.getAllPlayers().forEach(player ->
                CountdownManager.startCountdown(player.getUuid()));

        MinecraftServer.getSchedulerManager().submitTask(new java.util.function.Supplier<>() {
            int count = 3;

            @Override
            public TaskSchedule get() {
                if (battle.state != PartyBattle.State.COUNTDOWN) {
                    clearCountdown(battle);
                    return TaskSchedule.stop();
                }
                if (!battlePlayersReady(battle)) {
                    abortBattle(battle, "참가자가 이탈해 파티전을 취소했습니다.");
                    return TaskSchedule.stop();
                }
                if (count > 0) {
                    Title title = Title.title(Component.text(count, NamedTextColor.RED), Component.empty());
                    battle.getAllPlayers().forEach(player -> player.showTitle(title));
                    count--;
                    return TaskSchedule.seconds(1);
                }

                try {
                    if (battle.mode == BattleMode.ALL_OUT) {
                        battle.getAllPlayers().forEach(player -> {
                            player.setGameMode(GameMode.SURVIVAL);
                            battle.kit.apply(player, playerDataManager.getStats(player.getUuid()),
                                    kitCustomizationManager);
                        });
                    } else if (battle.mode == BattleMode.RELAY) {
                        for (int t = 0; t < battle.teams.size(); t++) {
                            Player p = battle.getNextAlivePlayer(t);
                            if (p != null) {
                                p.setGameMode(GameMode.SURVIVAL);
                                battle.kit.apply(p, playerDataManager.getStats(p.getUuid()), kitCustomizationManager);
                            }
                        }
                    }
                    battle.state = PartyBattle.State.IN_PROGRESS;
                    Title start = Title.title(Component.text("시작!", NamedTextColor.GREEN), Component.empty());
                    battle.getAllPlayers().forEach(player -> player.showTitle(start));
                } catch (RuntimeException failure) {
                    org.qoneq.minestom.util.SafeLog.warn("Failed to start party battle", failure);
                    abortBattle(battle, "파티전 킷 준비에 실패해 경기를 취소했습니다.");
                } finally {
                    clearCountdown(battle);
                }
                return TaskSchedule.stop();
            }
        });
    }

    public void leaveBattle(Player player) {
        PartyBattle battle = playerBattles.get(player.getUuid());
        if (battle == null) return;
        if (battle.state != PartyBattle.State.IN_PROGRESS) {
            abortBattle(battle, "참가자가 이탈해 파티전을 취소했습니다.");
            return;
        }

        battle.deadPlayers.add(player.getUuid());
        playerBattles.remove(player.getUuid(), battle);
        if (player.isOnline()) {
            restorePlayerToLobby(player);
        }

        checkBattleEndOrRelaySpawn(battle);
    }

    public void onPlayerDeath(Player player) {
        PartyBattle battle = playerBattles.get(player.getUuid());
        if (battle == null || battle.state != PartyBattle.State.IN_PROGRESS) return;
        battle.deadPlayers.add(player.getUuid());
        
        Pos deathPos = player.getPosition();
        
        net.minestom.server.MinecraftServer.getSchedulerManager().buildTask(() -> {
            if (player.isOnline()) {
                player.respawn();
                player.setGameMode(GameMode.SPECTATOR);
                org.qoneq.minestom.util.PlayerUtils.teleportOrSetInstance(player, battle.instance, deathPos);
            }
        }).delay(net.minestom.server.timer.TaskSchedule.tick(1)).schedule();

        checkBattleEndOrRelaySpawn(battle);
    }

        private void checkBattleEndOrRelaySpawn(PartyBattle battle) {
        int aliveTeams = 0;
        int lastAliveTeamIndex = -1;
        for (int t = 0; t < battle.teams.size(); t++) {
            if (!battle.isTeamEliminated(t)) {
                aliveTeams++;
                lastAliveTeamIndex = t;
                
                if (battle.mode == BattleMode.RELAY && battle.state == PartyBattle.State.IN_PROGRESS) {
                    Player nextPlayer = battle.getNextAlivePlayer(t);
                    if (nextPlayer != null && nextPlayer.getGameMode() == GameMode.SPECTATOR) {
                        // Spawn next player for this team
                        double angle = t * (2 * Math.PI / battle.teams.size());
                        double radius = 10.5;
                        double x = radius * Math.cos(angle);
                        double z = radius * Math.sin(angle);
                        float yaw = (float) Math.toDegrees(angle) + 90;
                        Pos baseSpawn = new Pos(x, 1, z, yaw, 0);
                        
                        nextPlayer.teleport(baseSpawn);
                        nextPlayer.setGameMode(GameMode.SURVIVAL);
                        // Apply kit but KOF style means they start fresh, winner keeps health.
                        battle.kit.apply(nextPlayer, playerDataManager.getStats(nextPlayer.getUuid()), kitCustomizationManager);
                        
                        Component msg = Component.text("팀 " + (t+1) + "의 다음 타자 " + nextPlayer.getUsername() + " 등장!", NamedTextColor.YELLOW);
                        battle.getAllPlayers().forEach(p -> p.sendMessage(msg));
                    }
                }
            }
        }
        
        if (aliveTeams <= 1) {
            endBattle(battle, lastAliveTeamIndex + 1); // 1-indexed for display
        }
    }
    
private void endBattle(PartyBattle battle, int winnerTeam) {
        if (!battle.transition(PartyBattle.State.IN_PROGRESS, PartyBattle.State.FINISHED)) return;
        Component message = Component.text("팀 " + winnerTeam + " 승리!", NamedTextColor.GOLD);
        battle.getAllPlayers().forEach(player -> {
            if (player.isOnline()) {
                player.sendMessage(message);
                player.showTitle(Title.title(message, Component.empty()));
            }
        });
        MinecraftServer.getSchedulerManager().buildTask(() -> cleanupBattle(battle))
                .delay(Duration.ofSeconds(5)).schedule();
    }

    private void abortBattle(PartyBattle battle, String reason) {
        if (!battle.finishUnlessFinished()) return;
        Component message = Component.text(reason, NamedTextColor.RED);
        battle.getAllPlayers().forEach(player -> {
            if (player.isOnline()) player.sendMessage(message);
        });
        cleanupBattle(battle);
    }

    private void cleanupBattle(PartyBattle battle) {
        clearCountdown(battle);
        battle.getAllPlayers().forEach(player ->
                playerBattles.remove(player.getUuid(), battle));
        if (!battle.cleanupClaimed.compareAndSet(false, true)) return;

        List<CompletableFuture<Void>> moves = new ArrayList<>();
        for (Player player : battle.getAllPlayers()) {
            if (player.isOnline() && player.getInstance() == battle.instance) {
                moves.add(restorePlayerToLobby(player));
            }
        }
        CompletableFuture.allOf(moves.toArray(CompletableFuture[]::new))
                .whenComplete((ignored, failure) ->
                        MinecraftServer.getSchedulerManager().scheduleNextTick(() -> {
                            if (battle.instance instanceof net.minestom.server.instance.SharedInstance shared) {
                                MinecraftServer.getInstanceManager().unregisterInstance(shared);
                            } else if (battle.instance instanceof net.minestom.server.instance.InstanceContainer container) {
                                boolean recycle = !battle.kit.isMapDamaging();
                                instancePoolManager.releaseInstance(container, failure == null && recycle);
                            }
                            lobbyManager.updateAllLobbyDuelItems();
                        }));
    }

    private CompletableFuture<Void> restorePlayerToLobby(Player player) {
        player.getInventory().clear();
        PlayerUtils.clearEquipment(player);
        player.setHealth((float) player.getAttributeValue(Attribute.MAX_HEALTH));
        org.qoneq.minestom.util.FoodPolicy.lock(player);
        player.clearEffects();
        player.setFireTicks(0);
        return lobbyManager.sendToLobby(player);
    }

    private void preparePlayer(Player player) {
        player.getInventory().clear();
        PlayerUtils.clearEquipment(player);
        player.setInvulnerable(false);
        player.setHealth((float) player.getAttributeValue(Attribute.MAX_HEALTH));
        org.qoneq.minestom.util.FoodPolicy.lock(player);
        player.clearEffects();
        player.setFireTicks(0);
        player.setGameMode(GameMode.ADVENTURE);
    }

    private boolean isEligible(Player player) {
        return player != null && player.isOnline()
                && !playerBattles.containsKey(player.getUuid())
                && !duelManager.isInDuel(player)
                && (gameManager == null || !gameManager.isInGame(player));
    }

    private boolean partyAvailable(Party party) {
        return party != null && getOnlineMembers(party).stream().allMatch(this::isEligible);
    }

    private boolean battlePlayersReady(PartyBattle battle) {
        return battle.getAllPlayers().stream().allMatch(player ->
                player.isOnline()
                        && playerBattles.get(player.getUuid()) == battle
                        && player.getInstance() == battle.instance);
    }

    private static List<Player> distinctPlayers(List<Player> players) {
        java.util.Map<UUID, Player> unique = new java.util.LinkedHashMap<>();
        for (Player player : players) {
            if (player != null) unique.putIfAbsent(player.getUuid(), player);
        }
        return new ArrayList<>(unique.values());
    }

    private List<Player> getOnlineMembers(Party party) {
        if (party == null) return List.of();
        List<Player> members = new ArrayList<>();
        for (UUID uuid : party.getMembers()) {
            Player player = MinecraftServer.getConnectionManager().getOnlinePlayerByUuid(uuid);
            if (player != null && player.isOnline()) members.add(player);
        }
        return members;
    }

    private static void clearCountdown(PartyBattle battle) {
        battle.getAllPlayers().forEach(player ->
                CountdownManager.endCountdown(player.getUuid()));
    }

    public boolean isInBattle(Player player) {
        return player != null && playerBattles.containsKey(player.getUuid());
    }

    public PartyBattle getPlayerBattle(Player player) {
        return player == null ? null : playerBattles.get(player.getUuid());
    }

    private record PartyBattleInvite(UUID inviter, UUID invited, Party inviterParty,
                                     Party invitedParty, PVPKit kit, long expiresAtMillis) {
        private PartyBattleInvite {
            Objects.requireNonNull(inviter);
            Objects.requireNonNull(invited);
            Objects.requireNonNull(inviterParty);
            Objects.requireNonNull(invitedParty);
            Objects.requireNonNull(kit);
        }
    }

    public enum BattleMode { ALL_OUT, RELAY }

    public static class PartyBattle {
        enum State { WAITING, COUNTDOWN, IN_PROGRESS, FINISHED }

        final net.minestom.server.instance.Instance instance;
        final List<List<Player>> teams;
        final PVPKit kit;
        final String type;
        final BattleMode mode;
        final Set<UUID> deadPlayers = ConcurrentHashMap.newKeySet();
        final AtomicBoolean cleanupClaimed = new AtomicBoolean();
        volatile State state = State.WAITING;
        int[] scores;
        int winningScore = 1;

        PartyBattle(net.minestom.server.instance.Instance instance, List<List<Player>> teams, PVPKit kit, String type, BattleMode mode) {
            this.instance = Objects.requireNonNull(instance);
            this.teams = teams;
            this.kit = Objects.requireNonNull(kit);
            this.type = type;
            this.mode = mode;
            this.scores = new int[teams.size()];
        }

        synchronized boolean transition(State expected, State next) {
            if (state != expected) return false;
            state = next;
            return true;
        }

        synchronized boolean finishUnlessFinished() {
            if (state == State.FINISHED) return false;
            state = State.FINISHED;
            return true;
        }

        List<Player> getAllPlayers() {
            List<Player> all = new ArrayList<>();
            for (List<Player> team : teams) all.addAll(team);
            return all;
        }

        boolean isTeamEliminated(int teamIndex) {
            if (teamIndex < 0 || teamIndex >= teams.size()) return true;
            return teams.get(teamIndex).stream().allMatch(player ->
                    !player.isOnline() || deadPlayers.contains(player.getUuid()));
        }

        public PVPKit getKit() {
            return kit;
        }

        public String getBattleId() {
            return type;
        }

        public List<List<Player>> getTeams() {
            return teams;
        }

        public int getScore(int teamIndex) {
            if (teamIndex < 0 || teamIndex >= scores.length) return 0;
            return scores[teamIndex];
        }

        public void setScore(int teamIndex, int score) {
            if (teamIndex >= 0 && teamIndex < scores.length) {
                scores[teamIndex] = Math.max(0, score);
            }
        }

        public int getWinningScore() {
            return winningScore;
        }

        public void setWinningScore(int winningScore) {
            this.winningScore = Math.max(1, winningScore);
        }

        public boolean isMultiRound() {
            return winningScore > 1;
        }
        
        public Player getNextAlivePlayer(int teamIndex) {
            if (teamIndex < 0 || teamIndex >= teams.size()) return null;
            for (Player p : teams.get(teamIndex)) {
                if (p.isOnline() && !deadPlayers.contains(p.getUuid())) return p;
            }
            return null;
        }
    }
}
