package org.qoneq.minestom.command;

import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.format.NamedTextColor;
import net.minestom.server.command.builder.Command;
import net.minestom.server.entity.Player;

public class HelpCommand extends Command {
    public HelpCommand() {
        super("help", "?", "도움말");

        setDefaultExecutor((sender, context) -> {
            if (!(sender instanceof Player player)) return;
            sendHelp(player);
        });
    }

    private void sendHelp(Player player) {
        player.sendMessage(Component.text(""));
        player.sendMessage(Component.text("========== [ 서버 도움말 ] ==========", NamedTextColor.GOLD));
        player.sendMessage(Component.text("/menu - 메인 메뉴 열기", NamedTextColor.YELLOW));
        player.sendMessage(Component.text("/party help - 파티 관련 명령어 확인", NamedTextColor.YELLOW));
        player.sendMessage(Component.text("/guild help - 길드 관련 명령어 확인", NamedTextColor.YELLOW));
        player.sendMessage(Component.text("/friend - 친구 메뉴 열기", NamedTextColor.YELLOW));
        player.sendMessage(Component.text("/stats - 내 전적 확인", NamedTextColor.YELLOW));
        player.sendMessage(Component.text("/rank - 랭크 상점 열기", NamedTextColor.YELLOW));
        player.sendMessage(Component.text("/shop - 상점 열기", NamedTextColor.YELLOW));
        player.sendMessage(Component.text("/quests - 퀘스트 메뉴 열기", NamedTextColor.YELLOW));
        player.sendMessage(Component.text("/duel - 결투 관련 기능", NamedTextColor.YELLOW));
        player.sendMessage(Component.text("/lobby, /spawn - 로비로 이동", NamedTextColor.YELLOW));
        player.sendMessage(Component.text("/nick - 닉네임 변경 (권한 필요)", NamedTextColor.YELLOW));
        player.sendMessage(Component.text("/afk - 잠수 상태 전환", NamedTextColor.YELLOW));
        player.sendMessage(Component.text("/sit - 앉기", NamedTextColor.YELLOW));
        player.sendMessage(Component.text("/spectate - 관전 모드", NamedTextColor.YELLOW));
        player.sendMessage(Component.text("=====================================", NamedTextColor.GOLD));
        player.sendMessage(Component.text(""));
    }
}
