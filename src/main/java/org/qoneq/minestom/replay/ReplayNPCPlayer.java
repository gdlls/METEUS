package org.qoneq.minestom.replay;

import net.minestom.server.entity.Player;
import net.minestom.server.network.packet.server.play.PlayerInfoRemovePacket;
import net.minestom.server.network.packet.server.play.PlayerInfoUpdatePacket;
import net.minestom.server.network.player.GameProfile;

import java.util.UUID;

/**
 * 리플레이 재생용 NPC 플레이어. 가짜 연결을 달고 있으므로 온라인 상태로
 * 취급되지 않으며(서버의 실제 연결 목록에 없음), 기존 매치/데이터 시스템이
 * NPC를 진짜 플레이어로 오인하지 않는다.
 */
public final class ReplayNPCPlayer extends Player {
    public ReplayNPCPlayer(UUID uuid, String username) {
        super(new FakePlayerConnection(), new GameProfile(uuid, username));
    }

    /**
     * 클라이언트 탭 목록(플레이어 목록) 등록 패킷.
     *
     * <p>Minestom은 Player 엔티티 스폰 시 이 패킷을 자동으로 보내지 않는다.
     * 탭 목록에 등록돼야 스킨/닉네임이 렌더링되므로, 스폰 패킷보다 먼저
     * 뷰어에게 직접 보내야 한다.</p>
     */
    public PlayerInfoUpdatePacket getAddPlayerListPacket() {
        return getAddPlayerToList();
    }

    /** 클라이언트 탭 목록에서 제거하는 패킷. */
    public PlayerInfoRemovePacket getRemovePlayerListPacket() {
        return getRemovePlayerToList();
    }
}
