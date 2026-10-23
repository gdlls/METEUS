package com.andrei1058.bedwars.meteus;

import com.andrei1058.bedwars.api.arena.GameState;
import com.andrei1058.bedwars.api.arena.IArena;
import com.andrei1058.bedwars.api.arena.team.ITeam;
import com.andrei1058.bedwars.api.events.gameplay.GameEndEvent;
import com.andrei1058.bedwars.api.events.gameplay.GameStateChangeEvent;
import com.andrei1058.bedwars.api.events.team.TeamEliminatedEvent;
import java.time.Instant;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.UUID;
import java.util.concurrent.CompletableFuture;
import java.util.concurrent.ConcurrentHashMap;
import kr.meteus.common.Meteus;
import kr.meteus.common.data.StatsRepository;
import kr.meteus.common.rating.Elo;
import kr.meteus.core.MeteusCore;
import org.bukkit.entity.Player;
import org.bukkit.event.EventHandler;
import org.bukkit.event.Listener;

/**
 * METEUS: every BedWars match is recorded once (match id) with each team's place: the winner first,
 * then teams in reverse order of elimination. The places give a rank-based team rating per mode
 * ({@code bedwars:solo|duo|trio|squad}) for tiers and leaderboards; BedWars' own levels and totals
 * are kept as before.
 */
public final class MeteusMatches implements Listener {
    private static final class Match {
        final UUID id = UUID.randomUUID();
        final Instant started = Instant.now();
        final Map<String, List<UUID>> teams = new LinkedHashMap<>();
        final List<String> eliminated = new ArrayList<>();
    }

    private static final Map<String, Match> running = new ConcurrentHashMap<>();

    /** The id of the match running in an arena (quests count challenges per match). */
    static String gameId(IArena arena) {
        Match match = running.get(arena.getWorldName());
        return match == null ? arena.getWorldName() : match.id.toString();
    }

    static String ratingMode(IArena arena) {
        return switch (arena.getMaxInTeam()) {
            case 1 -> "bedwars:solo";
            case 2 -> "bedwars:duo";
            case 3 -> "bedwars:trio";
            default -> "bedwars:squad";
        };
    }

    @EventHandler
    public void onState(GameStateChangeEvent event) {
        IArena arena = event.getArena();
        if (event.getNewState() != GameState.playing) return;
        Match match = new Match();
        for (ITeam team : arena.getTeams()) {
            List<UUID> members = team.getMembers().stream().map(Player::getUniqueId).toList();
            if (!members.isEmpty()) match.teams.put(team.getName(), new ArrayList<>(members));
        }
        running.put(arena.getWorldName(), match);
    }

    @EventHandler
    public void onEliminated(TeamEliminatedEvent event) {
        Match match = running.get(event.getArena().getWorldName());
        if (match != null && !match.eliminated.contains(event.getTeam().getName())) match.eliminated.add(event.getTeam().getName());
    }

    /** BedWars saves totals when a player quits; save them right after a match as well (two seconds later,
     * after BedWars counted the result), so leaderboards do not wait for the player to leave. */
    @EventHandler(priority = org.bukkit.event.EventPriority.MONITOR)
    public void onEndSave(GameEndEvent event) {
        List<UUID> players = new ArrayList<>(event.getWinners());
        players.addAll(event.getLosers());
        org.bukkit.Bukkit.getScheduler().runTaskLaterAsynchronously(com.andrei1058.bedwars.BedWars.plugin, () -> {
            for (UUID uuid : players) {
                var stats = com.andrei1058.bedwars.BedWars.getStatsManager().getUnsafe(uuid);
                if (stats != null) com.andrei1058.bedwars.BedWars.getRemoteDatabase().saveStats(stats);
            }
        }, 40L);
    }

    @EventHandler
    public void onEnd(GameEndEvent event) {
        IArena arena = event.getArena();
        Match match = running.remove(arena.getWorldName());
        if (match == null || match.teams.size() < 2) return;
        // Places: the winner 1, then the last team out 2, ...; teams never eliminated (no winner) share 1.
        Map<String, Integer> place = new HashMap<>();
        String winner = event.getTeamWinner() == null ? null : event.getTeamWinner().getName();
        if (winner != null) place.put(winner, 1);
        int next = winner != null ? 2 : 1;
        for (int i = match.eliminated.size() - 1; i >= 0; i--) {
            String team = match.eliminated.get(i);
            if (!place.containsKey(team)) place.put(team, next++);
        }
        for (String team : match.teams.keySet()) place.putIfAbsent(team, 1);
        String mode = ratingMode(arena);
        StatsRepository stats = MeteusCore.get().stats();
        List<UUID> everyone = match.teams.values().stream().flatMap(List::stream).toList();
        Map<UUID, CompletableFuture<Map<String, StatsRepository.Rating>>> loads = new HashMap<>();
        for (UUID uuid : everyone) loads.put(uuid, stats.ratings(uuid, mode).exceptionally(e -> Map.of()));
        CompletableFuture.allOf(loads.values().toArray(CompletableFuture[]::new)).thenAccept(v -> {
            List<String> teams = new ArrayList<>(match.teams.keySet());
            int[] ratings = new int[teams.size()];
            int[] places = new int[teams.size()];
            Map<UUID, Integer> before = new HashMap<>();
            for (int i = 0; i < teams.size(); i++) {
                int sum = 0;
                for (UUID uuid : match.teams.get(teams.get(i))) {
                    int elo = loads.get(uuid).join().getOrDefault(mode, StatsRepository.Rating.fresh(mode)).elo();
                    before.put(uuid, elo);
                    sum += elo;
                }
                ratings[i] = sum / match.teams.get(teams.get(i)).size();
                places[i] = place.get(teams.get(i));
            }
            int[] changes = Elo.placementChanges(ratings, places);
            List<StatsRepository.Participant> participants = new ArrayList<>();
            for (int i = 0; i < teams.size(); i++) {
                for (UUID uuid : match.teams.get(teams.get(i))) {
                    int b = before.get(uuid);
                    participants.add(new StatsRepository.Participant(uuid, teams.get(i), places[i], mode, b, Elo.apply(b, changes[i]),
                        places[i] == 1 && winner != null, List.of(), 0));
                }
            }
            String data = "{\"arena\":\"" + arena.getArenaName() + "\",\"group\":\"" + arena.getGroup() + "\"}";
            MeteusCore.get().matches().record(new StatsRepository.Match(match.id, "bedwars", arena.getArenaName(), Meteus.instance(),
                match.started, Instant.now(), data, participants));
        }).exceptionally(error -> {
            MeteusCore.get().getLogger().warning("BedWars match of " + arena.getArenaName() + " not recorded: " + error);
            return null;
        });
    }
}
