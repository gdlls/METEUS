package org.qoneq.minestom.security;

import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.format.NamedTextColor;
import net.minestom.server.entity.Player;
import net.minestom.server.event.GlobalEventHandler;
import net.minestom.server.event.player.PlayerChatEvent;
import net.minestom.server.event.player.PlayerCommandEvent;

import java.util.regex.Pattern;

public class SecurityManager {
    // 띄어쓰기, 한글, 기본 기호들을 허용하도록 패턴 수정
    private static final Pattern COMMAND_SAFE_PATTERN = Pattern.compile("^[a-zA-Z0-9_\\-./\\s가-힣]+$");
    private static final Pattern CHAT_SAFE_PATTERN = Pattern.compile("^[\\p{Print}\\s가-힣ㄱ-ㅎㅏ-ㅣ]+$");
    
    public static void register(GlobalEventHandler globalEventHandler) {
        // Command injection protection
        globalEventHandler.addListener(PlayerCommandEvent.class, event -> {
            String command = event.getCommand();
            if (!isValidCommand(command)) {
                event.setCancelled(true);
                event.getPlayer().sendMessage(Component.text("명령어에 허용되지 않는 문자가 포함되어 있습니다.", NamedTextColor.RED));
            }
        });
        
        // Chat injection protection
        globalEventHandler.addListener(PlayerChatEvent.class, event -> {
            String message = event.getRawMessage();
            if (!isValidChat(message)) {
                event.setCancelled(true);
                event.getPlayer().sendMessage(Component.text("채팅에 허용되지 않는 문자가 포함되어 있습니다.", NamedTextColor.RED));
            }
        });
    }
    
    private static boolean isValidCommand(String command) {
        if (command == null) return false;
        // 빈 명령어는 허용하지 않음 (이벤트에서 이미 걸러지겠지만 안전을 위해)
        return COMMAND_SAFE_PATTERN.matcher(command).matches();
    }
    
    private static boolean isValidChat(String message) {
        if (message == null) return false;
        return CHAT_SAFE_PATTERN.matcher(message).matches();
    }
    
    public static String sanitizeInput(String input) {
        if (input == null) return "";
        // 비정상적인 제어 문자 등 제거
        return input.replaceAll("[\\p{Cntrl}]", "");
    }
}
