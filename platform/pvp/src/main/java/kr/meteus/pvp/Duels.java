package kr.meteus.pvp;

import java.time.Instant;
import java.util.ArrayDeque;
import java.util.Deque;
import java.util.EnumMap;
import java.util.List;
import java.util.Map;
import java.util.Optional;
import java.util.Set;
import java.util.UUID;
import java.util.concurrent.ConcurrentHashMap;
import kr.meteus.common.Meteus;
import kr.meteus.common.data.StatsRepository;
import kr.meteus.common.text.Messages;
import kr.meteus.core.display.Countdown;
import kr.meteus.core.display.Effects;
import kr.meteus.core.display.Sounds;
import org.bukkit.Bukkit;
import org.bukkit.GameMode;
import org.bukkit.entity.Player;

/**
 * Duels: a ranked queue per kit (two in a queue are matched, one round, rated, one coin for the
 * winner) and friendly invites (first to N rounds, not rated). Rounds start with 3-2-1; the score
 * shows on the sidebar; spectators may watch with /spectate.
 */
final class Duels {
    static final long INVITE_MS = 60_000;

    /** {@code custom} = the inviter's vanilla kit both will use (null for a regular kit). */
    record Invite(UUID from, Kit kit, int rounds, long at, org.bukkit.inventory.ItemStack[] custom, String customName) {}

    static final class Duel {
        final UUID matchId = UUID.randomUUID();
        final Player a;
        final Player b;
        final Kit kit;
        final int rounds;
        final boolean ranked;
        final Arenas.Arena arena;
        final Instant started = Instant.now();
        final Set<UUID> spectators = ConcurrentHashMap.newKeySet();
        /** Vanilla kits of each side (null = the regular kit). */
        org.bukkit.inventory.ItemStack[] loadoutA;
        org.bukkit.inventory.ItemStack[] loadoutB;
        String loadoutName;
        int scoreA;
        int scoreB;
        volatile boolean live;
        volatile boolean over;

        Duel(Player a, Player b, Kit kit, int rounds, boolean ranked, Arenas.Arena arena) {
            this.a = a;
            this.b = b;
            this.kit = kit;
            this.rounds = rounds;
            this.ranked = ranked;
            this.arena = arena;
        }

        Player opponent(Player p) {
            return p.equals(a) ? b : a;
        }

        int score(Player p) {
            return p.equals(a) ? scoreA : scoreB;
        }
    }

    private final MeteusPvp pvp;
    private final Map<Kit, Deque<UUID>> queues = new EnumMap<>(Kit.class);
    private final Map<UUID, Duel> duels = new ConcurrentHashMap<>();
    private final Map<UUID, Duel> watching = new ConcurrentHashMap<>();
    private final Map<UUID, Map<UUID, Invite>> invites = new ConcurrentHashMap<>();

    Duels(MeteusPvp pvp) {
        this.pvp = pvp;
        for (Kit kit : Kit.values()) queues.put(kit, new ArrayDeque<>());
    }

    Duel duel(Player p) {
        return duels.get(p.getUniqueId());
    }

    Duel watched(Player p) {
        return watching.get(p.getUniqueId());
    }

    synchronized int queued(Kit kit) {
        return queues.get(kit).size();
    }

    int playing(Kit kit) {
        return (int) duels.values().stream().filter(d -> d.kit == kit).count();
    }

    synchronized Optional<Kit> queueOf(Player player) {
        return queues.entrySet().stream().filter(e -> e.getValue().contains(player.getUniqueId())).map(Map.Entry::getKey).findFirst();
    }

    // ---- ranked queue ------------------------------------------------------------------------------

    /** Joins (or, if already in it, leaves) the ranked queue of a kit. */
    void toggleQueue(Player player, Kit kit) {
        PvpPlayers.Data data = pvp.players().get(player);
        if (duels.containsKey(player.getUniqueId()) || pvp.ffa().fight(player) != null || pvp.partyFights().busy(player)) {
            player.sendMessage(pvp.msg("queue.busy"));
            return;
        }
        Player opponent = null;
        synchronized (this) {
            Deque<UUID> queue = queues.get(kit);
            if (queue.remove(player.getUniqueId())) {
                data.state = PvpPlayers.State.HUB;
                player.sendMessage(pvp.msg("queue.left", Messages.arg("kit", kit.display())));
                Sounds.queueLeave(player);
                return;
            }
            queues.values().forEach(q -> q.remove(player.getUniqueId()));
            while (!queue.isEmpty() && opponent == null) {
                Player waiting = Bukkit.getPlayer(queue.poll());
                if (waiting != null && waiting.isOnline() && !duels.containsKey(waiting.getUniqueId())) opponent = waiting;
            }
            if (opponent == null) {
                queue.add(player.getUniqueId());
                if (data.state != PvpPlayers.State.FFA) data.state = PvpPlayers.State.QUEUE;
                player.sendMessage(pvp.msg("queue.joined", Messages.arg("kit", kit.display()), Messages.arg("count", queue.size())));
                Sounds.queueJoin(player);
                return;
            }
        }
        start(opponent, player, kit, 1, true);
    }

    void leaveQueue(Player player, boolean silent) {
        boolean left;
        synchronized (this) {
            left = false;
            for (Deque<UUID> q : queues.values()) left |= q.remove(player.getUniqueId());
            left |= customQueue.removeIf(e -> e.uuid().equals(player.getUniqueId()));
        }
        if (left) {
            pvp.players().find(player.getUniqueId()).ifPresent(d -> { if (d.state == PvpPlayers.State.QUEUE) d.state = PvpPlayers.State.HUB; });
            if (!silent) {
                player.sendMessage(pvp.msg("queue.left-all"));
                Sounds.queueLeave(player);
            }
        }
    }

    // ---- vanilla kit queue (unrated; each fighter brings their own kit) --------------------------------------

    private record CustomEntry(UUID uuid, org.bukkit.inventory.ItemStack[] loadout, String name) {}

    private final Deque<CustomEntry> customQueue = new ArrayDeque<>();

    synchronized int customQueued() {
        return customQueue.size();
    }

    void toggleCustomQueue(Player player, org.bukkit.inventory.ItemStack[] loadout, String name) {
        if (duels.containsKey(player.getUniqueId()) || pvp.ffa().fight(player) != null || pvp.partyFights().busy(player)) {
            player.sendMessage(pvp.msg("queue.busy"));
            return;
        }
        CustomEntry opponent = null;
        synchronized (this) {
            if (customQueue.removeIf(e -> e.uuid().equals(player.getUniqueId()))) {
                player.sendMessage(pvp.msg("queue.left", Messages.arg("kit", "바닐라 킷")));
                Sounds.queueLeave(player);
                return;
            }
            queues.values().forEach(q -> q.remove(player.getUniqueId()));
            while (!customQueue.isEmpty() && opponent == null) {
                CustomEntry e = customQueue.poll();
                Player waiting = Bukkit.getPlayer(e.uuid());
                if (waiting != null && waiting.isOnline() && !duels.containsKey(e.uuid())) opponent = e;
            }
            if (opponent == null) {
                customQueue.add(new CustomEntry(player.getUniqueId(), loadout, name));
                player.sendMessage(pvp.msg("queue.joined", Messages.arg("kit", "바닐라 킷 (" + name + ")"), Messages.arg("count", customQueue.size())));
                Sounds.queueJoin(player);
                return;
            }
        }
        start(Bukkit.getPlayer(opponent.uuid()), player, Kit.VANILLA, 1, false, opponent.loadout(), loadout, "바닐라 킷");
    }

    // ---- invites (friendly) ---------------------------------------------------------------------------

    void invite(Player from, Player to, Kit kit, int rounds) {
        invite(from, to, kit, rounds, null, null);
    }

    void invite(Player from, Player to, Kit kit, int rounds, org.bukkit.inventory.ItemStack[] custom, String customName) {
        if (from.equals(to)) {
            from.sendMessage(pvp.msg("invite.self"));
            return;
        }
        if (duels.containsKey(from.getUniqueId()) || duels.containsKey(to.getUniqueId())
            || pvp.partyFights().busy(from) || pvp.partyFights().busy(to)) {
            from.sendMessage(pvp.msg("invite.busy", Messages.arg("name", to.getName())));
            return;
        }
        invites.computeIfAbsent(to.getUniqueId(), k -> new ConcurrentHashMap<>())
            .put(from.getUniqueId(), new Invite(from.getUniqueId(), kit, rounds, System.currentTimeMillis(), custom, customName));
        String kitName = custom != null ? customName : kit.display();
        from.sendMessage(pvp.msg("invite.sent", Messages.arg("name", to.getName()), Messages.arg("kit", kitName), Messages.arg("rounds", rounds)));
        to.sendMessage(pvp.msg("invite.received", Messages.arg("name", from.getName()), Messages.arg("kit", kitName),
            Messages.arg("rounds", rounds), Messages.click("accept", "/duel accept " + from.getName()),
            Messages.click("deny", "/duel deny " + from.getName())));
        Sounds.inviteSent(from);
        Sounds.inviteReceived(to);
    }

    void accept(Player player, Player from) {
        Invite invite = take(player, from);
        if (invite == null) {
            player.sendMessage(pvp.msg("invite.none", Messages.arg("name", from.getName())));
            return;
        }
        if (duels.containsKey(from.getUniqueId()) || duels.containsKey(player.getUniqueId())
            || pvp.partyFights().busy(from) || pvp.partyFights().busy(player)) {
            player.sendMessage(pvp.msg("invite.busy", Messages.arg("name", from.getName())));
            return;
        }
        start(from, player, invite.kit(), invite.rounds(), false, invite.custom(), invite.custom(), invite.customName());
    }

    void deny(Player player, Player from) {
        if (take(player, from) == null) {
            player.sendMessage(pvp.msg("invite.none", Messages.arg("name", from.getName())));
            return;
        }
        player.sendMessage(pvp.msg("invite.denied", Messages.arg("name", from.getName())));
        from.sendMessage(pvp.msg("invite.was-denied", Messages.arg("name", player.getName())));
    }

    private Invite take(Player to, Player from) {
        Map<UUID, Invite> mine = invites.get(to.getUniqueId());
        Invite invite = mine == null ? null : mine.remove(from.getUniqueId());
        return invite == null || System.currentTimeMillis() - invite.at() > INVITE_MS ? null : invite;
    }

    // ---- the duel ---------------------------------------------------------------------------------------

    private void start(Player a, Player b, Kit kit, int rounds, boolean ranked) {
        start(a, b, kit, rounds, ranked, null, null, null);
    }

    private void start(Player a, Player b, Kit kit, int rounds, boolean ranked, org.bukkit.inventory.ItemStack[] loadoutA,
                       org.bukkit.inventory.ItemStack[] loadoutB, String loadoutName) {
        leaveQueue(a, true);
        leaveQueue(b, true);
        pvp.ffa().left(a);
        pvp.ffa().left(b);
        Duel duel = new Duel(a, b, kit, rounds, ranked, pvp.arenas().lease(kit));
        duel.loadoutA = loadoutA;
        duel.loadoutB = loadoutB;
        duel.loadoutName = loadoutName;
        duels.put(a.getUniqueId(), duel);
        duels.put(b.getUniqueId(), duel);
        for (Player p : List.of(a, b)) {
            pvp.players().get(p).state = PvpPlayers.State.DUEL;
            p.sendMessage(pvp.msg("duel.card", Messages.arg("opponent", duel.opponent(p).getName()),
                Messages.arg("kit", loadoutName != null ? loadoutName : kit.display()),
                Messages.arg("rounds", rounds), Messages.arg("type", ranked ? "랭크" : "친선")));
            Sounds.matchFound(p);
        }
        round(duel);
    }

    private void round(Duel duel) {
        duel.live = false;
        for (Player p : List.of(duel.a, duel.b)) {
            p.teleport(p.equals(duel.a) ? duel.arena.spawn1() : duel.arena.spawn2());
            Hub.reset(p);
            p.setGameMode(GameMode.ADVENTURE);
            var loadout = p.equals(duel.a) ? duel.loadoutA : duel.loadoutB;
            if (loadout != null) CustomKits.apply(p, loadout);
            else duel.kit.apply(p, pvp.players().get(p).layout(duel.kit));
        }
        Countdown.start(List.of(duel.a, duel.b), 3, () -> {
            if (duel.over) return;
            duel.live = true;
            for (Player p : List.of(duel.a, duel.b)) if (p.isOnline()) p.setGameMode(GameMode.SURVIVAL);
        }, () -> {
            if (duel.over) return;
            Player stayed = duel.a.isOnline() ? duel.a : duel.b.isOnline() ? duel.b : null;
            finish(duel, stayed, stayed == null ? null : duel.opponent(stayed), true);
        });
    }

    /** A round loss (death, or falling off the sumo platform). */
    void died(Player loser) {
        Duel duel = duels.get(loser.getUniqueId());
        if (duel == null || !duel.live || duel.over) return;
        duel.live = false;
        Player winner = duel.opponent(loser);
        if (winner.equals(duel.a)) duel.scoreA++;
        else duel.scoreB++;
        if (duel.score(winner) >= duel.rounds) {
            finish(duel, winner, loser, false);
            return;
        }
        String score = duel.scoreA + " - " + duel.scoreB;
        for (Player p : List.of(duel.a, duel.b)) {
            p.sendMessage(pvp.msg("duel.round", Messages.arg("score", score)));
            Sounds.roundScore(p);
        }
        Bukkit.getScheduler().runTaskLater(pvp, () -> {
            if (!duel.over && duel.a.isOnline() && duel.b.isOnline()) round(duel);
        }, 40L);
    }

    /** A duelist left: the other wins (a ranked result counts; that is the rule against rage-quitting). */
    void left(Player leaver) {
        leaveQueue(leaver, true);
        invites.remove(leaver.getUniqueId());
        invites.values().forEach(m -> m.remove(leaver.getUniqueId()));
        Duel watched = watching.remove(leaver.getUniqueId());
        if (watched != null) watched.spectators.remove(leaver.getUniqueId());
        Duel duel = duels.get(leaver.getUniqueId());
        if (duel == null || duel.over) return;
        Player winner = duel.opponent(leaver);
        finish(duel, winner.isOnline() ? winner : null, leaver, !duel.live && duel.scoreA + duel.scoreB == 0);
    }

    /** Ends the duel; {@code void_} = nobody fought (aborted before the first round), no result is kept. */
    private void finish(Duel duel, Player winner, Player loser, boolean void_) {
        if (duel.over) return;
        duel.over = true;
        duel.live = false;
        if (!void_ && winner != null && loser != null) {
            PvpPlayers players = pvp.players();
            PvpPlayers.Data w = players.get(winner);
            PvpPlayers.Data l = players.find(loser.getUniqueId()).orElse(null);
            int[] elo = duel.ranked && l != null ? players.rate(w, l, duel.kit) : null;
            var wc = PvpPlayers.join(players.kill(w), players.duelResult(w, true));
            var lc = l == null ? List.<StatsRepository.Counter>of() : PvpPlayers.join(players.death(l), players.duelResult(l, false));
            long coins = duel.ranked ? 1 : 0;
            String mode = duel.ranked ? "pvp:ranked" : duel.loadoutA != null ? "pvp:custom" : "pvp:duel";
            pvp.core().matches().record(new StatsRepository.Match(duel.matchId, mode, duel.loadoutA != null ? "pvp:custom" : duel.kit.mode(),
                Meteus.instance(), duel.started, Instant.now(),
                "{\"kit\":\"" + duel.kit.id() + "\",\"rounds\":" + duel.rounds + ",\"score\":[" + duel.score(winner) + "," + duel.score(loser) + "]}",
                List.of(PvpPlayers.participant(winner.getUniqueId(), 1, duel.ranked ? duel.kit : null, elo, true, true, wc, coins),
                    PvpPlayers.participant(loser.getUniqueId(), 2, duel.ranked ? duel.kit : null, elo, false, false, lc, 0))));
            String score = duel.score(winner) + " - " + duel.score(loser);
            if (duel.ranked) {
                winner.sendMessage(pvp.msg("duel.won-ranked", Messages.arg("kit", duel.kit.display()), Messages.arg("before", elo[0]),
                    Messages.arg("after", elo[1]), Messages.arg("coins", coins)));
                if (loser.isOnline()) loser.sendMessage(pvp.msg("duel.lost-ranked", Messages.arg("kit", duel.kit.display()),
                    Messages.arg("before", elo[2]), Messages.arg("after", elo[3])));
            } else {
                winner.sendMessage(pvp.msg("duel.won-friendly"));
                if (loser.isOnline()) loser.sendMessage(pvp.msg("duel.lost-friendly"));
            }
            Bukkit.getScheduler().runTaskLater(pvp, () -> {
                if (winner.isOnline()) {
                    Effects.victory(winner, "점수: " + score);
                    pvp.core().cosmetics().celebrate(winner);
                }
                if (loser.isOnline()) Effects.defeat(loser, "점수: " + score);
            }, 5L);
        }
        // Everyone leaves the arena after a short look at the result.
        Bukkit.getScheduler().runTaskLater(pvp, () -> {
            for (Player p : List.of(duel.a, duel.b)) {
                duels.remove(p.getUniqueId(), duel);
                if (p.isOnline() && duel.arena.world().equals(p.getWorld())) pvp.hub().send(p);
            }
            for (UUID s : duel.spectators) {
                watching.remove(s);
                Player spectator = Bukkit.getPlayer(s);
                if (spectator != null) pvp.hub().send(spectator);
            }
            pvp.arenas().release(duel.arena);
        }, 60L);
    }

    // ---- spectating -------------------------------------------------------------------------------------

    void spectate(Player spectator, Player target) {
        Duel duel = duels.get(target.getUniqueId());
        if (duel == null || duel.over) {
            spectator.sendMessage(pvp.msg("spectate.none"));
            return;
        }
        if (duels.containsKey(spectator.getUniqueId()) || pvp.partyFights().busy(spectator)) {
            spectator.sendMessage(pvp.msg("queue.busy"));
            return;
        }
        leaveQueue(spectator, true);
        pvp.ffa().left(spectator);
        pvp.players().get(spectator).state = PvpPlayers.State.SPECTATE;
        duel.spectators.add(spectator.getUniqueId());
        watching.put(spectator.getUniqueId(), duel);
        Hub.reset(spectator);
        spectator.setGameMode(GameMode.SPECTATOR);
        spectator.teleport(target.getLocation().add(0, 3, 0));
        spectator.sendMessage(pvp.msg("spectate.started", Messages.arg("name", target.getName())));
    }

    void stopSpectating(Player spectator) {
        Duel duel = watching.remove(spectator.getUniqueId());
        if (duel != null) duel.spectators.remove(spectator.getUniqueId());
        pvp.hub().send(spectator);
    }
}
