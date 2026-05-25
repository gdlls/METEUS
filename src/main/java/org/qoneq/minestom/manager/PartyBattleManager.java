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
import net.minestom.server.instance.block.Block;
import net.minestom.server.timer.TaskSchedule;
import org.qoneq.minestom.kit.PVPKit;
import org.qoneq.minestom.party.Party;
import org.qoneq.minestom.party.PartyManager;

import java.time.Duration;
import java.util.*;
import java.util.concurrent.ConcurrentHashMap;

public class PartyBattleManager {
    private final PartyManager partyManager;
    private final PlayerDataManager playerDataManager;
    private final WorldManager worldManager;
    private final KitCustomizationManager kitCustomizationManager;
    private final InstancePoolManager instancePoolManager;
    private final DuelManager duelManager;
    private final LobbyManager lobbyManager;

    private final Map<UUID, PartyBattle> playerBattles = new ConcurrentHashMap<>();
    private final Map<UUID, UUID> pendingPartyVsParty = new ConcurrentHashMap<>();
    private final Map<UUID, PVPKit> pendingPartyKits = new ConcurrentHashMap<>();

    public PartyBattleManager(PartyManager partyManager, PlayerDataManager playerDataManager, 
                              WorldManager worldManager, KitCustomizationManager kitCustomizationManager,
                              InstancePoolManager instancePoolManager, DuelManager duelManager,
                              LobbyManager lobbyManager) {
        this.partyManager = partyManager;
        this.playerDataManager = playerDataManager;
        this.worldManager = worldManager;
        this.kitCustomizationManager = kitCustomizationManager;
        this.instancePoolManager = instancePoolManager;
        this.duelManager = duelManager;
        this.lobbyManager = lobbyManager;
    }

    public boolean startRandomSplit(Player leader, PVPKit kit) {
        Party party = partyManager.getPlayerParty(leader.getUuid());
        if (party == null || !party.isLeader(leader.getUuid())) {
            leader.sendMessage(Component.text("파티장만 팀전을 시작할 수 있습니다.", NamedTextColor.RED));
            return false;
        }

        List<Player> members = new ArrayList<>();
        for (UUID uuid : party.getMembers()) {
            Player p = MinecraftServer.getConnectionManager().getOnlinePlayerByUuid(uuid);
            if (p != null) members.add(p);
        }

        if (members.size() < 2) {
            leader.sendMessage(Component.text("최소 2명의 온라인 파티원이 필요합니다.", NamedTextColor.RED));
            return false;
        }

        Collections.shuffle(members);
        int half = members.size() / 2;
        List<Player> team1 = new ArrayList<>(members.subList(0, half));
        List<Player> team2 = new ArrayList<>(members.subList(half, members.size()));

        return startTeamBattle(team1, team2, kit, "파티 랜덤 팀전");
    }

    public boolean sendPartyVsPartyInvite(Player leader, String targetLeaderName, PVPKit kit) {
        Party myParty = partyManager.getPlayerParty(leader.getUuid());
        if (myParty == null || !myParty.isLeader(leader.getUuid())) {
            leader.sendMessage(Component.text("파티장만 신청할 수 있습니다.", NamedTextColor.RED));
            return false;
        }

        Player targetLeader = org.qoneq.minestom.util.PlayerUtils.getOnlinePlayerByUsername(targetLeaderName);
        if (targetLeader == null) {
            leader.sendMessage(Component.text("플레이어를 찾을 수 없습니다.", NamedTextColor.RED));
            return false;
        }

        Party targetParty = partyManager.getPlayerParty(targetLeader.getUuid());
        if (targetParty == null || !targetParty.isLeader(targetLeader.getUuid())) {
            leader.sendMessage(Component.text("상대방이 파티장이 아닙니다.", NamedTextColor.RED));
            return false;
        }

        pendingPartyVsParty.put(targetLeader.getUuid(), leader.getUuid());
        pendingPartyKits.put(targetLeader.getUuid(), kit);

        leader.sendMessage(Component.text(targetLeader.getUsername() + " 파티에 파티전을 신청했습니다.", NamedTextColor.GREEN));
        targetLeader.sendMessage(Component.text("----------------------------------------", NamedTextColor.GOLD));
        targetLeader.sendMessage(Component.text(leader.getUsername() + " 파티가 파티전을 신청했습니다!", NamedTextColor.YELLOW));
        targetLeader.sendMessage(Component.text("모드: " + kit.getDisplayName(), NamedTextColor.YELLOW));
        targetLeader.sendMessage(Component.text("[수락하려면 /party battle accept " + leader.getUsername() + " 입력]", NamedTextColor.GREEN));
        targetLeader.sendMessage(Component.text("----------------------------------------", NamedTextColor.GOLD));

        return true;
    }

    public boolean acceptPartyVsParty(Player leader, String senderName) {
        UUID inviterUUID = pendingPartyVsParty.get(leader.getUuid());
        if (inviterUUID == null) {
            leader.sendMessage(Component.text("받은 파티전 초대가 없습니다.", NamedTextColor.RED));
            return false;
        }

        Player inviterLeader = MinecraftServer.getConnectionManager().getOnlinePlayerByUuid(inviterUUID);
        if (inviterLeader == null || !inviterLeader.getUsername().equalsIgnoreCase(senderName)) {
            leader.sendMessage(Component.text("해당 파티장으로부터 받은 초대가 없습니다.", NamedTextColor.RED));
            return false;
        }

        PVPKit kit = pendingPartyKits.remove(leader.getUuid());
        pendingPartyVsParty.remove(leader.getUuid());

        Party party1 = partyManager.getPlayerParty(inviterLeader.getUuid());
        Party party2 = partyManager.getPlayerParty(leader.getUuid());

        List<Player> team1 = getOnlineMembers(party1);
        List<Player> team2 = getOnlineMembers(party2);

        return startTeamBattle(team1, team2, kit, "파티 vs 파티");
    }

    public boolean startTeamBattle(List<Player> team1, List<Player> team2, PVPKit kit, String type) {
        // Use unified combat pool for party games
        net.minestom.server.instance.InstanceContainer instance = instancePoolManager.acquireInstance();
        instance.setTag(net.minestom.server.tag.Tag.Boolean("can_build"), kit.isMapDamaging());

        PartyBattle battle = new PartyBattle(instance, team1, team2, kit, type);
        for (Player p : battle.getAllPlayers()) {
            playerBattles.put(p.getUuid(), battle);
        }

        Pos spawn1 = new Pos(-10.5, 1, 0.5, 270, 0);
        Pos spawn2 = new Pos(10.5, 1, 0.5, 90, 0);

        for (int i = 0; i < team1.size(); i++) {
            org.qoneq.minestom.util.PlayerUtils.teleportOrSetInstance(team1.get(i), instance, spawn1.add(0, 0, i * 2));
            preparePlayer(team1.get(i));
        }
        for (int i = 0; i < team2.size(); i++) {
            org.qoneq.minestom.util.PlayerUtils.teleportOrSetInstance(team2.get(i), instance, spawn2.add(0, 0, i * 2));
            preparePlayer(team2.get(i));
        }

        startCountdown(battle);
        return true;
    }

    private void startCountdown(PartyBattle battle) {
        List<Player> players = battle.getAllPlayers();

        // Mark all players as in countdown
        players.forEach(p -> CountdownManager.startCountdown(p.getUuid()));

        MinecraftServer.getSchedulerManager().submitTask(() -> {
            new Object() {
                int count = 3;
                final net.minestom.server.timer.Task task = MinecraftServer.getSchedulerManager().buildTask(() -> {
                    List<Player> currentPlayers = battle.getAllPlayers();
                    if (count > 0) {
                        Title title = Title.title(Component.text(count, NamedTextColor.RED), Component.empty());
                        currentPlayers.forEach(p -> p.showTitle(title));
                        count--;
                    } else {
                        Title startTitle = Title.title(Component.text("시작!", NamedTextColor.GREEN), Component.empty());
                        currentPlayers.forEach(p -> {
                            p.showTitle(startTitle);
                            p.setGameMode(GameMode.SURVIVAL);
                            battle.getKit().apply(p, playerDataManager.getStats(p.getUuid()), kitCustomizationManager);
                        });
                        battle.state = PartyBattle.State.IN_PROGRESS;

                        // End countdown status for all players
                        currentPlayers.forEach(p -> CountdownManager.endCountdown(p.getUuid()));
                    }
                }).repeat(Duration.ofSeconds(1)).schedule();
            };
            return TaskSchedule.stop();
        });
    }

    public void leaveBattle(Player player) {
        PartyBattle battle = playerBattles.get(player.getUuid());
        if (battle == null || battle.state != PartyBattle.State.IN_PROGRESS) {
            playerBattles.remove(player.getUuid());
            return;
        }

        battle.deadPlayers.add(player.getUuid());
        playerBattles.remove(player.getUuid());

        if (battle.isTeamEliminated(battle.team1)) {
            endBattle(battle, 2);
        } else if (battle.isTeamEliminated(battle.team2)) {
            endBattle(battle, 1);
        }
    }

    public void onPlayerDeath(Player player) {
        PartyBattle battle = playerBattles.get(player.getUuid());
        if (battle == null || battle.state != PartyBattle.State.IN_PROGRESS) return;

        battle.deadPlayers.add(player.getUuid());
        player.setGameMode(GameMode.SPECTATOR);

        if (battle.isTeamEliminated(battle.team1)) {
            endBattle(battle, 2);
        } else if (battle.isTeamEliminated(battle.team2)) {
            endBattle(battle, 1);
        }
    }

    private void endBattle(PartyBattle battle, int winnerTeam) {
        battle.state = PartyBattle.State.FINISHED;
        Component msg = Component.text("팀 " + winnerTeam + " 승리!", NamedTextColor.GOLD);
        battle.getAllPlayers().forEach(p -> {
            p.sendMessage(msg);
            p.showTitle(Title.title(msg, Component.empty()));
        });

        MinecraftServer.getSchedulerManager().buildTask(() -> {
            battle.getAllPlayers().forEach(p -> {
                if (p.isOnline()) {
                    p.getInventory().clear();
                    p.setHealth((float) p.getAttributeValue(Attribute.MAX_HEALTH));
                    org.qoneq.minestom.util.FoodPolicy.lock(p);
                    p.clearEffects();
                    org.qoneq.minestom.util.PlayerUtils.teleportOrSetInstance(p, worldManager.getLobby(), worldManager.getLobbySpawn());
                    lobbyManager.giveLobbyItems(p);
                }
                playerBattles.remove(p.getUuid());
            });
            // Clean up dropped items before releasing
            for (net.minestom.server.entity.Entity entity : battle.instance.getEntities()) {
                if (entity instanceof net.minestom.server.entity.ItemEntity itemEntity) {
                    if (itemEntity.hasTag(net.minestom.server.tag.Tag.Boolean("combat_drop"))) {
                        itemEntity.remove();
                    }
                }
            }

            // Return to unified pool
            boolean recycle = battle.getKit() != PVPKit.UHC && battle.getKit() != PVPKit.CRYSTAL;
            instancePoolManager.releaseInstance(battle.instance, recycle);
            
            lobbyManager.updateAllLobbyDuelItems();
        }).delay(Duration.ofSeconds(5)).schedule();
    }

    private void preparePlayer(Player player) {
        player.getInventory().clear();
        player.setInvulnerable(false);
        player.setHealth((float) player.getAttributeValue(Attribute.MAX_HEALTH));
        player.setGameMode(GameMode.ADVENTURE);
    }

    private List<Player> getOnlineMembers(Party party) {
        List<Player> members = new ArrayList<>();
        for (UUID uuid : party.getMembers()) {
            Player p = MinecraftServer.getConnectionManager().getOnlinePlayerByUuid(uuid);
            if (p != null) members.add(p);
        }
        return members;
    }

    public boolean isInBattle(Player player) {
        return playerBattles.containsKey(player.getUuid());
    }

    public PartyBattle getPlayerBattle(Player player) {
        return playerBattles.get(player.getUuid());
    }

    public static class PartyBattle {
        enum State { WAITING, IN_PROGRESS, FINISHED }
        final InstanceContainer instance;
        final List<Player> team1, team2;
        final PVPKit kit;
        final String type;
        final Set<UUID> deadPlayers = new HashSet<>();
        State state = State.WAITING;
        int team1Score;
        int team2Score;
        int winningScore = 1;

        PartyBattle(InstanceContainer instance, List<Player> team1, List<Player> team2, PVPKit kit, String type) {
            this.instance = instance;
            this.team1 = team1;
            this.team2 = team2;
            this.kit = kit;
            this.type = type;
        }

        List<Player> getAllPlayers() {
            List<Player> all = new ArrayList<>(team1);
            all.addAll(team2);
            return all;
        }

        boolean isTeamEliminated(List<Player> team) {
            return team.stream().allMatch(p -> !p.isOnline() || deadPlayers.contains(p.getUuid()));
        }

        public PVPKit getKit() {
            return kit;
        }

        public String getBattleId() {
            return type;
        }

        public List<Player> getTeam1() {
            return team1;
        }

        public List<Player> getTeam2() {
            return team2;
        }

        public int getTeam1Score() {
            return team1Score;
        }

        public int getTeam2Score() {
            return team2Score;
        }

        public void setScore(int team1Score, int team2Score) {
            this.team1Score = Math.max(0, team1Score);
            this.team2Score = Math.max(0, team2Score);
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
    }
}
