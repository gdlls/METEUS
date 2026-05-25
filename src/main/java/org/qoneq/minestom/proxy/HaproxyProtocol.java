package org.qoneq.minestom.proxy;

import java.io.IOException;
import java.io.PushbackInputStream;
import java.nio.charset.StandardCharsets;
import java.util.Arrays;

public final class HaproxyProtocol {
    private static final byte[] V1_PREFIX = "PROXY ".getBytes(StandardCharsets.US_ASCII);
    private static final byte[] V2_SIGNATURE = new byte[]{
            0x0D, 0x0A, 0x0D, 0x0A, 0x00, 0x0D, 0x0A, 0x51, 0x55, 0x49, 0x54, 0x0A
    };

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
        String sourceAddress = parts.length >= 3 ? parts[2] : "unknown";
        int sourcePort = parseInt(parts.length >= 5 ? parts[4] : "", -1);
        return new ProxyHeader(true, sourceAddress, sourcePort);
    }

    private static ProxyHeader consumeV2(PushbackInputStream input, byte[] first) throws IOException {
        int length = ((first[14] & 0xFF) << 8) | (first[15] & 0xFF);
        if (length > 0) {
            input.readNBytes(length);
        }
        return new ProxyHeader(true, "proxy-v2", -1);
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

    public record ProxyHeader(boolean present, String sourceAddress, int sourcePort) {
        public static ProxyHeader absent() {
            return new ProxyHeader(false, "", -1);
        }
    }
}
