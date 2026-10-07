package kr.meteus.pvp;

import java.time.Instant;
import java.util.ArrayList;
import java.util.Collections;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.UUID;
import java.util.concurrent.ConcurrentHashMap;
import java.util.function.IntConsumer;
import kr.meteus.common.Meteus;
import kr.meteus.common.data.StatsRepository;
import kr.meteus.common.text.Messages;
import kr.meteus.core.display.Countdown;
import kr.meteus.core.display.Effects;
import kr.meteus.core.display.Sounds;
import kr.meteus.core.net.PartyView;
import org.bukkit.Bukkit;
import org.bukkit.GameMode;
import org.bukkit.Location;
import org.bukkit.entity.Player;

/**
 * Party battles started by the party leader, as on the PvP server: a random split into two teams,
 * a party free-for-all, and a single-elimination tournament (1v1 matches, the rest watch, odd one
 * out gets a bye). Not rated; teammates cannot hurt each other unless the party has friendly fire on.
 */
final class PartyFights {
    enum Mode {
        SPLIT("랜덤 팀전"), FFA("파티 개인전"), TOURNAMENT("토너먼트"), VERSUS("파티 대 파티");

        final String display;

        Mode(String display) {
            this.display = display;
        }
    }

    static final class Fight {
        final UUID matchId = UUID.randomUUID();
        final Mode mode;
        final Kit kit;
        final Arenas.Arena arena;
        final List<List<Player>> teams;
        final boolean friendlyFire;
        final Set<UUID> alive = ConcurrentHashMap.newKeySet();
        final Set<UUID> spectators = ConcurrentHashMap.newKeySet();
        final Instant started = Instant.now();
        /** Told the winning team's index when the fight ends (-1 = nobody). */
        IntConsumer onEnd = team -> { };
        volatile boolean live;
        volatile boolean over;

        Fight(Mode mode, Kit kit, Arenas.Arena arena, List<List<Player>> teams, boolean friendlyFire) {
            this.mode = mode;
            this.kit = kit;
            this.arena = arena;
            this.teams = teams;
            this.friendlyFire = friendlyFire;
            teams.forEach(t -> t.forEach(p -> alive.add(p.getUniqueId())));
        }

        int team(Player p) {
            for (int i = 0; i < teams.size(); i++) if (teams.get(i).contains(p)) return i;
            return -1;
        }

        List<Player> players() {
            return teams.stream().flatMap(List::stream).toList();
        }

        /** The one team still standing, -2 while several are, -1 when none is. */
        int standing() {
            int left = -1;
            for (int i = 0; i < teams.size(); i++) {
                if (teams.get(i).stream().noneMatch(p -> alive.contains(p.getUniqueId()))) continue;
                if (left != -1) return -2;
                left = i;
            }
            return left;
        }

        boolean mayHit(Player attacker, Player victim) {
            if (!live || !alive.contains(attacker.getUniqueId()) || !alive.contains(victim.getUniqueId())) return false;
            return friendlyFire || mode == Mode.FFA || team(attacker) != team(victim);
        }
    }

    private static final class Tournament {
        final UUID leader;
        final Kit kit;
        final List<Player> everyone;
        final List<Player> bracket;
        final List<Player> next = new ArrayList<>();
        int round = 1;
        Fight current;

        Tournament(UUID leader, Kit kit, List<Player> players) {
            this.leader = leader;
            this.kit = kit;
            this.everyone = new ArrayList<>(players);
            this.bracket = new ArrayList<>(players);
        }
    }

    private final MeteusPvp pvp;
    private final Map<UUID, Fight> fights = new ConcurrentHashMap<>();
    private final Map<UUID, Tournament> tournaments = new ConcurrentHashMap<>();
    /** Party against party: challenged leader -> (challenging leader -> challenge). */
    private record Challenge(UUID from, Kit kit, long at) {}

    static final long CHALLENGE_MS = 60_000;
    private final Map<UUID, Map<UUID, Challenge>> challenges = new ConcurrentHashMap<>();

    PartyFights(MeteusPvp pvp) {
        this.pvp = pvp;
    }

    Fight fight(Player p) {
        return fights.get(p.getUniqueId());
    }

    boolean busy(Player p) {
        return fights.containsKey(p.getUniqueId()) || tournaments.values().stream().anyMatch(t -> t.everyone.contains(p));
    }

    /** The leader starts a battle with every party member on this server who is free. */
    void start(Player leader, Mode mode, Kit kit) {
        PartyView.Party party = pvp.core().parties().of(leader.getUniqueId()).orElse(null);
        if (party == null) {
            leader.sendMessage(pvp.msg("party.none"));
            return;
        }
        if (!party.isLeader(leader.getUniqueId())) {
            leader.sendMessage(pvp.msg("party.not-leader"));
            return;
        }
        List<Player> members = new ArrayList<>();
        for (UUID uuid : party.members()) {
            Player p = Bukkit.getPlayer(uuid);
            if (p == null || busy(p) || pvp.duels().duel(p) != null) continue;
            members.add(p);
        }
        if (members.size() < 2) {
            leader.sendMessage(pvp.msg("party.too-few"));
            return;
        }
        Collections.shuffle(members);
        switch (mode) {
            case SPLIT -> {
                int half = members.size() / 2;
                begin(Mode.SPLIT, kit, List.of(new ArrayList<>(members.subList(0, half)), new ArrayList<>(members.subList(half, members.size()))),
                    party.friendlyFire());
            }
            case FFA -> begin(Mode.FFA, kit, members.stream().map(p -> (List<Player>) new ArrayList<>(List.of(p))).toList(), true);
            case VERSUS -> leader.sendMessage(pvp.msg("party.versus.how"));
            case TOURNAMENT -> {
                Tournament t = new Tournament(leader.getUniqueId(), kit, members);
                tournaments.put(leader.getUniqueId(), t);
                for (Player p : members) {
                    p.sendMessage(pvp.msg("party.tournament.start", Messages.arg("kit", kit.display()), Messages.arg("count", members.size())));
                    Sounds.matchFound(p);
                }
                nextMatch(t);
            }
        }
    }

    private Fight begin(Mode mode, Kit kit, List<List<Player>> teams, boolean friendlyFire) {
        Fight fight = new Fight(mode, kit, pvp.arenas().lease(kit), teams, friendlyFire);
        List<Player> all = fight.players();
        List<Location> spawns = spawns(fight);
        for (int i = 0; i < all.size(); i++) {
            Player p = all.get(i);
            pvp.duels().leaveQueue(p, true);
            pvp.ffa().left(p);
            fights.put(p.getUniqueId(), fight);
            pvp.players().get(p).state = PvpPlayers.State.PARTY;
            p.teleport(spawns.get(i));
            Hub.reset(p);
            p.setGameMode(GameMode.ADVENTURE);
            fight.kit.apply(p, pvp.players().get(p).layout(fight.kit));
            var team = mode == Mode.SPLIT || mode == Mode.VERSUS ? pvp.msg("party.team." + fight.team(p)) : net.kyori.adventure.text.Component.empty();
            p.sendMessage(pvp.msg("party.card", Messages.arg("mode", mode.display), Messages.arg("kit", kit.display()),
                Messages.arg("count", all.size()), Messages.arg("team", team)));
            Sounds.matchFound(p);
        }
        Countdown.start(all, 3, () -> {
            if (fight.over) return;
            fight.live = true;
            for (Player p : all) if (p.isOnline() && fight.alive.contains(p.getUniqueId())) p.setGameMode(GameMode.SURVIVAL);
        }, () -> {
            for (Player p : all) if (!p.isOnline()) out(p, false);
        });
        return fight;
    }

    /** Teams face each other across the arena; a free-for-all stands in a circle. */
    private static List<Location> spawns(Fight fight) {
        List<Location> list = new ArrayList<>();
        Location a = fight.arena.spawn1();
        Location b = fight.arena.spawn2();
        if (fight.mode != Mode.FFA) {
            for (List<Player> team : fight.teams) {
                Location base = fight.team(team.getFirst()) == 0 ? a : b;
                for (int i = 0; i < team.size(); i++) {
                    double offset = (i - (team.size() - 1) / 2.0) * 1.5;
                    list.add(base.clone().add(offset, 0, 0));
                }
            }
            return list;
        }
        Location center = a.clone().add(b).multiply(0.5);
        double radius = a.distance(b) / 2;
        int n = fight.teams.size();
        for (int i = 0; i < n; i++) {
            double angle = 2 * Math.PI * i / n;
            Location at = center.clone().add(Math.cos(angle) * radius, 0, Math.sin(angle) * radius);
            at.setDirection(center.toVector().subtract(at.toVector()));
            at.setPitch(0);
            list.add(at);
        }
        return list;
    }

    /** A fighter is out (death, sumo fall, leaving); {@code watch} = stays to watch as a spectator. */
    void out(Player player, boolean watch) {
        Fight fight = fights.get(player.getUniqueId());
        if (fight == null || fight.over || !fight.alive.remove(player.getUniqueId())) return;
        for (Player p : fight.players()) if (p.isOnline()) p.sendMessage(pvp.msg("party.out", Messages.arg("name", player.getName()),
            Messages.arg("left", fight.alive.size())));
        if (watch && player.isOnline()) Bukkit.getScheduler().runTask(pvp, () -> {
            if (!player.isOnline() || fight.over) return;
            Hub.reset(player);
            player.setGameMode(GameMode.SPECTATOR);
        });
        int standing = fight.standing();
        if (standing != -2) finish(fight, standing);
    }

    private void finish(Fight fight, int winnerTeam) {
        if (fight.over) return;
        fight.over = true;
        fight.live = false;
        List<Player> all = fight.players();
        List<Player> winners = winnerTeam >= 0 ? fight.teams.get(winnerTeam) : List.of();
        String names = String.join(", ", winners.stream().map(Player::getName).toList());
        List<StatsRepository.Participant> participants = new ArrayList<>();
        for (Player p : all) {
            boolean won = winners.contains(p);
            participants.add(PvpPlayers.participant(p.getUniqueId(), won ? 1 : 2, null, null, won, won, List.of(), 0));
            if (!p.isOnline()) continue;
            p.sendMessage(pvp.msg("party.result", Messages.arg("winners", names.isEmpty() ? "-" : names)));
            Bukkit.getScheduler().runTaskLater(pvp, () -> {
                if (!p.isOnline()) return;
                if (won) {
                    Effects.victory(p, fight.mode.display);
                    pvp.core().cosmetics().celebrate(p);
                }
                else Effects.defeat(p, fight.mode.display);
            }, 5L);
        }
        if (winnerTeam >= 0) {
            pvp.core().matches().record(new StatsRepository.Match(fight.matchId, "pvp:party", fight.kit.mode(), Meteus.instance(),
                fight.started, Instant.now(), "{\"mode\":\"" + fight.mode.name().toLowerCase() + "\",\"kit\":\"" + fight.kit.id() + "\"}", participants));
        }
        Bukkit.getScheduler().runTaskLater(pvp, () -> {
            for (Player p : all) {
                fights.remove(p.getUniqueId(), fight);
                if (p.isOnline() && fight.arena.world().equals(p.getWorld()) && !inTournament(p)) pvp.hub().send(p);
            }
            for (UUID s : fight.spectators) {
                Player spectator = Bukkit.getPlayer(s);
                if (spectator != null && fight.arena.world().equals(spectator.getWorld()) && !inTournament(spectator)) pvp.hub().send(spectator);
            }
            fight.onEnd.accept(winnerTeam);
            pvp.arenas().release(fight.arena);
        }, 60L);
    }

    private boolean inTournament(Player p) {
        return tournaments.values().stream().anyMatch(t -> t.everyone.contains(p));
    }

    // ---- tournament -----------------------------------------------------------------------------------

    private void nextMatch(Tournament t) {
        t.bracket.removeIf(p -> !p.isOnline());
        if (t.bracket.size() == 1) {
            Player bye = t.bracket.removeFirst();
            t.next.add(bye);
            tell(t, pvp.msg("party.tournament.bye", Messages.arg("name", bye.getName())));
        }
        if (t.bracket.isEmpty()) {
            t.next.removeIf(p -> !p.isOnline());
            if (t.next.size() <= 1) {
                end(t, t.next.isEmpty() ? null : t.next.getFirst());
                return;
            }
            t.bracket.addAll(t.next);
            t.next.clear();
            t.round++;
            tell(t, pvp.msg("party.tournament.round", Messages.arg("round", t.round)));
        }
        Player a = t.bracket.removeFirst();
        Player b = t.bracket.removeFirst();
        tell(t, pvp.msg("party.tournament.match", Messages.arg("a", a.getName()), Messages.arg("b", b.getName())));
        Fight fight = begin(Mode.TOURNAMENT, t.kit, List.of(new ArrayList<>(List.of(a)), new ArrayList<>(List.of(b))), false);
        t.current = fight;
        // The others watch this match.
        for (Player p : t.everyone) {
            if (p.equals(a) || p.equals(b) || !p.isOnline()) continue;
            fight.spectators.add(p.getUniqueId());
            pvp.players().get(p).state = PvpPlayers.State.SPECTATE;
            Hub.reset(p);
            p.setGameMode(GameMode.SPECTATOR);
            p.teleport(fight.arena.spawn1().clone().add(fight.arena.spawn2()).multiply(0.5).add(0, 4, 0));
        }
        fight.onEnd = team -> {
            if (team >= 0) {
                Player winner = fight.teams.get(team).getFirst();
                t.next.add(winner);
                tell(t, pvp.msg("party.tournament.advance", Messages.arg("name", winner.getName())));
            }
            if (tournaments.get(t.leader) == t) nextMatch(t);
        };
    }

    private void end(Tournament t, Player champion) {
        tournaments.remove(t.leader, t);
        for (Player p : t.everyone) {
            if (!p.isOnline()) continue;
            if (champion != null) p.sendMessage(pvp.msg("party.tournament.champion", Messages.arg("name", champion.getName())));
            if (p.equals(champion)) Effects.victory(p, Mode.TOURNAMENT.display);
            pvp.hub().send(p);
        }
    }

    private void tell(Tournament t, net.kyori.adventure.text.Component message) {
        for (Player p : t.everyone) if (p.isOnline()) p.sendMessage(message);
    }

    // ---- party against party ------------------------------------------------------------------------

    /** Members of a party on this server who are free to fight. */
    private List<Player> free(PartyView.Party party) {
        List<Player> list = new ArrayList<>();
        for (UUID uuid : party.members()) {
            Player p = Bukkit.getPlayer(uuid);
            if (p != null && !busy(p) && pvp.duels().duel(p) == null) list.add(p);
        }
        return list;
    }

    /** A leader challenges another party (through its leader); the other leader accepts or declines. */
    void challenge(Player leader, Player target, Kit kit) {
        PartyView.Party mine = pvp.core().parties().of(leader.getUniqueId()).orElse(null);
        if (mine == null) {
            leader.sendMessage(pvp.msg("party.none"));
            return;
        }
        if (!mine.isLeader(leader.getUniqueId())) {
            leader.sendMessage(pvp.msg("party.not-leader"));
            return;
        }
        PartyView.Party theirs = pvp.core().parties().of(target.getUniqueId()).orElse(null);
        if (theirs == null || !theirs.isLeader(target.getUniqueId())) {
            leader.sendMessage(pvp.msg("party.versus.not-leader", Messages.arg("name", target.getName())));
            return;
        }
        if (theirs.id().equals(mine.id())) {
            leader.sendMessage(pvp.msg("party.versus.same"));
            return;
        }
        challenges.computeIfAbsent(target.getUniqueId(), k -> new ConcurrentHashMap<>())
            .put(leader.getUniqueId(), new Challenge(leader.getUniqueId(), kit, System.currentTimeMillis()));
        leader.sendMessage(pvp.msg("party.versus.sent", Messages.arg("name", target.getName()), Messages.arg("kit", kit.display())));
        target.sendMessage(pvp.msg("party.versus.received", Messages.arg("name", leader.getName()), Messages.arg("kit", kit.display()),
            Messages.arg("count", free(mine).size()), Messages.click("accept", "/partyfight accept " + leader.getName()),
            Messages.click("deny", "/partyfight deny " + leader.getName())));
        Sounds.inviteSent(leader);
        Sounds.inviteReceived(target);
    }

    private Challenge take(Player target, Player from) {
        Map<UUID, Challenge> mine = challenges.get(target.getUniqueId());
        Challenge c = mine == null ? null : mine.remove(from.getUniqueId());
        return c == null || System.currentTimeMillis() - c.at() > CHALLENGE_MS ? null : c;
    }

    void accept(Player target, Player from) {
        Challenge c = take(target, from);
        if (c == null) {
            target.sendMessage(pvp.msg("party.versus.none", Messages.arg("name", from.getName())));
            return;
        }
        PartyView.Party theirs = pvp.core().parties().of(from.getUniqueId()).orElse(null);
        PartyView.Party mine = pvp.core().parties().of(target.getUniqueId()).orElse(null);
        if (theirs == null || mine == null || !theirs.isLeader(from.getUniqueId()) || !mine.isLeader(target.getUniqueId())) {
            target.sendMessage(pvp.msg("party.versus.gone"));
            return;
        }
        List<Player> a = free(theirs), b = free(mine);
        if (a.isEmpty() || b.isEmpty()) {
            for (Player p : List.of(target, from)) p.sendMessage(pvp.msg("party.versus.nobody"));
            return;
        }
        begin(Mode.VERSUS, c.kit(), List.of(a, b), false);
    }

    void deny(Player target, Player from) {
        if (take(target, from) == null) {
            target.sendMessage(pvp.msg("party.versus.none", Messages.arg("name", from.getName())));
            return;
        }
        target.sendMessage(pvp.msg("party.versus.denied", Messages.arg("name", from.getName())));
        from.sendMessage(pvp.msg("party.versus.was-denied", Messages.arg("name", target.getName())));
    }

    /** Leaving the server (or /leave): out of the fight, out of the tournament. */
    void left(Player player) {
        challenges.remove(player.getUniqueId());
        challenges.values().forEach(m -> m.remove(player.getUniqueId()));
        out(player, false);
        for (Tournament t : tournaments.values()) {
            if (!t.everyone.remove(player)) continue;
            t.bracket.remove(player);
            t.next.remove(player);
            if (t.current != null) t.current.spectators.remove(player.getUniqueId());
            if (t.everyone.isEmpty()) tournaments.remove(t.leader, t);
        }
    }

    /** Where a fighter who died respawns: inside the arena, to watch (null = not in a party battle). */
    Location respawn(Player player) {
        Fight fight = fights.get(player.getUniqueId());
        if (fight == null || fight.over) return null;
        return fight.arena.spawn1().clone().add(fight.arena.spawn2()).multiply(0.5).add(0, 4, 0);
    }
}
