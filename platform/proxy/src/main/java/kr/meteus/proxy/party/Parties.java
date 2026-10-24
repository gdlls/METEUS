package kr.meteus.proxy.party;

import com.google.gson.JsonArray;
import com.google.gson.JsonObject;
import java.util.ArrayList;
import java.util.List;
import java.util.Map;
import java.util.Optional;
import java.util.UUID;
import java.util.concurrent.ConcurrentHashMap;
import kr.meteus.common.rank.Rank;

/**
 * Parties, kept by the proxy (a party lives across servers). Rules from the PvP server: the size
 * limit follows the leader's rank, invites expire after 60 s, a public party can be joined by anyone,
 * a password lets someone join without an invite, friendly fire is off unless the leader turns it on.
 */
public final class Parties {
    public static final long INVITE_MS = 60_000;

    public static final class Party {
        public final UUID id = UUID.randomUUID();
        volatile UUID leader;
        final List<UUID> members = new ArrayList<>();
        volatile int maxSize;
        volatile boolean open;
        volatile boolean friendlyFire;
        volatile String password;

        Party(UUID leader, int maxSize, String password) {
            this.leader = leader;
            this.maxSize = maxSize;
            this.password = password;
            members.add(leader);
        }

        public UUID leader() { return leader; }

        public synchronized List<UUID> members() { return List.copyOf(members); }

        public int maxSize() { return maxSize; }

        public boolean open() { return open; }

        public boolean friendlyFire() { return friendlyFire; }

        public boolean hasPassword() { return password != null && !password.isEmpty(); }

        synchronized boolean full() { return members.size() >= maxSize; }

        /** What every backend is told about the party. */
        public synchronized JsonObject toJson(java.util.function.Function<UUID, String> nameLookup) {
            JsonObject json = new JsonObject();
            json.addProperty("id", id.toString());
            json.addProperty("leader", leader.toString());
            JsonArray list = new JsonArray();
            JsonObject names = new JsonObject();
            for (UUID m : members) {
                list.add(m.toString());
                if (nameLookup != null) {
                    names.addProperty(m.toString(), nameLookup.apply(m));
                }
            }
            json.add("members", list);
            json.add("names", names);
            json.addProperty("max", maxSize);
            json.addProperty("open", open);
            json.addProperty("ff", friendlyFire);
            json.addProperty("password", hasPassword());
            return json;
        }

        public synchronized JsonObject toJson() {
            return toJson(null);
        }
    }

    public enum Result { OK, ALREADY_IN_PARTY, NOT_IN_PARTY, NOT_LEADER, FULL, NO_INVITE, NOT_MEMBER, SELF, NO_PARTY, CLOSED, WRONG_PASSWORD }

    private record Invite(UUID party, UUID inviter, long at) {}

    private final Map<UUID, Party> byPlayer = new ConcurrentHashMap<>();
    private final Map<UUID, Map<UUID, Invite>> invites = new ConcurrentHashMap<>();

    /** Every party once (sent to a backend when it links). */
    public java.util.Collection<Party> all() {
        return java.util.Set.copyOf(byPlayer.values());
    }

    public Optional<Party> of(UUID player) {
        return Optional.ofNullable(byPlayer.get(player));
    }

    public static int maxSize(Rank rank) {
        return rank.maxPartyMembers();
    }

    public synchronized Party create(UUID leader, Rank rank, String password) {
        if (byPlayer.containsKey(leader)) return null;
        Party party = new Party(leader, maxSize(rank), password == null || password.isBlank() ? null : password.strip());
        byPlayer.put(leader, party);
        return party;
    }

    public synchronized Result invite(UUID inviter, UUID target) {
        Party party = byPlayer.get(inviter);
        if (party == null) return Result.NOT_IN_PARTY;
        if (!party.leader.equals(inviter)) return Result.NOT_LEADER;
        if (inviter.equals(target)) return Result.SELF;
        if (byPlayer.containsKey(target)) return Result.ALREADY_IN_PARTY;
        if (party.full()) return Result.FULL;
        invites.computeIfAbsent(target, k -> new ConcurrentHashMap<>()).put(inviter, new Invite(party.id, inviter, System.currentTimeMillis()));
        return Result.OK;
    }

    /** Accepts the invite of {@code inviter}, or the newest one when null. */
    public synchronized Result accept(UUID player, UUID inviter) {
        if (byPlayer.containsKey(player)) return Result.ALREADY_IN_PARTY;
        Map<UUID, Invite> mine = invites.get(player);
        if (mine == null || mine.isEmpty()) return Result.NO_INVITE;
        Invite invite = inviter != null ? mine.remove(inviter)
            : mine.values().stream().max((a, b) -> Long.compare(a.at(), b.at())).map(i -> mine.remove(i.inviter())).orElse(null);
        if (invite == null || System.currentTimeMillis() - invite.at() > INVITE_MS) return Result.NO_INVITE;
        Party party = byPlayer.get(invite.inviter());
        if (party == null || !party.id.equals(invite.party())) return Result.NO_PARTY;
        if (party.full()) return Result.FULL;
        join(party, player);
        invites.remove(player);
        return Result.OK;
    }

    public synchronized Result deny(UUID player, UUID inviter) {
        Map<UUID, Invite> mine = invites.get(player);
        if (mine == null) return Result.NO_INVITE;
        Invite removed = inviter != null ? mine.remove(inviter) : null;
        if (inviter == null && !mine.isEmpty()) {
            removed = mine.values().iterator().next();
            mine.remove(removed.inviter());
        }
        return removed == null ? Result.NO_INVITE : Result.OK;
    }

    /** Joins without an invite: the party is public, or the password is right. */
    public synchronized Result join(UUID player, UUID leader, String password) {
        if (byPlayer.containsKey(player)) return Result.ALREADY_IN_PARTY;
        Party party = byPlayer.get(leader);
        if (party == null || !party.leader.equals(leader)) return Result.NO_PARTY;
        boolean passwordOk = party.hasPassword() && party.password.equals(password == null ? "" : password.strip());
        if (!party.open && !passwordOk) return party.hasPassword() ? Result.WRONG_PASSWORD : Result.CLOSED;
        if (party.full()) return Result.FULL;
        join(party, player);
        return Result.OK;
    }

    private void join(Party party, UUID player) {
        synchronized (party) {
            party.members.add(player);
        }
        byPlayer.put(player, party);
    }

    /** Leaves; a leaving leader hands the party to the next member, the last one disbands it. Returns the party (or null). */
    public synchronized Party leave(UUID player) {
        Party party = byPlayer.remove(player);
        if (party == null) return null;
        synchronized (party) {
            party.members.remove(player);
            if (!party.members.isEmpty() && party.leader.equals(player)) party.leader = party.members.getFirst();
        }
        return party;
    }

    public synchronized Result kick(UUID leader, UUID target) {
        Party party = byPlayer.get(leader);
        if (party == null) return Result.NOT_IN_PARTY;
        if (!party.leader.equals(leader)) return Result.NOT_LEADER;
        if (leader.equals(target)) return Result.SELF;
        if (!party.members().contains(target)) return Result.NOT_MEMBER;
        leave(target);
        return Result.OK;
    }

    public synchronized Result transfer(UUID leader, UUID target) {
        Party party = byPlayer.get(leader);
        if (party == null) return Result.NOT_IN_PARTY;
        if (!party.leader.equals(leader)) return Result.NOT_LEADER;
        if (leader.equals(target)) return Result.SELF;
        if (!party.members().contains(target)) return Result.NOT_MEMBER;
        party.leader = target;
        return Result.OK;
    }

    /** Disbands the leader's party; returns its former members. */
    public synchronized List<UUID> disband(UUID leader) {
        Party party = byPlayer.get(leader);
        if (party == null || !party.leader.equals(leader)) return List.of();
        List<UUID> members = party.members();
        members.forEach(byPlayer::remove);
        return members;
    }

    public synchronized Result setOpen(UUID leader, boolean open) {
        Party party = byPlayer.get(leader);
        if (party == null) return Result.NOT_IN_PARTY;
        if (!party.leader.equals(leader)) return Result.NOT_LEADER;
        party.open = open;
        return Result.OK;
    }

    public synchronized Result setFriendlyFire(UUID leader, boolean on) {
        Party party = byPlayer.get(leader);
        if (party == null) return Result.NOT_IN_PARTY;
        if (!party.leader.equals(leader)) return Result.NOT_LEADER;
        party.friendlyFire = on;
        return Result.OK;
    }

    /** Pending invites of a player (inviter ids), newest first; expired ones are dropped. */
    public List<UUID> invitesOf(UUID player) {
        Map<UUID, Invite> mine = invites.get(player);
        if (mine == null) return List.of();
        mine.values().removeIf(i -> System.currentTimeMillis() - i.at() > INVITE_MS);
        return mine.values().stream().sorted((a, b) -> Long.compare(b.at(), a.at())).map(Invite::inviter).toList();
    }

    public synchronized void removePlayer(UUID player) {
        invites.remove(player);
        invites.values().forEach(m -> m.remove(player));
    }
}
