package org.qoneq.minestom.security;

import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.format.NamedTextColor;
import net.minestom.server.event.GlobalEventHandler;
import net.minestom.server.event.player.PlayerChatEvent;
import net.minestom.server.event.player.PlayerCommandEvent;

public final class SecurityManager {
    private SecurityManager() {
    }

    public static void register(GlobalEventHandler globalEventHandler) {
        globalEventHandler.addListener(PlayerCommandEvent.class, event -> {
            if (!isValidCommand(event.getCommand())) {
                event.setCancelled(true);
                event.getPlayer().sendMessage(
                        Component.text("명령어에 허용되지 않는 제어 문자가 포함되어 있습니다.", NamedTextColor.RED));
            }
        });

        globalEventHandler.addListener(PlayerChatEvent.class, event -> {
            if (!isValidChat(event.getRawMessage())) {
                event.setCancelled(true);
                event.getPlayer().sendMessage(
                        Component.text("채팅에 허용되지 않는 제어 문자가 포함되어 있습니다.", NamedTextColor.RED));
            }
        });
    }

    public static boolean isValidCommand(String command) {
        return isNonEmptyWithoutControls(command);
    }

    public static boolean isValidChat(String message) {
        return isNonEmptyWithoutControls(message);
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

    private static boolean isNonEmptyWithoutControls(String value) {
        if (value == null || value.isEmpty()) return false;
        for (int index = 0; index < value.length(); index++) {
            if (isControl(value.charAt(index))) return false;
        }
        return true;
    }

    private static boolean isControl(char character) {
        return character <= 0x1F || (character >= 0x7F && character <= 0x9F);
    }
}
