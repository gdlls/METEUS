package org.qoneq.minestom.security;

import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.format.NamedTextColor;
import net.minestom.server.event.GlobalEventHandler;
import net.minestom.server.event.player.PlayerChatEvent;
import net.minestom.server.event.player.PlayerCommandEvent;

import java.util.Map;
import java.util.UUID;
import java.util.concurrent.ConcurrentHashMap;

/**
 * 보안 매니저 — input 검증, 채팅 flood 가드, username 검증.
 *
 * <p>역할:
 * <ul>
 *   <li>명령어 / 채팅 길이 제한 (DOS 방지)</li>
 *   <li>username 화이트리스트 (mojang username 형식)</li>
 *   <li>동일 uuid의 짧은 시간 내 다중 채팅 flood 감지</li>
 * </ul>
 * </p>
 */
public final class SecurityManager {
    // vanilla mc 1.21.11에서 채팅 256자, 명령어 256자 정도가 합리적 상한.
    private static final int MAX_CHAT_LENGTH = 256;
    private static final int MAX_COMMAND_LENGTH = 256;
    // 1초 안에 5회 이상 채팅 → flood 의심
    private static final long CHAT_FLOOD_WINDOW_MS = 1000L;
    private static final int CHAT_FLOOD_LIMIT = 5;
    // 5초 안에 같은 텍스트 3회 → spam 봇 의심
    private static final long DUPLICATE_CHAT_WINDOW_MS = 5000L;
    private static final int DUPLICATE_CHAT_LIMIT = 3;

    private SecurityManager() {
    }

    public static void register(GlobalEventHandler globalEventHandler) {
        globalEventHandler.addListener(PlayerCommandEvent.class, event -> {
            if (!isValidCommand(event.getCommand())) {
                event.setCancelled(true);
                event.getPlayer().sendMessage(
                        Component.text("명령어가 비어 있거나 너무 길거나 허용되지 않는 문자가 포함되어 있습니다.", NamedTextColor.RED));
            }
        });

        globalEventHandler.addListener(PlayerChatEvent.class, event -> {
            if (!isValidChat(event.getRawMessage())) {
                event.setCancelled(true);
                event.getPlayer().sendMessage(
                        Component.text("채팅이 비어 있거나 너무 길거나 허용되지 않는 문자가 포함되어 있습니다.", NamedTextColor.RED));
                return;
            }
            // 채팅 flood / 중복 spam 감지
            if (isChatFlooding(event.getPlayer().getUuid(), event.getRawMessage())) {
                event.setCancelled(true);
                event.getPlayer().sendMessage(
                        Component.text("§c채팅이 너무 빠르거나 중복입니다! 잠시 후 다시 시도해주세요.", NamedTextColor.RED));
                return;
            }
        });

        // 플레이어 disconnect 시 flood/spam 추적 데이터 정리
        globalEventHandler.addListener(net.minestom.server.event.player.PlayerDisconnectEvent.class, event -> {
            clearPlayer(event.getPlayer().getUuid());
        });
    }

    public static boolean isValidCommand(String command) {
        if (command == null || command.isEmpty()) return false;
        // 공백만 있는 명령어는 실행할 내용이 없으므로 거부
        if (command.trim().isEmpty()) return false;
        if (command.length() > MAX_COMMAND_LENGTH) return false;
        if (command.contains("\u001b[") || command.contains("\033[")) return false;
        if (command.contains("`") || command.contains(";")) return false;
        if (isZalgo(command)) return false;
        for (int index = 0; index < command.length(); index++) {
            if (isControl(command.charAt(index))) return false;
        }
        return true;
    }

    public static boolean isValidChat(String message) {
        if (message == null || message.isEmpty()) return false;
        // 공백만 있는 메시지는 거부
        if (message.trim().isEmpty()) return false;
        if (message.length() > MAX_CHAT_LENGTH) return false;
        // § (U+00A7) 컬러코드 인젝션 차단 — 채팅에 색/포맷 코드를 주입해
        // 가짜 관리자 메시지처럼 보이게 하거나 화면을 도배하는 것을 방지한다.
        if (message.indexOf('\u00A7') >= 0) return false;
        if (message.contains("\u001b[") || message.contains("\033[")) return false;
        if (isZalgo(message)) return false;
        for (int index = 0; index < message.length(); index++) {
            if (isControl(message.charAt(index))) return false;
        }
        return true;
    }

    /**
     * Vanilla Mojang username 검증. 3~16자, 영숫자+언더스코어만.
     * 클라이언트가 보낸 username이 형식에 안 맞으면 (proxy 우회 시도) 차단.
     */
    public static boolean isValidUsername(String username) {
        if (username == null || username.isEmpty()) return false;
        if (username.length() < 3 || username.length() > 16) return false;
        for (int i = 0; i < username.length(); i++) {
            char c = username.charAt(i);
            boolean ok = (c >= 'a' && c <= 'z')
                    || (c >= 'A' && c <= 'Z')
                    || (c >= '0' && c <= '9')
                    || c == '_';
            if (!ok) return false;
        }
        return true;
    }

    public static String sanitizeInput(String input) {
        if (input == null) return "";
        StringBuilder sanitized = null;
        for (int index = 0; index < input.length(); index++) {
            char character = input.charAt(index);
            if (isControl(character)) {
                if (sanitized == null) {
                    sanitized = new StringBuilder(input.length());
                    sanitized.append(input, 0, index);
                }
            } else if (sanitized != null) {
                sanitized.append(character);
            }
        }
        return sanitized == null ? input : sanitized.toString();
    }

    // 채팅 flood / 중복 추적
    private static final Map<UUID, long[]> chatTimestamps = new ConcurrentHashMap<>();
    private static final Map<UUID, java.util.Deque<ChatEntry>> recentMessages = new ConcurrentHashMap<>();
    
    private record ChatEntry(String text, long timestamp) {}

    private static boolean isChatFlooding(UUID uuid, String message) {
        long now = System.currentTimeMillis();

        long[] timestamps = chatTimestamps.computeIfAbsent(uuid, k -> new long[CHAT_FLOOD_LIMIT]);
        synchronized (timestamps) {
            int dropCount = 0;
            for (int i = 0; i < timestamps.length; i++) {
                if (now - timestamps[i] > CHAT_FLOOD_WINDOW_MS) dropCount++;
                else break;
            }
            if (dropCount > 0) {
                // Shift expired entries left, then zero-fill the tail.
                System.arraycopy(timestamps, dropCount, timestamps, 0, timestamps.length - dropCount);
                for (int i = timestamps.length - dropCount; i < timestamps.length; i++) timestamps[i] = 0L;
            }
            int slot = -1;
            for (int i = 0; i < timestamps.length; i++) {
                if (timestamps[i] == 0L) { slot = i; break; }
            }
            if (slot == -1) {
                return true; // window 가득 참 → flood
            }
            timestamps[slot] = now;
        }

        java.util.Deque<ChatEntry> deque = recentMessages.computeIfAbsent(uuid, k -> new java.util.ArrayDeque<>(DUPLICATE_CHAT_LIMIT));
        synchronized (deque) {
            deque.addLast(new ChatEntry(message, System.currentTimeMillis()));
            while (!deque.isEmpty() && System.currentTimeMillis() - deque.peekFirst().timestamp() > DUPLICATE_CHAT_WINDOW_MS) deque.pollFirst();
            int sameCount = 0;
            for (ChatEntry entry : deque) {
                if (entry.text().equals(message)) sameCount++;
            }
            return sameCount >= DUPLICATE_CHAT_LIMIT;
        }
    }

    public static void clearPlayer(UUID uuid) {
        chatTimestamps.remove(uuid);
        recentMessages.remove(uuid);
    }

    private static boolean isControl(char character) {
        return character <= 0x1F || (character >= 0x7F && character <= 0x9F);
    }

    private static boolean isZalgo(String text) {
        int combiningCount = 0;
        for (int i = 0; i < text.length(); i++) {
            char c = text.charAt(i);
            if (c >= '\u0300' && c <= '\u036F') {
                combiningCount++;
                if (combiningCount > 1) return true;
            } else {
                combiningCount = 0;
            }
        }
        return false;
    }
}
