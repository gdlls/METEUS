package org.qoneq.minestom.replay;

import java.io.DataInputStream;
import java.io.DataOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.List;
import java.util.UUID;
import java.util.zip.GZIPInputStream;
import java.util.zip.GZIPOutputStream;

/**
 * {@link ReplaySegment} 의 gzip 압축 바이너리 저장 포맷.
 *
 * <p>프레임 데이터는 float/byte 그대로지만 위치 좌표가 프레임 간 유사하므로
 * gzip 이 자연스럽게 델타 압축 효과를 낸다. 90초·2인 듀얼 기준 수십 KB 수준.</p>
 */
public final class ReplaySegmentIO {
    private static final byte[] MAGIC = {'M', 'R', 'P', 'L'};
    /** v2: ReplayEvent 에 블록 좌표용 c 필드와 BLOCK_BREAK/BLOCK_PLACE 타입 추가. */
    private static final int VERSION = 2;

    private ReplaySegmentIO() {}

    public static void write(ReplaySegment segment, Path file) throws IOException {
        try (OutputStream raw = Files.newOutputStream(file);
             GZIPOutputStream gzip = new GZIPOutputStream(raw);
             DataOutputStream out = new DataOutputStream(gzip)) {
            out.write(MAGIC);
            out.writeByte(VERSION);
            out.writeUTF(segment.worldTemplate);
            out.writeLong(segment.fromMillis);
            out.writeLong(segment.toMillis);
            out.writeLong(segment.capturedAtMillis);
            out.writeInt(segment.intervalTicks);

            out.writeInt(segment.playerUuids.size());
            for (int i = 0; i < segment.playerUuids.size(); i++) {
                UUID uuid = segment.playerUuids.get(i);
                out.writeLong(uuid.getMostSignificantBits());
                out.writeLong(uuid.getLeastSignificantBits());
                out.writeUTF(segment.playerNames.get(i));
            }

            out.writeInt(segment.projectileTypes.size());
            for (String type : segment.projectileTypes) {
                out.writeUTF(type);
            }

            out.writeInt(segment.frames.size());
            for (ReplayFrame frame : segment.frames) {
                writeFrame(out, frame);
            }

            out.writeInt(segment.events.size());
            for (ReplayEvent event : segment.events) {
                out.writeByte(event.type);
                out.writeLong(event.millis);
                out.writeInt(event.a);
                out.writeInt(event.b);
                out.writeInt(event.c);
                out.writeFloat(event.amount);
                out.writeUTF(event.text == null ? "" : event.text);
            }
        }
    }

    public static ReplaySegment read(Path file) throws IOException {
        try (InputStream raw = Files.newInputStream(file);
             GZIPInputStream gzip = new GZIPInputStream(raw);
             DataInputStream in = new DataInputStream(gzip)) {
            byte[] magic = in.readNBytes(4);
            for (int i = 0; i < 4; i++) {
                if (magic[i] != MAGIC[i]) {
                    throw new IOException("Not a replay file: " + file);
                }
            }
            int version = in.readByte();
            if (version != VERSION) {
                throw new IOException("Unsupported replay version " + version);
            }

            String worldTemplate = in.readUTF();
            long fromMillis = in.readLong();
            long toMillis = in.readLong();
            long capturedAtMillis = in.readLong();
            int intervalTicks = in.readInt();

            int playerCount = in.readInt();
            if (playerCount < 0 || playerCount > 1024) {
                throw new IOException("Corrupt replay player count: " + playerCount);
            }
            List<UUID> uuids = new ArrayList<>(playerCount);
            List<String> names = new ArrayList<>(playerCount);
            for (int i = 0; i < playerCount; i++) {
                uuids.add(new UUID(in.readLong(), in.readLong()));
                names.add(in.readUTF());
            }

            int typeCount = in.readInt();
            if (typeCount < 0 || typeCount > 64) {
                throw new IOException("Corrupt replay projectile type count: " + typeCount);
            }
            List<String> projectileTypes = new ArrayList<>(typeCount);
            for (int i = 0; i < typeCount; i++) {
                projectileTypes.add(in.readUTF());
            }

            int frameCount = in.readInt();
            if (frameCount < 0 || frameCount > 1_000_000) {
                throw new IOException("Corrupt replay frame count: " + frameCount);
            }
            List<ReplayFrame> frames = new ArrayList<>(frameCount);
            for (int i = 0; i < frameCount; i++) {
                frames.add(readFrame(in));
            }

            int eventCount = in.readInt();
            if (eventCount < 0 || eventCount > 1_000_000) {
                throw new IOException("Corrupt replay event count: " + eventCount);
            }
            List<ReplayEvent> events = new ArrayList<>(eventCount);
            for (int i = 0; i < eventCount; i++) {
                int type = in.readByte();
                long millis = in.readLong();
                int a = in.readInt();
                int b = in.readInt();
                int c = in.readInt();
                float amount = in.readFloat();
                String text = in.readUTF();
                events.add(new ReplayEvent(type, millis, a, b, c, amount, text.isEmpty() ? null : text));
            }

            return new ReplaySegment(worldTemplate, fromMillis, toMillis, capturedAtMillis,
                    intervalTicks, uuids, names, projectileTypes, frames, events);
        }
    }

    private static void writeFrame(DataOutputStream out, ReplayFrame frame) throws IOException {
        out.writeLong(frame.millis);
        out.writeInt(frame.playerCount);
        for (int i = 0; i < frame.playerCount; i++) {
            out.writeInt(frame.playerIds[i]);
            out.writeFloat(frame.x[i]);
            out.writeFloat(frame.y[i]);
            out.writeFloat(frame.z[i]);
            out.writeShort(frame.yaw[i]);
            out.writeShort(frame.pitch[i]);
            out.writeByte(frame.health[i]);
            out.writeByte(frame.flags[i]);
        }
        out.writeInt(frame.projectileCount);
        for (int i = 0; i < frame.projectileCount; i++) {
            out.writeInt(frame.pEntityIds[i]);
            out.writeByte(frame.pTypeIdx[i]);
            out.writeInt(frame.pShooter[i]);
            out.writeFloat(frame.px[i]);
            out.writeFloat(frame.py[i]);
            out.writeFloat(frame.pz[i]);
        }
    }

    private static ReplayFrame readFrame(DataInputStream in) throws IOException {
        ReplayFrame frame = new ReplayFrame();
        frame.millis = in.readLong();
        int players = in.readInt();
        if (players < 0 || players > 1024) {
            throw new IOException("Corrupt frame player count: " + players);
        }
        frame.ensure(players, 0);
        for (int i = 0; i < players; i++) {
            frame.playerIds[i] = in.readInt();
            frame.x[i] = in.readFloat();
            frame.y[i] = in.readFloat();
            frame.z[i] = in.readFloat();
            frame.yaw[i] = in.readShort();
            frame.pitch[i] = in.readShort();
            frame.health[i] = in.readByte();
            frame.flags[i] = in.readByte();
        }
        frame.playerCount = players;
        int projectiles = in.readInt();
        if (projectiles < 0 || projectiles > 1024) {
            throw new IOException("Corrupt frame projectile count: " + projectiles);
        }
        frame.ensure(players, projectiles);
        for (int i = 0; i < projectiles; i++) {
            frame.pEntityIds[i] = in.readInt();
            frame.pTypeIdx[i] = in.readByte();
            frame.pShooter[i] = in.readInt();
            frame.px[i] = in.readFloat();
            frame.py[i] = in.readFloat();
            frame.pz[i] = in.readFloat();
        }
        frame.projectileCount = projectiles;
        return frame;
    }
}
