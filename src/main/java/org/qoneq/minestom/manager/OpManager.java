package org.qoneq.minestom.manager;

import com.google.gson.Gson;
import com.google.gson.GsonBuilder;
import com.google.gson.reflect.TypeToken;
import net.minestom.server.entity.Player;
import org.qoneq.minestom.model.PlayerStats;
import org.qoneq.minestom.rank.Rank;
import org.slf4j.Logger;
import org.slf4j.LoggerFactory;

import java.io.*;
import java.nio.file.Files;
import java.util.HashSet;
import java.util.Set;
import java.util.UUID;

/**
 * 운영진(OP) 및 역할별 권한 관리 — 권한 매트릭스의 단일 진실의 원천.
 *
 * <p>역할 계층 (낮은 순 → 높은 순):</p>
 * <pre>
 *   MODERATOR  : mute/unmute, tempban, kick, 신고/리플레이 처리, 타인 위치 조회
 *   ADMIN      : 영구 밴, IP 밴, 게임모드, 스탯/ELO/길드 스탯 수정, MOTD, 은신, 부스트, 성능, 관전
 *   OWNER / OP : op/deop, 코인/랭크 조작, 프록시 시크릿 교체
 * </pre>
 *
 * <p>주의: {@code isOp(Player)} 는 ops.json 멤버십만으로 판정한다. 과거에는
 * {@code permissionLevel >= 4} 를 OP 로 취급해 ADMIN 랭크(level 4 부여)가
 * 오너 권한까지 통과하는 권한 승격 누수가 있었다.</p>
 */
public class OpManager {
    private static final Logger LOGGER = LoggerFactory.getLogger(OpManager.class);
    private static final Gson GSON = new GsonBuilder().setPrettyPrinting().create();
    private final File opFile;
    private final Set<UUID> operators = new HashSet<>();

    public OpManager(File dataFolder) {
        if (!dataFolder.exists()) {
            dataFolder.mkdirs();
        }
        this.opFile = new File(dataFolder, "ops.json");
        loadOps();
    }

    private void loadOps() {
        if (!opFile.exists()) {
            saveOps();
            return;
        }

        try (Reader reader = Files.newBufferedReader(opFile.toPath())) {
            Set<UUID> loaded = GSON.fromJson(reader, new TypeToken<Set<UUID>>() {
            }.getType());
            if (loaded != null) {
                operators.addAll(loaded);
            }
        } catch (IOException e) {
            LOGGER.error("Could not load ops.json", e);
        }
    }

    public synchronized void saveOps() {
        try (Writer writer = Files.newBufferedWriter(opFile.toPath())) {
            GSON.toJson(operators, writer);
        } catch (IOException e) {
            LOGGER.error("Could not save ops.json", e);
        }
    }

    // ── 순수 권한 매트릭스 (단위 테스트 가능, null-safe) ──

    /** MODERATOR 이상 접근 (mute/tempban/kick/신고 처리/위치 조회 등). */
    public static boolean canModerate(boolean isOp, Rank rank) {
        return isOp || (rank != null && rank.isAtLeastModerator());
    }

    /** ADMIN 이상 접근 (영구 밴/IP 밴/게임모드/스탯 수정 등). */
    public static boolean canAdmin(boolean isOp, Rank rank) {
        return isOp || (rank != null && rank.isAtLeastAdmin());
    }

    /** OWNER 또는 OP 전용 접근 (op/deop/코인/랭크/프록시 시크릿). */
    public static boolean canOwner(boolean isOp, Rank rank) {
        return isOp || (rank != null && rank.isOwner());
    }

    // ── ops.json 멤버십 ──

    /**
     * OP 여부 — ops.json 에 등록된 UUID 만 인정한다.
     * (permission level 은 클라이언트 명령어 제안용 표시일 뿐 권한 판정에 사용하지 않는다.)
     */
    public boolean isOp(Player player) {
        return operators.contains(player.getUuid());
    }

    public boolean isOp(UUID uuid) {
        return operators.contains(uuid);
    }

    public void addOp(UUID uuid) {
        if (operators.add(uuid)) {
            saveOps();
            Player player = net.minestom.server.MinecraftServer.getConnectionManager().getOnlinePlayerByUuid(uuid);
            if (player != null) {
                player.setPermissionLevel(4);
                player.refreshCommands();
            }
        }
    }

    public void removeOp(UUID uuid) {
        if (operators.remove(uuid)) {
            saveOps();
            Player player = net.minestom.server.MinecraftServer.getConnectionManager().getOnlinePlayerByUuid(uuid);
            if (player != null) {
                // fail-closed: 표시 레벨 초기화. 올바른 랭크 레벨은 다음 로그인 시 적용된다.
                player.setPermissionLevel(0);
                player.refreshCommands();
            }
        }
    }

    public Set<UUID> getOperators() {
        return new HashSet<>(operators);
    }

    // ── 랭크 기반 역할 판정 (실제 플레이어 기준) ──
    // ADMIN/OWNER 판정이 필요하면 정적 매트릭스 canAdmin/canOwner + safeRank 를 조합한다.

    /** MODERATOR 이상 (OP 포함) — 신고/리플레이, 타인 위치 조회, AFK 면제. */
    public boolean hasModeratorPermission(Player player, PlayerDataManager dataManager) {
        return canModerate(isOp(player), safeRank(player, dataManager));
    }

    private static Rank safeRank(Player player, PlayerDataManager dataManager) {
        try {
            PlayerStats stats = dataManager.getStats(player.getUuid());
            return stats != null ? stats.getRank() : null;
        } catch (Exception ignored) {
            return null; // DB 실패 시 fail-closed (권한 거부)
        }
    }
}
