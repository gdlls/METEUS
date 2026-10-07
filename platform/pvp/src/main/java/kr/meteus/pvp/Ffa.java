package kr.meteus.pvp;

import java.time.Instant;
import java.util.List;
import java.util.Map;
import java.util.UUID;
import java.util.concurrent.ConcurrentHashMap;
import kr.meteus.common.data.StatsRepository;
import kr.meteus.common.data.StatsRepository.Counter;
import kr.meteus.common.text.Messages;
import kr.meteus.core.display.Countdown;
import kr.meteus.core.display.Effects;
import kr.meteus.core.display.Sounds;
import org.bukkit.Bukkit;
import org.bukkit.Location;
import org.bukkit.entity.Player;

/**
 * FFA as on the PvP server: players pick a kit and wait in the kit arena; hitting a player with the
 * same kit challenges them, hitting back starts a one-on-one fight (3-2-1, each sees only the
 * other). Some kits fight in their own arena. The winner returns to the waiting area, the loser to
 * the hub. Leaving mid-fight gives nobody anything.
 */
final class Ffa {
    /** Kill streak rewards (coins) of the PvP server. */
    private static final Map<Integer, Integer> STREAK_REWARDS = Map.of(3, 50, 5, 100, 10, 250, 20, 500, 50, 1500, 100, 5000, 1000, 50000);
    private static final long CHALLENGE_MS = 10_000;

    private record Challenge(UUID target, long at) {}

    static final class Fight {
        final UUID matchId = UUID.randomUUID();
        final Player a;
        final Player b;
        final Kit kit;
        final Arenas.Arena arena;
        final Instant started = Instant.now();
        volatile boolean live;

        Fight(Player a, Player b, Kit kit, Arenas.Arena arena) {
            this.a = a;
            this.b = b;
            this.kit = kit;
            this.arena = arena;
        }

        Player opponent(Player p) {
            return p.equals(a) ? b : a;
        }
    }

    private final MeteusPvp pvp;
    private final Location spawn;
    private final int combatTagSeconds;
    private final Map<UUID, Challenge> challenges = new ConcurrentHashMap<>();
    private final Map<UUID, Fight> fights = new ConcurrentHashMap<>();

    Ffa(MeteusPvp pvp, Location spawn, int combatTagSeconds) {
        this.pvp = pvp;
        this.spawn = spawn;
        this.combatTagSeconds = combatTagSeconds;
    }

    Location spawn() {
        return spawn;
    }

    boolean in(Player p) {
        return pvp.players().find(p.getUniqueId()).map(d -> d.state == PvpPlayers.State.FFA).orElse(false);
    }

    Fight fight(Player p) {
        return fights.get(p.getUniqueId());
    }

    int players(Kit kit) {
        return (int) Bukkit.getOnlinePlayers().stream()
            .filter(p -> pvp.players().find(p.getUniqueId()).map(d -> d.state == PvpPlayers.State.FFA && d.ffaKit == kit).orElse(false))
            .count();
    }

    /** Kit choice puts the player in the FFA waiting area (the kit is handed out when a fight starts). */
    void select(Player player, Kit kit) {
        PvpPlayers.Data data = pvp.players().get(player);
        if (data.state == PvpPlayers.State.DUEL || fights.containsKey(player.getUniqueId())) {
            player.sendMessage(pvp.msg("ffa.busy"));
            return;
        }
        pvp.duels().leaveQueue(player, true);
        data.state = PvpPlayers.State.FFA;
        data.ffaKit = kit;
        player.teleport(spawn);
        Hub.reset(player);
        pvp.hub().giveItems(player);
        player.sendMessage(pvp.msg("ffa.joined", Messages.arg("kit", kit.display())));
        Sounds.queueJoin(player);
    }

    /** A hit between two FFA players: a challenge, or the answer that starts the fight. */
    void hit(Player attacker, Player victim) {
        if (fights.containsKey(attacker.getUniqueId()) || fights.containsKey(victim.getUniqueId())) return;
        Kit k1 = pvp.players().get(attacker).ffaKit, k2 = pvp.players().get(victim).ffaKit;
        if (k1 == null || k2 == null) {
            attacker.sendMessage(pvp.msg("ffa.no-kit"));
            return;
        }
        if (k1 != k2) {
            attacker.sendMessage(pvp.msg("ffa.other-kit", Messages.arg("kit", k2.display())));
            return;
        }
        Challenge theirs = challenges.get(victim.getUniqueId());
        if (theirs != null && theirs.target().equals(attacker.getUniqueId()) && System.currentTimeMillis() - theirs.at() < CHALLENGE_MS) {
            challenges.remove(victim.getUniqueId());
            challenges.remove(attacker.getUniqueId());
            start(victim, attacker, k1);
            return;
        }
        Challenge mine = challenges.get(attacker.getUniqueId());
        if (mine != null && mine.target().equals(victim.getUniqueId()) && System.currentTimeMillis() - mine.at() < CHALLENGE_MS) return;
        challenges.put(attacker.getUniqueId(), new Challenge(victim.getUniqueId(), System.currentTimeMillis()));
        attacker.sendMessage(pvp.msg("ffa.challenge-sent", Messages.arg("name", victim.getName())));
        victim.sendMessage(pvp.msg("ffa.challenge-received", Messages.arg("name", attacker.getName())));
        Sounds.inviteSent(attacker);
        Sounds.inviteReceived(victim);
    }

    private void start(Player a, Player b, Kit kit) {
        Arenas.Arena arena = kit.ownArena() ? pvp.arenas().lease(kit) : null;
        Fight fight = new Fight(a, b, kit, arena);
        fights.put(a.getUniqueId(), fight);
        fights.put(b.getUniqueId(), fight);
        isolate(a, b);
        isolate(b, a);
        for (Player p : List.of(a, b)) {
            if (arena != null) p.teleport(p.equals(a) ? arena.spawn1() : arena.spawn2());
            Hub.reset(p);
            kit.apply(p, pvp.players().get(p).layout(kit));
        }
        Countdown.start(List.of(a, b), 3, () -> fight.live = true, () -> abort(fight));
    }

    /** Someone left during the 3-2-1: the other goes back to waiting, nobody is rated. */
    private void abort(Fight fight) {
        end(fight);
        for (Player p : List.of(fight.a, fight.b)) if (p.isOnline()) toWaiting(p);
    }

    /** The loser died (or fell off a sumo platform). */
    void died(Player loser) {
        Fight fight = fights.get(loser.getUniqueId());
        if (fight == null) return;
        Player winner = fight.opponent(loser);
        end(fight);
        PvpPlayers players = pvp.players();
        PvpPlayers.Data w = players.get(winner), l = players.get(loser);
        int[] elo = players.rate(w, l, fight.kit);
        List<Counter> wc = players.kill(w);
        List<Counter> lc = players.death(l);
        long coins = 1;
        Integer streakReward = STREAK_REWARDS.get((int) w.streak);
        if (streakReward != null) {
            coins += streakReward;
            Bukkit.getServer().sendMessage(pvp.msg("ffa.streak", Messages.arg("name", winner.getName()), Messages.arg("streak", w.streak)));
            winner.sendMessage(pvp.msg("ffa.streak-reward", Messages.arg("streak", w.streak), Messages.arg("coins", streakReward)));
        }
        pvp.core().matches().record(new StatsRepository.Match(fight.matchId, "pvp:ffa", fight.kit.mode(), kr.meteus.common.Meteus.instance(),
            fight.started, Instant.now(), "{\"kit\":\"" + fight.kit.id() + "\"}", List.of(
                PvpPlayers.participant(winner.getUniqueId(), 1, fight.kit, elo, true, true, wc, coins),
                PvpPlayers.participant(loser.getUniqueId(), 2, fight.kit, elo, false, false, lc, 0))));
        winner.sendMessage(pvp.msg("ffa.won", Messages.arg("name", loser.getName()), Messages.arg("kit", fight.kit.display()),
            Messages.arg("before", elo[0]), Messages.arg("after", elo[1]), Messages.arg("coins", coins)));
        loser.sendMessage(pvp.msg("ffa.lost", Messages.arg("name", winner.getName()), Messages.arg("kit", fight.kit.display()),
            Messages.arg("before", elo[2]), Messages.arg("after", elo[3])));
        Effects.victory(winner, null);
        toWaiting(winner);
        // The loser respawns in the hub (the respawn handler reads this state).
        l.state = PvpPlayers.State.HUB;
        l.ffaKit = null;
        if (!loser.isDead()) pvp.hub().send(loser);
    }

    /** A fighter left (quit, /leave, server move): the other is reset without a result. */
    void left(Player leaver) {
        challenges.remove(leaver.getUniqueId());
        challenges.values().removeIf(c -> c.target().equals(leaver.getUniqueId()));
        Fight fight = fights.get(leaver.getUniqueId());
        if (fight == null) return;
        Player other = fight.opponent(leaver);
        end(fight);
        if (other.isOnline()) {
            other.sendMessage(pvp.msg("ffa.opponent-left"));
            toWaiting(other);
        }
    }

    private void end(Fight fight) {
        fights.remove(fight.a.getUniqueId(), fight);
        fights.remove(fight.b.getUniqueId(), fight);
        fight.live = false;
        unisolate(fight.a);
        unisolate(fight.b);
        if (fight.arena != null) {
            Bukkit.getScheduler().runTaskLater(pvp, () -> pvp.arenas().release(fight.arena), 2L);
        }
    }

    private void toWaiting(Player player) {
        PvpPlayers.Data data = pvp.players().get(player);
        if (data.state != PvpPlayers.State.FFA) return;
        player.teleport(spawn);
        Hub.reset(player);
        pvp.hub().giveItems(player);
    }

    private void isolate(Player self, Player opponent) {
        for (Player other : Bukkit.getOnlinePlayers()) {
            if (!other.equals(self) && !other.equals(opponent)) self.hidePlayer(pvp, other);
        }
        self.showPlayer(pvp, opponent);
    }

    private void unisolate(Player player) {
        if (!player.isOnline()) return;
        for (Player other : Bukkit.getOnlinePlayers()) player.showPlayer(pvp, other);
    }

    int combatTagSeconds() {
        return combatTagSeconds;
    }
}
