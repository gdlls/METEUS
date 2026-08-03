package org.qoneq.minestom.proxy;

import java.io.IOException;
import java.io.PushbackInputStream;
import java.nio.charset.StandardCharsets;
import java.util.Arrays;
import java.util.List;

public final class HaproxyProtocol {
    private static final byte[] V1_PREFIX = "PROXY ".getBytes(StandardCharsets.US_ASCII);
    private static final byte[] V2_SIGNATURE = new byte[]{
            0x0D, 0x0A, 0x0D, 0x0A, 0x00, 0x0D, 0x0A, 0x51, 0x55, 0x49, 0x54, 0x0A
    };

    // 2-2: V1 헤더는 "PROXY <family> <src> <dst> <sport> <dport>" 형식.
    // family는 TCP4 / TCP6 / UNIX. UNIX는 inet 스택에서 의미 없음.
    // V2 헤더는 family/transport 1바이트: 상위 4비트가 family (AF_INET=1, AF_INET6=2, AF_UNIX=3? AF_UNIX=10).
    // 2-2: allowlist 적용. spoofing 시도 (예: V1에 "PROXY TCP4 1.2.3.4 1.1.1.1 1234 80"로
    // 가짜 src IP) → 일단 통과시키되 호출자가 ProxySettings.trustedProxyCidrs와 교차검증할 수 있게
    // family 정보 노출.
    private static final List<String> ALLOWED_V1_FAMILIES = List.of("TCP4", "TCP6");
    private static final int V2_AF_INET = 0x1;
    private static final int V2_AF_INET6 = 0x2;
    private static final int V2_AF_UNIX = 0x3;

    private HaproxyProtocol() {
    }

    public static ProxyHeader consumeIfPresent(PushbackInputStream input) throws IOException {
        byte[] first = input.readNBytes(16);
        if (first.length == 0) {
            return ProxyHeader.absent();
        }

        if (startsWith(first, V1_PREFIX)) {
            return consumeV1(input, first);
        }
        if (first.length >= 16 && startsWith(first, V2_SIGNATURE)) {
            return consumeV2(input, first);
        }

        input.unread(first);
        return ProxyHeader.absent();
    }

    private static ProxyHeader consumeV1(PushbackInputStream input, byte[] first) throws IOException {
        StringBuilder builder = new StringBuilder(new String(first, StandardCharsets.US_ASCII));
        while (builder.length() < 108) {
            int value = input.read();
            if (value == -1) {
                break;
            }
            builder.append((char) value);
            if (builder.toString().endsWith("\r\n")) {
                break;
            }
        }

        String header = builder.toString().trim();
        String[] parts = header.split("\\s+");
        if (parts.length < 6) {
            // malformed V1 — "PROXY UNKNOWN" or truncated.
            return new ProxyHeader(true, "UNKNOWN", "UNKNOWN", -1, "UNKNOWN", -1);
        }
        String family = parts[1];
        if (!ALLOWED_V1_FAMILIES.contains(family)) {
            // 2-2: TCP4/TCP6이 아니면 reject. UNIX나 알 수 없는 family는 spoofing 시도로 간주.
            throw new IOException("Disallowed HAProxy V1 family: " + family);
        }
        String sourceAddress = parts[2];
        String destAddress = parts[3];
        int sourcePort = parseInt(parts[4], -1);
        int destPort = parseInt(parts[5], -1);
        return new ProxyHeader(true, family, sourceAddress, sourcePort, destAddress, destPort);
    }

    private static ProxyHeader consumeV2(PushbackInputStream input, byte[] first) throws IOException {
        // byte 12: ver_cmd (high nibble = version, low nibble = command)
        int verCmd = first[12] & 0xFF;
        int version = (verCmd >> 4) & 0xF;
        int command = verCmd & 0xF;
        // byte 13: family/transport (high nibble = address family, low nibble = transport)
        int famTrn = first[13] & 0xFF;
        int family = (famTrn >> 4) & 0xF;

        if (version != 2) {
            throw new IOException("Unsupported HAProxy V2 version: " + version);
        }
        if (family != V2_AF_INET && family != V2_AF_INET6) {
            throw new IOException("Disallowed HAProxy V2 address family: " + family);
        }
        // command: 0 = LOCAL (health check), 1 = PROXY (real connection)
        if (command != 0 && command != 1) {
            throw new IOException("Unknown HAProxy V2 command: " + command);
        }

        int length = ((first[14] & 0xFF) << 8) | (first[15] & 0xFF);
        if (length > 0) {
            byte[] rest = input.readNBytes(length);
            if (rest.length < length) {
                throw new IOException("Truncated HAProxy V2 header");
            }
            // V2 PROXY: 4 byte src addr, 4 byte dst addr, 2 byte src port, 2 byte dst port
            if (command == 1 && family == V2_AF_INET && length >= 12) {
                String srcAddr = ((rest[0] & 0xFF)) + "."
                        + ((rest[1] & 0xFF)) + "."
                        + ((rest[2] & 0xFF)) + "."
                        + ((rest[3] & 0xFF));
                String dstAddr = ((rest[4] & 0xFF)) + "."
                        + ((rest[5] & 0xFF)) + "."
                        + ((rest[6] & 0xFF)) + "."
                        + ((rest[7] & 0xFF));
                int srcPort = ((rest[8] & 0xFF) << 8) | (rest[9] & 0xFF);
                int dstPort = ((rest[10] & 0xFF) << 8) | (rest[11] & 0xFF);
                return new ProxyHeader(true, "TCP4", srcAddr, srcPort, dstAddr, dstPort);
            }
        }
        return new ProxyHeader(true, command == 0 ? "LOCAL" : "TCP" + (family == V2_AF_INET6 ? "6" : "4"),
                "unknown", -1, "unknown", -1);
    }

    private static boolean startsWith(byte[] source, byte[] prefix) {
        return source.length >= prefix.length && Arrays.equals(Arrays.copyOf(source, prefix.length), prefix);
    }

    private static int parseInt(String value, int fallback) {
        try {
            return Integer.parseInt(value);
        } catch (NumberFormatException ignored) {
            return fallback;
        }
    }

    /**
     * 2-2: family + source/dest + port까지 노출.
     * - present: PROXY 헤더를 받았는지
     * - family: "TCP4" / "TCP6" / "LOCAL" (v2 health check) / "UNKNOWN" (malformed)
     * - sourceAddress / sourcePort: 클라가 보낸 (또는 위조한) source
     * - destAddress / destPort: 서버 측 (보통 의미 없음)
     * 호출자는 ProxySettings.trustedProxyCidrs와 교차검증 필요.
     */
    public record ProxyHeader(boolean present, String family, String sourceAddress, int sourcePort,
                              String destAddress, int destPort) {
        public static ProxyHeader absent() {
            return new ProxyHeader(false, "", "", -1, "", -1);
        }
    }
}
