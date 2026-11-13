package com.meteus.social;

import com.meteus.data.Database;
import com.meteus.util.Text;
import net.kyori.adventure.text.Component;
import org.bukkit.Bukkit;
import org.bukkit.OfflinePlayer;
import org.bukkit.Sound;
import org.bukkit.entity.Player;

import java.sql.Connection;
import java.sql.PreparedStatement;
import java.sql.ResultSet;
import java.sql.SQLException;
import java.util.ArrayList;
import java.util.Comparator;
import java.util.HashSet;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.UUID;
import java.util.concurrent.ConcurrentHashMap;

/**
 * 친구 시스템.
 *
 * <p>관계는 전부 SQLite 에 영구 저장하고, 접속 중인 플레이어의 관계만 메모리 캐시로 들고 있다.
 * (친구 목록 GUI 는 매 클릭마다 DB 를 때리지 않는다.)</p>
 *
 * <p>핵심 동작</p>
 * <ul>
 *   <li><b>맞요청 자동 수락</b>: A→B 요청이 대기 중일 때 B 가 A 에게 요청하면 그 자리에서 친구 성립.</li>
 *   <li><b>차단 연동</b>: 한쪽이라도 차단 관계면 요청·수락 모두 불가.</li>
 *   <li>요청은 오프라인 상태에서도 저장되어 상대가 접속했을 때 그대로 보인다.</li>
 * </ul>
 */
public final class FriendService {

    /** 친구 1명. name 은 오프라인 표시용으로 DB 에 함께 보관한다. */
    public record Friend(UUID uuid, String name, long since) {}

    /** 대기 중인 친구 요청 1건. */
    public record Request(UUID uuid, String name, long ts) {}

    /** METEUS: one player's relations as read from storage (blocks null when there are none). */
    public record Snapshot(Map<UUID, Friend> friends, Map<UUID, Request> incoming,
                           Map<UUID, Request> outgoing, Map<UUID, Friend> blocks) {}

    public enum Status {
        OK, MUTUAL, SELF, NOT_FOUND, ALREADY_FRIENDS, BLOCKED,
        ALREADY_REQUESTED, NO_REQUEST, FRIEND_LIMIT, REQUEST_LIMIT, NOT_BLOCKED;

        public boolean success() {
            return this == OK || this == MUTUAL;
        }
    }

    public record Outcome(Status status, String target) {
        public boolean success() { return status.success(); }
    }

    private final Database db;
    private final SocialConfig config;

    /** uuid → (친구 uuid → Friend) */
    private final Map<UUID, Map<UUID, Friend>> friends = new ConcurrentHashMap<>();
    /** 받은 요청: to → (from → Request) */
    private final Map<UUID, Map<UUID, Request>> incoming = new ConcurrentHashMap<>();
    /** 보낸 요청: from → (to → Request) */
    private final Map<UUID, Map<UUID, Request>> outgoing = new ConcurrentHashMap<>();
    /** 내가 차단한 대상: me → (blocked → Friend(ts=차단시각)) */
    private final Map<UUID, Map<UUID, Friend>> blocks = new ConcurrentHashMap<>();
    private final java.util.concurrent.atomic.AtomicInteger activeBlockCount = new java.util.concurrent.atomic.AtomicInteger(0);
    private final Set<UUID> loaded = ConcurrentHashMap.newKeySet();
    /** 접속 로드와 퇴장이 겹치면 늦게 끝난 로드가 캐시를 다시 채우지 못하게 한다. */
    private final ConcurrentHashMap<UUID, Long> loadEpoch = new ConcurrentHashMap<>();
    /** 로드가 읽는 동안 생긴 친구/요청/차단 변경. 발행 시 그 메모리 값이 스냅샷을 이긴다. */
    private final ConcurrentHashMap<UUID, Long> mutationStamp = new ConcurrentHashMap<>();
    private final ConcurrentHashMap<UUID, Set<UUID>> suppressedFriends = new ConcurrentHashMap<>();
    private final ConcurrentHashMap<UUID, Set<UUID>> suppressedIncoming = new ConcurrentHashMap<>();
    private final ConcurrentHashMap<UUID, Set<UUID>> suppressedOutgoing = new ConcurrentHashMap<>();
    private final ConcurrentHashMap<UUID, Set<UUID>> suppressedBlocks = new ConcurrentHashMap<>();
    private final Object loadPublishLock = new Object();
    /**
     * 캐시 발행 직전에 호출된다. 운영에서는 null.
     * 테스트가 로드와 퇴장 순서를 고정할 때만 넣는다.
     */
    public static volatile Runnable beforeCachePublish;
    /** 운영에서는 null. 테스트가 바뀐 닉네임의 UUID 를 고정할 때만 넣는다. */
    public static volatile java.util.function.Function<String, UUID> resolveUuidOverride;

    public FriendService(Database db, SocialConfig config) {
        this.db = db;
        this.config = config;
    }

    // ------------------------------------------------------------------
    // 로드 / 언로드
    // ------------------------------------------------------------------

    /**
     * 접속 시 1회 호출(비동기 pre-login 스레드). 관계 전체를 캐시로 올린다.
     * 실패하면 캐시를 비우고 loaded 표시를 되돌려 다음 접속에서 재시도한다.
     */
    public void load(UUID uuid, String name) {
        load(uuid, name, false);
    }

    /**
     * METEUS: the proxy or another server changed this player's relations: read them again (database
     * thread). Only for players whose relations are cached here.
     */
    public void refresh(UUID uuid) {
        if (uuid != null && loaded.contains(uuid)) load(uuid, null, true);
    }

    private void load(UUID uuid, String name, boolean force) {
        if (uuid == null) return;
        final long ticket;
        final long mutSeen;
        synchronized (loadPublishLock) {
            if (force ? !loaded.contains(uuid) : loaded.contains(uuid)) return;
            ticket = loadEpoch.merge(uuid, 1L, Long::sum);
            mutSeen = mutationStamp.getOrDefault(uuid, 0L);
        }
        try {
            long expireBefore = System.currentTimeMillis() - config.friendRequestExpireHours() * 3_600_000L;

            // METEUS start - on the network the relations live in the shared tables (proxy and every server)
            Snapshot snapshot = db.dialect() == Database.Dialect.POSTGRES
                    ? com.meteus.platform.NetworkFriends.load(db, uuid, expireBefore, this::deleteRequest)
                    : loadLocal(uuid, expireBefore);
            Map<UUID, Friend> f = snapshot.friends();
            Map<UUID, Request> in = snapshot.incoming();
            Map<UUID, Request> out = snapshot.outgoing();
            Map<UUID, Friend> b = snapshot.blocks();
            // METEUS end
            Runnable hook = beforeCachePublish;
            if (hook != null) hook.run();
            synchronized (loadPublishLock) {
                Long current = loadEpoch.get(uuid);
                if (current == null || current.longValue() != ticket) return;
                long mutNow = mutationStamp.getOrDefault(uuid, 0L);
                if (mutNow != mutSeen) {
                    mergeAbsent(friends, uuid, f, suppressedFriends.get(uuid));
                    mergeAbsent(incoming, uuid, in, suppressedIncoming.get(uuid));
                    mergeAbsent(outgoing, uuid, out, suppressedOutgoing.get(uuid));
                    mergeBlocks(uuid, b);
                    clearSuppressions(uuid);
                } else {
                    friends.put(uuid, f);
                    incoming.put(uuid, in);
                    outgoing.put(uuid, out);
                    replaceBlocks(uuid, b);
                }
                loaded.add(uuid);
            }
        } catch (Throwable t) {
            synchronized (loadPublishLock) {
                Long current = loadEpoch.get(uuid);
                if (current != null && current.longValue() == ticket) loaded.remove(uuid);
            }
            throw new IllegalStateException("친구 데이터 로드 실패: " + uuid, t);
        }
    }

    /** METEUS: the plugin's own SQLite tables (its test suites); moved out of load unchanged. */
    private Snapshot loadLocal(UUID uuid, long expireBefore) throws SQLException {
        Map<UUID, Friend> f = new ConcurrentHashMap<>();
        try (Connection conn = db.getConnection();
             PreparedStatement ps = conn.prepareStatement(
                     "SELECT uuid_a, uuid_b, name_a, name_b, since FROM friend_links WHERE uuid_a = ? OR uuid_b = ?")) {
            ps.setString(1, uuid.toString());
            ps.setString(2, uuid.toString());
            try (ResultSet rs = ps.executeQuery()) {
                while (rs.next()) {
                    boolean selfIsA = uuid.toString().equals(rs.getString("uuid_a"));
                    UUID other = UUID.fromString(selfIsA ? rs.getString("uuid_b") : rs.getString("uuid_a"));
                    String otherName = selfIsA ? rs.getString("name_b") : rs.getString("name_a");
                    f.put(other, new Friend(other, otherName == null ? "알 수 없음" : otherName, rs.getLong("since")));
                }
            }
        }

        Map<UUID, Request> in = new ConcurrentHashMap<>();
        List<UUID> expired = new ArrayList<>();
        try (Connection conn = db.getConnection();
             PreparedStatement ps = conn.prepareStatement(
                     "SELECT from_uuid, from_name, ts FROM friend_requests WHERE to_uuid = ?")) {
            ps.setString(1, uuid.toString());
            try (ResultSet rs = ps.executeQuery()) {
                while (rs.next()) {
                    UUID from = UUID.fromString(rs.getString("from_uuid"));
                    long ts = rs.getLong("ts");
                    if (ts < expireBefore) {
                        expired.add(from);
                        continue;
                    }
                    String fromName = rs.getString("from_name");
                    in.put(from, new Request(from, fromName == null ? "알 수 없음" : fromName, ts));
                }
            }
        }
        // 만료된 요청은 (from -> uuid) 방향 행을 지워야 한다. 인자를 뒤집으면
        // 반대 방향의 살아 있는 요청이 대신 삭제되어 요청이 영구히 사라진다.
        for (UUID from : expired) deleteRequest(from, uuid);

        Map<UUID, Request> out = new ConcurrentHashMap<>();
        List<UUID> expiredOut = new ArrayList<>();
        try (Connection conn = db.getConnection();
             PreparedStatement ps = conn.prepareStatement(
                     "SELECT to_uuid, to_name, ts FROM friend_requests WHERE from_uuid = ?")) {
            ps.setString(1, uuid.toString());
            try (ResultSet rs = ps.executeQuery()) {
                while (rs.next()) {
                    UUID to = UUID.fromString(rs.getString("to_uuid"));
                    long ts = rs.getLong("ts");
                    if (ts < expireBefore) {
                        expiredOut.add(to);
                        continue;
                    }
                    String toName = rs.getString("to_name");
                    out.put(to, new Request(to, toName == null ? "알 수 없음" : toName, ts));
                }
            }
        }
        for (UUID to : expiredOut) deleteRequest(uuid, to);

        Map<UUID, Friend> b = null;
        try (Connection conn = db.getConnection();
             PreparedStatement ps = conn.prepareStatement(
                     "SELECT blocked_uuid, blocked_name, ts FROM player_blocks WHERE uuid = ?")) {
            ps.setString(1, uuid.toString());
            try (ResultSet rs = ps.executeQuery()) {
                while (rs.next()) {
                    if (b == null) b = new ConcurrentHashMap<>();
                    UUID blocked = UUID.fromString(rs.getString("blocked_uuid"));
                    String blockedName = rs.getString("blocked_name");
                    b.put(blocked, new Friend(blocked, blockedName == null ? "알 수 없음" : blockedName, rs.getLong("ts")));
                }
            }
        }
        return new Snapshot(f, in, out, b);
    }

    private void bumpMutation(UUID uuid) {
        if (uuid != null) mutationStamp.merge(uuid, 1L, Long::sum);
    }

    private void suppress(ConcurrentHashMap<UUID, Set<UUID>> table, UUID owner, UUID other) {
        if (owner == null || other == null) return;
        table.computeIfAbsent(owner, k -> ConcurrentHashMap.newKeySet()).add(other);
        bumpMutation(owner);
    }

    private void unsuppress(ConcurrentHashMap<UUID, Set<UUID>> table, UUID owner, UUID other) {
        if (owner == null || other == null) return;
        Set<UUID> set = table.get(owner);
        if (set != null) set.remove(other);
    }

    private void clearSuppressions(UUID uuid) {
        suppressedFriends.remove(uuid);
        suppressedIncoming.remove(uuid);
        suppressedOutgoing.remove(uuid);
        suppressedBlocks.remove(uuid);
    }

    /** 메모리에 있는 변경은 유지하고, DB 스냅샷에서 아직 없는 키만 채운다. 호출부는 락을 잡고 있어야 한다. */
    private <T> void mergeAbsent(Map<UUID, Map<UUID, T>> cache, UUID uuid, Map<UUID, T> fromDb, Set<UUID> suppressed) {
        Map<UUID, T> memory = cache.get(uuid);
        if (memory == null) {
            Map<UUID, T> copy = new ConcurrentHashMap<>();
            if (fromDb != null) {
                for (Map.Entry<UUID, T> e : fromDb.entrySet()) {
                    if (suppressed != null && suppressed.contains(e.getKey())) continue;
                    copy.put(e.getKey(), e.getValue());
                }
            }
            if (!copy.isEmpty()) cache.put(uuid, copy);
            return;
        }
        if (fromDb != null) {
            for (Map.Entry<UUID, T> e : fromDb.entrySet()) {
                if (suppressed != null && suppressed.contains(e.getKey())) continue;
                memory.putIfAbsent(e.getKey(), e.getValue());
            }
        }
        if (suppressed != null) {
            for (UUID id : suppressed) memory.remove(id);
        }
    }

    private void mergeBlocks(UUID uuid, Map<UUID, Friend> fromDb) {
        Set<UUID> suppressed = suppressedBlocks.get(uuid);
        Map<UUID, Friend> memory = blocks.get(uuid);
        if (memory == null) {
            Map<UUID, Friend> copy = new ConcurrentHashMap<>();
            if (fromDb != null) {
                for (Map.Entry<UUID, Friend> e : fromDb.entrySet()) {
                    if (suppressed != null && suppressed.contains(e.getKey())) continue;
                    copy.put(e.getKey(), e.getValue());
                }
            }
            replaceBlocks(uuid, copy.isEmpty() ? null : copy);
            return;
        }
        int before = memory.size();
        if (fromDb != null) {
            for (Map.Entry<UUID, Friend> e : fromDb.entrySet()) {
                if (suppressed != null && suppressed.contains(e.getKey())) continue;
                memory.putIfAbsent(e.getKey(), e.getValue());
            }
        }
        if (suppressed != null) {
            for (UUID id : suppressed) memory.remove(id);
        }
        int delta = memory.size() - before;
        if (delta != 0) activeBlockCount.addAndGet(delta);
    }

    /** 이미 세어 둔 차단 맵을 새 스냅샷으로 바꾼다. 호출부는 loadPublishLock 을 잡고 있어야 한다. */
    private void replaceBlocks(UUID uuid, Map<UUID, Friend> next) {
        int newSize = (next == null || next.isEmpty()) ? 0 : next.size();
        Map<UUID, Friend> prev = newSize == 0 ? blocks.remove(uuid) : blocks.put(uuid, next);
        int oldSize = prev == null ? 0 : prev.size();
        int delta = newSize - oldSize;
        if (delta != 0) activeBlockCount.addAndGet(delta);
    }

    public boolean isLoaded(UUID uuid) {
        return uuid != null && loaded.contains(uuid);
    }

    /** 접속 종료 시 캐시 정리. 저장은 각 변경 시점에 이미 비동기로 끝났다. */
    public void unload(UUID uuid) {
        if (uuid == null) return;
        synchronized (loadPublishLock) {
            loadEpoch.merge(uuid, 1L, Long::sum);
            loaded.remove(uuid);
            friends.remove(uuid);
            incoming.remove(uuid);
            outgoing.remove(uuid);
            Map<UUID, Friend> removedBlocks = blocks.remove(uuid);
            if (removedBlocks != null && !removedBlocks.isEmpty()) {
                activeBlockCount.addAndGet(-removedBlocks.size());
            }
        }
    }

    /** 캐시가 비어 있으면(리로드·이상 종료 등) 같은 스레드에서 즉시 복구한다. */
    private void ensureLoaded(UUID uuid, String fallbackName) {
        if (uuid == null || loaded.contains(uuid)) return;
        try {
            load(uuid, fallbackName);
        } catch (Throwable ignored) {
            // 로드 실패 시 빈 캐시라도 유지해 NPE 를 막는다.
            friends.computeIfAbsent(uuid, k -> new ConcurrentHashMap<>());
            incoming.computeIfAbsent(uuid, k -> new ConcurrentHashMap<>());
            outgoing.computeIfAbsent(uuid, k -> new ConcurrentHashMap<>());
            // blocks 는 차단자가 없는 99% 사용자에 대해 null 유지 (0 allocation)
        }
    }

    // ------------------------------------------------------------------
    // 조회
    // ------------------------------------------------------------------

    public boolean areFriends(UUID a, UUID b) {
        if (a == null || b == null || a.equals(b)) return false;
        Map<UUID, Friend> m = friends.get(a);
        return m != null && m.containsKey(b);
    }

    /** 접속 중인 친구 우선, 그다음 이름순. */
    public List<Friend> friendsOf(UUID uuid) {
        Map<UUID, Friend> m = friends.get(uuid);
        if (m == null || m.isEmpty()) return List.of();
        List<Friend> list = new ArrayList<>(m.values());
        list.sort(Comparator
                .comparingInt((Friend f) -> Bukkit.getPlayer(f.uuid()) != null ? 0 : 1)
                .thenComparing(f -> f.name() == null ? "" : f.name().toLowerCase(java.util.Locale.ROOT)));
        return list;
    }

    public List<Request> incomingOf(UUID uuid) {
        Map<UUID, Request> m = incoming.get(uuid);
        if (m == null || m.isEmpty()) return List.of();
        List<Request> list = new ArrayList<>(m.values());
        list.sort(Comparator.comparingLong(Request::ts).reversed());
        return list;
    }

    public List<Request> outgoingOf(UUID uuid) {
        Map<UUID, Request> m = outgoing.get(uuid);
        if (m == null || m.isEmpty()) return List.of();
        List<Request> list = new ArrayList<>(m.values());
        list.sort(Comparator.comparingLong(Request::ts).reversed());
        return list;
    }

    public List<Friend> blocksOf(UUID uuid) {
        Map<UUID, Friend> m = blocks.get(uuid);
        if (m == null || m.isEmpty()) return List.of();
        List<Friend> list = new ArrayList<>(m.values());
        list.sort(Comparator.comparingLong(Friend::since).reversed());
        return list;
    }

    public List<Player> onlineFriendsOf(UUID uuid) {
        Map<UUID, Friend> m = friends.get(uuid);
        if (m == null || m.isEmpty()) return List.of();
        List<Player> out = new ArrayList<>(m.size());
        for (UUID id : m.keySet()) {
            Player p = Bukkit.getPlayer(id);
            if (p != null && p.isOnline()) out.add(p);
        }
        return out;
    }

    public int friendCount(UUID uuid) {
        Map<UUID, Friend> m = friends.get(uuid);
        return m == null ? 0 : m.size();
    }

    public int outgoingCount(UUID uuid) {
        Map<UUID, Request> m = outgoing.get(uuid);
        return m == null ? 0 : m.size();
    }

    /** 한쪽이라도 차단한 관계인지. 상대 캐시가 없으면 DB 로 확인한다. */
    public boolean isBlockedEither(UUID a, UUID b) {
        if (a == null || b == null) return false;
        if (a.equals(b)) return false;
        if (loaded.contains(a) && loaded.contains(b)) {
            Map<UUID, Friend> ma = blocks.get(a);
            Map<UUID, Friend> mb = blocks.get(b);
            return (ma != null && ma.containsKey(b)) || (mb != null && mb.containsKey(a));
        }
        return blockedInDb(a, b);
    }

    /**
     * {@code owner} 가 {@code target} 을 차단했는지(단방향).
     *
     * <p>채팅/귓속말 필터는 이 방향만 본다 — 차단한 사람에게만 상대 말이 안 보이고,
     * 상대는 차단당한 사실을 알 수 없이 평소처럼 말할 수 있다(일반적인 /ignore 동작).
     * 대기 스레드(채팅)에서도 호출되므로 캐시 우선 + DB 폴백으로 처리한다.</p>
     */
    public boolean hasBlocked(UUID owner, UUID target) {
        if (owner == null || target == null || owner.equals(target)) return false;
        if (loaded.contains(owner)) {
            Map<UUID, Friend> m = blocks.get(owner);
            return m != null && m.containsKey(target);
        }
        return blockedOneWayInDb(owner, target);
    }

    public Map<UUID, Friend> blocksOfRaw(UUID uuid) {
        return blocks.get(uuid);
    }

    private boolean blockedOneWayInDb(UUID owner, UUID target) {
        if (db.dialect() == Database.Dialect.POSTGRES) return com.meteus.platform.NetworkFriends.blocked(db, owner, target, false); // METEUS
        String sql = "SELECT 1 FROM player_blocks WHERE uuid = ? AND blocked_uuid = ? LIMIT 1";
        try (Connection conn = db.getConnection();
             PreparedStatement ps = conn.prepareStatement(sql)) {
            ps.setString(1, owner.toString());
            ps.setString(2, target.toString());
            try (ResultSet rs = ps.executeQuery()) {
                return rs.next();
            }
        } catch (SQLException e) {
            return false;
        }
    }

    private boolean blockedInDb(UUID a, UUID b) {
        if (db.dialect() == Database.Dialect.POSTGRES) return com.meteus.platform.NetworkFriends.blocked(db, a, b, true); // METEUS
        String sql = "SELECT 1 FROM player_blocks WHERE (uuid = ? AND blocked_uuid = ?) "
                + "OR (uuid = ? AND blocked_uuid = ?) LIMIT 1";
        try (Connection conn = db.getConnection();
             PreparedStatement ps = conn.prepareStatement(sql)) {
            ps.setString(1, a.toString());
            ps.setString(2, b.toString());
            ps.setString(3, b.toString());
            ps.setString(4, a.toString());
            try (ResultSet rs = ps.executeQuery()) {
                return rs.next();
            }
        } catch (SQLException e) {
            return false;
        }
    }

    // ------------------------------------------------------------------
    // 요청 / 수락 / 거절
    // ------------------------------------------------------------------

    public Outcome request(Player from, String targetName) {
        if (from == null || targetName == null || targetName.isBlank()) {
            return new Outcome(Status.NOT_FOUND, targetName);
        }
        UUID targetId = resolveUuid(targetName);
        if (targetId == null) return new Outcome(Status.NOT_FOUND, targetName);
        Player onlineTarget = Bukkit.getPlayer(targetId);
        String name = onlineTarget != null ? onlineTarget.getName() : resolveName(targetId, targetName);
        return requestTo(from, targetId, name);
    }

    public Outcome requestTo(Player from, UUID targetId, String targetName) {
        UUID fromId = from.getUniqueId();
        String fromName = from.getName();
        ensureLoaded(fromId, fromName);

        if (targetId.equals(fromId)) return new Outcome(Status.SELF, from.getName());
        if (areFriends(fromId, targetId)) return new Outcome(Status.ALREADY_FRIENDS, targetName);
        if (isBlockedEither(fromId, targetId)) return new Outcome(Status.BLOCKED, targetName);
        if (friendCount(fromId) >= config.maxFriends() || friendCount(targetId) >= config.maxFriends()) {
            return new Outcome(Status.FRIEND_LIMIT, targetName);
        }

        // 맞요청 자동 수락: 상대의 요청이 이미 대기 중이면 새 요청을 만들지 않고 즉시 친구가 된다.
        Map<UUID, Request> in = incoming.computeIfAbsent(fromId, k -> new ConcurrentHashMap<>());
        if (in.containsKey(targetId)) {
            linkFriends(fromId, fromName, targetId, targetName);
            removeRequest(targetId, fromId);
            Player target = Bukkit.getPlayer(targetId);
            Component msg = Text.mini(SocialText.PREFIX + "<white>" + Text.escape(fromName)
                    + "</white><gray>님과 </gray><green><bold>친구가 되었습니다!</bold></green> <dark_gray>(맞요청 자동 수락)</dark_gray>");
            from.sendMessage(msg);
            if (target != null) {
                target.sendMessage(msg);
                target.playSound(target, Sound.ENTITY_PLAYER_LEVELUP, 0.8f, 1.6f);
            } else {
                com.meteus.platform.Network.tell(targetId, msg); // METEUS - the target is on another server
            }
            from.playSound(from, Sound.ENTITY_PLAYER_LEVELUP, 0.8f, 1.6f);
            return new Outcome(Status.MUTUAL, targetName);
        }

        Map<UUID, Request> out = outgoing.computeIfAbsent(fromId, k -> new ConcurrentHashMap<>());
        if (out.containsKey(targetId)) return new Outcome(Status.ALREADY_REQUESTED, targetName);
        if (out.size() >= config.maxOutgoingRequests()) return new Outcome(Status.REQUEST_LIMIT, targetName);

        long now = System.currentTimeMillis();
        insertRequest(fromId, fromName, targetId, targetName, now);
        synchronized (loadPublishLock) {
            bumpMutation(fromId);
            bumpMutation(targetId);
            unsuppress(suppressedOutgoing, fromId, targetId);
            unsuppress(suppressedIncoming, targetId, fromId);
            out.put(targetId, new Request(targetId, targetName, now));
            incoming.computeIfAbsent(targetId, k -> new ConcurrentHashMap<>())
                    .put(fromId, new Request(fromId, fromName, now));
        }

        Player target = Bukkit.getPlayer(targetId);
        if (target != null) {
            target.sendMessage(SocialText.friendRequest(fromName));
            target.playSound(target, Sound.BLOCK_NOTE_BLOCK_PLING, 0.9f, 1.4f);
        } else {
            com.meteus.platform.Network.tell(targetId, SocialText.friendRequest(fromName)); // METEUS
        }
        return new Outcome(Status.OK, targetName);
    }

    public Outcome accept(Player me, String fromName) {
        UUID meId = me.getUniqueId();
        ensureLoaded(meId, me.getName());
        Map<UUID, Request> in = incoming.computeIfAbsent(meId, k -> new ConcurrentHashMap<>());
        if (in.isEmpty()) return new Outcome(Status.NO_REQUEST, fromName);

        Request pick = selectIncoming(in, fromName);
        if (pick == null) return new Outcome(Status.NO_REQUEST, fromName);

        if (friendCount(meId) >= config.maxFriends() || friendCount(pick.uuid()) >= config.maxFriends()) {
            return new Outcome(Status.FRIEND_LIMIT, pick.name());
        }
        if (isBlockedEither(meId, pick.uuid())) return new Outcome(Status.BLOCKED, pick.name());

        linkFriends(meId, me.getName(), pick.uuid(), pick.name());
        removeRequest(pick.uuid(), meId);

        Component msg = Text.mini(SocialText.PREFIX + "<white>" + Text.escape(pick.name())
                + "</white><gray>님과 </gray><green><bold>친구가 되었습니다!</bold></green>");
        me.sendMessage(msg);
        me.playSound(me, Sound.ENTITY_PLAYER_LEVELUP, 0.8f, 1.5f);
        Player requester = Bukkit.getPlayer(pick.uuid());
        if (requester != null) {
            requester.sendMessage(Text.mini(SocialText.PREFIX + "<white>" + Text.escape(me.getName())
                    + "</white><gray>님이 친구 요청을 </gray><green>수락</green><gray>했습니다.</gray>"));
            requester.playSound(requester, Sound.ENTITY_PLAYER_LEVELUP, 0.8f, 1.5f);
        } else { // METEUS - the requester is on another server
            com.meteus.platform.Network.tell(pick.uuid(), Text.mini(SocialText.PREFIX + "<white>" + Text.escape(me.getName())
                    + "</white><gray>님이 친구 요청을 </gray><green>수락</green><gray>했습니다.</gray>"));
        }
        return new Outcome(Status.OK, pick.name());
    }

    public Outcome deny(Player me, String fromName) {
        UUID meId = me.getUniqueId();
        ensureLoaded(meId, me.getName());
        Map<UUID, Request> in = incoming.computeIfAbsent(meId, k -> new ConcurrentHashMap<>());

        Request pick = selectIncoming(in, fromName);
        if (pick == null) return new Outcome(Status.NO_REQUEST, fromName);

        removeRequest(pick.uuid(), meId);
        try {
            Player requester = Bukkit.getPlayer(pick.uuid());
            if (requester != null) {
                requester.sendMessage(Text.mini(SocialText.PREFIX + "<white>" + Text.escape(me.getName())
                        + "</white><gray>님이 친구 요청을 </gray><red>거절</red><gray>했습니다.</gray>"));
            }
        } catch (Throwable ignored) {
            // 알림 실패가 거절 자체를 되돌리지는 않는다.
        }
        return new Outcome(Status.OK, pick.name());
    }

    /** 저장된 요청 이름 또는, 닉네임이 바뀌었으면 resolveUuid 로 찾은 UUID 로 고른다. */
    private Request selectIncoming(Map<UUID, Request> in, String fromName) {
        if (in == null || in.isEmpty()) return null;
        if (fromName == null || fromName.isBlank()) {
            return in.values().stream().max(Comparator.comparingLong(Request::ts)).orElse(null);
        }
        Request pick = in.values().stream()
                .filter(r -> r.name() != null && r.name().equalsIgnoreCase(fromName))
                .findFirst().orElse(null);
        if (pick == null) {
            UUID id = resolveUuid(fromName);
            pick = id != null ? in.get(id) : null;
        }
        return pick;
    }

    /** 내가 보낸 요청 취소. */
    public Outcome cancel(Player me, UUID targetId) {
        UUID meId = me.getUniqueId();
        ensureLoaded(meId, me.getName());
        Map<UUID, Request> out = outgoing.computeIfAbsent(meId, k -> new ConcurrentHashMap<>());
        Request req = out.get(targetId);
        if (req == null) return new Outcome(Status.NO_REQUEST, null);
        removeRequest(meId, targetId);
        return new Outcome(Status.OK, req.name());
    }

    public Outcome remove(Player me, UUID otherId) {
        UUID meId = me.getUniqueId();
        ensureLoaded(meId, me.getName());
        Map<UUID, Friend> m = friends.computeIfAbsent(meId, k -> new ConcurrentHashMap<>());
        Friend f = m.get(otherId);
        if (f == null) return new Outcome(Status.NO_REQUEST, null);
        unlinkFriends(meId, otherId);
        return new Outcome(Status.OK, f.name());
    }

    // ------------------------------------------------------------------
    // 차단
    // ------------------------------------------------------------------

    public Outcome block(Player me, String targetName) {
        UUID meId = me.getUniqueId();
        ensureLoaded(meId, me.getName());
        UUID targetId = resolveUuid(targetName);
        if (targetId == null) return new Outcome(Status.NOT_FOUND, targetName);
        if (targetId.equals(meId)) return new Outcome(Status.SELF, me.getName());
        String name = resolveName(targetId, targetName);

        long now = System.currentTimeMillis();
        insertBlock(meId, me.getName(), targetId, name, now);
        Friend newBlock = new Friend(targetId, name, now);
        synchronized (loadPublishLock) {
            bumpMutation(meId);
            unsuppress(suppressedBlocks, meId, targetId);
            blocks.compute(meId, (k, inner) -> {
                Map<UUID, Friend> m = inner != null ? inner : new ConcurrentHashMap<>();
                if (m.put(targetId, newBlock) == null) {
                    activeBlockCount.incrementAndGet();
                }
                return m;
            });
        }

        // 차단하면 기존 친구 관계와 양방향 대기 요청을 모두 정리한다.
        unlinkFriends(meId, targetId);
        removeRequest(meId, targetId);
        removeRequest(targetId, meId);
        return new Outcome(Status.OK, name);
    }

    public Outcome unblock(Player me, String targetName) {
        UUID meId = me.getUniqueId();
        ensureLoaded(meId, me.getName());
        UUID targetId = resolveUuid(targetName);
        if (targetId == null) return new Outcome(Status.NOT_FOUND, targetName);
        Friend removed = forgetBlock(meId, targetId);
        if (removed == null) return new Outcome(Status.NOT_BLOCKED, targetName);
        deleteBlock(meId, targetId);
        return new Outcome(Status.OK, removed.name());
    }

    public Outcome unblock(Player me, UUID targetId) {
        if (targetId == null) return new Outcome(Status.NOT_BLOCKED, null);
        UUID meId = me.getUniqueId();
        ensureLoaded(meId, me.getName());

        Friend removed = forgetBlock(meId, targetId);
        if (removed == null) return new Outcome(Status.NOT_BLOCKED, null);
        deleteBlock(meId, targetId);
        return new Outcome(Status.OK, removed.name());
    }

    private Friend forgetBlock(UUID meId, UUID targetId) {
        final Friend[] removed = new Friend[1];
        synchronized (loadPublishLock) {
            suppress(suppressedBlocks, meId, targetId);
            blocks.computeIfPresent(meId, (k, inner) -> {
                Friend f = inner.remove(targetId);
                if (f != null) {
                    removed[0] = f;
                    activeBlockCount.decrementAndGet();
                }
                return inner.isEmpty() ? null : inner;
            });
        }
        return removed[0];
    }

    public boolean hasActiveBlocks() {
        return activeBlockCount.get() > 0;
    }

    public int totalBlockedRelations() {
        return activeBlockCount.get();
    }

    public Set<UUID> activeBlockers() {
        return blocks.keySet();
    }

    public Set<UUID> blockedUuidsOf(UUID uuid) {
        Map<UUID, Friend> m = blocks.get(uuid);
        return m != null ? m.keySet() : Set.of();
    }

    // ------------------------------------------------------------------
    // 내부: 관계/요청 반영 + DB 쓰기
    // ------------------------------------------------------------------

    private void linkFriends(UUID a, String aName, UUID b, String bName) {
        long now = System.currentTimeMillis();
        synchronized (loadPublishLock) {
            bumpMutation(a);
            bumpMutation(b);
            unsuppress(suppressedFriends, a, b);
            unsuppress(suppressedFriends, b, a);
            friends.computeIfAbsent(a, k -> new ConcurrentHashMap<>()).put(b, new Friend(b, bName, now));
            friends.computeIfAbsent(b, k -> new ConcurrentHashMap<>()).put(a, new Friend(a, aName, now));
            suppress(suppressedIncoming, a, b);
            suppress(suppressedIncoming, b, a);
            suppress(suppressedOutgoing, a, b);
            suppress(suppressedOutgoing, b, a);
            Map<UUID, Request> inA = incoming.get(a);
            Map<UUID, Request> inB = incoming.get(b);
            Map<UUID, Request> outA = outgoing.get(a);
            Map<UUID, Request> outB = outgoing.get(b);
            if (inA != null) inA.remove(b);
            if (inB != null) inB.remove(a);
            if (outA != null) outA.remove(b);
            if (outB != null) outB.remove(a);
        }
        insertFriend(a, aName, b, bName, now);
    }

    private void unlinkFriends(UUID a, UUID b) {
        synchronized (loadPublishLock) {
            suppress(suppressedFriends, a, b);
            suppress(suppressedFriends, b, a);
            Map<UUID, Friend> ma = friends.get(a);
            Map<UUID, Friend> mb = friends.get(b);
            if (ma != null) ma.remove(b);
            if (mb != null) mb.remove(a);
        }
        deleteFriend(a, b);
    }

    private void removeRequest(UUID from, UUID to) {
        synchronized (loadPublishLock) {
            suppress(suppressedIncoming, to, from);
            suppress(suppressedOutgoing, from, to);
            Map<UUID, Request> in = incoming.get(to);
            Map<UUID, Request> out = outgoing.get(from);
            if (in != null) in.remove(from);
            if (out != null) out.remove(to);
        }
        deleteRequest(from, to);
    }

    private static UUID normalizeA(UUID a, UUID b) {
        return a.toString().compareTo(b.toString()) <= 0 ? a : b;
    }

    private static UUID normalizeB(UUID a, UUID b) {
        return a.toString().compareTo(b.toString()) <= 0 ? b : a;
    }

    private void insertFriend(UUID a, String aName, UUID b, String bName, long since) {
        if (db.dialect() == Database.Dialect.POSTGRES) { // METEUS - the network's shared tables
            db.runAsync(() -> com.meteus.platform.NetworkFriends.insertFriend(db, a, b, since));
            return;
        }
        UUID na = normalizeA(a, b);
        UUID nb = normalizeB(a, b);
        String nnA = na.equals(a) ? aName : bName;
        String nnB = na.equals(a) ? bName : aName;
        db.runAsync(() -> {
            String sql = "INSERT INTO friend_links(uuid_a, uuid_b, name_a, name_b, since) VALUES(?,?,?,?,?)"
                    + " ON CONFLICT(uuid_a, uuid_b) DO UPDATE SET name_a = excluded.name_a, name_b = excluded.name_b, since = excluded.since"; // METEUS - portable upsert
            try (Connection conn = db.getConnection();
                 PreparedStatement ps = conn.prepareStatement(sql)) {
                ps.setString(1, na.toString());
                ps.setString(2, nb.toString());
                ps.setString(3, nnA);
                ps.setString(4, nnB);
                ps.setLong(5, since);
                ps.executeUpdate();
            } catch (SQLException e) {
                com.meteus.MeteusPlugin.getInstance().getLogger()
                        .warning("[Friend] 친구 저장 실패: " + e.getMessage());
            }
        });
    }

    private void deleteFriend(UUID a, UUID b) {
        if (db.dialect() == Database.Dialect.POSTGRES) { // METEUS - the network's shared tables
            db.runAsync(() -> com.meteus.platform.NetworkFriends.deleteFriend(db, a, b));
            return;
        }
        UUID na = normalizeA(a, b);
        UUID nb = normalizeB(a, b);
        db.runAsync(() -> {
            try (Connection conn = db.getConnection();
                 PreparedStatement ps = conn.prepareStatement(
                         "DELETE FROM friend_links WHERE uuid_a = ? AND uuid_b = ?")) {
                ps.setString(1, na.toString());
                ps.setString(2, nb.toString());
                ps.executeUpdate();
            } catch (SQLException e) {
                com.meteus.MeteusPlugin.getInstance().getLogger()
                        .warning("[Friend] 친구 삭제 실패: " + e.getMessage());
            }
        });
    }

    private void insertRequest(UUID from, String fromName, UUID to, String toName, long ts) {
        if (db.dialect() == Database.Dialect.POSTGRES) { // METEUS - the network's shared tables
            db.runAsync(() -> com.meteus.platform.NetworkFriends.insertRequest(db, from, to, ts));
            return;
        }
        db.runAsync(() -> {
            String sql = "INSERT INTO friend_requests(from_uuid, from_name, to_uuid, to_name, ts) "
                    + "VALUES(?,?,?,?,?)"
                    + " ON CONFLICT(from_uuid, to_uuid) DO UPDATE SET from_name = excluded.from_name, to_name = excluded.to_name, ts = excluded.ts"; // METEUS - portable upsert
            try (Connection conn = db.getConnection();
                 PreparedStatement ps = conn.prepareStatement(sql)) {
                ps.setString(1, from.toString());
                ps.setString(2, fromName);
                ps.setString(3, to.toString());
                ps.setString(4, toName);
                ps.setLong(5, ts);
                ps.executeUpdate();
            } catch (SQLException e) {
                com.meteus.MeteusPlugin.getInstance().getLogger()
                        .warning("[Friend] 요청 저장 실패: " + e.getMessage());
            }
        });
    }

    private void deleteRequest(UUID from, UUID to) {
        if (db.dialect() == Database.Dialect.POSTGRES) { // METEUS - the network's shared tables
            db.runAsync(() -> com.meteus.platform.NetworkFriends.deleteRequest(db, from, to));
            return;
        }
        db.runAsync(() -> {
            try (Connection conn = db.getConnection();
                 PreparedStatement ps = conn.prepareStatement(
                         "DELETE FROM friend_requests WHERE from_uuid = ? AND to_uuid = ?")) {
                ps.setString(1, from.toString());
                ps.setString(2, to.toString());
                ps.executeUpdate();
            } catch (SQLException e) {
                com.meteus.MeteusPlugin.getInstance().getLogger()
                        .warning("[Friend] 요청 삭제 실패: " + e.getMessage());
            }
        });
    }

    private void insertBlock(UUID owner, String ownerName, UUID target, String targetName, long ts) {
        if (db.dialect() == Database.Dialect.POSTGRES) { // METEUS - the network's shared tables
            db.runAsync(() -> com.meteus.platform.NetworkFriends.insertBlock(db, owner, target, ts));
            return;
        }
        db.runAsync(() -> {
            String sql = "INSERT INTO player_blocks(uuid, name, blocked_uuid, blocked_name, ts) "
                    + "VALUES(?,?,?,?,?)"
                    + " ON CONFLICT(uuid, blocked_uuid) DO UPDATE SET name = excluded.name, blocked_name = excluded.blocked_name, ts = excluded.ts"; // METEUS - portable upsert
            try (Connection conn = db.getConnection();
                 PreparedStatement ps = conn.prepareStatement(sql)) {
                ps.setString(1, owner.toString());
                ps.setString(2, ownerName);
                ps.setString(3, target.toString());
                ps.setString(4, targetName);
                ps.setLong(5, ts);
                ps.executeUpdate();
            } catch (SQLException e) {
                com.meteus.MeteusPlugin.getInstance().getLogger()
                        .warning("[Friend] 차단 저장 실패: " + e.getMessage());
            }
        });
    }

    private void deleteBlock(UUID owner, UUID target) {
        if (db.dialect() == Database.Dialect.POSTGRES) { // METEUS - the network's shared tables
            db.runAsync(() -> com.meteus.platform.NetworkFriends.deleteBlock(db, owner, target));
            return;
        }
        db.runAsync(() -> {
            try (Connection conn = db.getConnection();
                 PreparedStatement ps = conn.prepareStatement(
                         "DELETE FROM player_blocks WHERE uuid = ? AND blocked_uuid = ?")) {
                ps.setString(1, owner.toString());
                ps.setString(2, target.toString());
                ps.executeUpdate();
            } catch (SQLException e) {
                com.meteus.MeteusPlugin.getInstance().getLogger()
                        .warning("[Friend] 차단 해제 실패: " + e.getMessage());
            }
        });
    }

    // ------------------------------------------------------------------
    // 이름 ↔ UUID
    // ------------------------------------------------------------------

    /** 온라인 우선, 없으면 서버 캐시에 있는 오프라인 프로필. 한 번도 접속한 적 없으면 null. */
    public static UUID resolveUuid(String name) {
        if (name == null || name.isBlank()) return null;
        java.util.function.Function<String, UUID> hook = resolveUuidOverride;
        if (hook != null) return hook.apply(name);
        Player online = Bukkit.getPlayerExact(name);
        if (online != null) return online.getUniqueId();
        // 닉네임 대소문자는 플레이어가 외우기 어려우므로 무시하고 찾아준다.
        for (Player p : Bukkit.getOnlinePlayers()) {
            if (p.getName().equalsIgnoreCase(name)) return p.getUniqueId();
        }
        UUID network = com.meteus.platform.Network.findUuid(name); // METEUS - anyone who played on the network
        if (network != null) return network;
        try {
            OfflinePlayer cached = Bukkit.getOfflinePlayerIfCached(name);
            if (cached != null) return cached.getUniqueId();
        } catch (Throwable ignored) {}
        return null;
    }

    public static String resolveName(UUID uuid, String fallback) {
        Player online = Bukkit.getPlayer(uuid);
        if (online != null) return online.getName();
        String network = com.meteus.platform.Network.findName(uuid); // METEUS
        if (network != null) return network;
        try {
            OfflinePlayer off = Bukkit.getOfflinePlayer(uuid);
            if (off != null && off.getName() != null) return off.getName();
        } catch (Throwable ignored) {}
        return fallback;
    }

    /** 친구 목록 GUI 정렬용: 접속 중이면 true. */
    public static boolean isOnline(UUID uuid) {
        Player p = Bukkit.getPlayer(uuid);
        return p != null && p.isOnline();
    }

    /** 테스트/디버그용: 캐시에 올라온 UUID 집합(읽기 전용 사본). */
    public Set<UUID> loadedPlayers() {
        return new HashSet<>(loaded);
    }
}
