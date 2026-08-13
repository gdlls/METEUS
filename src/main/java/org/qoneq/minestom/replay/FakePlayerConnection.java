package org.qoneq.minestom.replay;

import net.minestom.server.network.packet.server.SendablePacket;
import net.minestom.server.network.player.PlayerConnection;

import java.net.InetSocketAddress;
import java.net.SocketAddress;

/**
 * NPC(재생용) 플레이어가 쓰는 가짜 연결. 실제 네트워크 연결이 아니므로
 * 발신 패킷은 모두 버린다. {@link PlayerConnection} 의 추상 메서드는
 * sendPacket / getRemoteAddress 두 개뿐이라 최소 구현만으로 충분하다.
 */
public final class FakePlayerConnection extends PlayerConnection {
    private static final SocketAddress LOCAL = new InetSocketAddress("127.0.0.1", 0);

    @Override
    public void sendPacket(SendablePacket packet) {
        // NPC는 클라이언트가 없으므로 패킷을 무시한다.
    }

    @Override
    public SocketAddress getRemoteAddress() {
        return LOCAL;
    }
}
