package com.meteus.battle;

import com.meteus.arena.ArenaService;
import com.meteus.arena.Cell;
import com.meteus.data.CustomKitData;
import com.meteus.data.PlayerDataService;
import com.meteus.data.PlayerStats;
import com.meteus.game.FFAManager;
import com.meteus.kit.Kit;
import com.meteus.kit.KitRegistry;
import com.meteus.lobby.LobbyService;
import com.meteus.social.Party;
import com.meteus.social.PartyService;
import com.meteus.social.SocialConfig;
import com.meteus.social.SocialText;
import com.meteus.util.Players;
import com.meteus.util.Text;
import net.kyori.adventure.text.Component;
import net.kyori.adventure.title.Title;
import org.bukkit.Bukkit;
import org.bukkit.GameMode;
import org.bukkit.Location;
import org.bukkit.Sound;
import org.bukkit.entity.Player;
import org.bukkit.event.EventHandler;
import org.bukkit.event.EventPriority;
import org.bukkit.event.Listener;
import org.bukkit.event.entity.EntityDamageEvent;
import org.bukkit.event.entity.PlayerDeathEvent;
import org.bukkit.event.player.PlayerQuitEvent;
import org.bukkit.event.player.PlayerRespawnEvent;
import org.bukkit.plugin.Plugin;
import org.bukkit.scheduler.BukkitTask;

import java.time.Duration;
import java.util.ArrayList;
import java.util.Collections;
import java.util.HashSet;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.UUID;

/**
 * 파티 배틀 오케스트레이터 (내전 / 파티 대항전 / 리그전).
 *
 * <p>설계 요점</p>
 * <ul>
 *   <li><b>전장은 기존 격리 셀 재사용</b>: {@link ArenaService} 의 셀 풀에서 {@code PARTY_BATTLE}
 *       전용 셀을 하나 빌려 쓴다. 지형 자동 빌드·블록 롤백·청크 관리가 그대로 따라온다.</li>
 *   <li><b>단판과 리그는 같은 상태 머신</b>: 단판도 "일정 1경기"로 표현해 코드 경로를 하나로 유지한다.</li>
 *   <li><b>세션은 서비스 티커가 진행</b>: 5틱(0.25초)마다 상태를 점검한다. 카운트다운·결과 대기처럼
 *       시간 기반 전이만 있어 틱 정확도가 필요 없다.</li>
 *   <li><b>대기 팀은 로비에서 관람</b>: 리그에서 자기 차례가 아닌 팀은 로비에 남아 안내 방송을 받고,
 *       자기 경기 차례에만 아레나로 소환된다.</li>
 * </ul>
 */
public final class PartyBattleService implements Listener {

    public enum StartResult {
        OK, DISABLED, NOT_IN_PARTY, NOT_LEADER, NOT_ENOUGH_MEMBERS, ALREADY_IN_BATTLE,
        BUSY, KIT_NOT_FOUND, NO_TARGET, TARGET_NOT_LEADER, TOO_MANY_TEAMS, SELF, NO_CHALLENGE, BLOCKED
    }

    private record Challenge(UUID challengerLeader, UUID challengerPartyId, String challengerName,
                             UUID targetLeader, UUID targetPartyId, String kitId, long expiresAt) {}

    private static final int MAX_TEAMS = 8;

    private final Plugin plugin;
    private final SocialConfig config;
    private final PartyService parties;
    private final KitRegistry kits;
    private final ArenaService arena;
    private final FFAManager ffa;
    private final LobbyService lobby;
    private final PlayerDataService data;

    private Kit cellKit;
    private final List<BattleSession> sessions = new ArrayList<>();
    private final Map<UUID, BattleSession> byPlayer = new LinkedHashMap<>();
    private final Map<UUID, Challenge> challenges = new LinkedHashMap<>();
    private BukkitTask ticker;

    public PartyBattleService(Plugin plugin, SocialConfig config, PartyService parties, KitRegistry kits,
                              ArenaService arena, FFAManager ffa, LobbyService lobby, PlayerDataService data) {
        this.plugin = plugin;
        this.config = config;
        this.parties = parties;
        this.kits = kits;
        this.arena = arena;
        this.ffa = ffa;
        this.lobby = lobby;
        this.data = data;
    }

    public void init() {
        if (!config.battleEnabled()) return;
        this.cellKit = buildCellKit();
        try {
            if (arena != null && arena.world() != null) {
                // 부트 시 셀 1개를 미리 빌드해 첫 배틀이 대기 없이 시작되게 한다.
                arena.prebuildForKit(cellKit, 1);
            }
        } catch (Throwable t) {
            plugin.getLogger().warning("[PartyBattle] 배틀 셀 프리빌드 실패: " + t.getMessage());
        }
        ticker = Bukkit.getScheduler().runTaskTimer(plugin, this::tick, 20L, 5L);
    }

    public void shutdown() {
        if (ticker != null) {
            ticker.cancel();
            ticker = null;
        }
        for (BattleSession s : new ArrayList<>(sessions)) {
            cleanup(s);
        }
        sessions.clear();
        byPlayer.clear();
        challenges.clear();
    }

    private Kit buildCellKit() {
        Kit kit = new Kit("PARTY_BATTLE");
        kit.setDisplayName("파티 배틀");
        kit.setRequiresIsolation(true);
        kit.setIsolationRadius(config.battleArenaRadius());
        kit.setBarrierEnabled(true);
        kit.setArenaShape("CIRCLE");
        int floor = arena != null ? arena.floorY() : 1;
        kit.setFloorY(floor);
        kit.setFloorThickness(3);
        // 배틀 킷 자체도 지형 파괴를 허용해야 바닐라(크리스탈)/물/블록 설치 킷이 정상 동작한다.
        // (허용 여부의 최종 판정은 실제 선택된 킷의 isMapDamaging() 으로 한다.)
        kit.setMapDamaging(true);
        return kit;
    }

    // ------------------------------------------------------------------
    // 조회
    // ------------------------------------------------------------------

    public boolean isInBattle(Player player) {
        return player != null && byPlayer.containsKey(player.getUniqueId());
    }

    public boolean isInBattle(UUID uuid) {
        return uuid != null && byPlayer.containsKey(uuid);
    }

    /** 실제 전투 중(피해/블록 보호 판정용). 카운트다운·결과 대기는 제외. */
    public boolean isFighting(Player player) {
        BattleSession s = player == null ? null : byPlayer.get(player.getUniqueId());
        return s != null && s.phase() == BattleSession.Phase.FIGHTING && !s.isEliminated(player.getUniqueId());
    }

    public BattleSession sessionOf(Player player) {
        return player == null ? null : byPlayer.get(player.getUniqueId());
    }

    public Kit kitOf(Player player) {
        BattleSession s = sessionOf(player);
        return s == null ? null : s.kit();
    }

    public Cell cellOf(Player player) {
        BattleSession s = sessionOf(player);
        return s == null ? null : s.cell();
    }

    public boolean areOpposingTeams(Player a, Player b) {
        if (a == null || b == null) return false;
        BattleSession s = byPlayer.get(a.getUniqueId());
        if (s == null) return false;
        Integer ta = s.teamIndexOf(a.getUniqueId());
        Integer tb = s.teamIndexOf(b.getUniqueId());
        return ta != null && tb != null && !ta.equals(tb);
    }

    public boolean areSameTeam(Player a, Player b) {
        if (a == null || b == null) return false;
        BattleSession s = byPlayer.get(a.getUniqueId());
        if (s == null) return false;
        Integer ta = s.teamIndexOf(a.getUniqueId());
        Integer tb = s.teamIndexOf(b.getUniqueId());
        return ta != null && ta.equals(tb);
    }

    public int activeSessions() {
        return sessions.size();
    }

    /** 이 셀이 배틀 전장으로 쓰이고 있는가. */
    public boolean isBattleCell(Cell cell) {
        if (cell == null) return false;
        for (BattleSession s : sessions) {
            if (cell.equals(s.cell())) return true;
        }
        return false;
    }

    /** 이 배틀 전장에서 지형 파괴(블록 설치/파괴)를 허용하는가 — 선택한 킷이 기준. */
    public boolean isMapDamagingCell(Cell cell) {
        if (cell == null) return false;
        for (BattleSession s : sessions) {
            if (cell.equals(s.cell())) return s.kit() != null && s.kit().isMapDamaging();
        }
        return false;
    }

    /** GUI/명령어 상태 표시용 한 줄. 배틀 중이 아니면 null. */
    public String statusLine(Player player) {
        BattleSession s = sessionOf(player);
        if (s == null) return null;
        BattleTeam team = s.teamOf(player.getUniqueId());
        String teamName = team != null ? team.display() : "<gray>-</gray>";
        String phase = switch (s.phase()) {
            case PREPARING -> "아레나 준비 중";
            case COUNTDOWN -> "카운트다운";
            case FIGHTING -> "전투 중";
            case RESULT -> "결과 발표";
            case FINISHED -> "종료";
        };
        String progress = s.isLeague()
                ? " <dark_gray>(" + Math.min(s.matchIndex() + 1, s.totalMatches()) + "/" + s.totalMatches() + "경기)</dark_gray>"
                : "";
        return teamName + " <gray>·</gray> <white>" + phase + "</white>" + progress;
    }

    // ------------------------------------------------------------------
    // 시작
    // ------------------------------------------------------------------

    public StartResult startRandom(Player leader, Kit kit) {
        StartResult pre = validateLeader(leader, kit);
        if (pre != StartResult.OK) return pre;
        Party party = parties.partyOf(leader);

        List<Player> roster = eligibleMembers(party);
        if (roster.size() < 2) return StartResult.NOT_ENOUGH_MEMBERS;
        Collections.shuffle(roster);

        // 절반씩 나누되 인원이 홀수면 1팀이 한 명 더 가져간다.
        int half = (roster.size() + 1) / 2;
        BattleTeam t0 = new BattleTeam(0);
        BattleTeam t1 = new BattleTeam(1);
        for (int i = 0; i < roster.size(); i++) {
            Player p = roster.get(i);
            (i < half ? t0 : t1).add(p.getUniqueId(), p.getName());
        }
        List<BattleTeam> teams = List.of(t0, t1);
        return start(BattleMode.RANDOM, kit, teams, LeagueSchedule.roundRobin(2), leader);
    }

    public StartResult startLeague(Player leader, int teamSize, Kit kit) {
        StartResult pre = validateLeader(leader, kit);
        if (pre != StartResult.OK) return pre;
        Party party = parties.partyOf(leader);

        List<Player> roster = eligibleMembers(party);
        if (roster.size() < 2) return StartResult.NOT_ENOUGH_MEMBERS;

        int size = Math.max(1, Math.min(config.battleMaxTeamSize(), teamSize));
        Collections.shuffle(roster);
        int teamCount = LeagueSchedule.teamCount(roster.size(), size);
        if (teamCount < 2) return StartResult.NOT_ENOUGH_MEMBERS;
        if (teamCount > MAX_TEAMS) return StartResult.TOO_MANY_TEAMS;

        List<BattleTeam> teams = new ArrayList<>(teamCount);
        for (int i = 0; i < teamCount; i++) teams.add(new BattleTeam(i));
        for (int i = 0; i < roster.size(); i++) {
            Player p = roster.get(i);
            // 자투리 인원은 마지막 팀에 합류한다.
            int idx = Math.min(teamCount - 1, i / size);
            teams.get(idx).add(p.getUniqueId(), p.getName());
        }
        List<int[]> schedule = LeagueSchedule.roundRobin(teamCount);
        return start(BattleMode.LEAGUE, kit, teams, schedule, leader);
    }

    public StartResult challenge(Player leader, String targetLeaderName, Kit kit) {
        StartResult pre = validateLeader(leader, kit);
        if (pre != StartResult.OK) return pre;
        Player target = com.meteus.social.PartyService.onlineIgnoreCase(targetLeaderName);
        if (target == null) return StartResult.NO_TARGET;
        if (target.equals(leader)) return StartResult.SELF;
        if (parties.blockedBetween(leader.getUniqueId(), target.getUniqueId())) return StartResult.BLOCKED;
        Party targetParty = parties.partyOf(target);
        if (targetParty == null) return StartResult.NO_TARGET;
        if (!targetParty.isLeader(target.getUniqueId())) return StartResult.TARGET_NOT_LEADER;
        if (isInBattle(target)) return StartResult.ALREADY_IN_BATTLE;
        if (ffa != null && ffa.isInFight(target)) return StartResult.BUSY;

        long expiresAt = System.currentTimeMillis() + config.battleChallengeExpireSeconds() * 1000L;
        Party myParty = parties.partyOf(leader);
        challenges.put(target.getUniqueId(), new Challenge(
                leader.getUniqueId(), myParty.id(), leader.getName(),
                target.getUniqueId(), targetParty.id(), kit.id(), expiresAt));

        target.sendMessage(SocialText.battleChallenge(leader.getName(), kit.displayName(), myParty.onlineCount()));
        target.playSound(target, Sound.BLOCK_ANVIL_LAND, 0.7f, 1.2f);
        return StartResult.OK;
    }

    public StartResult acceptChallenge(Player targetLeader) {
        if (targetLeader == null) return StartResult.NO_CHALLENGE;
        Challenge ch = challenges.get(targetLeader.getUniqueId());
        if (ch == null || ch.expiresAt() < System.currentTimeMillis()) {
            if (ch != null) challenges.remove(targetLeader.getUniqueId(), ch);
            return StartResult.NO_CHALLENGE;
        }
        if (!config.battleEnabled()) return StartResult.DISABLED;
        if (isInBattle(targetLeader)) return StartResult.ALREADY_IN_BATTLE;
        if (ffa != null && ffa.isInFight(targetLeader)) return StartResult.BUSY;

        Player challenger = Bukkit.getPlayer(ch.challengerLeader());
        if (challenger == null || !challenger.isOnline()) return StartResult.NO_TARGET;
        Party challengerParty = parties.partyOf(challenger);
        Party targetParty = parties.partyOf(targetLeader);
        if (challengerParty == null || targetParty == null) return StartResult.NO_TARGET;
        Kit kit = findKit(ch.kitId());
        if (kit == null) return StartResult.KIT_NOT_FOUND;

        List<Player> rosterA = eligibleMembers(challengerParty);
        List<Player> rosterB = eligibleMembers(targetParty);
        if (rosterA.isEmpty() || rosterB.isEmpty()) return StartResult.NOT_ENOUGH_MEMBERS;

        if (!challenges.remove(targetLeader.getUniqueId(), ch)) return StartResult.NO_CHALLENGE;

        BattleTeam t0 = new BattleTeam(0);
        BattleTeam t1 = new BattleTeam(1);
        for (Player p : rosterA) t0.add(p.getUniqueId(), p.getName());
        for (Player p : rosterB) t1.add(p.getUniqueId(), p.getName());

        List<BattleTeam> teams = List.of(t0, t1);
        StartResult started = start(BattleMode.VERSUS, kit, teams, LeagueSchedule.roundRobin(2), challenger, targetLeader);
        if (started != StartResult.OK) challenges.putIfAbsent(targetLeader.getUniqueId(), ch);
        return started;
    }

    public boolean denyChallenge(Player targetLeader) {
        return challenges.remove(targetLeader.getUniqueId()) != null;
    }

    private StartResult start(BattleMode mode, Kit kit, List<BattleTeam> teams, List<int[]> schedule, Player... starters) {
        BattleSession session = new BattleSession(mode, kit, teams, schedule);
        sessions.add(session);
        for (UUID id : session.allMembers()) {
            byPlayer.put(id, session);
        }

        StringBuilder names = new StringBuilder();
        for (BattleTeam t : teams) {
            if (!names.isEmpty()) names.append(" <dark_gray>vs</dark_gray> ");
            names.append(t.display()).append(" <gray>(").append(t.size()).append(")</gray>");
        }
        for (Player p : starters) {
            if (p != null && p.isOnline()) {
                p.playSound(p, Sound.ENTITY_ENDER_DRAGON_AMBIENT, 0.6f, 1.4f);
            }
        }
        broadcastAll(session, SocialText.battle("<gold><bold>" + mode.label() + " 시작</bold></gold> "
                + "<dark_gray>|</dark_gray> <yellow>" + Text.escape(kit.displayName()) + "</yellow> "
                + "<gray>킷</gray> <dark_gray>|</dark_gray> " + names));
        if (mode == BattleMode.LEAGUE) {
            broadcastAll(session, SocialText.battle("<gray>총 </gray><white>" + schedule.size()
                    + "</white><gray>경기 풀리그가 시작됩니다. 자기 경기 차례에 아레나로 소환됩니다.</gray>"));
        }
        return StartResult.OK;
    }

    // ------------------------------------------------------------------
    // 틱 상태 머신
    // ------------------------------------------------------------------

    private void tick() {
        if (sessions.isEmpty() && challenges.isEmpty()) return;
        long now = System.currentTimeMillis();
        expireChallenges(now);
        for (BattleSession s : new ArrayList<>(sessions)) {
            try {
                switch (s.phase()) {
                    case PREPARING -> tickPreparing(s, now);
                    case COUNTDOWN -> tickCountdown(s, now);
                    case FIGHTING -> tickFighting(s, now);
                    case RESULT -> tickResult(s, now);
                    case FINISHED -> tickFinished(s, now);
                }
            } catch (Throwable t) {
                plugin.getLogger().log(java.util.logging.Level.WARNING, "[PartyBattle] 세션 진행 실패 — 정리합니다.", t);
                broadcastAll(s, SocialText.battle("<red>배틀 진행 중 오류가 발생해 중단되었습니다.</red>"));
                cleanup(s);
            }
        }
    }

    private void tickPreparing(BattleSession s, long now) {
        if (s.cell() == null) {
            Cell cell = arena != null ? arena.acquireCell(cellKit) : null;
            if (cell == null) {
                s.bumpPrepareTicks();
                if (s.prepareTicks() == 1) {
                    broadcastAll(s, SocialText.battle("<yellow>격리 아레나를 준비하는 중입니다...</yellow>"));
                }
                // 최대 20초 대기 후 취소.
                if (s.prepareTicks() > 80) {
                    broadcastAll(s, SocialText.battle("<red>아레나를 확보하지 못해 배틀을 취소했습니다.</red>"));
                    cleanup(s);
                }
                return;
            }
            s.setCell(cell);
        }
        beginMatch(s, 0, now);
    }

    private void beginMatch(BattleSession s, int matchIndex, long now) {
        s.setMatchIndex(matchIndex);
        int[] pair = s.schedule().get(matchIndex);
        s.setCurrentMatch(pair);
        s.eliminated().clear();
        s.spectators().clear();
        s.setLastCountdownSecond(Integer.MIN_VALUE);

        BattleTeam ta = s.teams().get(pair[0]);
        BattleTeam tb = s.teams().get(pair[1]);
        List<Player> rosterA = onlineMembersOf(s, ta);
        List<Player> rosterB = onlineMembersOf(s, tb);

        // 부전승: 한쪽에 출전 인원이 없으면 그대로 승패만 기록하고 다음 경기로.
        if (rosterA.isEmpty() || rosterB.isEmpty()) {
            if (rosterA.isEmpty() && rosterB.isEmpty()) {
                broadcastAll(s, SocialText.battle(ta.display() + " <gray>vs</gray> " + tb.display()
                        + " <red>양 팀 모두 출전 인원이 없어 무승부 처리합니다.</red>"));
                resolveMatch(s, -1, now, "무출전");
            } else {
                BattleTeam empty = rosterA.isEmpty() ? ta : tb;
                BattleTeam winner = rosterA.isEmpty() ? tb : ta;
                broadcastAll(s, SocialText.battle(empty.display() + "<gray> 출전 인원 없음 — </gray>"
                        + winner.display() + " <green>부전승</green>"));
                resolveMatch(s, winner.index(), now, "부전승");
            }
            return;
        }

        teleportTeamIn(s, ta, rosterA, 0);
        teleportTeamIn(s, tb, rosterB, 1);

        broadcastAll(s, SocialText.battle("<white>" + (matchIndex + 1) + "경기</white> <dark_gray>·</dark_gray> "
                + ta.display() + " <dark_gray>vs</dark_gray> " + tb.display()
                + " <gray>— </gray><yellow>" + Text.escape(s.kit().displayName()) + "</yellow> <gray>킷</gray>"));

        s.setPhase(BattleSession.Phase.COUNTDOWN);
        s.setDeadline(now + config.battleCountdownSeconds() * 1000L);
        if (config.battleCountdownSeconds() <= 0) {
            beginFighting(s);
        }
    }

    private void teleportTeamIn(BattleSession s, BattleTeam team, List<Player> roster, int side) {
        Cell cell = s.cell();
        if (cell == null) return;
        int size = roster.size();
        for (int i = 0; i < size; i++) {
            Player p = roster.get(i);
            if (!p.isOnline()) continue;
            if (ffa != null && ffa.isSpectating(p)) ffa.exitSpectateOnLeave(p);
            // 배틀 준비 중에 열린 1v1 세션을 남긴 채 인벤토리를 비우면 한 명이 두 경기에 속한다.
            if (ffa != null && ffa.isInFight(p)) ffa.handleFightEscape(p);
            if (!p.isOnline() || (ffa != null && ffa.isInFight(p))) continue;

            Location spawn = spawnPoint(cell, side, i, size);
            try {
                // 셀은 READY(빌드 완료)지만 청크는 동면 상태일 수 있으므로 스폰 청크를 먼저 확보한다.
                spawn.getWorld().getChunkAt(spawn.getBlockX() >> 4, spawn.getBlockZ() >> 4);
            } catch (Throwable ignored) {}

            Players.reset(p);
            p.setGameMode(GameMode.SURVIVAL);
            p.setFallDistance(0f);
            p.setFireTicks(0);
            p.setVelocity(new org.bukkit.util.Vector(0, 0, 0));
            p.teleport(spawn);
            // 이전 1v1 관전/격리로 숨겨진 상태가 남아 있으면 같은 팀끼리 안 보인다.
            if (ffa != null) ffa.restoreVisibility(p);
            p.setHealth(Players.maxHealth(p));
            applyKit(p, s.kit());
            p.setInvulnerable(true);
            p.sendActionBar(Text.mini("<gray>팀: </gray>" + team.display()
                    + " <dark_gray>|</dark_gray> " + s.mode().label()));
        }
    }

    private void applyKit(Player p, Kit kit) {
        if (kit == null) return;
        CustomKitData custom = null;
        try {
            if (data != null) {
                PlayerStats stats = data.get(p.getUniqueId());
                if (stats != null) custom = stats.getActiveCustomKit(kit.id());
            }
        } catch (Throwable ignored) {}
        if (custom != null) {
            custom.applyTo(p, kit);
        } else {
            kit.apply(p);
        }
    }

    private void tickCountdown(BattleSession s, long now) {
        long remain = s.deadline() - now;
        int second = (int) Math.ceil(Math.max(0, remain) / 1000.0);
        if (second > 0 && second != s.lastCountdownSecond()) {
            s.setLastCountdownSecond(second);
            for (Player p : currentPlayers(s)) {
                p.showTitle(Title.title(
                        Text.mini("<yellow><bold>" + second + "</bold></yellow>"),
                        Text.mini("<gray>곧 시작합니다</gray>"),
                        Title.Times.times(Duration.ZERO, Duration.ofMillis(700), Duration.ofMillis(200))));
                p.playSound(p, Sound.BLOCK_NOTE_BLOCK_HAT, 1f, second >= 3 ? 1.2f : 1.6f);
            }
        }
        if (remain <= 0) beginFighting(s);
    }

    private void beginFighting(BattleSession s) {
        s.setPhase(BattleSession.Phase.FIGHTING);
        s.markMatchStart();
        for (Player p : currentPlayers(s)) {
            p.setInvulnerable(false);
            p.showTitle(Title.title(
                    Text.mini("<green><bold>시작!</bold></green>"),
                    Text.mini("<gray>" + Text.escape(s.kit().displayName()) + "</gray>"),
                    Title.Times.times(Duration.ZERO, Duration.ofMillis(900), Duration.ofMillis(300))));
            p.playSound(p, Sound.ENTITY_ENDER_DRAGON_GROWL, 0.5f, 1.6f);
            p.playSound(p, Sound.BLOCK_NOTE_BLOCK_PLING, 1f, 2f);
        }
    }

    private void tickFighting(BattleSession s, long now) {
        Cell cell = s.cell();
        if (cell == null) {
            resolveMatch(s, -1, now, "아레나 없음");
            return;
        }
        boolean undying = s.kit() != null && s.kit().isUndying();
        double centerX = cell.centerX() + 0.5;
        double centerZ = cell.centerZ() + 0.5;
        double limit = undying ? cell.radius() * 0.8 : cell.radius() + 6.0;

        for (int teamIndex : s.currentMatch()) {
            for (UUID id : s.teams().get(teamIndex).members()) {
                if (s.isEliminated(id) || s.isWithdrawn(id)) continue;
                Player p = Bukkit.getPlayer(id);
                if (p == null || !p.isOnline()) {
                    eliminate(s, id, "접속 종료");
                    continue;
                }
                Location loc = p.getLocation();
                if (loc.getWorld() == null || !loc.getWorld().equals(cell.world())) {
                    eliminate(s, id, "아레나 이탈");
                    continue;
                }
                double dx = loc.getX() - centerX;
                double dz = loc.getZ() - centerZ;
                if (loc.getY() < cell.floorY() - 12 || (dx * dx + dz * dz) > limit * limit) {
                    eliminate(s, id, undying ? "링아웃" : "아레나 이탈");
                }
            }
        }

        int a = s.currentMatch()[0];
        int b = s.currentMatch()[1];
        int aliveA = s.aliveCount(a);
        int aliveB = s.aliveCount(b);
        if (aliveA == 0 || aliveB == 0) {
            int winner = (aliveA == 0 && aliveB == 0) ? -1 : (aliveA == 0 ? b : a);
            resolveMatch(s, winner, now, aliveA == 0 && aliveB == 0 ? "전멸" : null);
            return;
        }
        // 교착 방지: 제한 시간을 넘기면 잔존 인원이 많은 팀 승리.
        if (s.matchStartedAt() > 0 && now - s.matchStartedAt() > config.battleMatchTimeoutSeconds() * 1000L) {
            int winner = Integer.compare(aliveA, aliveB) == 0 ? -1 : (aliveA > aliveB ? a : b);
            resolveMatch(s, winner, now, "시간 초과");
        }
    }

    private void resolveMatch(BattleSession s, int winnerIndex, long now, String reason) {
        int[] pair = s.currentMatch();
        if (pair == null) {
            cleanup(s);
            return;
        }
        BattleTeam ta = s.teams().get(pair[0]);
        BattleTeam tb = s.teams().get(pair[1]);
        if (winnerIndex >= 0) {
            BattleTeam winner = s.teams().get(winnerIndex);
            BattleTeam loser = winner == ta ? tb : ta;
            winner.recordWin();
            loser.recordLoss();
        }
        s.setLastWinner(winnerIndex);
        s.setPhase(BattleSession.Phase.RESULT);
        long waitSeconds = s.isLeague() ? config.leagueMatchGapSeconds() : config.battleResultSeconds();
        s.setDeadline(now + waitSeconds * 1000L);

        String title;
        if (winnerIndex < 0) {
            title = "<gray><bold>무승부</bold></gray> " + ta.display() + " <dark_gray>vs</dark_gray> " + tb.display();
        } else {
            BattleTeam winner = s.teams().get(winnerIndex);
            BattleTeam loser = winner == ta ? tb : ta;
            title = "<gold><bold>승리</bold></gold> " + winner.display() + " <dark_gray>›</dark_gray> " + loser.display();
        }
        if (reason != null) title += " <dark_gray>(" + reason + ")</dark_gray>";
        broadcastAll(s, SocialText.battle(title));

        if (s.isLeague()) {
            broadcastAll(s, SocialText.battle("<gray>현재 순위</gray> " + s.standingsText()));
        }

        for (Player p : currentPlayers(s)) {
            boolean won = winnerIndex >= 0 && Integer.valueOf(winnerIndex).equals(s.teamIndexOf(p.getUniqueId()));
            boolean draw = winnerIndex < 0;
            p.showTitle(Title.title(
                    draw ? Text.mini("<gray><bold>DRAW</bold></gray>")
                            : won ? Text.mini("<green><bold>승리!</bold></green>")
                            : Text.mini("<red><bold>패배</bold></red>"),
                    Text.mini("<gray>" + (s.isLeague() ? (s.matchIndex() + 1) + "경기 종료" : "배틀 종료") + "</gray>"),
                    Title.Times.times(Duration.ZERO, Duration.ofMillis(1200), Duration.ofMillis(400))));
            p.playSound(p, won ? Sound.ENTITY_PLAYER_LEVELUP : Sound.ENTITY_VILLAGER_NO, 0.8f, 1f);
        }
    }

    private void tickResult(BattleSession s, long now) {
        if (now < s.deadline()) return;
        sendEveryoneToLobby(s);
        if (s.isLeague() && s.hasMoreMatches()) {
            beginMatch(s, s.matchIndex() + 1, now);
            return;
        }
        announceFinal(s, now);
        s.setPhase(BattleSession.Phase.FINISHED);
        s.setDeadline(now + config.battleResultSeconds() * 1000L);
    }

    private void announceFinal(BattleSession s, long now) {
        if (s.isLeague()) {
            List<BattleTeam> champions = s.champions();
            String winnerLine;
            if (champions.isEmpty()) {
                winnerLine = "<gray>우승 팀이 없습니다.</gray>";
            } else if (champions.size() == 1) {
                BattleTeam c = champions.get(0);
                winnerLine = "<gold>우승: </gold>" + c.display() + " <dark_gray>(" + c.wins() + "승 "
                        + c.losses() + "패)</dark_gray>";
            } else {
                StringBuilder sb = new StringBuilder("<gold>공동 우승: </gold>");
                for (int i = 0; i < champions.size(); i++) {
                    if (i > 0) sb.append("<dark_gray> · </dark_gray>");
                    sb.append(champions.get(i).display());
                }
                sb.append(" <dark_gray>(").append(champions.get(0).wins()).append("승 ")
                        .append(champions.get(0).losses()).append("패)</dark_gray>");
                winnerLine = sb.toString();
            }
            broadcastAll(s, Text.mini("<newline>" + SocialText.SEP
                    + "<newline><gold><bold>🏆 리그전 종료 — 최종 순위</bold></gold><newline>"
                    + "<gray>" + s.standingsText() + "</gray><newline>"
                    + winnerLine
                    + "<newline>" + SocialText.SEP));
            return;
        }
        int winnerIndex = s.lastWinner();
        if (winnerIndex < 0) {
            broadcastAll(s, SocialText.battle("<gray><bold>무승부</bold></gray> — 승자를 가리지 못했습니다.</gray>"));
        } else {
            BattleTeam winner = s.teams().get(winnerIndex);
            broadcastAll(s, Text.mini("<newline>" + SocialText.SEP
                    + "<newline><gold><bold>🏆 " + s.mode().label() + " 승리</bold></gold> "
                    + winner.display() + "<newline>"
                    + "<gray>킷 </gray><yellow>" + Text.escape(s.kit().displayName()) + "</yellow>"
                    + "<newline>" + SocialText.SEP));
        }
    }

    private void tickFinished(BattleSession s, long now) {
        if (now < s.deadline()) return;
        cleanup(s);
    }

    // ------------------------------------------------------------------
    // 탈락 / 피해 처리
    // ------------------------------------------------------------------

    private void eliminate(BattleSession s, UUID victimId, String reason) {
        eliminate(s, victimId, reason, null);
    }

    /** 탈락도 킬로그 형식: 죽은 사람 빨강, 잡은 사람(있으면) 초록. */
    private void eliminate(BattleSession s, UUID victimId, String reason, String killerName) {
        if (victimId == null) return;
        if (!s.eliminate(victimId)) return;
        String name = nameOf(s, victimId);
        broadcastAll(s, killerName != null
                ? com.meteus.util.Messages.killLog(name, killerName)
                : com.meteus.util.Messages.deathLog(name, reason == null ? "전투 불능" : reason));
        Player p = Bukkit.getPlayer(victimId);
        if (p == null || !p.isOnline()) return;
        s.spectators().add(victimId);
        Bukkit.getScheduler().runTask(plugin, () -> toSpectator(p, s));
    }

    private void toSpectator(Player p, BattleSession s) {
        if (!p.isOnline()) return;
        if (sessionOf(p) != s) return;
        Cell cell = s.cell();
        p.setGameMode(GameMode.SPECTATOR);
        p.setInvulnerable(true);
        if (cell != null) {
            Location spec = new Location(cell.world(), cell.centerX() + 0.5, cell.floorY() + 9, cell.centerZ() + 0.5);
            try {
                spec.getWorld().getChunkAt(spec.getBlockX() >> 4, spec.getBlockZ() >> 4);
            } catch (Throwable ignored) {}
            p.teleport(spec);
        }
        if (ffa != null) ffa.restoreVisibility(p);
        p.sendMessage(SocialText.battle("<gray>관전 모드로 전환되었습니다. 경기가 끝나면 자동으로 로비로 돌아갑니다.</gray>"));
    }

    /**
     * 파티 배틀 피해 처리. {@code CombatListener} 가 "1v1 세션이 아니면 모든 피해 취소" 로
     * 빠지기 전에 호출되어 배틀 전용 규칙으로 대신 판정한다.
     *
     * @return true = 이 이벤트를 배틀이 처리했다(추가 처리 금지)
     */
    public boolean handleDamage(EntityDamageEvent event, Player victim, Player attacker) {
        BattleSession s = byPlayer.get(victim.getUniqueId());
        if (s == null) return false;

        if (s.phase() != BattleSession.Phase.FIGHTING || s.isEliminated(victim.getUniqueId())) {
            event.setCancelled(true);
            event.setDamage(0);
            return true;
        }
        if (attacker != null && !attacker.equals(victim)) {
            Integer teamAttacker = s.teamIndexOf(attacker.getUniqueId());
            Integer teamVictim = s.teamIndexOf(victim.getUniqueId());
            if (teamAttacker == null || teamAttacker.equals(teamVictim)) {
                event.setCancelled(true);
                attacker.sendActionBar(Text.mini("<red>같은 팀은 공격할 수 없습니다.</red>"));
                return true;
            }
        }
        // 불사(SUMO 등) 킷: 체력은 줄지 않고 링아웃으로만 승부. 이벤트는 살려 Paper 넉백이 한 번 나간다.
        // 데미지 0이 lastHurt로 남으면 매 타 수직 넉백이 다시 들어가 COMBO처럼 하늘로 뜬다.
        // 복싱은 무적 시간을 무시하고 타수를 세므로 되돌리지 않는다.
        if (s.kit() != null && s.kit().isUndying()) {
            double incoming = event.getDamage();
            event.setDamage(0);
            if (!s.kit().id().equalsIgnoreCase("BOXING")) {
                Players.keepPaperHitIFrames(plugin, victim, incoming);
            }
            return true;
        }
        if (event.getFinalDamage() >= victim.getHealth()) {
            event.setCancelled(true);
            event.setDamage(0);
            Player killer = attacker != null && !attacker.equals(victim) ? attacker : null;
            eliminate(s, victim.getUniqueId(), "전투 불능", killer != null ? killer.getName() : null);
            return true;
        }
        return true;
    }

    /** 실제 사망(낙사·/kill 등)이 발생한 경우의 안전망. */
    @EventHandler(priority = EventPriority.HIGHEST)
    public void onDeath(PlayerDeathEvent event) {
        Player p = event.getPlayer();
        BattleSession s = byPlayer.get(p.getUniqueId());
        if (s == null) return;
        event.getDrops().clear();
        event.setDroppedExp(0);
        event.deathMessage(null);
        eliminate(s, p.getUniqueId(), "사망");
    }

    @EventHandler(priority = EventPriority.HIGHEST)
    public void onRespawn(PlayerRespawnEvent event) {
        Player p = event.getPlayer();
        BattleSession s = byPlayer.get(p.getUniqueId());
        if (s == null) return;
        // 사망 안전망은 eliminate → 관전으로 이어진다. 경기가 끝나기 전에 로비로 보내면
        // 그 관전 텔레포트가 같은 틱의 로비 이동에 덮여 탈락자가 경기 중에 로비에 선다.
        if (s.phase() != BattleSession.Phase.FINISHED) {
            Cell cell = s.cell();
            if (cell != null) {
                event.setRespawnLocation(new Location(cell.world(),
                        cell.centerX() + 0.5, cell.floorY() + 9, cell.centerZ() + 0.5));
            }
            return;
        }
        Location target = lobby != null ? lobby.lobbySpawn() : null;
        if (target != null) {
            event.setRespawnLocation(target);
            Bukkit.getScheduler().runTask(plugin, () -> {
                if (p.isOnline() && lobby != null && isInBattle(p)) lobby.teleportToLobby(p);
            });
        }
    }

    @EventHandler
    public void onQuit(PlayerQuitEvent event) {
        Player p = event.getPlayer();
        challenges.remove(p.getUniqueId());
        challenges.entrySet().removeIf(e -> e.getValue().challengerLeader().equals(p.getUniqueId()));
        BattleSession s = byPlayer.get(p.getUniqueId());
        if (s == null) return;
        if (s.phase() == BattleSession.Phase.FIGHTING
                && s.isInCurrentMatch(p.getUniqueId())
                && !s.isEliminated(p.getUniqueId())) {
            eliminate(s, p.getUniqueId(), "접속 종료");
        }
    }

    /** 자발적 이탈(명령어). 현재 경기는 탈락 처리되고 이후 경기에서 제외된다. */
    public boolean withdraw(Player p) {
        BattleSession s = byPlayer.get(p.getUniqueId());
        if (s == null) return false;
        // 이탈한 뒤에도 byPlayer 매핑이 남으면 로비에서 피해/채팅 처리가 경기로 흘러간다.
        byPlayer.remove(p.getUniqueId(), s);
        s.withdraw(p.getUniqueId());
        if (s.isInCurrentMatch(p.getUniqueId()) && !s.isEliminated(p.getUniqueId())) {
            eliminate(s, p.getUniqueId(), "자발적 이탈");
        }
        restorePlayer(p);
        return true;
    }

    // ------------------------------------------------------------------
    // 정리 / 복귀
    // ------------------------------------------------------------------

    private void sendEveryoneToLobby(BattleSession s) {
        for (UUID id : s.allMembers()) {
            if (!returnsToLobby(s, id)) continue;
            Player p = Bukkit.getPlayer(id);
            if (p != null && p.isOnline()) restorePlayer(p);
        }
    }

    /** 자발적 이탈은 이후 경기와 종료 정리가 다시 로비로 끌어오지 않는다. */
    public static boolean returnsToLobby(BattleSession s, UUID id) {
        return s != null && id != null && !s.isWithdrawn(id);
    }

    private void restorePlayer(Player p) {
        if (!p.isOnline()) return;
        try {
            p.setGameMode(GameMode.ADVENTURE);
            p.setInvulnerable(false);
            p.setCollidable(true);
            p.setAllowFlight(false);
            p.setFlying(false);
            p.removePotionEffect(org.bukkit.potion.PotionEffectType.INVISIBILITY);
            p.setFireTicks(0);
            p.setFallDistance(0f);
        } catch (Throwable ignored) {}
        Players.reset(p);
        if (lobby != null && lobby.lobbySpawn() != null) {
            lobby.teleportToLobby(p);
        } else if (ffa != null) {
            ffa.returnToHub(p);
        }
    }

    private void cleanup(BattleSession s) {
        sessions.remove(s);
        for (UUID id : s.allMembers()) {
            if (byPlayer.get(id) == s) byPlayer.remove(id);
            if (!returnsToLobby(s, id)) continue;
            Player p = Bukkit.getPlayer(id);
            if (p != null && p.isOnline()) restorePlayer(p);
        }
        Cell cell = s.cell();
        if (cell != null) {
            s.setCell(null);
            try {
                if (arena != null) arena.releaseCell(cell);
            } catch (Throwable t) {
                plugin.getLogger().warning("[PartyBattle] 셀 반납 실패: " + t.getMessage());
            }
        }
    }

    // ------------------------------------------------------------------
    // 보조
    // ------------------------------------------------------------------

    private StartResult validateLeader(Player leader, Kit kit) {
        if (!config.battleEnabled()) return StartResult.DISABLED;
        if (leader == null || !leader.isOnline()) return StartResult.NOT_IN_PARTY;
        if (kit == null) return StartResult.KIT_NOT_FOUND;
        Party party = parties.partyOf(leader);
        if (party == null) return StartResult.NOT_IN_PARTY;
        if (!party.isLeader(leader.getUniqueId())) return StartResult.NOT_LEADER;
        if (isInBattle(leader)) return StartResult.ALREADY_IN_BATTLE;
        if (ffa != null && ffa.isInFight(leader)) return StartResult.BUSY;
        return StartResult.OK;
    }

    /** 출전 가능 인원: 접속 중 + 1v1 전투 중 아님 + 이미 배틀 중 아님 + 자발적 이탈 아님. */
    private List<Player> eligibleMembers(Party party) {
        List<Player> out = new ArrayList<>();
        if (party == null) return out;
        for (Player p : party.onlineMembers()) {
            if (isInBattle(p)) continue;
            if (ffa != null && ffa.isInFight(p)) continue;
            out.add(p);
        }
        return out;
    }

    private List<Player> onlineMembersOf(BattleSession s, BattleTeam team) {
        List<Player> out = new ArrayList<>();
        for (UUID id : team.members()) {
            if (s.isWithdrawn(id)) continue;
            Player p = Bukkit.getPlayer(id);
            if (p != null && p.isOnline()) out.add(p);
        }
        return out;
    }

    private List<Player> currentPlayers(BattleSession s) {
        List<Player> out = new ArrayList<>();
        int[] pair = s.currentMatch();
        if (pair == null) return out;
        for (int teamIndex : pair) {
            for (UUID id : s.teams().get(teamIndex).members()) {
                if (!returnsToLobby(s, id)) continue;
                Player p = Bukkit.getPlayer(id);
                if (p != null && p.isOnline()) out.add(p);
            }
        }
        return out;
    }

    /** 모든 참가자(대기 팀 포함)에게 안내. 리그 대기 팀도 결과 방송을 받는다. */
    private void broadcastAll(BattleSession s, Component message) {
        for (UUID id : s.allMembers()) {
            Player p = Bukkit.getPlayer(id);
            if (p != null && p.isOnline()) p.sendMessage(message);
        }
    }

    private String nameOf(BattleSession s, UUID uuid) {
        BattleTeam t = s.teamOf(uuid);
        String name = t != null ? t.nameOf(uuid) : null;
        if (name != null) return name;
        Player p = Bukkit.getPlayer(uuid);
        return p != null ? p.getName() : "알 수 없음";
    }

    /**
     * 팀 스폰 좌표. 셀 중심에서 양쪽으로 마주 보게 배치하고, 10명을 넘으면 뒷줄로 밀어낸다.
     * (셀 반경이 작아도 좌표가 플랫폼을 벗어나지 않도록 오프셋을 반경의 50%로 제한)
     */
    public static Location spawnPoint(Cell cell, int side, int slot, int teamSize) {
        double cx = cell.centerX() + 0.5;
        double cz = cell.centerZ() + 0.5;
        double y = cell.floorY() + 1.0;
        double offset = Math.min(cell.radius() * 0.5, 16.0);
        int perRow = 10;
        int row = slot / perRow;
        int col = slot % perRow;
        int inThisRow = Math.min(perRow, teamSize - row * perRow);
        double x = cx + (col - (inThisRow - 1) / 2.0) * 1.8;
        double z = side == 0 ? cz - offset - row * 2.5 : cz + offset + row * 2.5;
        float yaw = side == 0 ? 0f : 180f;
        return new Location(cell.world(), x, y, z, yaw, 0f);
    }

    public Kit findKit(String kitId) {
        if (kits == null || kitId == null || kitId.isBlank()) return null;
        Kit direct = null;
        try {
            direct = kits.getKit(kitId);
        } catch (Throwable ignored) {}
        if (direct != null) return direct;
        for (Kit kit : kits.getKits()) {
            if (kit.id().equalsIgnoreCase(kitId)) return kit;
        }
        return null;
    }

    private void expireChallenges(long now) {
        if (challenges.isEmpty()) return;
        List<UUID> expired = new ArrayList<>();
        for (Map.Entry<UUID, Challenge> e : challenges.entrySet()) {
            if (e.getValue().expiresAt() <= now) expired.add(e.getKey());
        }
        for (UUID id : expired) {
            Challenge ch = challenges.remove(id);
            if (ch == null) continue;
            Player challenger = Bukkit.getPlayer(ch.challengerLeader());
            if (challenger != null) {
                challenger.sendMessage(SocialText.battle("<gray>파티 대항전 도전장이 만료되었습니다.</gray>"));
            }
        }
    }

    /** 테스트용: 로그인 없이 스케줄 계산만 확인할 때 사용. */
    public Set<String> debugTeamLabels(Player player) {
        BattleSession s = sessionOf(player);
        if (s == null) return Set.of();
        Set<String> out = new HashSet<>();
        for (BattleTeam t : s.teams()) out.add(t.debugId());
        return out;
    }
}
