package org.qoneq.minestom.manager;

import net.minestom.server.MinecraftServer;
import net.minestom.server.entity.Player;
import net.minestom.server.instance.Instance;
import org.qoneq.minestom.database.DatabaseManager;
import org.qoneq.minestom.model.Report;
import org.qoneq.minestom.replay.ReplayConfig;
import org.qoneq.minestom.replay.ReplayManager;
import org.qoneq.minestom.replay.ReplaySegment;
import org.qoneq.minestom.replay.ReplaySegmentIO;
import org.qoneq.minestom.util.SafeLog;
import org.qoneq.minestom.util.PlayerUtils;

import java.nio.file.Files;
import java.sql.Connection;
import java.sql.PreparedStatement;
import java.sql.ResultSet;
import java.sql.Statement;
import java.util.ArrayList;
import java.util.List;
import java.util.UUID;
import java.util.concurrent.CompletableFuture;

/**
 * 신고 접수/조회/상태 변경. 신고 시점에 레코더 링버퍼에서 세그먼트를 잘라
 * gzip 파일로 저장하고 reports 테이블에 행을 추가한다.
 *
 * <p>캡처(틱 스레드, 빠름)와 파일 쓰기+DB 쓰기(비동기 워커)를 분리해
 * 신고 명령이 틱을 막지 않게 한다.</p>
 */
public final class ReportManager {
    private static final int PAGE_SIZE = 45;

    private final DatabaseManager db;
    private final ReplayManager replayManager;
    private final WorldManager worldManager;

    public ReportManager(DatabaseManager db, ReplayManager replayManager, WorldManager worldManager) {
        this.db = db;
        this.replayManager = replayManager;
        this.worldManager = worldManager;
    }

    // ────────────────────────────────────────────────────────────────────
    //  접수
    // ────────────────────────────────────────────────────────────────────

    /**
     * 신고를 접수한다. 서버 틱 스레드에서 호출할 것.
     *
     * @param windowSeconds 신고 시점 기준 소급 캡처 길이 (초)
     */
    public CompletableFuture<Report> submit(Player reporter, String targetName, UUID targetUuid,
            String reason, int windowSeconds) {
        CompletableFuture<Report> result = new CompletableFuture<>();

        Instance instance = reporter.getInstance();
        if (instance == null) {
            result.completeExceptionally(new IllegalStateException("현재 위치를 확인할 수 없습니다."));
            return result;
        }
        if (!worldManager.isFfaInstance(instance) && !worldManager.isDuelInstance(instance)) {
            result.completeExceptionally(
                    new IllegalStateException("전투(FFA/듀얼) 인스턴스에서만 신고할 수 있습니다."));
            return result;
        }

        long now = System.currentTimeMillis();
        int window = Math.clamp(windowSeconds, 10, ReplayConfig.MAX_CAPTURE_SECONDS);
        long fromMillis = now - window * 1000L;

        // 신고의 핵심 증거는 신고자 인스턴스가 아니라 신고 대상의 행동이다.
        // 대상이 온라인이고 FFA/듀얼 인스턴스에 있으면 그 인스턴스를 캡처하고,
        // 아니면(오프라인 등) 신고자 인스턴스로 대체한다.
        Instance captureInstance = instance;
        if (targetUuid != null) {
            Player target = MinecraftServer.getConnectionManager().getOnlinePlayerByUuid(targetUuid);
            if (target != null && target.getInstance() != null
                    && (worldManager.isFfaInstance(target.getInstance())
                            || worldManager.isDuelInstance(target.getInstance()))) {
                captureInstance = target.getInstance();
            }
        }

        ReplaySegment segment = replayManager.capture(captureInstance, fromMillis, now);
        if (segment == null || segment.frames.isEmpty()) {
            result.completeExceptionally(
                    new IllegalStateException("최근 " + window + "초간 기록이 없습니다. 잠시 후 다시 시도하세요."));
            return result;
        }

        String fileName = "report_" + now + "_" + sanitizeFileName(targetName) + ".replay";
        java.nio.file.Path file = ReplayConfig.REPLAY_DIR.resolve(fileName);

        db.getWriteExecutor().execute(() -> {
            try {
                Files.createDirectories(ReplayConfig.REPLAY_DIR);
                ReplaySegmentIO.write(segment, file);
                int id = insert(reporter, targetName, targetUuid, reason,
                        segment.worldTemplate, fromMillis, now, fileName);
                Report report = loadById(id);
                MinecraftServer.getSchedulerManager().scheduleNextTick(() -> {
                    if (report != null) {
                        result.complete(report);
                    } else {
                        result.completeExceptionally(
                                new IllegalStateException("신고 저장 후 조회에 실패했습니다."));
                    }
                });
            } catch (Exception failure) {
                SafeLog.warn("Failed to store report from " + reporter.getUsername(), failure);
                MinecraftServer.getSchedulerManager().scheduleNextTick(() ->
                        result.completeExceptionally(failure));
            }
        });
        return result;
    }

    private int insert(Player reporter, String targetName, UUID targetUuid, String reason,
            String worldTemplate, long fromMillis, long toMillis, String fileName) throws Exception {
        try (Connection connection = db.getConnection();
             PreparedStatement statement = connection.prepareStatement(
                     "INSERT INTO reports (reporter_uuid, reporter_name, target_uuid, target_name,"
                             + " reason, world_template, from_millis, to_millis, replay_file, status, created_at)"
                             + " VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
                     Statement.RETURN_GENERATED_KEYS)) {
            statement.setString(1, reporter.getUuid().toString());
            statement.setString(2, reporter.getUsername());
            statement.setString(3, targetUuid == null ? null : targetUuid.toString());
            statement.setString(4, targetName);
            statement.setString(5, reason);
            statement.setString(6, worldTemplate);
            statement.setLong(7, fromMillis);
            statement.setLong(8, toMillis);
            statement.setString(9, fileName);
            statement.setString(10, Report.STATUS_OPEN);
            statement.setLong(11, System.currentTimeMillis());
            statement.executeUpdate();
            try (ResultSet keys = statement.getGeneratedKeys()) {
                if (keys.next()) {
                    return keys.getInt(1);
                }
            }
            throw new IllegalStateException("Insert did not return a report id");
        }
    }

    // ────────────────────────────────────────────────────────────────────
    //  조회
    // ────────────────────────────────────────────────────────────────────

    public CompletableFuture<List<Report>> listReportsAsync(int page) {
        CompletableFuture<List<Report>> result = new CompletableFuture<>();
        db.getExecutor().execute(() -> {
            try {
                List<Report> reports = list(page);
                MinecraftServer.getSchedulerManager().scheduleNextTick(() -> result.complete(reports));
            } catch (Exception failure) {
                MinecraftServer.getSchedulerManager().scheduleNextTick(() ->
                        result.completeExceptionally(failure));
            }
        });
        return result;
    }

    public CompletableFuture<Report> getReportAsync(int id) {
        CompletableFuture<Report> result = new CompletableFuture<>();
        db.getExecutor().execute(() -> {
            try {
                Report report = loadById(id);
                MinecraftServer.getSchedulerManager().scheduleNextTick(() -> result.complete(report));
            } catch (Exception failure) {
                MinecraftServer.getSchedulerManager().scheduleNextTick(() ->
                        result.completeExceptionally(failure));
            }
        });
        return result;
    }

    public CompletableFuture<Void> setStatusAsync(int id, String status) {
        CompletableFuture<Void> result = new CompletableFuture<>();
        db.getWriteExecutor().execute(() -> {
            try (Connection connection = db.getConnection();
                 PreparedStatement statement = connection.prepareStatement(
                         "UPDATE reports SET status = ? WHERE id = ?")) {
                statement.setString(1, status);
                statement.setInt(2, id);
                statement.executeUpdate();
                MinecraftServer.getSchedulerManager().scheduleNextTick(() -> result.complete(null));
            } catch (Exception failure) {
                MinecraftServer.getSchedulerManager().scheduleNextTick(() ->
                        result.completeExceptionally(failure));
            }
        });
        return result;
    }

    private List<Report> list(int page) throws Exception {
        List<Report> reports = new ArrayList<>();
        try (Connection connection = db.getConnection();
             PreparedStatement statement = connection.prepareStatement(
                     "SELECT id, reporter_uuid, reporter_name, target_uuid, target_name, reason,"
                             + " world_template, from_millis, to_millis, replay_file, status, created_at"
                             + " FROM reports ORDER BY created_at DESC, id DESC LIMIT ? OFFSET ?")) {
            statement.setInt(1, PAGE_SIZE);
            statement.setInt(2, Math.max(0, page) * PAGE_SIZE);
            try (ResultSet result = statement.executeQuery()) {
                while (result.next()) {
                    reports.add(map(result));
                }
            }
        }
        return reports;
    }

    private Report loadById(int id) throws Exception {
        try (Connection connection = db.getConnection();
             PreparedStatement statement = connection.prepareStatement(
                     "SELECT id, reporter_uuid, reporter_name, target_uuid, target_name, reason,"
                             + " world_template, from_millis, to_millis, replay_file, status, created_at"
                             + " FROM reports WHERE id = ?")) {
            statement.setInt(1, id);
            try (ResultSet result = statement.executeQuery()) {
                return result.next() ? map(result) : null;
            }
        }
    }

    private static Report map(ResultSet result) throws Exception {
        String reporterUuid = result.getString("reporter_uuid");
        String targetUuid = result.getString("target_uuid");
        return new Report(
                result.getInt("id"),
                reporterUuid == null ? null : UUID.fromString(reporterUuid),
                result.getString("reporter_name"),
                targetUuid == null ? null : UUID.fromString(targetUuid),
                result.getString("target_name"),
                result.getString("reason"),
                result.getString("world_template"),
                result.getLong("from_millis"),
                result.getLong("to_millis"),
                result.getString("replay_file"),
                result.getString("status"),
                result.getLong("created_at"));
    }

    // ────────────────────────────────────────────────────────────────────
    //  대상 UUID 해석
    // ────────────────────────────────────────────────────────────────────

    /** 온라인 우선, 없으면 player_stats 이름으로 비동기 UUID 조회 (틱 스레드 차단 없음). */
    public CompletableFuture<UUID> resolveTargetUuidAsync(String name) {
        Player online = PlayerUtils.getOnlinePlayerByUsername(name);
        if (online != null) {
            return CompletableFuture.completedFuture(online.getUuid());
        }
        CompletableFuture<UUID> result = new CompletableFuture<>();
        db.getExecutor().execute(() -> {
            UUID resolved = null;
            try (Connection connection = db.getConnection();
                 PreparedStatement statement = connection.prepareStatement(
                         "SELECT uuid FROM player_stats WHERE lower(name) = lower(?) LIMIT 1")) {
                statement.setString(1, name);
                try (ResultSet rs = statement.executeQuery()) {
                    if (rs.next()) {
                        resolved = UUID.fromString(rs.getString("uuid"));
                    }
                }
            } catch (Exception failure) {
                SafeLog.warn("Failed to resolve target uuid for " + name, failure);
            }
            UUID finalResolved = resolved;
            MinecraftServer.getSchedulerManager().scheduleNextTick(() -> result.complete(finalResolved));
        });
        return result;
    }

    private static String sanitizeFileName(String name) {
        String cleaned = name == null ? "unknown" : name.replaceAll("[^A-Za-z0-9_\\-]", "_");
        return cleaned.isEmpty() ? "unknown" : cleaned;
    }
}
