package org.qoneq.minestom.manager;

import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.format.NamedTextColor;
import net.minestom.server.entity.Player;
import net.minestom.server.scoreboard.Sidebar;
import org.qoneq.minestom.duel.DuelArena;
import org.qoneq.minestom.game.AbstractGameMode;
import org.qoneq.minestom.game.FFAMode;
import org.qoneq.minestom.game.GameManager;
import org.qoneq.minestom.manager.DuelManager;
import org.qoneq.minestom.manager.PartyBattleManager;
import org.qoneq.minestom.guild.GuildManager;
import org.qoneq.minestom.kit.PVPKit;
import org.qoneq.minestom.model.PlayerStats;
import org.qoneq.minestom.rank.Rank;
import org.qoneq.minestom.listener.CombatListener;
import org.qoneq.minestom.util.MessageUtils;

import java.util.HashMap;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.UUID;
import java.util.concurrent.ConcurrentHashMap;
import java.util.concurrent.atomic.AtomicBoolean;

public class ScoreboardManager {
    private static final Component TAB_HEADER = Component.text("\n")
            .append(MessageUtils.getMeteusComponent())
            .append(Component.text("\n§f최고의 PvP 서버\n"));
    private static final Set<String> LINE_IDS = Set.of(
            "empty1", "empty2", "empty3", "empty4",
            "rank", "kd", "coins",
            "kills", "deaths", "opponent", "distance",
            "map", "kit", "red_ping", "blue_ping",
            "mode", "streak", "best_streak", "score", "win_score",
            "team1_header", "team2_header",
            "team1_player_0", "team1_player_1", "team1_player_2", "team1_player_3",
            "team2_player_0", "team2_player_1", "team2_player_2", "team2_player_3",
            "footer");
    private static final int MAX_TEAM_PLAYERS_ON_SCOREBOARD = 4;

    private static final Component SPACE_1 = Component.text(" ");
    private static final Component SPACE_2 = Component.text("  ");
    private static final Component SPACE_3 = Component.text("   ");
    private static final Component SPACE_4 = Component.text("    ");
    private static final Component SPACE_5 = Component.text("     ");
    private static final Component FOOTER = Component.text("§e§lmeteus.xgs.kr");
    private static final Component TEAM_RED = Component.text("§c레드 팀");
    private static final Component TEAM_BLUE = Component.text("§9블루 팀");

    private final PlayerDataManager playerDataManager;
    private final DuelManager duelManager;
    private final PartyBattleManager partyBattleManager;
    private final GuildManager guildManager;
    private GameManager gameManager;
    private final Map<UUID, Sidebar> sidebars = new ConcurrentHashMap<>();
    private final Map<UUID, SidebarState> sidebarStates = new ConcurrentHashMap<>();
    
    // Dirty flag: 변경된 플레이어만 업데이트
    private final Map<UUID, AtomicBoolean> dirtyFlags = new ConcurrentHashMap<>();
    // Render key cache: hashCode 기반 빠른 비교
    private final Map<UUID, String> lastContextKeys = new ConcurrentHashMap<>();
    private final Map<UUID, Long> lastUpdateTimes = new ConcurrentHashMap<>();

    public ScoreboardManager(PlayerDataManager playerDataManager, DuelManager duelManager,
            PartyBattleManager partyBattleManager, GuildManager guildManager) {
        this.playerDataManager = playerDataManager;
        this.duelManager = duelManager;
        this.partyBattleManager = partyBattleManager;
        this.guildManager = guildManager;
    }

    public void setGameManager(GameManager gameManager) {
        this.gameManager = gameManager;
    }

    public void initPlayer(Player player) {
        UUID uuid = player.getUuid();
        Sidebar previous = sidebars.remove(uuid);
        if (previous != null) {
            previous.removeViewer(player);
        }
        Sidebar sidebar = new Sidebar(MessageUtils.getMeteusComponent());
        sidebar.addViewer(player);
        sidebars.put(uuid, sidebar);
        sidebarStates.put(uuid, new SidebarState());
        dirtyFlags.put(uuid, new AtomicBoolean(true));
        update(player);
        lastContextKeys.put(uuid, contextKey(player));
        lastUpdateTimes.put(uuid, System.currentTimeMillis());
    }

    public void removePlayer(Player player) {
        UUID uuid = player.getUuid();
        Sidebar sidebar = sidebars.remove(uuid);
        sidebarStates.remove(uuid);
        dirtyFlags.remove(uuid);
        lastContextKeys.remove(uuid);
        lastUpdateTimes.remove(uuid);
        if (sidebar != null) {
            sidebar.removeViewer(player);
        }
    }

    public void updateScoreboard(Player player) {
        markDirty(player.getUuid());
    }

    public void forceUpdate(Player player) {
        if (player == null || !player.isOnline()) return;
        UUID uuid = player.getUuid();
        Sidebar sidebar = sidebars.get(uuid);
        if (sidebar == null) {
            initPlayer(player);
            return;
        }
        SidebarState state = sidebarStates.computeIfAbsent(uuid, u -> new SidebarState());
        resetLines(sidebar, state);
        update(player);
        AtomicBoolean flag = dirtyFlags.get(uuid);
        if (flag != null) {
            flag.set(false);
        }
    }

    /**
     * 플레이어의 스코어보드를 dirty 상태로 표시 (다음 tick에 업데이트)
     */
    public void markDirty(UUID uuid) {
        AtomicBoolean flag = dirtyFlags.get(uuid);
        if (flag != null) {
            flag.set(true);
        }
    }

    /**
     * 모든 dirty 플레이어를 batch 업데이트 (Main tick에서 호출)
     */
    public void updateAllDirty() {
        long now = System.currentTimeMillis();
        for (Map.Entry<UUID, AtomicBoolean> entry : dirtyFlags.entrySet()) {
            UUID uuid = entry.getKey();
            Player player = net.minestom.server.MinecraftServer.getConnectionManager()
                    .getOnlinePlayerByUuid(uuid);
            if (player != null && player.isOnline()) {
                String contextKey = contextKey(player);
                boolean contextChanged = !contextKey.equals(lastContextKeys.get(uuid));
                boolean dynamicRefresh = !contextKey.equals("lobby")
                        && now - lastUpdateTimes.getOrDefault(uuid, 0L) >= 1000L;
                if (entry.getValue().compareAndSet(true, false) || contextChanged || dynamicRefresh) {
                    update(player);
                    lastContextKeys.put(uuid, contextKey);
                    lastUpdateTimes.put(uuid, now);
                }
            }
        }
    }

    /**
     * 배치 업데이트: 특정 조건의 플레이어만 효율적으로 업데이트
     */
    public void updateBatch(Set<UUID> uuids) {
        for (UUID uuid : uuids) {
            AtomicBoolean flag = dirtyFlags.get(uuid);
            if (flag != null && flag.compareAndSet(true, false)) {
                Player player = net.minestom.server.MinecraftServer.getConnectionManager()
                        .getOnlinePlayerByUuid(uuid);
                if (player != null && player.isOnline()) {
                    update(player);
                    lastContextKeys.put(uuid, contextKey(player));
                    lastUpdateTimes.put(uuid, System.currentTimeMillis());
                }
            }
        }
    }

    public void update(Player player) {
        Sidebar sidebar = sidebars.get(player.getUuid());
        UUID uuid = player.getUuid();
        SidebarState state = sidebarStates.computeIfAbsent(uuid, u -> new SidebarState());
        if (sidebar == null)
            return;

        String currentContext = contextKey(player);
        String previousContext = lastContextKeys.get(uuid);
        if (previousContext != null && !previousContext.equals(currentContext)) {
            resetLines(sidebar, state);
        }

        PlayerStats stats = playerDataManager.getStats(player.getUuid());
        // stats null 방어. login 직후 preload 전에 update가 호출되면 null.
        // 다음 tick에서 재시도. NPE 방지.
        if (stats == null) {
            return;
        }
        if (!state.titleInitialized) {
            sidebar.setTitle(MessageUtils.getMeteusComponent());
            state.titleInitialized = true;
        }

        boolean isInMatch = duelManager.isInDuel(player) || partyBattleManager.isInBattle(player);
        boolean isInCombat = stats.isInCombat();

        if (isInMatch) {
            updateMatchScoreboard(sidebar, state, player, stats);
        } else if (isKitFfa(player)) {
            updateKitFfaScoreboard(sidebar, state, player, stats);
        } else if (isInCombat) {
            updateGameScoreboard(sidebar, state, player, stats);
        } else {
            updateLobbyScoreboard(sidebar, state, player, stats);
        }
        lastContextKeys.put(uuid, currentContext);
        lastUpdateTimes.put(uuid, System.currentTimeMillis());
    }

    private static volatile int lastBroadcastOnlineCount = -1;
    private static volatile long lastBroadcastTime = 0;
    private static final long BROADCAST_INTERVAL_MS = 1000; // 1 second throttle

    public void broadcastTabUpdate() {
        int onlineCount = net.minestom.server.MinecraftServer.getConnectionManager().getOnlinePlayers().size();
        long now = System.currentTimeMillis();
        
        // Throttle: only update if count changed AND at least 1 second has passed
        if (onlineCount == lastBroadcastOnlineCount && now - lastBroadcastTime < BROADCAST_INTERVAL_MS) {
            return;
        }
        
        lastBroadcastOnlineCount = onlineCount;
        lastBroadcastTime = now;
        Component footer = Component.text("\n§e§l" + onlineCount + "§r §7명 접속 중\n");
        
        for (Player player : net.minestom.server.MinecraftServer.getConnectionManager().getOnlinePlayers()) {
            player.sendPlayerListHeaderAndFooter(TAB_HEADER, footer);
        }
    }

    private void updateLobbyScoreboard(Sidebar sidebar, SidebarState state, Player player, PlayerStats stats) {
        long _kdRatio = Math.round(stats.getKDRatio() * 100);
        String kd = (_kdRatio / 100) + "." + (_kdRatio % 100 < 10 ? "0" : "") + (_kdRatio % 100);
        // 닉네임 사용 중에는 선택 랭크만 표시
        Rank displayRank = NickManager.getEffectiveRank(player.getUuid(), stats.getRank());
        setLine(sidebar, state, "empty1", "space:1", SPACE_1, 11);
        setLine(sidebar, state, "rank", "rank:" + displayRank.name(),
                Component.text("§f랭크: ").append(formatRankForScoreboard(player, displayRank)), 10);
        setLine(sidebar, state, "kd", "kd:" + kd,
                Component.text("§f킬뎃: §e" + kd), 9);
        setLine(sidebar, state, "coins", "coins:" + stats.getCoins(), Component.text("§f코인: §e" + stats.getCoins()), 8);
        setLine(sidebar, state, "empty2", "space:2", SPACE_2, 7);
        setLine(sidebar, state, "footer", "footer", FOOTER, 6);

        removeLine(sidebar, state, "kills");
        removeLine(sidebar, state, "deaths");
        removeLine(sidebar, state, "opponent");
        removeLine(sidebar, state, "distance");
        removeLine(sidebar, state, "map");
        removeLine(sidebar, state, "kit");
        removeLine(sidebar, state, "red_ping");
        removeLine(sidebar, state, "blue_ping");
        removeLine(sidebar, state, "mode");
        removeLine(sidebar, state, "streak");
        removeLine(sidebar, state, "best_streak");
        removeLine(sidebar, state, "empty3");
        removeLine(sidebar, state, "empty4");
    }

    private void updateGameScoreboard(Sidebar sidebar, SidebarState state, Player player, PlayerStats stats) {
        long _kdRatio = Math.round(stats.getKDRatio() * 100);
        String kd = (_kdRatio / 100) + "." + (_kdRatio % 100 < 10 ? "0" : "") + (_kdRatio % 100);
        UUID opponentUuid = CombatListener.getLastAttacker(player.getUuid());
        String opponentName = "없음";
        String distance = "0.0";
        if (opponentUuid != null) {
            Player opponent = net.minestom.server.MinecraftServer.getConnectionManager()
                    .getOnlinePlayerByUuid(opponentUuid);
            if (opponent != null) {
                opponentName = opponent.getUsername();
                long _dist = Math.round(player.getPosition().distance(opponent.getPosition()) * 10);
                distance = (_dist / 10) + "." + (_dist % 10);
            }
        }

        setLine(sidebar, state, "empty1", "space:1", SPACE_1, 13);
        setLine(sidebar, state, "opponent", "opponent:" + opponentName, Component.text("§f상대: §e" + opponentName), 12);
        setLine(sidebar, state, "distance", "distance:" + distance, Component.text("§f거리: §e" + distance + "m"), 11);
        setLine(sidebar, state, "empty2", "space:2", SPACE_2, 10);
        setLine(sidebar, state, "kd", "kd:" + kd,
                Component.text("§f킬뎃: §e" + kd), 9);
        setLine(sidebar, state, "kills", "kills:" + stats.getKills(), Component.text("§f킬: §a" + stats.getKills()), 8);
        setLine(sidebar, state, "deaths", "deaths:" + stats.getDeaths(), Component.text("§f데스: §c" + stats.getDeaths()), 7);
        setLine(sidebar, state, "coins", "coins:" + stats.getCoins(), Component.text("§f코인: §e" + stats.getCoins()), 6);
        setLine(sidebar, state, "empty3", "space:3", SPACE_3, 5);
        setLine(sidebar, state, "footer", "footer", FOOTER, 4);

        removeLine(sidebar, state, "rank");
        removeLine(sidebar, state, "map");
        removeLine(sidebar, state, "kit");
        removeLine(sidebar, state, "red_ping");
        removeLine(sidebar, state, "blue_ping");
        removeLine(sidebar, state, "mode");
        removeLine(sidebar, state, "streak");
        removeLine(sidebar, state, "best_streak");
        removeLine(sidebar, state, "empty4");
    }

    private void updateKitFfaScoreboard(Sidebar sidebar, SidebarState state, Player player, PlayerStats stats) {
        long _kdRatio = Math.round(stats.getKDRatio() * 100);
        String kd = (_kdRatio / 100) + "." + (_kdRatio % 100 < 10 ? "0" : "") + (_kdRatio % 100);
        String kitName = "선택 없음";
        PVPKit kit = getKitFfaKit(player);
        if (kit != null) {
            kitName = kit.getDisplayName();
        }

        // best_streak과 empty4가 score 7에 동시에 배치되어 sidebar 충돌 →
        // 최상단 줄이 사라져 보이는 버그. best_streak을 7, empty4를 6.5 사이로
        // 분리해서 안정적으로 두 줄이 모두 노출되게 한다.
        setLine(sidebar, state, "empty1", "space:1", SPACE_1, 15);
        setLine(sidebar, state, "kit", "kit:" + kitName, Component.text("§f킷: §e" + kitName), 14);
        setLine(sidebar, state, "empty2", "space:2", SPACE_2, 13);
        setLine(sidebar, state, "kills", "kills:" + stats.getKills(), Component.text("§f킬: §a" + stats.getKills()), 12);
        setLine(sidebar, state, "deaths", "deaths:" + stats.getDeaths(), Component.text("§f데스: §c" + stats.getDeaths()), 11);
        setLine(sidebar, state, "kd", "kd:" + kd, Component.text("§f킬뎃: §e" + kd), 10);
        setLine(sidebar, state, "empty3", "space:3", SPACE_3, 9);
        setLine(sidebar, state, "streak", "streak:" + stats.getCurrentKillstreak(),
                Component.text("§f연속킬: §b" + stats.getCurrentKillstreak()), 8);
        setLine(sidebar, state, "best_streak", "best_streak:" + stats.getBestKillstreak(),
                Component.text("§f최고: §d" + stats.getBestKillstreak()), 7);
        setLine(sidebar, state, "empty4", "space:4", SPACE_4, 6);
        setLine(sidebar, state, "coins", "coins:" + stats.getCoins(), Component.text("§f코인: §e" + stats.getCoins()), 5);

        setLine(sidebar, state, "distance", "space:5", SPACE_5, 4);
        setLine(sidebar, state, "footer", "footer", FOOTER, 3);

        removeLine(sidebar, state, "mode");
        removeLine(sidebar, state, "rank");
        removeLine(sidebar, state, "opponent");
        removeLine(sidebar, state, "map");
        removeLine(sidebar, state, "red_ping");
        removeLine(sidebar, state, "blue_ping");
    }

    private void updateMatchScoreboard(Sidebar sidebar, SidebarState state, Player player, PlayerStats stats) {
        if (duelManager.isInDuel(player)) {
            DuelArena arena = duelManager.getPlayerArena(player);
            if (arena != null) {
                updateDuelScoreboard(sidebar, state, player, arena);
                return;
            }
        }

        if (partyBattleManager.isInBattle(player)) {
            PartyBattleManager.PartyBattle battle = partyBattleManager.getPlayerBattle(player);
            if (battle != null) {
                updateTeamBattleScoreboard(sidebar, state, battle);
                return;
            }
        }
        String kitName = "없음";
        String redPing = "0";
        String bluePing = "0";

        if (duelManager.isInDuel(player)) {
            DuelArena arena = duelManager.getPlayerArena(player);
            if (arena != null) {
                kitName = arena.getKit() != null ? arena.getKit().getDisplayName() : "없음";
                redPing = arena.getPlayer1() != null ? String.valueOf(arena.getPlayer1().getLatency()) : "0";
                bluePing = arena.getPlayer2() != null ? String.valueOf(arena.getPlayer2().getLatency()) : "0";
            }
        } else if (partyBattleManager.isInBattle(player)) {
            PartyBattleManager.PartyBattle battle = partyBattleManager.getPlayerBattle(player);
            if (battle != null) {
                kitName = battle.getKit() != null ? battle.getKit().getDisplayName() : "없음";
                redPing = String
                        .valueOf((int) battle.getTeams().get(0).stream().mapToInt(Player::getLatency).average().orElse(0));
                if (battle.getTeams().size() > 1) {
                    bluePing = String
                            .valueOf((int) battle.getTeams().get(1).stream().mapToInt(Player::getLatency).average().orElse(0));
                } else {
                    bluePing = "0";
                }
            }
        }

        setLine(sidebar, state, "empty1", "space:1", SPACE_1, 8);
        setLine(sidebar, state, "kit", "kit:" + kitName, Component.text("§f킷: §e" + kitName), 7);
        setLine(sidebar, state, "empty2", "space:2", SPACE_2, 6);
        setLine(sidebar, state, "red_ping", "red:" + redPing, Component.text("§c레드 팀 핑: §f" + redPing), 5);
        setLine(sidebar, state, "blue_ping", "blue:" + bluePing, Component.text("§9블루 팀 핑: §f" + bluePing), 4);
        setLine(sidebar, state, "empty3", "space:3", SPACE_3, 3);
        setLine(sidebar, state, "footer", "footer", FOOTER, 2);

        removeLine(sidebar, state, "rank");
        removeLine(sidebar, state, "coins");
        removeLine(sidebar, state, "opponent");
        removeLine(sidebar, state, "distance");
        removeLine(sidebar, state, "map");
        removeLine(sidebar, state, "mode");
        removeLine(sidebar, state, "kd");
        removeLine(sidebar, state, "kills");
        removeLine(sidebar, state, "deaths");
        removeLine(sidebar, state, "streak");
        removeLine(sidebar, state, "best_streak");
        removeLine(sidebar, state, "empty4");
    }

    private void updateDuelScoreboard(Sidebar sidebar, SidebarState state, Player player, DuelArena arena) {
        String kitName = kitName(arena.getKit());
        
        Player p1 = arena.getPlayer1();
        Player p2 = arena.getPlayer2();
        
        String p1Name = p1 != null ? p1.getUsername() : "없음";
        int p1Ping = p1 != null ? p1.getLatency() : 0;
        
        String p2Name = p2 != null ? p2.getUsername() : "없음";
        int p2Ping = p2 != null ? p2.getLatency() : 0;

        clearMatchOnlyLines(sidebar, state);
        removeLine(sidebar, state, "team1_header");
        removeLine(sidebar, state, "team2_header");
        clearTeamLines(sidebar, state);

        setLine(sidebar, state, "empty1", "space:1", SPACE_1, 12);
        setLine(sidebar, state, "kit", "kit:" + kitName, Component.text("§f킷: §e" + kitName), 11);
        setLine(sidebar, state, "empty2", "space:2", SPACE_2, 10);
        
        setLine(sidebar, state, "team1_header", "team1_header", TEAM_RED, 9);
        setLine(sidebar, state, "opponent", "p1:" + p1Name, Component.text("§f" + p1Name + " §7(" + p1Ping + "ms)"), 8);
        
        setLine(sidebar, state, "empty3", "space:3", SPACE_3, 7);
        
        setLine(sidebar, state, "team2_header", "team2_header", TEAM_BLUE, 6);
        setLine(sidebar, state, "streak", "p2:" + p2Name, Component.text("§f" + p2Name + " §7(" + p2Ping + "ms)"), 5);

        int footerScore = 2;
        if (arena.getWinningScore() >= 1) {
            setLine(sidebar, state, "empty4", "space:4", SPACE_4, 4);
            setLine(sidebar, state, "score", "score:" + arena.getPlayer1Score() + ":" + arena.getPlayer2Score(),
                    Component.text("§f스코어: §c" + arena.getPlayer1Score() + " §7- §9" + arena.getPlayer2Score()), 3);
            setLine(sidebar, state, "win_score", "win:" + arena.getWinningScore(),
                    Component.text("§f승리 점수: §e" + arena.getWinningScore()), 2);
            footerScore = -1;
        } else {
            removeLine(sidebar, state, "empty4");
            removeLine(sidebar, state, "score");
            removeLine(sidebar, state, "win_score");
        }

        setLine(sidebar, state, "map", "space:footer", SPACE_5, footerScore + 1);
        setLine(sidebar, state, "footer", "footer", FOOTER, footerScore);
    }

    private void updateTeamBattleScoreboard(Sidebar sidebar, SidebarState state, PartyBattleManager.PartyBattle battle) {
        clearMatchOnlyLines(sidebar, state);
        removeLine(sidebar, state, "opponent");
        removeLine(sidebar, state, "red_ping");
        removeLine(sidebar, state, "blue_ping");
        
        String kitName = kitName(battle.getKit());

        setLine(sidebar, state, "empty1", "space:1", SPACE_1, 15);
        setLine(sidebar, state, "kit", "kit:" + kitName, Component.text("§f킷: §e" + kitName), 14);
        setLine(sidebar, state, "empty2", "space:2", SPACE_2, 13);
        
        List<List<Player>> teams = battle.getTeams();
        if (teams.size() >= 1) {
            setLine(sidebar, state, "team1_header", "team1", TEAM_RED, 12);
            setTeamLines(sidebar, state, "team1_player_", teams.get(0), 11);
        }
        if (teams.size() >= 2) {
            setLine(sidebar, state, "team2_header", "team2", TEAM_BLUE, 7);
            setTeamLines(sidebar, state, "team2_player_", teams.get(1), 6);
        }

        int footerScore = 3;
        if (battle.getWinningScore() >= 1) {
            if (teams.size() >= 2) {
                setLine(sidebar, state, "score", "score:" + battle.getScore(0) + ":" + battle.getScore(1),
                        Component.text("§f스코어: §c" + battle.getScore(0) + " §7- §9" + battle.getScore(1)), 3);
            }
            setLine(sidebar, state, "win_score", "win:" + battle.getWinningScore(),
                    Component.text("§f승리 점수: §e" + battle.getWinningScore()), 2);
            footerScore = 0;
        } else {
            removeLine(sidebar, state, "score");
            removeLine(sidebar, state, "win_score");
        }

        setLine(sidebar, state, "map", "space:footer", SPACE_5, footerScore + 1);
        setLine(sidebar, state, "footer", "footer", FOOTER, footerScore);
    }

    private void setTeamLines(Sidebar sidebar, SidebarState state, String idPrefix, List<Player> players, int topScore) {
        for (int i = 0; i < MAX_TEAM_PLAYERS_ON_SCOREBOARD; i++) {
            String id = idPrefix + i;
            if (i >= players.size()) {
                removeLine(sidebar, state, id);
                continue;
            }
            if (i == MAX_TEAM_PLAYERS_ON_SCOREBOARD - 1 && players.size() > MAX_TEAM_PLAYERS_ON_SCOREBOARD) {
                int remaining = players.size() - (MAX_TEAM_PLAYERS_ON_SCOREBOARD - 1);
                setLine(sidebar, state, id, "more:" + remaining,
                        Component.text("§7외 " + remaining + "명"), topScore - i);
                continue;
            }
            Player teammate = players.get(i);
            setLine(sidebar, state, id, teammate.getUuid() + ":" + teammate.getLatency(),
                    Component.text("§f" + teammate.getUsername() + " §7(" + teammate.getLatency() + "ms)"),
                    topScore - i);
        }
    }

    private void clearTeamLines(Sidebar sidebar, SidebarState state) {
        for (int i = 0; i < MAX_TEAM_PLAYERS_ON_SCOREBOARD; i++) {
            removeLine(sidebar, state, "team1_player_" + i);
            removeLine(sidebar, state, "team2_player_" + i);
        }
    }

    private String kitName(PVPKit kit) {
        return kit != null ? kit.getDisplayName() : "없음";
    }

    private void clearMatchOnlyLines(Sidebar sidebar, SidebarState state) {
        removeLine(sidebar, state, "rank");
        removeLine(sidebar, state, "coins");
        removeLine(sidebar, state, "distance");
        removeLine(sidebar, state, "map");
        removeLine(sidebar, state, "mode");
        removeLine(sidebar, state, "kd");
        removeLine(sidebar, state, "kills");
        removeLine(sidebar, state, "deaths");
        removeLine(sidebar, state, "streak");
        removeLine(sidebar, state, "best_streak");
        removeLine(sidebar, state, "empty4");
    }

    private boolean isKitFfa(Player player) {
        if (gameManager == null) return false;
        AbstractGameMode mode = gameManager.getPlayerGame(player);
        return mode instanceof FFAMode;
    }

    private PVPKit getKitFfaKit(Player player) {
        if (gameManager == null) return null;
        AbstractGameMode mode = gameManager.getPlayerGame(player);
        return mode instanceof FFAMode ffa ? ffa.getKit(player) : null;
    }

    private String contextKey(Player player) {
        if (duelManager.isInDuel(player)) {
            DuelArena arena = duelManager.getPlayerArena(player);
            return arena != null ? "duel:" + arena.getArenaId() + ":" + arena.getState() : "duel";
        }
        if (partyBattleManager.isInBattle(player)) {
            PartyBattleManager.PartyBattle battle = partyBattleManager.getPlayerBattle(player);
            return battle != null ? "battle:" + battle.getBattleId() : "battle";
        }
        PVPKit kit = getKitFfaKit(player);
        if (kit != null || isKitFfa(player)) {
            return "kitffa:" + (kit != null ? kit.name() : "none");
        }
        PlayerStats stats = playerDataManager.getStats(player.getUuid());
        return stats != null && stats.isInCombat() ? "combat" : "lobby";
    }

    private String formatDuelMapName(DuelArena arena) {
        PVPKit kit = arena.getKit();
        if (kit == null) return "듀얼 경기장";
        return arena.isSharedInstance() ? kit.getDisplayName() + " 경기장" : kit.getDisplayName() + " 평지";
    }

    private String formatBattleMapName(String battleId) {
        if (battleId == null || battleId.isBlank()) return "파티 경기장";
        String cleaned = battleId.replaceFirst("_[0-9a-fA-F-]{36}$", "").replace('_', ' ').trim();
        return cleaned.isBlank() ? "파티 경기장" : cleaned;
    }

    private void setLine(Sidebar sidebar, SidebarState state, String id, String renderKey, Component content, int score) {
        LineState previous = state.lines.get(id);
        // dedup에서 score 변경을 무시하면 컨텍스트(lobby↔game↔kit ffa) 변경 시
        // 동일 값을 가진 라인이 이전 위치에 그대로 남는다. KD가 안 변하는 시점에 컨텍스트가
        // 바뀌면 줄이 잘못된 위치에 박혀 "킬뎃이 갑자기 내려가 보인다" 증상이 발생한다.
        // score가 다르면 renderKey가 같아도 강제로 갱신해야 한다.
        if (previous != null && previous.score == score && previous.renderKey.equals(renderKey)) {
            return;
        }

        if (sidebar.getLine(id) == null) {
            sidebar.createLine(new Sidebar.ScoreboardLine(id, content, score));
        } else {
            sidebar.updateLineContent(id, content);
            if (previous == null || previous.score != score) {
                sidebar.updateLineScore(id, score);
            }
        }
        state.lines.put(id, new LineState(renderKey, score));
    }

    private void removeLine(Sidebar sidebar, SidebarState state, String id) {
        state.lines.remove(id);
        if (sidebar.getLine(id) != null) {
            sidebar.removeLine(id);
        }
    }

    private void resetLines(Sidebar sidebar, SidebarState state) {
        for (String id : LINE_IDS) {
            removeLine(sidebar, state, id);
        }
        state.lines.clear();
    }

    private Component formatRankForScoreboard(Player player, Rank rank) {
        if (rank == Rank.DEFAULT) {
            return Component.text("DEFAULT", NamedTextColor.GRAY);
        }
        // MASTER+ 전용 랭크 색상 설정 시 그 색상으로 표시
        return org.qoneq.minestom.manager.RankManager.getRankPrefix(player.getUuid(), rank);
    }

    private static class SidebarState {
        // HashMap → ConcurrentHashMap. updateAllDirty는 단일 scheduler 스레드
        // 에서 호출되지만, markDirty() / forceUpdate() / initPlayer()는
        // 메인 tick + login 스레드에서 동시 호출 가능. lines에 대한 동시 put/get
        // 시 NPE 방지를 위해 ConcurrentHashMap 사용.
        final Map<String, LineState> lines = new java.util.concurrent.ConcurrentHashMap<>();
        boolean titleInitialized;
    }

    private static final class LineState {
        private final String renderKey;
        private final int score;

        private LineState(String renderKey, int score) {
            this.renderKey = renderKey;
            this.score = score;
        }
    }
}
